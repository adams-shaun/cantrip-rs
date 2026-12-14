//! The rows the state is made of. Every one is `Copy`: plain data that names everything else by id.

mod carry;

use crate::vocab::*;

/// Whether a token, or a copy of a card or spell, is double-faced (CR 707.8a, 707.10g, 712.1), fixed as it is created,
/// whatever copy effect later applies to it (`Obj::represented_double_faced`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TokenFaces {
    /// As its card says: double-faced if its card is a double-faced card (an Incubator; a copy of a double-faced permanent,
    /// whose card is that front face). Every card, every other token.
    Card,
    /// Single-faced, though its card is a double-faced card: made as a copy of one face alone, the values a Clone copied
    /// from a double-faced permanent (CR 707.8a's example).
    One,
}

/// One object (CR 109): a card or token in some zone, or a copy of a card on the stack.
///
/// Characteristics are not stored here beyond the card it is: they are computed from the card, the copy effect it
/// entered with and the continuous effects that apply to it (CR 613), when asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Obj {
    pub card: CardId,
    pub owner: PlayerId,
    /// Who controls it. A move to another zone makes a new object (CR 400.7) and leaves this row as it was, so the row of
    /// an object that has left the battlefield keeps the player who last controlled it there: its last-known controller
    /// (CR 113.7a, 608.2h), by which a departed damage source's protection, lifelink and `Event::Damage` are judged.
    pub controller: PlayerId,
    pub zone: Zone,
    pub token: bool,
    /// This physical card was designated as a player's commander; follows the card between zones and is never copied.
    pub commander: bool,
    /// Stable identity of this designated commander across zone changes; copies never receive it.
    pub commander_id: Option<ObjectId>,
    /// In graveyard or exile and eligible for its owner's command-zone choice at the next SBA check.
    pub commander_return_pending: bool,
    pub tapped: bool,
    /// The turn it came under its controller's control: summoning sick (CR 302.6) while that is not before the
    /// turn its controller's most recent turn began on.
    pub controlled_since: u32,
    pub damage: u32,
    /// Dealt damage by a source with deathtouch since the last state-based action check (CR 704.5h).
    pub deathtouched: bool,
    /// The counters on it (CR 122). Private: they are read through `counters` and `counter_array`, taken off through
    /// `remove_counters`, and put on only by the put path, `cantrip_rules::counters`, which names the player who puts them
    /// (CR 122.6a) and lets the replacement effects of counters being put apply (CR 614.1a). Kept in place: boxed, a state
    /// copy allocates for every object with a counter and costs more than the bytes it saves (measured).
    counters: [i32; CounterKind::COUNT],
    /// Whether the current counter array is nonempty. Kept by the same private put/remove/clear paths so that the
    /// layers' common no-counter guard does not scan every counter kind on every object.
    any_counters: bool,
    /// When it entered its zone (CR 613.7d), for ordering and for layer timestamps.
    pub timestamp: u32,
    /// Since when its static abilities have given what they give, where that is not its timestamp, else zero (`granting`): the
    /// timestamp it had when a new one left it the same abilities (`GameState::give_new_timestamp`).
    pub granting_since: u32,
    /// The start of its current uninterrupted interval as a World permanent (CR 704.5k), zero while it is not one.
    /// Unlike its layer timestamp this is not reset by attaching, turning face up, or changing copies while still a World.
    /// Simultaneous acquisitions share a clock value, independently of their APNAP layer timestamp order.
    pub world_since: u32,
    /// The copy effects on it (CR 707.2, 613.2, layer 1a): the values it copied, which are its copiable values unless it
    /// is face down (`copiable`, layer 1b). An object about to be put onto the battlefield face down holds the face-down
    /// values here until it enters (`put_onto_battlefield_face_down`). A double-faced token or copy holds its own faces'
    /// exceptions here (`own_faces`), which are no copy effect on it. A spell cast as another set of its card's
    /// characteristics has those (an Adventure, CR 716.3b; a half, 709.3b; prototyped, 719.3b), but a double-faced one cast as
    /// its back face has that face up (`transformed`, CR 712.6b, 712.6e) and nothing here: which face is up is no copiable
    /// value, and a copy effect over a double-faced object is told from its own faces by this field. Neither is what bestow
    /// makes of an object, which is `bestowed`.
    pub copy: Option<Copiable>,
    /// Bestowed (CR 702.103b): the spell was cast for its bestow cost, and it and the permanent it becomes are an Aura enchantment
    /// with "enchant creature" until it ceases to be bestowed (CR 702.103e-g). A copy of the spell is bestowed too (CR 702.103c).
    /// The effects that make it one are on this object and are no copiable values (CR 707.2), so they are kept apart from
    /// `copy`: a copy of the permanent has none of them, and a bestowed permanent that becomes a copy of something keeps them
    /// over the copied values. What an object with this has is `cantrip_api::CardTable::current`, and the layers.
    pub bestowed: bool,
    /// The turn a loyalty ability of it was last activated (CR 606.3), zero for never.
    pub loyalty_turn: u32,
    /// The new object it became when it changed zones (CR 400.7), so that a reference to the old one can be
    /// followed where the rules allow ("exile that card"). No rule follows it past one move: an effect finds the object a
    /// card or spell became where it went (CR 400.7a-c, 608.2h, dash's and warp's "it"), never what that object became in
    /// turn. The loop watch's fingerprint relies on it (`cantrip_rules::loops`, `Canon::id`): past one move a reference is
    /// named only by what it still says.
    pub became: Option<ObjectId>,
    /// Its last-known information, once it has ceased to be this object (CR 400.7, 608.2h, 113.7a): the row of
    /// `GameState::last_known` taken as it changed zones or ceased to exist, whatever zone it left.
    pub last_known: Option<u32>,
    /// If it would leave the battlefield, it is exiled instead (unearth, CR 702.84a; and the like).
    pub exile_on_leave: bool,
    /// How many times its kicker (or squad, or multikicker) cost was paid as it was cast (CR 702.33d), carried from
    /// the spell to the permanent it becomes. 32-bit: a multikicker or replicate paid off one Gaea's Cradle under a token army is
    /// paid hundreds of times.
    pub kicked: u32,
    /// How many times its `optional_cost` (an additional cost that is not kicker: bargain, teamwork, behold, blight,
    /// CR 601.2b) was paid as it was cast, carried from the spell to the permanent it becomes. Kept apart from `kicked`
    /// so a card with kicker and another optional cost is not ambiguous.
    pub paid: u32,
    /// The opponent its gift was promised to as it was cast (CR 702.174k), carried from the spell to the permanent it
    /// becomes: "if its gift cost was paid" (CR 702.174b). A copy of the spell has it too (CR 707.10); a permanent
    /// that enters as a copy of one does not (CR 707.9).
    pub gift: Option<PlayerId>,
    /// The mana spent to cast it, by kind (CR 601.2h): what converge, "if at least two of a color were spent" and "the
    /// amount of mana spent to cast it" read, each kind in 32 bits. Carried from the spell to the permanent; a copy has none.
    pub spent: ManaPool,
    /// Which way it was cast (0 its mana cost, n its nth alternative cost), carried to the permanent: evoke's "if
    /// its evoke cost was paid".
    pub cast_way: u8,
    /// A Class's level (CR 717): 0 for never set, which reads as 1.
    pub class_level: u8,
    /// Prepared (CR 723.1): while it is, its controller may cast a copy of its prepare spell.
    pub prepared: bool,
    /// A copy of a card (CR 707.12, 723.3): not a card; it ceases to exist anywhere but where it may be, and leaves
    /// the stack for nowhere.
    pub card_copy: bool,
    /// For a token or a copy of a card or spell, whether it is double-faced where its card alone does not say (CR 707.8a,
    /// 707.10g), whatever copy effect later applies to it (`TokenFaces`).
    pub token_faces: TokenFaces,
    /// For a prepare spell's copy in exile: the prepared permanent it belongs to, for as long as its exemption lasts
    /// (CR 723.3c). The link is severed for good when that permanent becomes unprepared or phases out (CR 702.26f), even
    /// if it prepares again or phases in before the next state-based check ends the copy (CR 704.5e).
    pub prepared_from: Option<ObjectId>,
    /// Exiled "on an adventure" (CR 716.3d): by the player who controlled the Adventure spell as it resolved, who "may play
    /// it" for as long as it remains exiled - its owner's exile zone holds it, whoever that player is.
    pub on_adventure: Option<PlayerId>,
    /// For a spell: the kind of zone it was cast from (CR 601.2a), what rebound ("cast from your hand") and "whenever
    /// you cast a spell from exile" ask. Not carried on when it leaves the stack.
    pub cast_from: Option<ZoneKind>,
    /// The turn some of its activated abilities were last activated, and which of them (bit n is the nth of its
    /// computed ability list): "activate only once each turn" (CR 602.5b-c), counted for this object and for each
    /// instance of the ability on its own.
    pub activated_turn: u32,
    pub activated_mask: u32,
    /// What it is attached to (CR 301.5, 303.4): an Aura's or Equipment's host. Only meaningful while the host is
    /// still the object it was (`live`) and where an attachment may be; state-based actions clear it otherwise
    /// (CR 704.5m-n). Kept on the row of an object that left, as last-known information.
    pub attached_to: Option<ObjectId>,
    /// The player an Aura with "enchant player" enchants (CR 303.4, 702.5): read by "enchanted player".
    pub attached_player: Option<PlayerId>,
    /// The Aura it was put onto the battlefield with and attached to (Animate Dead's "enchant creature put onto the
    /// battlefield with this Aura").
    pub entered_with: Option<ObjectId>,
    /// The X its spell was cast with (CR 107.3m), carried to the permanent: an enters trigger that reads X.
    pub x: u32,
    /// Designations and choices a permanent carries that no counter or characteristic holds.
    pub marks: Marks,
    /// A double-faced permanent or spell with its back face up (CR 712.6b, 712.6d-e): its characteristics are the back face's.
    pub transformed: bool,
    /// For a card in exile: the permanent whose ability exiled it, which a linked ability finds it by (CR 607.2a).
    /// A new object (CR 400.7) has none.
    pub exiled: Option<ExileLink>,
    /// Face down (CR 708): a permanent is a nameless 2/2 creature, its card's real values kept in `card` and any copy
    /// effects in `copy` (the face-down values apply over them, `Marks::face_down_as`, CR 708.2a, 613.2b); a card in exile
    /// has no characteristics at all (CR 406.3a), and only those who may look
    /// at it know what card it is (`seen_by`, CR 406.3).
    pub face_down: bool,
    /// For a face-down card in exile: the seats that may look at it, a bit each (CR 406.3), every seat a game deals
    /// (`MAX_SEATS`). Those who could see where it came from, and those it was shown to since.
    pub seen_by: u8,
}

/// What represents a merged permanent besides the card or token its row names (CR 731.2), one version of it: a new merge,
/// a face turned or a copy effect below a merge ending makes a new version (`GameState::merges` is only appended to) that
/// the object is pointed at (`GameState::merged_objects`). Its row stays the object's - the same object it was before it
/// merged (CR 731.2c) - and its own card is one of its components.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Merge {
    /// The face of the object's own card that is up (CR 712.6): the values it has as a component, what a transform changes
    /// (CR 731.2i).
    pub own_face: CardId,
    /// Whether the object's own component is a token (CR 731.2d): the permanent itself is a token only while its topmost
    /// component is (`Obj::token`), but its own component goes on being one as it leaves (CR 731.3).
    pub own_token: bool,
    /// The identity of the object's own component when it is a commander.
    pub own_commander_id: Option<ObjectId>,
    /// The face-down values of the object's own component while it is face down under a face-up component (CR 731.2e): a
    /// face-down permanent a face-up card merged over is a face-up permanent, and its own card stays face down - with no
    /// characteristics to give - until it leaves, when it is revealed (CR 708.9).
    pub own_face_down: Option<CardId>,
    /// The objects merged with it, in the order they merged (CR 731.2), each placed over or under everything before it.
    pub parts: Vec<MergedPart>,
}

/// One card, token or copy of a card that merged with a permanent (CR 731.2, 702.140c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MergedPart {
    /// The card it is (its front face for a double-faced card), or a token's definition.
    pub card: CardId,
    /// The face of it that is up.
    pub face: CardId,
    /// A token, or a copy of a spell that became one as it resolved (CR 707.10f, 111.1).
    pub token: bool,
    /// The identity of this component when it is a commander.
    pub commander_id: Option<ObjectId>,
    /// Its own copiable values where they are not its card's (CR 707.2): a copy of a spell's, a prototyped spell's.
    pub copy: Option<Copiable>,
    /// It was put on top of the permanent (CR 702.140c), its characteristics the permanent's from then on (CR 731.2a), or
    /// under it.
    pub on_top: bool,
    /// The time it merged: the timestamp of the copiable effect merging is (CR 731.2a, 613.2), which a copy effect with a
    /// later one overrides and one with an earlier one is overridden by.
    pub timestamp: u32,
    /// The permanent's copiable values just before this merge - what the copy effects and merges earlier in timestamp order
    /// make them, `None` for its own face's - which this merge applies over (CR 613.2a, 613.7).
    pub prior: Option<Copiable>,
    /// It is the counterpart a meld card melded with (CR 701.42a): the permanent has only the characteristics of the pair's
    /// combined back face, its own face (`Merge::own_face`), and none of this card's (CR 713.5c). Its `face` is its card's.
    pub melded: bool,
}

/// What a permanent is marked with: exerted (CR 701.43), monstrous (CR 701.37), solved (CR 720.3b), saddled (CR 702.171), a player chosen
/// as it entered (CR 614.12a), and whose it was before an effect changed its controller (CR 613.1b). All of it ends
/// when the object does: a permanent that changes zones is a new object (CR 400.7) with none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Marks {
    /// The unlocked designations of a permanent with a shared type line (CR 709.5c): `DOOR_LEFT` is "left half unlocked",
    /// `DOOR_RIGHT` "right half unlocked". Given as it enters (CR 709.5d) or by an unlock (CR 709.5e-f); a new object
    /// (CR 400.7) has neither.
    pub doors: u8,
    /// A bit for each player whose next untap step it sits out (CR 701.43a-b). Multiple exertions by
    /// one player expire together; exertions by different players retain their own expiry.
    pub exerted_by: u8,
    /// It has become monstrous (CR 701.37b).
    pub monstrous: bool,
    /// It has become solved (CR 720.3b): a designation, neither an ability nor a copiable value, kept until it leaves the
    /// battlefield. A permanent that becomes a copy of a solved Case is not solved; a solved Case that becomes a copy of
    /// another Case stays solved.
    pub solved: bool,
    /// It is its controller's Ring-bearer (CR 701.54a-b): a designation, neither an ability nor a copiable value, given as
    /// the Ring tempts its controller and they choose it, and ended when another creature becomes that player's Ring-bearer,
    /// when another player gains control of it (`cantrip_rules::designations::ring_tempts`, the layer-2 write of its
    /// controller), or when it leaves the battlefield (CR 400.7). So a permanent that has it is always its controller's.
    pub ring_bearer: bool,
    /// The player protecting a battle (CR 310.9): chosen as it entered (CR 310.9a), the defending player of what
    /// attacks it (CR 310.9d) and the only one who may block that.
    pub protector: Option<PlayerId>,
    /// A spell cast at a time a sorcery could not have been cast (CR 307.1, 117.1a) by its card's own "you may cast this spell
    /// as though it had flash" (`CardDef::cast_as_though_flash`) - not by another permission its caster chose (CR 601.3), nor by
    /// an effect as it resolves: what Necromancy's "if you cast it any time a sorcery couldn't have been cast" asks
    /// (`CardDef::untimely_cleanup_rider`, its 2022-12-08 ruling). Kept only for a card whose text asks it.
    pub untimely_by_own_flash: bool,
    /// A spell paid for with mana that makes it uncounterable (CR 106.6, 701.5).
    pub cant_be_countered: bool,
    /// The number of the turn it was saddled (CR 702.171b): saddled until that turn ends. Zero for never.
    pub saddled_turn: u32,
    /// What was chosen for it - as it entered, or as an ability of it resolved - each with the ability that chose it
    /// (CR 607.2d, 607.2f): read only through `GameState::chosen_color` and its siblings, with the asking ability's link.
    pub choices: Choices,
    /// Who controlled it before the control-changing effects that apply to it now (CR 613.1b): it goes back to them
    /// when the last of those ends. `None` while no such effect applies.
    pub control_base: Option<PlayerId>,
    /// The timestamp up to which every control-changing effect that has reached it has applied to it (CR 613.1b, 613.7):
    /// one later than this has never applied, and a "can't gain control" (CR 101.2) keeps it from applying, as
    /// `cantrip_rules::layers::control_order_waiting` reads it; one at or before it applies however it is forbidden. Moved
    /// on by layer 2 as effects apply (`cantrip_rules::ops::settle_control`). Zero for none.
    pub control_applied: u32,
    /// Phased out (CR 110.5, 702.26b), and how: what says when it phases in. `None` while it is phased in. The object is in
    /// `Zone::PHASED_OUT` exactly while this is set.
    pub phased: Option<Phased>,
    /// The face-down values of a face-down permanent (CR 708.2a; a cloaked one's ward {2}, CR 701.58a): the intrinsic card
    /// whose values its face-down status gives it in layer 1b, over its copy effects (CR 613.2b). Set as it enters face
    /// down, gone as it is turned face up.
    pub face_down_as: Option<CardId>,
}

/// The choices an object keeps with the ability that made each (`Kept`): names chosen by different abilities of it as they
/// resolved (Petrified Hamlet's, Medomai's Prophecy's) or as it entered, and objects and players chosen as an ability of it
/// resolved or as it transformed (Zenos yae Galvus's): one for each ability and kind of choice.
pub const CHOSEN_KEPT: usize = 2;

/// A choice an object keeps with the ability that made it (`Chosen`), told apart from that ability's other choices by its
/// kind: a card name (CR 201.3), an object, or a player. An emblem may keep the ability that made it the same way
/// (`Choices::maker`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kept {
    Name(CardId),
    /// Two ordered subtype choices made by one text as it entered (CR 607.2d).
    SubtypePair([Subtype; 2]),
    Color(Color),
    Number(u32),
    Object(ObjectId),
    Player(PlayerId),
    /// A creature type chosen in secret (CR 607.2d), by the player who chose it: only that player is shown it, until it is
    /// revealed (`Cost::reveal_secret_type`).
    SecretSubtype(Subtype, PlayerId),
    /// On an emblem, no choice but what its text names: the object whose ability made it, as the object it was then (CR
    /// 114.2, 400.7), that ability being the `Chosen`'s text and way of acquiring it. Read with `Choices::maker`, by any
    /// ability of the emblem, whatever has become of that object.
    Maker(ObjectId),
}

impl Kept {
    fn same_kind(self, other: Kept) -> bool {
        core::mem::discriminant(&self) == core::mem::discriminant(&other)
    }
}

/// What was chosen for a permanent (CR 607.2d, 607.2f), each choice with the ability that made it (`Chosen`), its fields the
/// engine's alone (`ChoiceRecord`): card code reads a choice only through `GameState::chosen_color` and its siblings, with
/// the link of the ability that asks, so a permanent that has become a copy of something else, or an ability an effect
/// gave it, reads no choice that ability didn't make (CR 607.5).
///
/// The choices made as it entered are all made by one text, the text it entered with (`by`): its own "as this enters" is
/// the only one of its own that modifies how it enters (CR 614.12, 707.9a). A name, an object or a player may also be chosen
/// as an ability of it resolves, or as it transforms (CR 701.27i): kept apart (`kept`) by the ability that chose it and its
/// kind; a later choice of that kind by the same ability replaces its earlier one. A permanent that changes zones is a new
/// object with none (CR 400.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Choices {
    /// The text that made the choices as it entered, as linked abilities know it (`Linked::text`). None while it chose
    /// nothing as it entered.
    by: Option<CardId>,
    color: Option<Color>,
    subtype: Option<Subtype>,
    player: Option<PlayerId>,
    option: Option<ChosenOption>,
    number: Option<u32>,
    object: Option<ObjectId>,
    /// Names, objects and players, each with the ability that chose it: a name chosen as it entered is its entering
    /// text's.
    kept: [Option<Chosen<Kept>>; CHOSEN_KEPT],
}

/// What a permanent chose as it entered (CR 614.12a), for `ChoiceRecord::entered`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Entered {
    pub color: Option<Color>,
    pub subtype: Option<Subtype>,
    pub subtype_pair: Option<[Subtype; 2]>,
    pub player: Option<PlayerId>,
    pub card: Option<CardId>,
    pub option: Option<ChosenOption>,
    /// The number chosen as this permanent entered (CR 614.12a, 607.2d).
    pub number: Option<u32>,
    pub object: Option<ObjectId>,
}

impl Entered {
    /// Whether anything was chosen.
    pub fn any(&self) -> bool {
        *self != Entered::default()
    }
}

/// The engine's own access to what a permanent chose (`Choices`): writing it, and reading it without asking which ability
/// reads. Not part of `cantrip_api`, so card code can't name it.
pub trait ChoiceRecord {
    /// The choices `text` made as the permanent entered (CR 614.12a), acquired as its own text.
    fn entered(text: CardId, made: Entered) -> Choices;
    /// `value` chosen by `by`, an ability of the permanent, as it resolved or as the permanent transformed: replacing that
    /// ability's earlier choice of the same kind. Every place taken (`CHOSEN_KEPT`), it is kept no more (beyond practical
    /// scale, docs/known-issues.md KI-135). Whether it was kept.
    fn keep(&mut self, by: Linked, value: Kept) -> bool {
        self.keep_at(by, value, 0)
    }
    /// `keep`, at the timestamp `stamp` (`Chosen::since`): a value the ability chose before and still has keeps its own.
    fn keep_at(&mut self, by: Linked, value: Kept, stamp: u32) -> bool;
    /// Whether `by` has chosen `value` and it still stands, so choosing it again changes nothing (`Chosen::since`).
    fn holds(&self, by: Linked, value: Kept) -> bool;
    /// What was chosen, with no ability asking: the scenario dump's and the loop watch's.
    fn entered_raw(&self) -> (Option<CardId>, Entered);
    /// Every object it names: chosen as it entered, then chosen as its abilities resolved or (an emblem) what made it (the
    /// loop watch's).
    fn objects_raw(&self) -> [Option<ObjectId>; 1 + CHOSEN_KEPT];
    /// The same choices with no object chosen (the loop watch's, which hashes the objects by their canonical names).
    fn without_objects(&self) -> Choices;
}

impl ChoiceRecord for Choices {
    fn entered(text: CardId, made: Entered) -> Choices {
        let own = |value| Chosen { value, text, acquired: Acquired::OWN, since: 0 };
        Choices {
            by: made.any().then_some(text),
            color: made.color,
            subtype: made.subtype,
            player: made.player,
            option: made.option,
            number: made.number,
            object: made.object,
            kept: [made.card.map(|card| own(Kept::Name(card))), made.subtype_pair.map(|pair| own(Kept::SubtypePair(pair)))],
        }
    }

    fn holds(&self, by: Linked, value: Kept) -> bool {
        self.kept.iter().flatten().any(|c| c.text == by.text && c.acquired == by.acquired && c.value == value)
    }

    fn keep_at(&mut self, by: Linked, value: Kept, stamp: u32) -> bool {
        // A reselected entry choice uses its existing carrier, without taking another kept slot.
        if by.acquired == Acquired::OWN && self.by == Some(by.text) {
            match value {
                Kept::Color(color) if self.color.is_some() => { self.color = Some(color); return true; }
                Kept::Number(number) if self.number.is_some() => { self.number = Some(number); return true; }
                _ => {}
            }
        }
        let mine = |c: &Option<Chosen<Kept>>| {
            c.is_some_and(|c| c.text == by.text && c.acquired == by.acquired && c.value.same_kind(value))
        };
        let slot = self.kept.iter().position(mine).or_else(|| self.kept.iter().position(Option::is_none));
        match slot {
            Some(at) => {
                let since = self.kept[at].filter(|c| c.value == value).map_or(stamp, |c| c.since);
                self.kept[at] = Some(Chosen { value, text: by.text, acquired: by.acquired, since });
                true
            }
            None => false,
        }
    }

    fn entered_raw(&self) -> (Option<CardId>, Entered) {
        let card = self.kept.iter().flatten().find_map(|c| match c.value {
            Kept::Name(card) if Some(c.text) == self.by && c.acquired == Acquired::OWN => Some(card),
            _ => None,
        });
        let subtype_pair = self.kept.iter().flatten().find_map(|c| match c.value {
            Kept::SubtypePair(pair) if Some(c.text) == self.by && c.acquired == Acquired::OWN => Some(pair),
            _ => None,
        });
        (self.by, Entered { color: self.color, subtype: self.subtype, subtype_pair, player: self.player, card, option: self.option, number: self.number, object: self.object })
    }

    fn objects_raw(&self) -> [Option<ObjectId>; 1 + CHOSEN_KEPT] {
        let mut all = [self.object; 1 + CHOSEN_KEPT];
        for (at, kept) in self.kept.iter().enumerate() {
            all[1 + at] = match kept {
                Some(Chosen { value: Kept::Object(id) | Kept::Maker(id), .. }) => Some(*id),
                _ => None,
            };
        }
        all
    }

    fn without_objects(&self) -> Choices {
        let mut kept = self.kept;
        for k in &mut kept {
            if let Some(Chosen { value: Kept::Object(id) | Kept::Maker(id), .. }) = k {
                *id = ObjectId::NONE;
            }
        }
        Choices { object: None, kept, ..*self }
    }
}

impl Choices {
    /// The choices made as it entered, to `by`: only if `by` is an ability of the text that made them, which the permanent
    /// has as its own (CR 607.2d, 607.2f, 607.5).
    fn entered_to(&self, by: Linked) -> Option<&Choices> {
        (by.acquired == Acquired::OWN && self.by == Some(by.text)).then_some(self)
    }

    /// The color chosen, to `by` (`GameState::chosen_color`).
    pub fn color(&self, by: Linked) -> Option<Color> {
        self.entered_to(by).and_then(|c| c.color)
            .or_else(|| self.kept_to(by, |k| match k { Kept::Color(c) => Some(c), _ => None }))
    }

    /// The creature or land type chosen, to `by`.
    pub fn subtype(&self, by: Linked) -> Option<Subtype> {
        self.entered_to(by)?.subtype
    }

    /// Two ordered subtypes chosen by the linked text (CR 607.2d).
    pub fn subtype_pair(&self, by: Linked) -> Option<[Subtype; 2]> {
        self.kept_to(by, |k| match k { Kept::SubtypePair(pair) => Some(pair), _ => None })
    }

    /// The player chosen, to `by`: as the permanent entered, or by `by` as it resolved or as the permanent transformed.
    pub fn player(&self, by: Linked) -> Option<PlayerId> {
        self.entered_to(by).and_then(|c| c.player).or_else(|| {
            self.kept_to(by, |k| match k {
                Kept::Player(p) => Some(p),
                _ => None,
            })
        })
    }

    /// The creature type `by` chose in secret and the player who chose it (`Kept::SecretSubtype`).
    pub fn secret_subtype(&self, by: Linked) -> Option<(Subtype, PlayerId)> {
        self.kept_to(by, |k| match k { Kept::SecretSubtype(subtype, chooser) => Some((subtype, chooser)), _ => None })
    }

    /// The word chosen, to `by`.
    pub fn option(&self, by: Linked) -> Option<ChosenOption> {
        self.entered_to(by)?.option
    }

    /// The number chosen as this permanent entered or reselected by its linked ability.
    pub fn number(&self, by: Linked) -> Option<u32> {
        self.entered_to(by).and_then(|c| c.number)
            .or_else(|| self.kept_to(by, |k| match k { Kept::Number(n) => Some(n), _ => None }))
    }

    /// The object chosen, to `by`, wherever it is now: as the permanent entered, or by `by` as it resolved.
    pub fn object(&self, by: Linked) -> Option<ObjectId> {
        self.entered_to(by).and_then(|c| c.object).or_else(|| {
            self.kept_to(by, |k| match k {
                Kept::Object(id) => Some(id),
                _ => None,
            })
        })
    }

    /// The object `by` chose as an ability of it resolved, and since when it has been the one chosen (`Chosen::since`); one
    /// chosen as the permanent entered, since then (0).
    pub fn object_since(&self, by: Linked) -> Option<(ObjectId, u32)> {
        self.entered_to(by).and_then(|c| c.object).map(|id| (id, 0)).or_else(|| {
            self.kept.iter().flatten().find_map(|c| match c.value {
                Kept::Object(id) if c.to(by).is_some() => Some((id, c.since)),
                _ => None,
            })
        })
    }

    /// The card name `by` chose (`Chosen::to`): as the permanent entered, or as `by` resolved.
    pub fn card(&self, by: Linked) -> Option<CardId> {
        self.kept_to(by, |k| match k {
            Kept::Name(card) => Some(card),
            _ => None,
        })
    }

    /// On an emblem, the ability that made it (`Kept::Maker`): the object as it was then, wherever it is now.
    pub fn maker(&self) -> Option<Linked> {
        self.kept.iter().flatten().find_map(|c| match c.value {
            Kept::Maker(object) => Some(Linked { object, text: c.text, acquired: c.acquired }),
            _ => None,
        })
    }

    /// The kept choice of one kind (`of`) that `by` made (`Chosen::to`).
    fn kept_to<T>(&self, by: Linked, of: impl Fn(Kept) -> Option<T>) -> Option<T> {
        self.kept.iter().flatten().find_map(|c| c.to(by).and_then(&of))
    }
}

/// One of the words a card's text offers to choose between - words that otherwise have no rules meaning (CR 607.2f), or the
/// card types "choose a card type" offers (CR 607.2d, `CardType::WORDS`): the `index`th of `card`'s `labels` (the face whose
/// text offered them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ChosenOption {
    pub card: CardId,
    pub index: u8,
}

/// A choice kept on a permanent with the ability that made it, as linked abilities know it (CR 607.1, 607.5): the card
/// whose text it is printed in (`Linked::text`) and how the permanent acquired it - a card name chosen as an ability of it
/// resolved, which any ability it has may have made (`Marks::chosen_card`). "Choose a [value]" and "the chosen [value]" are
/// linked (CR 607.2d): the second refers only to a choice the first made, so only an ability of the same text, acquired the
/// same way, reads it (`to`). The choices made as it entered are kept with the one text that made them all
/// (`Marks::chosen_by`). A permanent that changes zones is a new object with none (CR 400.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chosen<T> {
    pub value: T,
    /// The card whose text made the choice, as linked abilities know it (`Linked::text`).
    pub text: CardId,
    /// How the permanent had the ability that made it (`Linked::acquired`).
    pub acquired: Acquired,
    /// The timestamp at which that ability made this choice, kept while it chooses the same again (0 for one made as the
    /// permanent entered): since when "the last chosen card" has been that card (Koh, the Face Stealer, `Lent::since`).
    pub since: u32,
}

impl<T: Copy> Chosen<T> {
    /// The value chosen, to `by`, an ability of the permanent: only if `by` is linked to the ability that made the choice
    /// (CR 607.2d, 607.2f, 607.5) - of the same text, acquired the same way.
    pub fn to(&self, by: Linked) -> Option<T> {
        (by.text == self.text && by.acquired == self.acquired).then_some(self.value)
    }
}

/// How a permanent phased out (CR 702.26), which decides how it phases in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Phased {
    /// The characteristics just before simultaneous phase-out (CR 608.2h, 702.26b): source information while absent,
    /// not its projected current characteristics and not a zone-change/new-object snapshot.
    pub last_known: u32,
    /// Who controlled it as it phased out: it phases in during that player's untap step (CR 502.1), under their control.
    pub under: PlayerId,
    /// It phased out indirectly, with the permanent it is attached to (CR 702.26g), and phases in with that one alone.
    pub indirect: bool,
    /// It phased out "until [that permanent] leaves the battlefield" (CR 610.4): it phases in once that object has left,
    /// and not in an untap step (CR 610.4a).
    pub until_leaves: Option<ObjectId>,
    /// "Tap that creature as it phases in this way" (Oubliette): it phases in tapped by that second one-shot effect
    /// (CR 610.4), which is no tapping event.
    pub tapped_as_it_returns: bool,
}

/// How an object came to have an ability, as linked abilities know it (CR 607.1, 607.5): by its own text - what is printed
/// on it, or the copiable values it entered the battlefield with - or by an effect that gave it the ability later: a copy
/// effect (CR 707.2), named by the timestamp of the `EffectKind::RestoreCopy` it left, or an effect that granted the ability
/// (CR 613.1f), and, for an ability that effect lends from another object (Koh, the Face Stealer's "the last chosen card",
/// Agatha's Soul Cauldron's exiled cards), the lending (`Lent`). A resolved effect is named by its timestamp; a static ability's
/// by which of its source's static abilities it is and by what gave its source that ability: the source's own text
/// (`Obj::granting`), a copy effect, or an effect that granted it. Not by the timestamp that orders the static ability's effect
/// (CR 613.7a): a new one (CR 613.7e-g) makes the ability it gives no other. Abilities an object acquired by one effect are linked only to one
/// another (CR 607.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Acquired {
    pub by: AcquiredBy,
    pub stamp: u32,
    pub part: u8,
    pub lent: Lent,
}

/// One lending of another object's abilities by an effect (CR 607.5): the donor, the particular object whose abilities
/// are lent (`Chars::grant_ability_lent`), and since when that effect has lent them to it without a break (`since`, a
/// timestamp; 0 for an effect that lends a donor's abilities for as long as that object exists). The abilities of one
/// lending are a linked pair of their own: two cards of one name lent by one effect, or one card lent again after the
/// effect lent another, are each another acquisition, linked to nothing the other's abilities did ("regardless of what
/// other abilities the object may currently have or may have had in the past"). `Lent::NONE` for an ability no donor lent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Lent {
    pub donor: ObjectId,
    pub since: u32,
}

impl Lent {
    pub const NONE: Lent = Lent { donor: ObjectId::NONE, since: 0 };

    /// `donor`, lent for as long as it is that object.
    pub const fn of(donor: ObjectId) -> Lent {
        Lent { donor, since: 0 }
    }

    /// Whether a donor lent it.
    pub fn is_some(self) -> bool {
        self.donor != ObjectId::NONE
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum AcquiredBy {
    /// Its own text.
    #[default]
    Own,
    /// A copy effect applied to it after it entered.
    Copy,
    /// An effect that granted it the ability.
    Grant,
}

impl Acquired {
    pub const OWN: Acquired = Acquired { by: AcquiredBy::Own, stamp: 0, part: 0, lent: Lent::NONE };
}

/// An individual ability's acquisition (CR 113.2c, 602.5c), independent of its current offered slot.
/// `Acquired` still groups linked abilities (CR 607); this also distinguishes the donor and equal instances.
/// `acquired` is the actual layer entry even when linked abilities count a self-granted ability as its own text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AbilityAcquisition {
    pub acquired: Acquired,
    /// The particular card whose abilities were granted, not merely its card definition.
    pub origin: ObjectId,
    /// The other object whose effect gave the object the ability (CR 113.10, 613.1f): the Equipment whose "Equipped creature has
    /// '...'" it is, which an instruction of that ability that names it ("Return Trusty Boomerang to its owner's hand") means
    /// (CR 113.7a: the ability exists on the stack independently of both). `ObjectId::NONE` for the object's own text. It is the
    /// object then - a stale id, one that has since changed zones (`Obj::became`), is a new object (CR 400.7) that effect finds nothing of.
    pub granter: ObjectId,
    /// Equal occurrences within one acquisition/origin, counted before slots can be packed or costs paid.
    pub ordinal: u8,
    /// Granted by a static ability, rather than a resolving instruction; needed by grants with activation limits.
    pub static_grant: bool,
}
impl AbilityAcquisition {
    pub const OWN: Self = Self { acquired: Acquired::OWN, origin: ObjectId::NONE, granter: ObjectId::NONE, ordinal: 0, static_grant: false };

    /// Whether a static ability of `lender` gives it, from another object that has it: one of "those abilities" of "[This] has
    /// all activated abilities of [those objects]. You may ... to activate those abilities" (Drana and Linvala, Scheming
    /// Fence). Not the same ability as the object's own text or any other effect gives it, each an ability of its own (CR
    /// 113.2c), nor one a resolved ability of `lender` gave (an ability it was lent that says "gains all activated abilities of
    /// target creature").
    pub fn lent_by(&self, lender: ObjectId) -> bool {
        self.static_grant && self.granter == lender && self.origin != ObjectId::NONE
    }
}
impl Default for AbilityAcquisition { fn default() -> Self { Self::OWN } }

/// The definition and acquisition of the ability being asked, with its source carried by the asker/item/event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AbilityInstance {
    pub ability: AbilityRef,
    pub acquisition: AbilityAcquisition,
}

impl AbilityInstance {
    /// The triggered or static ability `ability`, which the object asking has as `acquired` says: its own text, each copy
    /// effect's anew, or the effect that gave it (CR 113.2c, `PendingTrigger::instance`). What a triggered ability's stack item
    /// carries as `StackItem::ability` and `StackItem::instance`, and what a permission or an alternative cost is asked as.
    pub const fn new(ability: AbilityRef, acquired: Acquired) -> AbilityInstance {
        AbilityInstance { ability, acquisition: AbilityAcquisition { acquired, ..AbilityAcquisition::OWN } }
    }
}

/// An ability as linked abilities know it (CR 607.1, 607.2a, 607.5): the object it is an ability of, the card whose text it
/// is printed in - the object's own card, the card a copy effect gives it (CR 707.2), or the card whose ability an effect
/// granted (CR 607.1a) - read as a whole (either face of a transforming double-faced card, CR 607.1b, and either door of a
/// Room are that card: `CardTable::linked_card`), and how the object acquired it (`Acquired`). Two abilities of one object
/// are linked only when all three agree, so cards one exiled are not "exiled with" the object to an ability of another
/// text, nor to one a copy or grant effect gave it before or after (CR 607.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Linked {
    pub object: ObjectId,
    pub text: CardId,
    pub acquired: Acquired,
}

/// A card exiled by a permanent's ability, and remembered as exiled with it (CR 607.2a, 610.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExileLink {
    /// The permanent whose ability exiled it, as the object it was then.
    pub by: ObjectId,
    /// The card whose text that ability is printed in (`Linked::text`): only an ability of the same text refers to it (CR
    /// 607.2a, 607.5).
    pub text: CardId,
    /// How `by` acquired that ability (`Linked::acquired`): only an ability it acquired the same way refers to it (CR 607.5).
    pub acquired: Acquired,
    /// Where it was exiled from, and where it returns to.
    pub from: Zone,
    /// "Until [by] leaves the battlefield" (CR 610.3): it returns as soon as `by` is no longer there.
    pub until_leaves: bool,
    /// The player responsible for the original effect, for its later one-shot return (CR 610.3). A spell merely
    /// making the exiler leave is not the player returning these objects. None for an actorless rules/setup effect.
    pub return_by: Option<PlayerId>,
    /// Exiled encoded on `by` by cipher (CR 702.99b): it is encoded on that creature while both stay where they are.
    pub encoded: bool,
}

impl ExileLink {
    /// Whether it was exiled by `ability` (CR 607.2a, 607.5): by that object, with an ability of that text it acquired so.
    pub fn is_by(&self, ability: Linked) -> bool {
        self.by == ability.object && self.text == ability.text && self.acquired == ability.acquired
    }

    /// Whether it was exiled by `ability` (`is_by`), or while paying the cost of the permanent spell that became the object
    /// `ability` is of (CR 607.2q): the spell is the object that became it as it resolved, a permanent that left and came
    /// back being none (CR 400.7).
    pub fn is_by_in(&self, s: &crate::Seen, ability: Linked) -> bool {
        self.is_by(ability)
            || (self.text == ability.text
                && self.acquired == ability.acquired
                && s.obj(self.by).zone.is(ZoneKind::Stack)
                && s.obj(self.by).became == Some(ability.object))
    }

    /// A link to the ability `by`, from `from`.
    pub fn new(by: Linked, from: Zone, until_leaves: bool) -> ExileLink {
        ExileLink { by: by.object, text: by.text, acquired: by.acquired, from, until_leaves, return_by: None, encoded: false }
    }
}

impl Obj {
    /// Whether its record names another object: what it became, what it was prepared from, what it is attached to, what it
    /// entered with, what exiled it, what it is phased out until. Every field is named here, with no rest pattern, so a field
    /// added to `Obj` or `Marks` must be sorted into a link or not before the crate compiles (the announcement search in
    /// `cantrip-rules` relies on it to know a card's record tells it of no other object).
    pub fn links_an_object(&self) -> bool {
        let Obj {
            card: _,
            owner: _,
            controller: _,
            zone: _,
            token: _,
            commander: _,
            commander_id: _,
            commander_return_pending: _,
            tapped: _,
            controlled_since: _,
            damage: _,
            deathtouched: _,
            counters: _,
            any_counters: _,
            timestamp: _,
            granting_since: _,
            world_since: _,
            copy: _,
            bestowed: _,
            loyalty_turn: _,
            became,
            last_known: _,
            exile_on_leave: _,
            kicked: _,
            paid: _,
            gift: _,
            spent: _,
            cast_way: _,
            class_level: _,
            prepared: _,
            card_copy: _,
            token_faces: _,
            prepared_from,
            on_adventure: _,
            cast_from: _,
            activated_turn: _,
            activated_mask: _,
            attached_to,
            attached_player: _,
            entered_with,
            x: _,
            marks,
            transformed: _,
            exiled,
            face_down: _,
            seen_by: _,
        } = *self;
        let Marks {
            doors: _,
            exerted_by: _,
            monstrous: _,
            solved: _,
            ring_bearer: _,
            protector: _,
            untimely_by_own_flash: _,
            cant_be_countered: _,
            saddled_turn: _,
            choices,
            control_base: _,
            control_applied: _,
            phased,
            face_down_as: _,
        } = marks;
        became.is_some()
            || prepared_from.is_some()
            || attached_to.is_some()
            || entered_with.is_some()
            || exiled.is_some()
            || phased.is_some_and(|p| p.until_leaves.is_some())
            || choices.entered_raw().1.object.is_some()
            || choices.maker().is_some()
    }

    /// A token that has left the battlefield (CR 111.8): in another zone until the state-based actions next end it there
    /// (CR 111.7, 704.5d). It can't move to another zone or come back onto the battlefield - if it would, it stays where it
    /// is. A phased-out token is still on the battlefield (CR 702.26d); one ceased to exist, or still being created, is in
    /// no zone.
    pub fn left_battlefield_token(&self) -> bool {
        self.token && !matches!(self.zone.kind(), ZoneKind::Battlefield | ZoneKind::PhasedOut | ZoneKind::Gone)
    }

    /// A fresh object in `zone`, with nothing about it set: the rules' own source for an ability that has none (the
    /// monarch's, rad counters'), which is in no zone's list, as well as any new object its caller puts in one.
    pub fn new(card: CardId, owner: PlayerId, zone: Zone) -> Obj {
        Obj {
            card,
            owner,
            controller: owner,
            zone,
            token: false,
            commander: false,
            commander_id: None,
            commander_return_pending: false,
            tapped: false,
            controlled_since: 0,
            damage: 0,
            deathtouched: false,
            counters: [0; CounterKind::COUNT],
            any_counters: false,
            timestamp: 0,
            granting_since: 0,
            world_since: 0,
            copy: None,
            bestowed: false,
            loyalty_turn: 0,
            became: None,
            last_known: None,
            exile_on_leave: false,
            kicked: 0,
            paid: 0,
            gift: None,
            spent: ManaPool::default(),
            cast_way: 0,
            class_level: 0,
            prepared: false,
            card_copy: false,
            token_faces: TokenFaces::Card,
            prepared_from: None,
            on_adventure: None,
            cast_from: None,
            activated_turn: 0,
            activated_mask: 0,
            attached_to: None,
            attached_player: None,
            entered_with: None,
            x: 0,
            marks: Marks::default(),
            transformed: false,
            exiled: None,
            face_down: false,
            seen_by: 0,
        }
    }

    /// The timestamp that names what its static abilities give (`Acquired::stamp`): since when it has had them and they have given
    /// it. A new timestamp that only orders its effects (CR 613.7e-g) leaves it as it is.
    pub fn granting(&self) -> u32 {
        if self.granting_since != 0 { self.granting_since } else { self.timestamp }
    }

    pub fn counters(&self, kind: CounterKind) -> i32 {
        self.counters[kind as usize]
    }

    /// A face-down card in a zone other than the battlefield and the stack (a card exiled face down): it has no
    /// characteristics (CR 406.3a). A face-down permanent, phased out or not, and a face-down spell have those of CR 708.2a.
    pub fn face_down_card(&self) -> bool {
        self.face_down && !matches!(self.zone.kind(), ZoneKind::Battlefield | ZoneKind::PhasedOut | ZoneKind::Stack)
    }

    /// Its copiable values (CR 707.2) where they are not its card's own: its copy effects' (`copy`, layer 1a), and over
    /// them, while it is a face-down permanent, the face-down values (layer 1b, CR 613.2b, 708.2a) - so a face-down
    /// permanent that becomes a copy is still a nameless 2/2, and the copy once turned face up (CR 708.10). What every
    /// reader of what an object is reads; `copy` alone is what it is once turned face up.
    pub fn copiable(&self) -> Option<Copiable> {
        match self.face_down_values() {
            Some(card) => Some(Copiable::of(card)),
            None => self.copy,
        }
    }

    /// The face-down values a face-down permanent has in layer 1b (`Marks::face_down_as`): set only as a permanent enters
    /// face down and cleared as it is turned face up, and a new object starts with none, so a card exiled face down
    /// (which has no characteristics at all) never has them.
    pub fn face_down_values(&self) -> Option<CardId> {
        self.marks.face_down_as
    }

    /// The card whose values it has from its copy effects and face-down status (layers 1a and 1b), if not its own card:
    /// `copiable().map(|c| c.card)` without copying the values.
    ///
    /// A double-faced token's or copy's own copiable values (CR 707.8a, 707.10g) are no copy effect over another card: its faces are those of
    /// its card, as a double-faced card's are, and its exceptions apply to whichever is up (`layers`), so it has none here.
    pub fn copied_card(&self) -> Option<CardId> {
        match self.marks.face_down_as {
            Some(card) => Some(card),
            None => self.copy.as_ref().filter(|c| !self.own_faces(c)).map(|c| c.card),
        }
    }

    /// Whether `copy`, its copy values, are a double-faced token's own faces (CR 707.8a), or those of a copy of a double-faced
    /// spell (CR 707.10g): a token or copy whose card is the front face of the double-faced object it copies, and whose values
    /// its creation kept for their exceptions, which apply to whichever face is up (`Copiable::own_faces_of`). Values a copy
    /// effect gives it later - Mirrorweave, Saheeli's "becomes a copy", a Clone's copy it entered as - are a copy effect over
    /// it, as on a card (CR 707.2), even where the card they copy is one of its own faces.
    pub fn own_faces(&self, copy: &Copiable) -> bool {
        (self.token || self.card_copy) && copy.is_own_faces()
    }

    /// Whether it is represented by a double-faced card or a double-faced token (CR 707.8a, 712.1), with a back face to be
    /// turned over to (CR 701.27a), given whether its card is a double-faced card (`CardDef::double_faced`;
    /// `Query::double_faced`). A card with a copy effect on it is still its card (Glasspool Mimic); a token made as a copy of
    /// one face alone (a copy of a Clone that copied a double-faced permanent, CR 707.8a's example) is single-faced
    /// (`TokenFaces::One`).
    pub fn represented_double_faced(&self, card_double_faced: bool) -> bool {
        card_double_faced && self.token_faces != TokenFaces::One
    }

    /// Whether it has any counter on it.
    pub fn has_counters(&self) -> bool {
        self.any_counters
    }

    /// Every kind of counter on it, by `CounterKind` number.
    pub fn counter_array(&self) -> [i32; CounterKind::COUNT] {
        self.counters
    }

    /// The kinds of counter on it, with how many of each, in `CounterKind` order.
    pub fn counter_kinds(&self) -> impl Iterator<Item = (CounterKind, i32)> + '_ {
        self.any_counters.then_some(&self.counters).into_iter().flat_map(|c| c.iter().enumerate().filter(|(_, n)| **n != 0).map(|(k, &n)| (CounterKind::ALL[k], n)))
    }

    /// Takes up to `n` counters of one kind off it (CR 122.1), never below none. Taking counters off is not putting
    /// them on, so anything may do it.
    pub fn remove_counters(&mut self, kind: CounterKind, n: i32) {
        let c = &mut self.counters[kind as usize];
        let had = *c != 0;
        *c = (*c - n.max(0)).max(0);
        if had && *c == 0 {
            self.any_counters = self.counters.iter().any(|&n| n != 0);
        }
    }

    /// Takes every counter off it: an object made into a normal form, for comparing positions (`cantrip_rules::loops`).
    pub fn clear_counters(&mut self) {
        self.counters = [0; CounterKind::COUNT];
        self.any_counters = false;
    }

    /// The write of the put path. Only `cantrip_rules::counters` calls this, once it has named the player putting the
    /// counters and applied the replacement effects of their being put (CR 122.6, 122.6a, 614.1a); a test there,
    /// `only_the_put_path_puts_counters`, fails the build of any other caller. Negative counts are ignored.
    #[doc(hidden)]
    pub fn put_path_add(&mut self, counts: &[i32; CounterKind::COUNT]) {
        if !counts.iter().any(|&add| add > 0) {
            return;
        }
        for (n, &add) in self.counters.iter_mut().zip(counts) {
            if add > 0 {
                *n += add;
                self.any_counters = true;
            }
        }
    }

    /// A counter put on it with no put path, for this crate's tests of the state.
    #[cfg(test)]
    pub(crate) fn test_counter(&mut self, kind: CounterKind) {
        let mut counts = [0; CounterKind::COUNT];
        counts[kind as usize] = 1;
        self.put_path_add(&counts);
    }
}

/// An ability an exception of a copy effect adds (CR 707.9b), and how many instances of it the copy has (CR 113.2c). An
/// empty slot has none. With `index` `TEXT`, it is the whole text of `card` the exception adds (`Copiable::with_text`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExtraAbility {
    pub card: CardId,
    pub index: u8,
    pub instances: u32,
}

/// The characteristics whose defining abilities a copy effect did not copy (CR 707.9d). Kept per text, not inferred
/// from the final characteristic: an ability acquired by a later copy effect is not excluded by an earlier exception.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CdaExclusions(u8);

impl CdaExclusions {
    pub const NONE: Self = Self(0);
    pub const TYPES: Self = Self(1);
    pub const COLOR: Self = Self(2);
    pub const PT: Self = Self(4);

    pub fn contains(self, characteristic: Self) -> bool {
        self.0 & characteristic.0 != 0
    }

    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// The texts the exceptions of a copy's values add, each instance once (`Copiable::extra_texts`). A walk of a few slots kept
/// small and plain, since every object's texts are walked (`CardTable::texts`) and nearly every object has none.
#[derive(Clone, Debug)]
pub struct ExceptionTexts<'a> {
    slots: std::iter::Enumerate<std::slice::Iter<'a, ExtraAbility>>,
    exclusions: u32,
    text: (CardId, CdaExclusions),
    left: u32,
}

impl<'a> ExceptionTexts<'a> {
    /// The texts among `slots`, with the defining abilities earlier copy effects excluded from each.
    #[inline]
    fn of(slots: &'a [ExtraAbility], exclusions: u32) -> ExceptionTexts<'a> {
        ExceptionTexts { slots: slots.iter().enumerate(), exclusions, text: (CardId(0), CdaExclusions::NONE), left: 0 }
    }
}

impl Iterator for ExceptionTexts<'_> {
    type Item = (CardId, CdaExclusions);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.left > 0 {
            self.left -= 1;
            return Some(self.text);
        }
        for (i, slot) in self.slots.by_ref() {
            // An empty slot has no instances, and the slots after it are empty too.
            if slot.instances == 0 {
                break;
            }
            if slot.is_text() {
                self.text = (slot.card, CdaExclusions(((self.exclusions >> Copiable::extra_cda_shift(i)) & 7) as u8));
                self.left = slot.instances - 1;
                return Some(self.text);
            }
        }
        None
    }
}

impl ExtraAbility {
    pub const NONE: ExtraAbility = ExtraAbility { card: CardId(0), index: 0, instances: 0 };
    /// The `index` of a slot that holds an exception's text (`Copiable::with_text`), not one ability of it.
    pub const TEXT: u8 = u8::MAX;

    #[inline]
    fn is_text(&self) -> bool {
        self.index == ExtraAbility::TEXT
    }

    pub fn ability(&self) -> AbilityRef {
        AbilityRef { card: self.card, index: self.index }
    }
}

/// Copiable values (CR 707.2): a card's printed values, and the exceptions copy effects have added to them
/// (CR 707.9b-d). A copy of a copy copies these, exceptions included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Copiable {
    pub card: CardId,
    /// Card types added by exceptions: Phyrexian Metamorph is an artifact in addition to its other types. With
    /// its types stated (`types_stated`), every card type it has but a kept instant or sorcery (CR 205.1a). With its creature
    /// types alone stated (`creature_types_stated`), still added to the card's.
    pub extra_types: TypeSet,
    /// Subtypes added by exceptions, as Phantasmal Image is an Illusion in addition to its other types. With
    /// its types stated, every subtype it has; with its creature types alone stated, every creature type it has. One that
    /// corresponds to no card type these values give (CR 205.3d) is not gained: `cantrip_api::copiable_subtypes` leaves it
    /// out, and the values a copy takes are without it (`Query::copiable_values`, `cantrip_api::settled_subtypes`). Until then
    /// it is kept, as the same exception may name the card type after it.
    pub extra_subtypes: SubtypeSet,
    /// Abilities added by exceptions, in order, each distinct ability once with the number of its instances (CR 113.2c):
    /// a Thespian's Stage that copies a Stage-copy, or itself, has one more instance of the Stage's ability each time.
    pub extra_abilities: [ExtraAbility; Copiable::EXTRA_ABILITIES],
    /// Keywords added by exceptions: "except it has haste".
    pub extra_keywords: Keywords,
    /// "Except it's black" (CR 707.9b): these are its colors, and a color-defining ability it copies is left behind
    /// (CR 707.9d).
    pub colors: Option<ColorSet>,
    /// "Except it's 4/4" (CR 707.9b, 707.9d): its power and toughness, whatever the copied card has or defines, when
    /// `stated` has `STATED_PT` (`pt`), and 0/0 otherwise.
    pub stated_pt: (i32, i32),
    /// "Except its name is X" (CR 707.9b): its name, whatever the copied card is called.
    pub name: Option<&'static str>,
    /// The exceptions that are a yes or no, one bit each (`Copiable::STATED_*`): read and set through `types_stated`,
    /// `has_no_cost`, `legendary_stated`, `stated_loyalty`, `pt`, `faces` and their builders. Packed, with `loyalty`,
    /// `stated_pt` and `front`, into the bytes the values had to spare, so an `Obj` pays nothing for the rare exceptions.
    pub stated: u16,
    /// "Except it has starting loyalty X": the loyalty, when `stated` has `STATED_LOYALTY`, and 0 otherwise.
    pub loyalty: i32,
    /// The words of its text changed from the card's (CR 612.4, 612.2a): a token made by an ability whose text was
    /// changed has the colors and creature types the changed text names, and so does a copy of it.
    pub words: Words,
    /// No exception: with `STATED_FACES_OF`, the front face of the double-faced card or token these are the copiable
    /// values of (CR 707.8a), with `STATED_BACK_UP` if its back face was up - so a token made as a copy of them is
    /// double-faced, its card that front face (`faces`). A copy effect on an object copies `card` alone, whatever this says
    /// (CR 707.8: the face that is up). With `STATED_COPY_EFFECT`, these are not that object's own faces' values but a copy
    /// effect's over both of them. Kept in the bytes the values had to spare, as `stated` is.
    pub front: CardId,
    /// The values of a merged permanent (CR 731.2a, 702.140e): these are its topmost component's, and it also has every
    /// ability of each of the values this names in `GameState::merged_sources` (one more than the index of their run, zero for
    /// none) - its other components', each as it is.
    /// Copiable (the Ikoria release notes: "the characteristics of the combined merged creature are copiable"), so a copy
    /// of a merged permanent has the abilities too, though it is one object of one card. Empty for any other values.
    pub merged: u32,
    /// CR 707.9d exclusions, three bits each: the primary text, the merged sources as a group, then each exception slot.
    /// Set by the characteristic-replacing builders, only for texts already present. A later `with_text` starts with none.
    #[doc(hidden)]
    pub cda_exclusions: [u8; 3],
    /// Subtypes exceptions added that only one of a double-faced object's faces gained (CR 707.8a, 205.3d): The Scarab God's
    /// token of Edgar, Charmed Groom is a Zombie as Edgar, a creature, and not as the Coffin, an artifact. A face has
    /// them by its own card types alone, never by one a later exception adds: that Coffin copied by Applied Geometry is a
    /// Fractal creature and still no Zombie. Set only as the values are taken (`cantrip_api::settled_subtypes`).
    pub one_face_subtypes: SubtypesKey,
}

impl Copiable {
    /// A card's own printed values: a copy of it with no exceptions.
    pub const fn of(card: CardId) -> Copiable {
        Copiable {
            card,
            extra_types: TypeSet::NONE,
            extra_subtypes: SubtypeSet::NONE,
            extra_abilities: [ExtraAbility::NONE; Copiable::EXTRA_ABILITIES],
            extra_keywords: Keywords::NONE,
            colors: None,
            stated_pt: (0, 0),
            name: None,
            stated: 0,
            loyalty: 0,
            words: Words::NONE,
            front: CardId(0),
            merged: 0,
            cda_exclusions: [0; 3],
            one_face_subtypes: SubtypesKey::NONE,
        }
    }

    // Three bits for each exception text plus the primary and merged-source groups must fit losslessly.
    const CDA_BITS_FIT: () = assert!(6 + Self::EXTRA_ABILITIES * 3 <= 24);

    fn cda_bits(&self) -> u32 {
        let () = Self::CDA_BITS_FIT;
        u32::from_le_bytes([self.cda_exclusions[0], self.cda_exclusions[1], self.cda_exclusions[2], 0])
    }

    fn set_cda_bits(&mut self, bits: u32) {
        let [a, b, c, _] = bits.to_le_bytes();
        self.cda_exclusions = [a, b, c];
    }

    fn extra_cda_shift(slot: usize) -> usize {
        6 + slot * 3
    }

    /// Defining abilities excluded from the primary card's text by copy effects (CR 707.9d).
    pub fn excluded_cdas(&self) -> CdaExclusions {
        CdaExclusions((self.cda_bits() & 7) as u8)
    }

    /// Defining abilities excluded from all the already-merged components by a later copy effect (CR 707.9d).
    pub fn merged_excluded_cdas(&self) -> CdaExclusions {
        CdaExclusions(((self.cda_bits() >> 3) & 7) as u8)
    }

    /// A characteristic-replacing exception excludes the existing texts' defining abilities, not later acquisitions.
    pub(crate) fn exclude_cdas(mut self, excluded: CdaExclusions) -> Self {
        let mut bits = self.cda_bits() | u32::from(excluded.0);
        if self.merged != 0 {
            bits |= u32::from(excluded.0) << 3;
        }
        for (i, extra) in self.extra_abilities.iter().enumerate().take_while(|(_, e)| e.instances > 0) {
            if extra.is_text() {
                bits |= u32::from(excluded.0) << Self::extra_cda_shift(i);
            }
        }
        self.set_cda_bits(bits);
        if excluded.contains(CdaExclusions::TYPES) {
            self.extra_keywords.0 &= !Keywords::of(&[Keyword::Changeling]).0;
        }
        self
    }

    /// "Except it's a 6/6 green Dinosaur creature" (CR 707.9b, 205.1a): the exception states its card types (`typed`).
    pub const STATED_TYPES: u16 = 1;
    /// "Except it has no mana cost" (`costless`).
    pub const STATED_NO_COST: u16 = 1 << 1;
    /// "Except it's legendary" or "except it isn't legendary" (`legendary`, `nonlegendary`); which is `LEGENDARY`.
    pub const STATED_LEGENDARY: u16 = 1 << 2;
    pub const LEGENDARY: u16 = 1 << 3;
    /// "Except it has starting loyalty X" (`with_loyalty`).
    pub const STATED_LOYALTY: u16 = 1 << 4;
    /// No exception: with `faces`, the double-faced object these are the values of had its back face up (CR 707.8a: a
    /// token copy of it enters back face up).
    pub const STATED_BACK_UP: u16 = 1 << 5;
    /// No exception: a double-faced token's own copy values, kept by its creation for their exceptions over its faces
    /// (CR 707.8a, `Obj::own_faces`). Never on values a copy effect gives an object.
    pub const STATED_OWN_FACES: u16 = 1 << 6;
    /// No exception: `front` names the double-faced object these are the values of (`faces`).
    pub const STATED_FACES_OF: u16 = 1 << 7;
    /// "Except it's [power]/[toughness]" (`sized`): `stated_pt` is its power and toughness.
    pub const STATED_PT: u16 = 1 << 8;
    /// "Except it doesn't copy that creature's color" (`uncopied_color`): the copy effect leaves color alone, so its colors
    /// are those the values it was applied over give (CR 707.9c, 613.2a).
    pub const STATED_UNCOPIED_COLOR: u16 = 1 << 9;
    /// "Except it's [color] in addition to its other colors" (`with_color`): `colors` are added to the colors of the copied
    /// card's mana cost (CR 707.9d), not its colors.
    pub const STATED_ADDED_COLOR: u16 = 1 << 10;
    /// "Except it's a 4/4 black Zombie" (CR 707.9b, 205.1a): the exception states its creature types, and no card type
    /// (`creature_typed`).
    pub const STATED_CREATURE_TYPES: u16 = 1 << 11;
    /// No exception: with `faces`, these are the values a copy effect gives that double-faced object, over both of its faces
    /// (`over_both_faces`). Said of them, never worked out from the card they name: an object may be a copy of one of its own
    /// faces (a Delver of Secrets Mirrorweave made a copy of another), and both its faces are then that face (CR 707.8a).
    pub const STATED_COPY_EFFECT: u16 = 1 << 12;
    /// The bits that are no exception.
    const STATED_FACES: u16 = Copiable::STATED_BACK_UP | Copiable::STATED_OWN_FACES | Copiable::STATED_FACES_OF | Copiable::STATED_COPY_EFFECT;

    /// The front face of the double-faced card or token these are the copiable values of (CR 707.8a), if they are one's.
    pub fn faces(&self) -> Option<CardId> {
        (self.stated & Copiable::STATED_FACES_OF != 0).then_some(self.front)
    }

    /// These values, as those of the double-faced card or token whose front face is `front`, back face up if `back_up`
    /// (`faces`), or of no double-faced object with `None`. They are its own faces': a copy effect's over them are
    /// `over_both_faces`.
    pub fn from_faces(mut self, front: Option<CardId>, back_up: bool) -> Copiable {
        self.stated &= !Copiable::STATED_FACES;
        self.front = front.unwrap_or(CardId(0));
        if front.is_some() {
            self.stated |= Copiable::STATED_FACES_OF;
            if back_up {
                self.stated |= Copiable::STATED_BACK_UP;
            }
        }
        self
    }

    /// These values, of a double-faced object (`from_faces`), as those a copy effect on it gives it: each of its faces has
    /// them, whichever card they copy (CR 707.8a: "as modified by any other copy effects that apply to that object").
    pub fn over_both_faces(mut self) -> Copiable {
        self.stated |= Copiable::STATED_COPY_EFFECT;
        self
    }

    /// Whether these are a copy effect's over both faces of the double-faced object they are the values of (`faces`), and not
    /// that object's own faces' (`over_both_faces`).
    pub fn is_over_both_faces(&self) -> bool {
        self.stated & Copiable::STATED_COPY_EFFECT != 0
    }

    /// Whether the double-faced object these are the values of (`faces`) had its back face up.
    pub fn back_up(&self) -> bool {
        self.stated & Copiable::STATED_BACK_UP != 0
    }

    /// These values as a double-faced token's or copy's own, over its faces from `front` (`STATED_OWN_FACES`): only the
    /// creation of a token, or of a copy of a card or spell, makes them.
    pub fn own_faces_of(self, front: CardId) -> Copiable {
        let mut c = self.from_faces(Some(front), false);
        c.stated |= Copiable::STATED_OWN_FACES;
        c
    }

    /// Whether these are a double-faced token's or copy's own copy values (`STATED_OWN_FACES`).
    pub fn is_own_faces(&self) -> bool {
        self.stated & Copiable::STATED_OWN_FACES != 0
    }

    /// "Except it's a 6/6 green Dinosaur creature" (CR 707.9b, 205.1a): the exception states its card types, so its card types
    /// and subtypes are `extra_types` and `extra_subtypes` instead of the copied card's, and a characteristic-defining
    /// ability that defines them (Changeling) is not copied (CR 707.9d). See `Copiable::typed`.
    pub fn types_stated(&self) -> bool {
        self.stated & Copiable::STATED_TYPES != 0
    }

    /// "Except it's a 4/4 black Zombie" (CR 707.9b, 205.1a): the exception states its creature types alone, so those of
    /// `extra_subtypes` are its creature types instead of the copied card's, and its card types and its subtypes of other sets
    /// are the copied card's. See `Copiable::creature_typed`.
    pub fn creature_types_stated(&self) -> bool {
        self.stated & Copiable::STATED_CREATURE_TYPES != 0
    }

    /// "Except it has no mana cost" (CR 707.9b): its mana value is 0 and it cannot be cast for a cost.
    pub fn has_no_cost(&self) -> bool {
        self.stated & Copiable::STATED_NO_COST != 0
    }

    /// "Except it's legendary" (`Some(true)`) or "except it isn't legendary" (`Some(false)`, CR 707.9b, 205.4): whether it
    /// has the legendary supertype, whatever the copied card has; its other supertypes are the card's. `None` keeps the
    /// card's. A later exception overrides an earlier one: a copy of a copy is what the copy is, then this copy's exceptions
    /// (CR 707.9b).
    pub fn legendary_stated(&self) -> Option<bool> {
        (self.stated & Copiable::STATED_LEGENDARY != 0).then_some(self.stated & Copiable::LEGENDARY != 0)
    }

    /// "Except it has starting loyalty X" (CR 707.9b, 306.5b): its printed loyalty, which a planeswalker enters with as
    /// loyalty counters, whatever the copied card prints. Ob Nixilis, the Adversary's copy.
    pub fn stated_loyalty(&self) -> Option<i32> {
        (self.stated & Copiable::STATED_LOYALTY != 0).then_some(self.loyalty)
    }

    /// "Except its name is X."
    pub fn named(mut self, name: &'static str) -> Copiable {
        self.name = Some(name);
        self
    }

    /// Whether any exception is stated: a copy with none is the card itself.
    pub fn has_exceptions(&self) -> bool {
        self.extra_types.0 != 0
            || !self.extra_subtypes.is_empty()
            || !self.one_face_subtypes.is_empty()
            || self.stated & !Copiable::STATED_FACES != 0
            || self.extra_abilities[0].instances > 0
            || self.extra_keywords.0 != 0
            || self.colors.is_some()
            || self.pt().is_some()
            || self.name.is_some()
            || !self.words.is_printed()
            || self.merged != 0
            || self.cda_exclusions != [0; 3]
    }

    /// These values without the abilities of a merged permanent's other components (`merged`): its topmost component's.
    pub fn unmerged(mut self) -> Copiable {
        self.merged = 0;
        self.set_cda_bits(self.cda_bits() & !(7 << 3));
        self
    }

    /// "Except it's a [type] in addition to its other types."
    pub fn with_type(mut self, t: CardType) -> Copiable {
        self.extra_types = self.extra_types.with(t);
        self
    }

    /// "Except it's a [subtypes] [card type]", with no "in addition to its other types": an exception that names a card type
    /// ("a 6/6 green Dinosaur creature"), so these are its card types and subtypes instead of the copied card's (CR 707.9b,
    /// 205.1a: "the new card type(s) replaces any existing card types", and the subtypes correlated with a removed card type go
    /// with it). One that names a subtype alone ("a 4/4 black Zombie") sets no card type: it is `creature_typed`. Supertypes
    /// are kept: a copy of a legendary card is legendary. An instant or sorcery keeps that type (CR 205.1a). A
    /// characteristic-defining ability of the copied card that defines its subtypes is not copied (CR 707.9d: Changeling). It
    /// replaces the types and subtypes earlier exceptions of these values added, and an exception applied after it adds to it;
    /// a copy of the copy is what the copy is (CR 707.9b). Taskmaster, Mercenary Mimic ("he's a legendary Human Mercenary
    /// Villain creature") and Dino DNA ("a 6/6 green Dinosaur creature") print it. Ardyn, the Usurper ("a 5/5 black Demon")
    /// names no card type and uses it all the same, for its own ruling's sake (its card file says which).
    pub fn typed(mut self, types: TypeSet, subtypes: SubtypeSet) -> Copiable {
        self.extra_types = types;
        self.extra_subtypes = subtypes;
        self.one_face_subtypes = SubtypesKey::NONE;
        self.stated |= Copiable::STATED_TYPES;
        self.exclude_cdas(CdaExclusions::TYPES)
    }

    /// "Except it's a [creature types]", with no card type named and no "in addition to its other types" ("a 4/4 black
    /// Zombie"): these are its creature types instead of the copied card's, and nothing else of its type line changes (CR
    /// 707.9b, 205.1a: "the new subtype(s) replaces any existing subtypes from the appropriate set", and "removing an object's
    /// subtype doesn't affect its card types at all"). So a copy of an artifact creature is an artifact creature still, and of
    /// an Equipment, a Forest or a Saga still that; the creature types earlier exceptions of these values added are
    /// replaced, the card types and other subtypes they added stay, and an exception applied after it adds to it. A copy that
    /// is neither a creature nor a kindred gains none of them (CR 205.3d, `cantrip_api::copiable_subtypes`). Changeling, which
    /// defines its creature types, is not copied (CR 707.9d). An exception that names a card type is `typed`. The Scarab God,
    /// Hashaton, Scarab's Fist, Lazotep Quarry and Croaking Counterpart ("a 1/1 green Frog") print it. Eternalize and embalm
    /// (CR 702.128a, 702.129a) make a Zombie in addition to its other types, and use `with_subtype`.
    pub fn creature_typed(mut self, creature_types: SubtypeSet) -> Copiable {
        self.extra_subtypes = self.extra_subtypes.minus(SubtypeSet::CREATURE_TYPES).union(creature_types);
        if !self.one_face_subtypes.is_empty() {
            self.one_face_subtypes = SubtypesKey::of(self.one_face_subtypes.set().minus(SubtypeSet::CREATURE_TYPES));
        }
        self.stated |= Copiable::STATED_CREATURE_TYPES;
        self.exclude_cdas(CdaExclusions::TYPES)
    }

    /// "Except it's a [subtype] in addition to its other types."
    pub fn with_subtype(mut self, s: Subtype) -> Copiable {
        self.extra_subtypes = self.extra_subtypes.with(s);
        self
    }

    /// The most distinct abilities exceptions add to one copy. Each card that prints such an exception adds its own one
    /// ability (Thespian's Stage, Phantasmal Image, Evil Twin, Likeness Looter), so a copy gathers one per such card in its
    /// chain of copies. A list that is full takes no more, as every full list does.
    pub const EXTRA_ABILITIES: usize = 6;

    /// "Except it has [this ability]." Another instance of an ability the exceptions already add is counted in its slot
    /// (CR 113.2c). The count is 32-bit: repeated self-copying by Thespian's Stage can pass 255 in a timed game.
    /// A new one with every slot taken (`EXTRA_ABILITIES`) is not added: the values are left as they were.
    pub fn with_ability(mut self, ability: AbilityRef) -> Copiable {
        let slot = self
            .extra_abilities
            .iter()
            .enumerate()
            .position(|(i, e)| e.instances > 0 && e.ability() == ability && (!e.is_text() || self.cda_bits() >> Self::extra_cda_shift(i) & 7 == 0))
            .or_else(|| self.extra_abilities.iter().position(|e| e.instances == 0));
        let Some(slot) = slot else { return self };
        let e = &mut self.extra_abilities[slot];
        *e = ExtraAbility { card: ability.card, index: ability.index, instances: e.instances + 1 };
        self
    }

    /// "Except it has \"[a static ability]\"" (CR 707.9b), for an ability that is no activated or triggered ability but a
    /// rule its card lists beside them - a cost change, a static ability, a replacement effect: the whole text of `card`, a
    /// definition that has only what the exception gives, read as the copy's own text (`CardTable::texts`). Firion, Wild Rose
    /// Warrior's token has "This Equipment's equip abilities cost {2} less to activate." Another instance of it is counted as
    /// `with_ability` counts one (CR 113.2c), and it takes a slot of `extra_abilities` as an ability does.
    pub fn with_text(self, card: CardId) -> Copiable {
        self.with_ability(AbilityRef { card, index: ExtraAbility::TEXT })
    }

    /// Every instance of the abilities the exceptions add, in order (CR 707.9b, 113.2c); not the texts (`extra_texts`).
    pub fn extra_instances(&self) -> impl Iterator<Item = AbilityRef> + '_ {
        self.extra_abilities
            .iter()
            .take_while(|e| e.instances > 0)
            .filter(|e| !e.is_text())
            .flat_map(|e| (0..e.instances).map(move |_| e.ability()))
    }

    /// Every instance of the texts the exceptions add (`with_text`), in order (CR 707.9b, 113.2c).
    #[inline]
    pub fn extra_texts(&self) -> impl Iterator<Item = CardId> + '_ {
        self.extra_texts_with_exclusions().map(|(card, _)| card)
    }

    /// Each exception text with the defining abilities copy effects excluded from that acquisition (CR 707.9a, 707.9d).
    #[inline]
    pub fn extra_texts_with_exclusions(&self) -> ExceptionTexts<'_> {
        ExceptionTexts::of(if self.extra_abilities[0].instances > 0 { &self.extra_abilities } else { &[] }, self.cda_bits())
    }

    /// Whether an exception adds `ability`.
    pub fn adds_ability(&self, ability: AbilityRef) -> bool {
        ability.index != ExtraAbility::TEXT && self.extra_abilities.iter().any(|e| e.instances > 0 && e.ability() == ability)
    }

    /// Whether an exception adds the text of `card` (`with_text`).
    pub fn adds_text(&self, card: CardId) -> bool {
        self.extra_abilities.iter().any(|e| e.instances > 0 && e.is_text() && e.card == card)
    }

    /// "Except it has [keyword]."
    pub fn with_keyword(mut self, k: Keyword) -> Copiable {
        self.extra_keywords = self.extra_keywords.with(k);
        self
    }

    /// "Except it's [color]."
    pub fn colored(mut self, colors: ColorSet) -> Copiable {
        self.colors = Some(colors);
        self.stated &= !(Copiable::STATED_UNCOPIED_COLOR | Copiable::STATED_ADDED_COLOR);
        self.exclude_cdas(CdaExclusions::COLOR)
    }

    /// "Except it's [color] in addition to its other colors" (CR 707.9b, 707.9d). The exception provides a value for color,
    /// and 707.9d's "in addition" carve-out covers only types, so a characteristic-defining ability of the copied card that
    /// defines its color is not copied, and neither is its color indicator: its other colors are those of its mana cost
    /// (CR 105.2, 202.2) - a devoid card's too - or, for a token, those the text that made it gave it (CR 111.4, 707.2),
    /// which the layers add `color` to (`colors_added`). Over values whose colors an earlier exception already states (a copy
    /// of such a copy, CR 707.9b), `color` joins those. The Jolly Balloon Man ("a 1/1 red Balloon creature in addition to
    /// its other colors and types"); Ratadrabik of Urborg and Invasion of Amonkhet print the same.
    pub fn with_color(mut self, color: Color) -> Copiable {
        match self.colors {
            Some(colors) => self.colors = Some(colors.with(color)),
            None => {
                self.colors = Some(ColorSet::of(color));
                self.stated = (self.stated | Copiable::STATED_ADDED_COLOR) & !Copiable::STATED_UNCOPIED_COLOR;
            }
        }
        self.exclude_cdas(CdaExclusions::COLOR)
    }

    /// Whether `colors` are added to those of the copied card's mana cost (`with_color`) rather than being its colors.
    pub fn colors_added(&self) -> bool {
        self.stated & Copiable::STATED_ADDED_COLOR != 0
    }

    /// "Except it doesn't copy that creature's color" (CR 707.9c): color is left out of the copying, so the copy's colors are
    /// whatever the copiable values it is applied over give in layer 1 - the object's own, or those of an earlier copy
    /// effect, and other ones again once that effect ends (CR 613.2a, 613.7) - not a value fixed as it began. The copied
    /// object's color indicator and color-defining ability are not copied (CR 707.9d). Vesuvan Doppelganger, the one printed
    /// card that says it. What a copy of these values copies is the colors they give then (CR 707.9b; the Doppelganger's
    /// ruling: "will copy Vesuvan Doppelganger's color"), fixed (`Query::copiable_values`).
    pub fn uncopied_color(mut self) -> Copiable {
        self.colors = None;
        self.stated = (self.stated | Copiable::STATED_UNCOPIED_COLOR) & !Copiable::STATED_ADDED_COLOR;
        self.exclude_cdas(CdaExclusions::COLOR)
    }

    /// Whether color is not copied (`uncopied_color`).
    pub fn color_uncopied(&self) -> bool {
        self.stated & Copiable::STATED_UNCOPIED_COLOR != 0
    }

    /// "Except it's [power]/[toughness]."
    pub fn sized(mut self, power: i32, toughness: i32) -> Copiable {
        self.stated |= Copiable::STATED_PT;
        self.stated_pt = (power, toughness);
        self.exclude_cdas(CdaExclusions::PT)
    }

    /// "Except it's [power]/[toughness]" (`sized`), if it says so.
    pub fn pt(&self) -> Option<(i32, i32)> {
        (self.stated & Copiable::STATED_PT != 0).then_some(self.stated_pt)
    }

    /// "Except it has no mana cost."
    pub fn costless(mut self) -> Copiable {
        self.stated |= Copiable::STATED_NO_COST;
        self
    }

    /// "Except it's legendary" (CR 707.9b, 205.4): the supertype added to whatever the copied card has.
    pub fn legendary(mut self) -> Copiable {
        self.stated |= Copiable::STATED_LEGENDARY | Copiable::LEGENDARY;
        self
    }

    /// "Except it isn't legendary" (CR 707.9b, 205.4): the supertype taken from whatever the copied card has, its other
    /// supertypes kept.
    pub fn nonlegendary(mut self) -> Copiable {
        self.stated = (self.stated | Copiable::STATED_LEGENDARY) & !Copiable::LEGENDARY;
        self
    }

    /// "Except it has starting loyalty N" (CR 707.9b, 306.5b): the loyalty it is printed with.
    pub fn with_loyalty(mut self, loyalty: i32) -> Copiable {
        self.stated |= Copiable::STATED_LOYALTY;
        self.loyalty = loyalty;
        self
    }
}

/// What a target is (CR 115).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Target {
    #[default]
    None,
    Player(PlayerId),
    Object(ObjectId),
    /// A triggered or activated ability on the stack (CR 115.1, 113.7a), named by the serial it was put there with.
    Ability(u32),
}

impl Target {
    pub fn object(self) -> Option<ObjectId> {
        match self {
            Target::Object(id) => Some(id),
            _ => None,
        }
    }

    pub fn player(self) -> Option<PlayerId> {
        match self {
            Target::Player(p) => Some(p),
            _ => None,
        }
    }
}

/// How many targets a stack item holds in itself; past that, all of them are held in `GameState`'s journaled target arena
/// (`GameState::spill_targets`), where the item says they start, so an ordinary item stays small to copy and the rules set
/// no limit (CR 115.1d: "any number of target ...", Appa; X targets).
pub const INLINE_TARGETS: usize = 16;


/// What kind of thing is on the stack (CR 405).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StackKind {
    Spell,
    Activated,
    Triggered,
}

/// One spell or ability on the stack, with everything announced for it (CR 601.2, 602.2, 603.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StackItem {
    pub kind: StackKind,
    /// The spell's own object, or the ability's source as it was when the ability was put on the stack.
    pub object: ObjectId,
    /// The ability: for a spell, its card's spell ability.
    pub ability: AbilityRef,
    pub controller: PlayerId,
    /// The first `INLINE_TARGETS` targets: read them through `GameState::targets` (or `target` for one of the first), and write
    /// them through `GameState::set_item_targets`, which keeps the spill of a longer list.
    pub inline_targets: [Target; INLINE_TARGETS],
    pub target_count: u32,
    /// For each target, parallel to `targets`, the target slot it was chosen for (CR 601.2c): the index of its spec in the
    /// spell's or ability's printed list (a modal item's: in the list of its chosen modes' specs, in printed order, CR
    /// 700.2c). So a slot that takes a variable number of targets ("attach any number of target Equipment you control to
    /// target creature you control") can stand anywhere in the list, and each target is judged by its own slot.
    pub inline_spec_of: [u8; INLINE_TARGETS],
    /// The X announced for it (CR 107.3); for a reflexive triggered ability, the number its "that many" counts
    /// (CR 603.12, `PendingTrigger::count`).
    pub x: u32,
    /// How many times it was kicked (CR 702.33).
    pub kicked: u32,
    /// What its target slots' `TargetSpec::COUNTED` read as they were chosen (CR 601.2c, 603.3d): a spell's X, or else the
    /// times it was kicked; an activated ability's X; a triggered ability's count it was given (`PendingTrigger::count`), or
    /// else its source's X or times kicked. Read again as its targets are judged together anew (`TargetSpec::together`, CR
    /// 115.7, 608.2b).
    pub counted: u32,
    /// How many times its `optional_cost` was paid (CR 601.2b, 707.10: a copy has the same).
    pub paid: u32,
    /// Which way it was cast (0 for the mana cost, n for the nth alternative cost), or activated.
    pub way: u8,
    /// The modes chosen as it was put on the stack (CR 700.2): a bit for each mode of its modal definition.
    pub modes: u32,
    /// Card code's own values chosen as it was put on the stack: a mode, a pile, a number. For a spell whose cost chose a
    /// creature type (`Cost::behold_type`), that type, written by the core as the cost is chosen (`announced_type`).
    pub choice: u32,
    /// What the event that triggered it was about (CR 603.2): not a target. For an ability or a permanent spell whose cost
    /// returned an attacking creature to hand (ninjutsu, sneak: CR 702.49a, 702.190b), what that creature was attacking.
    pub subject: Target,
    /// What the event that triggered it carried (CR 603.2): the spell cast, the object that targeted.
    pub data: [u32; 2],
    /// Bounded total frozen from matched damage events. None for legacy payloads.
    pub event_amount: Option<u32>,
    /// The objects it is about that are not its targets, in `GameState::members`. For a "one or more" ability (CR 603.2c):
    /// the objects of the batch that triggered it. For an activated ability: the permanents its cost chose and tapped,
    /// sacrificed or returned (CR 601.2h by way of 602.2b), which its effect may name ("the tapped creature's power",
    /// station, CR 702.184a); a copy of the ability has the same (CR 707.10). For a spell: the cards spliced onto it, then the
    /// object its cost chose (`Cost::choose`), which its effect names. For a spell or an activated ability, after
    /// those, the cards its cost or announcement revealed from a hand (behold, CR 701.4a; splice, CR 702.47a), revealed until
    /// it leaves the stack (CR 701.20a).
    pub members: Span,
    /// What names this item while it is on the stack, so that a spell or ability can target it (CR 115.1).
    pub serial: u32,
    /// For a spell cast with gift promised (CR 702.174): the opponent it was promised to.
    pub gift: Option<PlayerId>,
    /// For a spell or activated ability with a target slot "of an opponent's choice" (`TargetSpec::opponent_chooses`): the
    /// opponent who chose those targets, the one its controller decided on where there were more (CR 601.7a, 602.3a). Its
    /// filter asks about them as `Query::slot_opponent`, as the targets are chosen and as they are judged again: Preacher's
    /// "target creature of an opponent's choice they control". A copy has the same (CR 707.10).
    pub opponent_choosing: Option<PlayerId>,
    /// For a spell or ability that divides a total among its targets (CR 601.2d): where each target's share, parallel to
    /// `targets`, starts in the game's share arena (`GameState::shares`); `StackItem::NO_SHARES` for an item with no share
    /// above 0, which is every other item.
    pub shares: u32,
    /// For an item with more than `INLINE_TARGETS` targets, where all `target_count` of them and their slots start in the
    /// game's target arena (`GameState::targets`); 0 otherwise.
    pub spill: usize,
    /// The "if that spell would be put into your graveyard, exile it instead" of the effect that had it cast (CR 614.1a):
    /// a replacement of its move to its owner's graveyard only, ordered with the others that would change that move (CR
    /// 616.1; `ExileInstead`), and those effects since have made of it (`Game::exile_spell_instead`): each its own.
    pub exile_instead: ExileInsteads,
    /// For a spell cast with flashback that is not printed in its ways (CR 702.34a): one a permission gave (Snapcaster Mage)
    /// or a permanent's static ability (Iroh, Grand Lotus), or an aftermath half cast from a graveyard (CR 702.127a). It is
    /// exiled instead of put anywhere else any time it would leave the stack.
    pub flashback: bool,
    /// For a permanent spell cast by a way that has it enter attacking (sneak, CR 702.190b): it enters tapped and attacking
    /// what `subject` is, as a copy of it does too (CR 707.10). Kept on the item because a way a permanent gave is not in the
    /// card's `ways`.
    pub attacking: bool,
    /// The serial of the first event in the history after it was put on the stack (the history's head then), or, for a
    /// delayed triggered ability, after that ability was created (`Delayed::since`): what an instruction to transform its
    /// source asks the history about (CR 701.27g).
    pub since: u32,
    /// The history head immediately before this ability's own final {T} cost (CR 602.2b, 611.2b), or `since` if it has none.
    /// "Remains tapped" follows this interval: untapping while activating mana abilities before the final {T} cost
    /// cannot end the interval that cost starts. Copies start a new interval when created (CR 707.10).
    pub tapped_since: u32,
    /// A copy of an ability (CR 707.10): it was neither activated nor triggered, so it is not the instance of a state
    /// trigger that has triggered and not yet left the stack (CR 603.8). A copy of a spell is told by its object
    /// (`Obj::card_copy`).
    pub copied: bool,
    /// For a spell that was cast: the row of `GameState::last_known` that keeps it as it became cast (CR 601.2i), which
    /// `history::Cast::chars` reads. `u32::MAX` for anything else, a copy of a spell included (CR 707.10).
    pub cast_known: u32,
    /// How its source acquired the ability it is (CR 607.5): what an ability linked to it is linked by (`Query::linked`).
    /// Own for a spell.
    pub acquired: Acquired,
    /// Which instance of the ability it is (CR 113.2c): an activated ability's captured before its costs (CR 602.5c), a
    /// triggered ability's as it triggered (`PendingTrigger::instance`). A copy of the item keeps it. Own for a spell.
    pub instance: AbilityAcquisition,
    /// For an ability, the words of its text (CR 612) as it was put on the stack: its source's then - as activated (CR 602.2),
    /// as put there triggered (CR 603.3). The ability exists independently of its source (CR 113.7a), and a text-changing
    /// effect changes only the spell or permanent it affects (CR 612.1), so what changes the source's text after that changes
    /// none of the ability's: as it resolves its text is these words (`Query::words` of its source, while its own instructions
    /// are followed). A copy of it has the same (CR 707.10). `Words::NONE` for a spell, which is itself the object a text
    /// change affects, and reads its own words.
    pub words: Words,
    /// For a delayed triggered ability, the value the resolution that created it chose for it (`Delayed::chosen`, CR 607.2d):
    /// what its effect reads. A copy of it has the same (CR 707.10). None for any other.
    pub chosen: Option<ChosenValue>,
}

impl StackItem {
    /// The ability it is (CR 113.2c): which, and the instance of it that was activated or triggered. Nothing for a spell.
    pub const fn asked(&self) -> AbilityInstance {
        AbilityInstance { ability: self.ability, acquisition: self.instance }
    }

    /// The damage a "that much damage" triggered ability (`TriggeredDef::damage_amount`) matched, added up over its batch
    /// (CR 603.2c); 0 where it matched none.
    pub fn matched_damage_amount(&self) -> u32 {
        self.event_amount.unwrap_or(0)
    }

    /// No shares: every target's is 0.
    pub const NO_SHARES: u32 = u32::MAX;

    /// The creature type chosen as the spell's cost was announced (`Cost::behold_type`, CR 601.2b), kept in `choice` as its place
    /// among `Subtype::CREATURE_TYPES` plus one. None while none was.
    pub fn announced_type(&self) -> Option<Subtype> {
        Subtype::CREATURE_TYPES.get((self.choice as usize).checked_sub(1)?).copied()
    }

    /// `announced_type`'s value in `choice` for `chosen`, a creature type.
    pub fn announce_type(chosen: Subtype) -> u32 {
        Subtype::CREATURE_TYPES.iter().position(|&t| t == chosen).map_or(0, |at| at as u32 + 1)
    }

    /// Target `slot` among the first `INLINE_TARGETS`, which the item holds itself, or `Target::None` past the targets
    /// announced. A later one is read through `GameState::target`.
    pub fn target(&self, slot: usize) -> Target {
        assert!(slot < INLINE_TARGETS || self.holds_its_targets(), "target {slot} of a stack item is read through the game state");
        if slot < self.target_count as usize { self.inline_targets[slot] } else { Target::None }
    }

    /// Whether its targets are all in the item itself, so `inline` is the whole list.
    pub fn holds_its_targets(&self) -> bool {
        self.target_count as usize <= INLINE_TARGETS
    }
}

/// Stable identity of a printed part of a continuous characteristic effect (CR 613.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StaticDefinition {
    pub card: CardId,
    pub index: u32,
}

/// A static effect's definition and linked/grant identity, retained separately from its departed source's other abilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RetainedStatic {
    pub definition: StaticDefinition,
    pub first: StaticDefinition,
    pub by: Option<(Linked, CardId)>,
    pub acquired: Acquired,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
/// A continuous effect, applied in its layer (CR 613).
pub struct ContinuousEffect {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub timestamp: u32,
    pub affected: ObjectId,
    pub kind: EffectKind,
    pub duration: Duration,
    /// For a granted ability, replacement or prevention, the words of the text that created the effect (CR 611.2c,
    /// 612.1). Later text changes on its source do not change that resolved effect. Other effects use `Words::NONE`.
    pub words: Words,
}

/// When the effect lets its controller take a special action (CR 116.2c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpecialActionTiming {
    Priority,
    ManaAbility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EffectKind {
    /// A static effect whose printed lifetime continues after its source leaves (CR 611.3a).
    /// It retains its timestamp and definitions, not a fixed set of affected objects.
    RetainedStatic(RetainedStatic),
    /// Protection from these colors (CR 702.16), layer 6.
    Protection(ColorSet),
    /// Protection from colorless (CR 702.16a, 105.2c), layer 6.
    ProtectionFromColorless,
    /// Protection from objects of these card types (CR 702.16a): "protection from creatures", layer 6.
    ProtectionFromTypes(TypeSet),
    /// Protection from objects that have this subtype (CR 702.16a): "protection from Dragons", layer 6. One instance per
    /// subtype, as "protection from Demons and from Dragons" is two (CR 702.16j).
    ProtectionFromSubtype(Subtype),
    /// Protection from objects with this mana value or greater (CR 702.16a, 202.3): "protection from mana value 3 or greater",
    /// layer 6. Several instances add up to the least of them (`Chars::protection_mana_value`).
    ProtectionFromManaValueAtLeast(u32),
    /// Protection from spells that are one or more colors (CR 702.16a): Emrakul, the Aeons Torn's quality, layer 6.
    ProtectionFromColoredSpells,
    /// Hexproof from these qualities (CR 702.11d-h), layer 6: "gains hexproof from [the color of your choice]" (Mondo Gecko; Veil of
    /// Summer's "hexproof from blue and from black" prints the same). The qualities add to any it has (CR 702.11f).
    HexproofFrom(HexproofFrom),
    /// Protection from everything (CR 702.16e), layer 6.
    ProtectionFromEverything,
    /// +N/+M (CR 613.4c), layer 7c.
    Pump(i32, i32),
    /// Gains these keywords, layer 6.
    AddKeywords(Keywords),
    /// Loses these keywords (CR 613.1f), layer 6, at the effect's timestamp: "permanents your opponents control lose hexproof
    /// and indestructible" (Shadowspear). Named landwalk references include the matching snow variant
    /// (`Keywords::for_effect`); grants stay exact. What is granted after it is kept.
    LoseKeywords(Keywords),
    /// Loses every "bands with other" ability (CR 702.22, 613.1f), layer 6, at the effect's timestamp, ordinary banding
    /// kept: Shelkin Brownie's "target creature loses all 'bands with other' abilities until end of turn". What is granted
    /// after it is kept.
    LoseBandsWithOthers,
    /// Gains this ability (activated, triggered or a supported static rule), layer 6.
    AddAbility(AbilityRef),
    /// Protection from a player (CR 702.16a): their spells and abilities can't target it, their creatures can't block
    /// it, and damage their sources would deal to it is prevented. Layer 6.
    ProtectionFromPlayer(PlayerId),
    /// Gains these card types (CR 205.1b, 613.1d), layer 4: a crewed Vehicle is an artifact creature, and Tezzeret's
    /// emblem makes an artifact a Robot creature.
    AddTypes(TypeSet),
    /// Gains these supertypes (CR 205.4b, 613.1d), layer 4, keeping the supertypes it has: "target nonsnow basic land
    /// becomes snow" (Arcum's Weathervane, Thermal Flux). Its card types and subtypes are unchanged.
    AddSupertypes(Supertypes),
    /// Loses these supertypes (CR 205.4b, 613.1d), layer 4, at its timestamp, keeping its other supertypes: "target snow
    /// land is no longer snow" (Arcum's Weathervane, Thermal Flux). One given by an effect after it is had.
    LoseSupertypes(Supertypes),
    /// Its controller is this player (CR 613.1b, layer 2). The latest of an object's control effects applies.
    Control(PlayerId),
    /// Gains "this creature attacks each combat if able" (CR 508.1d), layer 6: an ability, which "loses all abilities" later
    /// takes (Carnage, Crimson Chaos).
    MustAttack,
    /// Gains toxic N (CR 702.164a), layer 6: an instance of its own, added to the ones it has (CR 702.164b), which "loses
    /// all abilities" later takes.
    Toxic(u16),
    /// "Attacks [that player or permanent] if able" (CR 508.1d): an attack requirement that names what to attack, and only
    /// that - Ursine Monstrosity's "attacks that player this combat if able", Gideon, Battle-Forged's "attacks Gideon during
    /// its controller's next turn if able". Where the creature can't attack that one - a cost to pay, a planeswalker gone or
    /// that can't be attacked - it may attack anything else, or nothing (the rulings of both). A permanent is named as the
    /// object it is: one that left and came back is a new object it never names (CR 400.7). An effect, not an ability: a
    /// creature that loses its abilities is still under it.
    MustAttackAt(Target),
    /// It becomes this subtype in addition to its other subtypes (CR 613.1d), layer 4.
    AddSubtype(Subtype),
    /// "That land is a Swamp" (CR 305.7, 613.1d), layer 4: a land's land type is set to this basic land type, which a
    /// resolved spell or ability's effect does as a static ability's does (`Chars::set_land_subtypes`): its other land types
    /// go, and so does every ability its rules text gives it, while the basic land type's mana ability comes with the type
    /// (CR 305.6) and what other effects grant it stays. Its card types and supertypes are unchanged (snow is kept: Cyclopean
    /// Tomb's ruling). Nothing for an object that is not a land at its timestamp. Cyclopean Tomb ("for as long as it has a mire
    /// counter on it"), Tide Shaper, Shimmering Mirage and Elsewhere Flask.
    SetLandType(Subtype),
    /// Its creature type becomes this one (CR 205.1a, 613.1d), layer 4: every creature type it had is replaced, its card types
    /// and its other subtypes (artifact types, land types) stay: "becomes a green Wurm" (Scale Up).
    SetCreatureType(Subtype),
    /// It gains all creature types (CR 205.3m, 613.1d), layer 4, in addition to its other subtypes: "becomes a 2/2
    /// creature with all creature types" (Mutavault, Soulstone Sanctuary). Only a creature or a Kindred can have creature
    /// types (CR 205.3d), so it gives them to an object that is one by its timestamp. It is not Changeling: the object
    /// gains no ability (the Mutavault ruling).
    AddAllCreatureTypes,
    /// It loses all creature types (CR 205.3m, 613.1d), layer 4, at its timestamp: its other subtypes and its card types stay,
    /// and a creature type an effect gives it later is had (the Nameless Inversion rulings). Changeling's types are taken
    /// too, the ability having applied first (CR 613.3); the ability itself stays.
    LoseAllCreatureTypes,
    /// Its power and toughness are switched (CR 613.4d), layer 7d: applied after every setting and modifying effect and
    /// the counters.
    SwitchPt,
    /// Its power and toughness become these (CR 613.4b), layer 7b: "it becomes a 0/0 creature".
    SetPt(i32, i32),
    /// Its power alone becomes this (CR 613.4b), layer 7b: "has base power 0" (Island of Wak-Wak, Singing Tree). Its
    /// toughness is left as the earlier layers and settings make it.
    SetPower(i32),
    /// Its toughness alone becomes this (CR 613.4b), layer 7b: "its base toughness becomes 5" (Sentinel). Its power is
    /// left as the earlier layers and settings make it.
    SetToughness(i32),
    /// Assigns no combat damage (CR 510.1a, 609.4), a resolved rule rather than removal or prevention of damage.
    /// Gaze of Pain and Cloak of Confusion apply it after their controller chooses their triggered effect.
    NoCombatDamageAssignment,
    /// Is exactly these card types (CR 205.1a, 613.1d), layer 4: an instant or sorcery stays one, and the subtypes it had stay
    /// only where they belong to a card type it still has (`Subtype::card_types`). An effect that also names its subtypes
    /// ("becomes an Equipment artifact") sets them with `LoseSubtypesOf` and `AddSubtype` after it.
    SetTypes(TypeSet),
    /// It loses every subtype of this card type's set (CR 205.1a, 613.1d), layer 4, at its timestamp: what an effect that
    /// sets its subtypes of that kind does before adding them - "becomes an Equipment artifact" (The Irencrag), "It's an
    /// Aura enchantment" (`EntersAs::aura`). Its card types stay. Creature types are `LoseAllCreatureTypes`.
    LoseSubtypesOf(CardType),
    /// Is exactly these colors (CR 105.3, 613.1e), layer 5.
    SetColors(ColorSet),
    /// Is these colors as well as the ones it has (CR 105.3, 613.1e), layer 5: "it becomes black in addition to its other colors"
    /// (Possessed Goat). It adds to what the effects before it at an earlier timestamp left, and one after it that sets the
    /// colors replaces both.
    AddColors(ColorSet),
    /// "Loses all abilities" (CR 613.1f), layer 6: at its timestamp, so what is granted later is kept.
    LoseAllAbilities,
    /// It loses the enchant ability `card` prints (CR 113.10, 613.1f, 702.5a), layer 6, at its timestamp: every instance of
    /// it (CR 113.10b), whether its own card's or a copy effect's (`AbilityRef::enchant`); one given after it is kept. Animate
    /// Dead's and Dance of the Dead's "it loses 'enchant creature card in a graveyard'", as their enters ability resolves.
    /// An enchant ability is read only off the object's abilities (`attach::enchants`), so taking it from them is all
    /// the loss is.
    LoseEnchant(CardId),
    /// Goaded by the effect's controller (CR 701.15a): attacks each combat if able, and attacks a player other than
    /// the goader if able (CR 701.15b). An effect, not an ability: a goaded creature that loses its abilities is still goaded.
    Goaded,
    /// "Can't block" (CR 509.1b) for as long as the effect lasts.
    CantBlock,
    /// "For as long as [its source] remains tapped, if a triggered ability of this creature triggers, that ability triggers an
    /// additional time" (CR 603.2d, 611.2b): Lwaxana Troi's chosen creature. Read as each triggering of that creature is collected
    /// (`settle::TriggerStatics`), whatever abilities the source has by then (CR 611.2a); the
    /// effect ends when the source untaps, and with its `affected` object (CR 400.7).
    TriggersAgainWhileSourceTapped,
    /// "It can't be blocked this turn" (CR 509.1b) for as long as the effect lasts: Escape Tunnel's, Manifold Key's, Creeping
    /// Tar Pit's. A resolved spell or ability that says so without "has" or "gains" makes an effect on the creature, not an
    /// ability it gains (CR 113.1a, 611.2c), so a creature that loses its abilities afterwards (CR 613.1f: Turn to Frog) still
    /// can't be blocked. "Gains 'this creature can't be blocked'" and a printed "can't be blocked" are
    /// `Keyword::CantBeBlocked`, which losing its abilities takes.
    CantBeBlocked,
    /// A restriction on blocking (CR 509.1b) a resolved spell or ability made, for as long as the effect lasts: the `index`th
    /// of the `lasting_block_rules` of `card`, the card whose spell or ability made it, which says which blocks it forbids.
    /// Gingerbrute's "this creature can't be blocked this turn except by creatures with haste". An effect, not an ability
    /// (CR 113.1a, 611.2c): it holds whatever abilities its source or the creature loses afterwards (CR 613.1f), and it ends
    /// with its `affected` object (CR 400.7).
    BlockRestriction { card: CardId, index: u8 },
    /// "Blocks this turn if able" (CR 509.1c): a requirement that the creature block, any attacker it is able to, in each
    /// declaration of blockers while the effect lasts - with `Duration::EndOfTurn`, each declare blockers step of the turn
    /// (CR 509.1c's last sentence). One requirement however many creatures it could block. It is an effect, not an ability
    /// (CR 113.1): a creature that loses its abilities still blocks if able. Obeyed only as far as the restrictions allow and
    /// at no cost: a tapped creature, one that can't block, or one with no attacker it may block is not required to (the
    /// rulings).
    MustBlock,
    /// "Blocks [this creature] this combat if able" (CR 509.1c, 702.39a): a requirement that the creature block this attacker,
    /// and only that one, in each declaration of blockers while the effect lasts - `Duration::EndOfCombat` for provoke. Where
    /// it may not block that attacker - tapped, can't block, restricted, or the attacker no longer attacking - it is required
    /// nothing, and may block another or none. An attacker named is the object it is: one that left combat and came back is a
    /// new object it never names (CR 400.7). An effect, not an ability, as `MustBlock` is.
    MustBlockAttacker(ObjectId),
    /// "Blocks each attacking creature this turn if able" (CR 509.1c, Blaze of Glory): a requirement for each attacker it may
    /// block, in each declaration of blockers while the effect lasts - a creature that can block more than one obeys more of
    /// them the more it blocks, and must obey as many as it can. An effect, not an ability, as `MustBlock` is.
    MustBlockEach,
    /// "Can block any number of creatures this turn" (Valor Made Real, Blaze of Glory) or "can block an additional creature
    /// this turn" (Act of Heroism, Mounted Archers) for as long as the effect lasts (CR 509.1a): what it adds to the attackers
    /// the creature can block (`BlockCapacity::total`), each such effect its own. A resolved spell or ability that says so
    /// without "has" or "gains" makes an effect on the creature, not an ability it gains (CR 113.1a, 611.2c), so a creature
    /// that loses its abilities afterwards (CR 613.1f) still can. A static ability's is `CardDef::block_capacities`.
    BlockCapacity(crate::decision::BlockCapacity),
    /// "Its activated abilities can't be activated" (CR 602.5) for as long as the effect lasts: every activated ability of
    /// the object, mana abilities (CR 605.1a) and abilities whose cost untaps it included, whoever would activate them. A
    /// resolved effect, so it outlasts its source (Braided Net).
    CantActivateAbilities,
    /// "Power-up abilities can't be activated" (CR 602.5, 702.193) while the effect applies: every power-up ability
    /// (`ActivatedDef::power_up`) of every permanent, whoever controls it and whoever would activate it, a permanent that arrives
    /// later included. A rule about the game, not an object: it outlives its `affected` object, the source (CR 611.2c). With
    /// `Duration::EndOfExtraTurn` it applies in that extra turn only.
    CantActivatePowerUp,
    /// "Can't attack" (CR 508.1c) for as long as the effect lasts: a restriction on declaring the creature as an attacker.
    CantAttack,
    /// "Can't attack [player]", optionally "or planeswalkers [player] controls" (CR 508.1c, 611.2c).
    /// A rule on the named object, not an ability: changing control or losing abilities does not end it.
    /// Promise of Loyalty; Chronomantic Escape uses the open-set `LastingRuleKind::CantAttackYou` counterpart.
    CantAttackPlayer { player: PlayerId, planeswalkers: bool },
    /// "It can't be sacrificed" (CR 101.2, 701.21a) for as long as the effect lasts (Slicer, Hired Muscle's "this turn"): as
    /// `Keyword::CantBeSacrificed`, but an effect, not an ability, so a permanent that loses its abilities is still under it.
    CantBeSacrificed,
    /// "It can't become untapped" (CR 101.2, 701.26b) for as long as the effect lasts: it stays tapped in the untap step and
    /// when an effect would untap it, and a stun counter on it stays (CR 122.1d). As `CardDef::cant_become_untapped`, but a
    /// resolved effect of an ability on the permanent it names, so it is no ability of that permanent (CR 613.1f).
    CantBecomeUntapped,
    /// "It doesn't untap during its controller's next untap step" (CR 502.3, 611.2c) for as long as the effect lasts: the
    /// permanent stays tapped in the untap step of the player who controls it then - with
    /// `Duration::DuringItsControllersNextUntapStep`, whoever that is by then (the Frost Titan and Tamiyo, the Moon Sage
    /// rulings); with `Duration::DuringNextUntapStepOf`, only in that player's ("that player's next untap step": Sleep).
    /// Weaker than `CantBecomeUntapped`: any other untap untaps it - a spell, an ability, another player's untap step it
    /// untaps in (`CardDef::untap_in_others_untap_steps`) - and a stun counter on it is removed as usual (CR 122.1d). A resolved
    /// effect, not an ability of the permanent, so it holds whatever abilities the permanent loses (CR 613.1f). Tangle's
    /// "each attacking creature", Frost Breath's "those creatures": the objects are the ones named as it resolves.
    DoesntUntap,
    /// The permanent is harnessed (CR 701.64): a designation it keeps as long as it stays where it is
    /// (`Duration::Indefinite`), which turns its infinity abilities on (CR 702.186).
    Harnessed,
    /// The permanent is suspected (CR 701.60): a designation it keeps until it leaves the battlefield or an effect ends it
    /// (`Duration::Indefinite`), neither an ability nor a copiable value (CR 701.60b). While it lasts the permanent has
    /// menace and "This creature can't block" (CR 701.60c), given in layer 6 at the effect's timestamp, so "loses all
    /// abilities" later takes them though it stays suspected (the rulings).
    Suspected,
    /// The effect's controller has hexproof (CR 702.11c): their opponents' spells and abilities can't target them. It
    /// is about the player and outlives its `affected` object, which is only the source.
    PlayerHexproof,
    /// The effect's controller has hexproof from these qualities (CR 702.11c-d, 702.11f): no [quality] spell an opponent controls,
    /// nor an ability an opponent controls from a [quality] source, can target them. Veil of Summer's "you ... gain hexproof
    /// from blue and from black until end of turn" (its colors as its text's words say, `worded`, CR 612.2). A rule about the
    /// player, so it outlives its `affected` object, which is only the source; several add up (CR 702.11f, 702.11h).
    PlayerHexproofFrom(HexproofFrom),
    /// Each creature the effect's controller controls with toughness greater than its power assigns combat damage equal to its
    /// toughness rather than its power (CR 510.1a, 611.2c) while it lasts: a rule about the player's creatures as damage is
    /// assigned, so it reaches one that arrives later. The Kingpin of Crime's "until end of turn". The same rule as a permanent's
    /// static ability is `CardDef::damage_by_toughness`. Outlives its `affected` object, the source.
    CreaturesAssignDamageByToughness,
    /// The effect's controller has protection from everything (CR 702.16j): nothing can target them, whoever controls it,
    /// and damage from any source is prevented. About the player, not its `affected` object, which is only the source.
    PlayerProtectionFromEverything,
    /// "You don't lose unspent [type] mana as steps and phases end" (CR 106.4, 500.5) for as long as the effect lasts: the
    /// effect's controller's mana of that type, restricted or not, stays in their pool as `CardDef::mana_kept` keeps it for a
    /// permanent's static ability (`static_rules::mana_kept`). About the player, not its `affected` object, which is only the
    /// source. The Last Agni Kai's "until end of turn, you don't lose unspent red mana".
    ManaKept(Mana),
    /// "You may cast [spells of these types] as though they had flash" (CR 307.5, 702.8): the effect's controller may
    /// cast them whenever they could cast an instant. Outlives its `affected` object, the source.
    CastAsThoughFlash(TypeSet),
    /// "You may activate loyalty abilities of [Jace] planeswalkers you control on any player's turn any time you could cast
    /// an instant" (CR 606.3, 611.2c; Jace's Machinations): the effect's controller may activate the loyalty abilities of the
    /// planeswalkers they control that have this planeswalker type (every planeswalker for `None`) whenever they have
    /// priority. Only the timing changes: one loyalty ability per permanent each turn still holds. A rule about the player,
    /// so it reaches planeswalkers that arrive later and outlives its `affected` object, which is only the source.
    /// It is in the core, though one printed card has it as a resolved effect, because it must outlive the spell, belong to
    /// the player and reach a planeswalker that does not exist yet, and only the core checks timing. The other cards that
    /// grant this (Teferi, Master of Time; The Wandering Emperor; the Teferi emblems) are statics: `CardDef.instant_activation`.
    InstantLoyalty(Option<Subtype>),
    /// The effect's controller has this maximum hand size, `None` for none (CR 402.2), for as long as it lasts: Spirit Water
    /// Revival's "no maximum hand size for the rest of the game" (`Duration::Indefinite`). It is ordered by its timestamp with
    /// the permanents' `PlayRule::MaximumHandSize` (CR 613.11). About the player, so it outlives its `affected` object, which
    /// is only the source.
    MaximumHandSize(Option<u32>),
    /// "You may play [N] additional land[s] this turn" (CR 305.2, 611.2c): the effect's controller may play N more lands than
    /// they otherwise could for as long as it lasts (`Duration::EndOfTurn`). Added to every other such effect and to the
    /// static abilities that do the same (`PlayRule::ExtraLandPlays`): the number of lands a player can play is the sum
    /// (CR 305.2), compared with the lands they have already played this turn, however they were played (CR 305.2a/b), so
    /// a land play made before the effect began still leaves the new one. It counts only lands played, never lands put onto
    /// the battlefield (CR 305.4). Explore, Urban Evolution, Scale the Heights, Kiora, the Crashing Wave's −1, Way of the
    /// Paradox; "up to two" (Journey of Discovery) is 2, "X additional lands" (Nahiri's Lithoforming) is X, so the count is
    /// 32-bit. About the player, so it outlives its `affected` object, which is only the source.
    ExtraLandPlays(u32),
    /// The player can't gain life (CR 119.7): Screaming Nemesis's "for the rest of the game" (`Duration::Indefinite`). It is
    /// about the player and outlives its `affected` object, which is only the source.
    CantGainLife(PlayerId),
    /// The player's life total can't change (CR 119.7, 119.8; Teferi's Protection's "until your next turn"): they gain no
    /// life and lose none, a life total set to another number stays as it is, and a cost of more than 0 life can't be paid
    /// (the rulings). Damage is still dealt to them; only the loss of life it would cause doesn't happen. About the player,
    /// so it outlives its `affected` object, which is only the source.
    LifeTotalCantChange(PlayerId),
    /// The player can't cast spells from these zones (CR 101.2, 601.3, 611.2c): Avatar's Wrath's "until your next turn, your
    /// opponents can't cast spells from anywhere other than their hands", one effect for each player affected, who are the
    /// opponents as it resolves - every zone but their own hand, another player's hand among them (`CastZones`, CR 400.3).
    /// Only casting is stopped: an activated ability is no spell, and a copy of a spell put onto the stack is not cast (CR
    /// 707.10). It is about the player, so it reaches cards that arrive in those zones later, and outlives its `affected`
    /// object, which is only the source. A static ability with the same words (Drannith Magistrate) is a
    /// `CardDef::cast_rules` entry, which is told the zone, and whose it is, too.
    CantCastSpellsFrom(PlayerId, CastZones),
    /// The creature can attack as though it didn't have defender (CR 702.3b, 609.4) for as long as the effect lasts.
    CanAttackDespiteDefender,
    /// A rule a resolving spell or ability gives an open set of objects (CR 611.2c) for as long as the effect lasts: the
    /// `index`th of the `lasting_rules` of `card`, the card whose spell or ability made it (the face that was up), which says
    /// what the rule is (can't block, attacks if able, doesn't untap: `LastingRuleKind`) and which
    /// objects it applies to. An effect that changes no characteristics is a rule of the game, so the set is asked again
    /// each time the rule is read - a creature that arrives or comes to match it afterwards is under it, one that stops
    /// matching is not - and it gives no object an ability, so one that loses its abilities is still under it (CR 613.1f).
    /// Falter's "creatures without flying can't block this turn", Goblin Diplomats' "each creature attacks this turn if
    /// able", Exhaustion's "creatures and lands target opponent controls don't untap during their next untap step". `about`
    /// is what its words named as it resolved, which the set is asked with: the player or object ("target opponent"), or
    /// `Target::None`. About no object, so it outlives its `affected` object, which is only the source.
    LastingRule { card: CardId, index: u8, about: Target },
    /// A replacement of the declaration of blockers (CR 614.1a, 509.1) a resolving spell or ability made, for as long as the
    /// effect lasts: the `index`th of the `blockers_instead` of `card`, the card whose spell or ability made it, carries out
    /// what each defending player does instead of declaring blockers, in each declare blockers step while it lasts.
    /// Camouflage's "this turn, instead of declaring blockers, ...". About no object, so it outlives its `affected` object,
    /// which is only the source.
    BlockersInstead { card: CardId, index: u8 },
    /// "You choose which creatures block this combat and how those creatures block" (CR 509.1, 101.1): the effect's
    /// controller, not the defending player, makes each declaration of blockers while the effect lasts - which creatures
    /// block and which attackers each blocks, under the same restrictions and requirements (CR 509.1a-c). Melee's "this
    /// combat" (`Duration::EndOfCombat`); Master Warcraft's and Berserker's Frenzy's "this turn", and Odric, Master
    /// Tactician's, print it too. About the player, so it outlives its `affected` object, which is only the source.
    ChoosesBlocks,
    /// A regeneration shield (CR 701.19a, 614.8): the next time the permanent would be destroyed this turn, it is
    /// tapped, its damage removed and it is removed from combat instead. One effect for each shield.
    RegenerationShield,
    /// A prevention effect (CR 615) a resolving spell or ability made, for as long as its duration lasts: the nth of the
    /// `granted_preventions` of `card`, the card whose spell or ability made it (the face that was up, for a double-faced
    /// permanent that transforms later), which says what damage it watches for. `to` is whom that damage is dealt to:
    /// an object (its `affected` object too, so the effect ends with it, CR 400.7), a player, or `Target::None` for damage
    /// to anyone ("prevent all combat damage that would be dealt this turn"), when it is about no object and outlives its
    /// `affected` object, which is only the source. `shield` is how much it has left to prevent (CR 615.7).
    Prevention { card: CardId, index: u8, to: Target, shield: Shield },
    /// A replacement effect (CR 611.2, 614) a resolving spell or ability made about its `affected` object, for as long
    /// as its duration lasts: the nth of the `granted_replacements` of `card`, the card whose spell or ability made it
    /// (the face that was up), as `Prevention` names its own - never read from the source as it is later, which may have
    /// become a copy of something else or turned over since (CR 707.2, 712.6). It ends with the object, which is a new
    /// one when it changes zones (CR 400.7): "if that creature would die this turn, exile it instead". The core makes one
    /// too for a granted way's "if you cast a spell this way" (`GrantedWay::spell_replacement`), about the spell.
    ///
    /// `to` is, for a damage replacement whose words name whom the damage is dealt to besides the source it is from, that
    /// recipient, as `Prevention`'s `to` is: "the next time a source of your choice would deal damage to target creature this
    /// turn, that source deals that damage to you instead" (Jade Monolith). The core asks the effect only about damage to it
    /// (CR 614.1a), and its `affected` object is then the source of damage it was made about, chosen as it was made (CR
    /// 609.7a), which its card's functions read: an effect that refers to the chosen source "even if that object is no longer
    /// in the zone it used to be in" (CR 609.7a), so it outlives that object. An object named as `to` gets no damage once it
    /// is a new object (CR 400.7). `Target::None` for every other replacement effect.
    ///
    /// `into` is, for a redirection effect (CR 614.9) whose words name the new recipient of the damage as the effect was
    /// made - a target of the spell or ability, neither its controller nor its source - that recipient: "that damage is
    /// dealt to target creature of an opponent's choice instead" (Nova Pentacle). Its card's functions read it
    /// (`Query::redirected_to`); damage redirected to an object that has left the battlefield or is no longer a creature,
    /// planeswalker or battle is not redirected (CR 614.9). `Target::None` for every other replacement effect.
    ///
    /// `value` is a number the effect's words fix as it is made (CR 608.2h), which each such effect keeps as its own, so
    /// two made by the same card are told apart (CR 616.1): the X of Aladdin's Lamp's "look at the top X cards of your
    /// library". Its card's functions read it (`Query::replacement_value`). 0 for every other replacement effect.
    Replacement { card: CardId, index: u8, to: Target, into: Target, value: u32 },
    /// The same, about a player or the game and not an object ("if a card would be put into your graveyard from
    /// anywhere this turn, exile it instead"): its `affected` object is only the source, and it outlives it. `value` is
    /// `Replacement`'s. `player` is the player the effect's words name as it is made (CR 608.2h), which its card's functions
    /// read (`Query::replacement_player`): Lightning, Army of One's "that player", whom each of its effects is about. `None`
    /// for every other replacement effect.
    ReplacementRule { card: CardId, index: u8, value: u32, player: Option<PlayerId> },
    /// "You may play lands and cast spells from your graveyard" (CR 305.1, 601.3) for the effect's controller. About the
    /// player, and outlives its `affected` object, which is only the source.
    PlayFromGraveyard,
    /// "You may cast spells from your graveyard" (CR 601.3) for the effect's controller, but not play lands from there: a
    /// land card is no spell (CR 305.9). About the player, and outlives its `affected` object, which is only the source
    /// (Forgotten Cellar's "when you unlock this door, you may cast spells from your graveyard this turn").
    CastFromGraveyard,
    /// A play rule the effect's controller has of their own until the effect ends (CR 611.2a, 305.1, 601.3, 401.2): an
    /// `AbilityDef::PlayRule` of the source card's `delayed` list, read as one a permanent they control prints. About the
    /// player, so it outlives its `affected` object, which is only the source, and no "loses all abilities" takes it.
    /// Gwenom, Remorseless's "until end of turn, you may look at the top card of your library any time and you may play cards
    /// from the top of your library" (for life); The Belligerent's, for mana.
    PlayerPlayRule(AbilityRef),
    /// An action the effect lets its controller take at a later time, for as long as it lasts (CR 116.2c): a special action,
    /// the `special_action` ability `ability` of the source card's `delayed` list, paid for and done at once with no stack
    /// (CR 116.1). `timing` gives the allowed windows. `about` is what the resolution that made the effect named for it to
    /// act on ("that permanent or player"), handed to the action's effect as its first target; `Target::None` for nothing.
    /// About the player, so it outlives its `affected` object, which is only the source. Guardian Angel's "until end of
    /// turn, you may pay {1} any time you could cast an instant. If you do, prevent the next 1 damage that would be dealt to
    /// that permanent or player this turn".
    PlayerSpecialAction { ability: AbilityRef, about: Target, timing: SpecialActionTiming },
    /// A copy effect (CR 707.2, layer 1) on the `affected` permanent, for its duration (CR 611.2b): it holds the copiable
    /// values it was applied over, put back when it ends (or handed to the next later copy effect on the permanent, CR
    /// 613.7: `GameState::effect_remove`). The copy the latest one makes is in `Obj::copy`.
    RestoreCopy(Option<Copiable>),
    /// A text-changing effect (CR 612, layer 3): every instance of `from` in the object's rules text and type line is
    /// `to` (Trait Doctoring, Artificial Evolution). Card code reads its words through `Query::words`; the layers change
    /// the type line.
    ChangeText { from: Word, to: Word },
    /// "[It] becomes ... named [name]" (CR 612.8): a text-changing effect (layer 3) that sets the object's name, so it
    /// loses any names it had and has only this one, for every rule and effect that asks its name (the legend rule,
    /// "with the same name", a chosen name). Its rules text is not changed: text that refers to the object by name still
    /// means the object (CR 201.5). The Irencrag's "become a legendary Equipment artifact named Everflame, Heroes'
    /// Legacy".
    SetName(&'static str),
    /// "The next spell you cast this turn can't be countered" (CR 611.2c, 601.2, 701.5a; Mistrise Village): a rule about the
    /// effect's controller that reaches a spell that does not exist yet, so it outlives its `affected` object, which is only the
    /// source. It marks the next spell that player casts, as it is cast and before anyone has priority, and is used up by it.
    /// It is in the core, though one printed card has it, because only the core is there while a spell is being cast: a
    /// card file can't mark a spell during casting, and a delayed trigger would go on the stack above the spell and could
    /// be answered. A kind of spell ("the next creature spell") is a filter to add when a printed card needs one.
    NextSpellCantBeCountered,
    /// "For one spell this turn, you may spend mana as though it were mana of any [type or color] to pay that spell's mana
    /// cost" (CR 609.4b, 611.2a, 601.2f-h): a rule a resolved spell or ability gave the effect's controller for as long as it
    /// lasts, whether or not its source is still on the battlefield. It is the `index`th of the `mana_cost_spend_rules` of
    /// `card`, the card whose spell or ability made it, which says what mana may be spent (`SpendAnyManaRule`). It reaches only
    /// the share of a spell's total cost that is its mana cost - not an alternative cost paid instead (CR 118.9), nor an
    /// additional cost or a cost increase (CR 118.8, 601.2f), which are still paid normally - and the payment keeps that share
    /// apart as it is paid. It is for one spell: the first spell whose payment could not have been made without it uses it up.
    /// About the player, so it reaches spells cast later and outlives its `affected` object, which is only the source.
    ManaCostRuleForOneSpell { card: CardId, index: u8 },
    /// "[This player] skips their next turn" (CR 500.11, 614.10): a replacement effect of the beginning of that player's
    /// next turn, used up by the turn it skips. "Skips their next N turns" is N of them, each waiting for the first turn
    /// the ones before it have not skipped (CR 614.10a). About the player, so it outlives its `affected` object, which is
    /// only the source.
    SkipNextTurn(PlayerId),
    /// "[The effect's controller] controls [player] during that player's next turn" (CR 724.1), or "during their next combat
    /// phase" (`ControlWindow`), waiting for it: the next turn or combat phase `player` actually takes, so a skipped one
    /// leaves it waiting (724.1b, Secret of Bloodbending's ruling). As it begins every such effect on the player for it is
    /// used up, each becoming the control of them for the window (`ControlsPlayer`), the last created whose controller is in
    /// the game the one that works (724.1a). About the player, so it outlives its `affected` object, which is only the
    /// source. Mindslaver, Sorin Markov, Worst Fears; Secret of Bloodbending. "You control the player while that spell is
    /// resolving" (Word of Command, CR 724.2) is `ControlWindow::Resolution`: it waits on its `affected` object, a spell on the
    /// stack, and so ends with it if that spell leaves the stack without resolving (CR 400.7).
    ControlNext { player: PlayerId, window: ControlWindow },
    /// "While doing so, the player can activate mana abilities only if they're from lands that player controls and only if
    /// mana they produce is spent to activate other mana abilities of lands the player controls and/or to play that card"
    /// (Word of Command, CR 724.2, 724.7): while `player` plays `card` as the effect has them, the only mana abilities they
    /// may activate are those of lands they control (CR 602.5), and only one some of whose mana can go to the cost still owed
    /// (owner ruling 2026-11-27: some spent and the rest left over is legal, and what is left over is ordinary mana; mana
    /// floating before is theirs to spend on the card). It lasts only while the play is being made: the core makes it as the cast begins
    /// and ends it as the cast is made or given up (`CastTerms::land_mana_only`). About the player, so it outlives its
    /// `affected` object, which is only the source.
    LandManaOnly { player: PlayerId, card: ObjectId },
    /// The effect's controller controls `player` (CR 724): they make every choice and decision `player` is allowed or told
    /// to make (724.5), with `player`'s resources (724.5a), and see what `player` sees of the game (724.4); `player` is still
    /// the active player and controls their objects (724.3). Who is asked is unchanged - the request is `player`'s - and
    /// the host routes it (`GameState::player_controller`). Made by `ControlNext` as its window begins. For a turn it lasts
    /// until the next turn begins (724.1) - through any turn skipped meanwhile, which never begins - and for a combat phase
    /// it has `Duration::EndOfCombat` and ends as the phase does; for the resolution of a spell or ability (CR 724.2: Word of
    /// Command's "until Word of Command finishes resolving", "while that spell is resolving") it has `Duration::UntilResolved`
    /// and ends as that spell or ability finishes resolving (CR 608.2n, 608.3); any of them ends at once if its controller
    /// leaves the game (CR 800.4a). Of several, the newest works (724.1a), and the older resume when it ends.
    ControlsPlayer(PlayerId),
    /// "The 'legend rule' doesn't apply to permanents [this player] controls" (CR 704.5j, 611.2c) for as long as it lasts:
    /// Hall of Echoes's "this turn". About the player, so it reaches legends that arrive later and outlives its `affected`
    /// object, which is only the source. When it ends, the legend rule applies at once to what they control (its ruling).
    /// The static abilities with these words (Mirror Box, Brothers Yamazaki's pair) are not built.
    NoLegendRule(PlayerId),
    /// "Artifact spells you cast this turn cost {1} less to cast" (CR 611.2c, 601.2f, 118.7): a cost change a resolved spell
    /// or ability made, which changes the total cost of the spells `player` casts for as long as it lasts, whether or not
    /// its source is still on the battlefield (CR 611.2a). It is the `index`th of the
    /// `lasting_cost_changes` of `card`, the card whose spell or ability made it, which says which spells and by how much.
    /// About the player, so it reaches spells cast later and outlives its `affected` object, which is only the source.
    SpellCostChange { card: CardId, index: u8, player: PlayerId, value: u32 },
    /// "The next red or green creature spell you cast this turn can be cast without paying its mana cost" (CR 611.2a/c, 118.9,
    /// 601.2b): an alternative cost a resolved spell or ability made available to the spells `player` casts, for as long as it
    /// lasts, whether or not its source is still on the battlefield. It is the `index`th of the `lasting_spell_alternatives` of
    /// `card`, the card whose spell or ability made it, which says which spells it is for and what is paid; it is used up by
    /// the first of them cast. About the player, so it reaches spells cast later and outlives its `affected` object, which is
    /// only the source. `words` are those of the text that made it as it resolved (CR 612.1, 608.2h): a text-changing effect
    /// on the source afterwards changes the source, not the effect already made ("red or green" stays so).
    SpellAlternative { card: CardId, index: u8, player: PlayerId, words: Words },
    /// "Until end of turn, you may cast creature spells from your graveyard" (CR 611.2a, 601.3, 604): a way of casting cards that a
    /// resolved spell or ability gave `player` for as long as it lasts, whether or not its source is still on the battlefield. It
    /// is the `index`th of the `lasting_ways` of `card`, the card whose spell or ability made it, which says which cards it
    /// casts, from where and for what, as a permanent's `granted_ways` do. About the player (its `GrantedWay::cost` is asked
    /// with the effect's controller as "you"), so it reaches cards that arrive later and outlives its `affected` object, which is
    /// only the source. `words` are those of the text that made it as it resolved (CR 612.1, 608.2h). With `once`, it is a
    /// way to cast one card ("you may cast a creature spell from your graveyard this turn"): the first cast by it uses it up, and
    /// each such effect a source makes gives one cast.
    LastingWay { card: CardId, index: u8, player: PlayerId, words: Words, once: bool },
    /// It has the enchant ability (CR 702.5a, layer 6) that `card` gives the objects its effects make Auras
    /// (`CardDef::becomes_aura_enchant`): what it may enchant as it enters (CR 303.4f) and for as long as it is attached
    /// (CR 303.4c, 704.5m). Necromancy's "it becomes an Aura with 'enchant creature put onto the battlefield with
    /// Necromancy'", Old-Growth Troll's "It's an Aura enchantment with enchant Forest you control" (`EntersAs`).
    Enchant(CardId),
    /// "It can't be regenerated" (CR 101.2, 701.19c), for as long as this effect
    /// lasts: Incinerate, Hurr Jackal. Shield-creating effects still resolve, but
    /// neither a shield nor a static regeneration replacement saves it. This is
    /// an effect on the permanent, not an ability it loses in layer 6.
    CantBeRegenerated,
    /// This spell has the ability by which it was cast, given to its card where the card was (CR 400.7g: "that ability will
    /// continue to apply to the new object that card became after it moved to the stack as a result of being cast this way"):
    /// escape Underworld Breach gave it, warp Tannuk did, retrace, miracle or suspend it was given. `Query::has_granted_way`
    /// reads it. It is the spell's alone: an ability that functions as the card is cast is none the permanent keeps (CR 400.7b),
    /// so no layer's, which the permanent would be carried (CR 400.7a); and a copy of the spell doesn't copy it (CR 707.2).
    GivenWay(AbilityRef),
}

impl EffectKind {
    /// This effect as the text that makes it reads under `words` (CR 612.1, 612.2): each color word and each land or
    /// creature type it names - a subtype it gives or sets, a color it gives or sets, a protection or hexproof from a
    /// color or a subtype, a basic landwalk - the word that text has now. A kind written in a card's static data (the
    /// effects a way gives the spell it casts, `GrantedWay::spell_effects`) names the printed words; the effect made from
    /// it is this. Unchanged for printed text, and for a kind that names no word.
    pub fn worded(self, words: Words) -> EffectKind {
        if words.is_printed() {
            return self;
        }
        match self {
            EffectKind::AddSubtype(s) => EffectKind::AddSubtype(words.subtype(s)),
            EffectKind::SetLandType(s) => EffectKind::SetLandType(words.subtype(s)),
            EffectKind::SetCreatureType(s) => EffectKind::SetCreatureType(words.subtype(s)),
            EffectKind::ProtectionFromSubtype(s) => EffectKind::ProtectionFromSubtype(words.subtype(s)),
            EffectKind::Protection(colors) => EffectKind::Protection(words.colors(colors)),
            EffectKind::SetColors(colors) => EffectKind::SetColors(words.colors(colors)),
            EffectKind::AddColors(colors) => EffectKind::AddColors(words.colors(colors)),
            EffectKind::HexproofFrom(h) => EffectKind::HexproofFrom(h.with_colors(words.colors(h.colors()))),
            EffectKind::PlayerHexproofFrom(h) => EffectKind::PlayerHexproofFrom(h.with_colors(words.colors(h.colors()))),
            // "Islandwalk" names a land type (CR 612.2): its keyword is the landwalk of the type the text says now.
            EffectKind::AddKeywords(keywords) => EffectKind::AddKeywords(words.keywords(keywords)),
            other => other,
        }
    }

    /// Whether the effect is about a player or a rule, not its `affected` object: it goes on when that object is gone
    /// (CR 611.2c).
    pub fn outlives_affected(self) -> bool {
        matches!(
            self,
            EffectKind::RetainedStatic(_)
                | EffectKind::PlayerHexproof
                | EffectKind::PlayerHexproofFrom(_)
                | EffectKind::CantActivatePowerUp
                | EffectKind::PlayerProtectionFromEverything
                | EffectKind::ManaKept(_)
                | EffectKind::CastAsThoughFlash(_)
                | EffectKind::InstantLoyalty(_)
                | EffectKind::MaximumHandSize(_)
                | EffectKind::ExtraLandPlays(_)
                | EffectKind::CantGainLife(_)
                | EffectKind::LifeTotalCantChange(_)
                | EffectKind::CantCastSpellsFrom(..)
                | EffectKind::ReplacementRule { .. }
                | EffectKind::CreaturesAssignDamageByToughness
                | EffectKind::PlayFromGraveyard
                | EffectKind::CastFromGraveyard
                | EffectKind::PlayerPlayRule(_)
                | EffectKind::PlayerSpecialAction { .. }
                | EffectKind::NextSpellCantBeCountered
                | EffectKind::ManaCostRuleForOneSpell { .. }
                | EffectKind::SkipNextTurn(_)
                | EffectKind::ControlNext { window: ControlWindow::Turn { .. } | ControlWindow::CombatPhase, .. }
                | EffectKind::ControlsPlayer(_)
                | EffectKind::LandManaOnly { .. }
                | EffectKind::NoLegendRule(_)
                | EffectKind::SpellCostChange { .. }
                | EffectKind::SpellAlternative { .. }
                | EffectKind::LastingWay { .. }
                | EffectKind::LastingRule { .. }
                | EffectKind::BlockersInstead { .. }
                | EffectKind::ChoosesBlocks
        ) || matches!(self, EffectKind::Prevention { to, .. } if to.object().is_none())
            || matches!(self, EffectKind::Replacement { to, .. } if to != Target::None)
    }

    /// The number a lasting replacement effect's words fixed as it was made (`Replacement`'s `value`, CR 608.2h); 0 for
    /// every other effect.
    pub const fn replacement_value(self) -> u32 {
        match self {
            EffectKind::Replacement { value, .. } | EffectKind::ReplacementRule { value, .. } | EffectKind::SpellCostChange { value, .. } => value,
            _ => 0,
        }
    }
}

/// How much damage a prevention effect a spell or ability made prevents (CR 615.1, 615.7). Of each damage it applies to, it
/// prevents all, or the part its definition's `portion` says ("prevent half that damage", Dark Sphere), within what this allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shield {
    /// All of the damage it applies to, for as long as it lasts: "prevent all damage that would be dealt to target
    /// creature this turn".
    All,
    /// The next N damage (CR 615.7): each 1 damage it prevents reduces it by 1, and once it is 0 the rest is dealt.
    Next(u32),
    /// The next time the damage it watches for would be dealt, all of that damage (CR 615.8): "the next time a source of your
    /// choice would deal damage to you this turn, prevent that damage". It prevents every part of the one damage event it
    /// first prevents some of - simultaneous damage is one event however many recipients it has (CR 120.2) - and is used up
    /// once that event has been dealt; later damage is dealt normally. Damage it prevents none of (damage that can't be
    /// prevented, CR 615.12; damage another effect has prevented in full first, CR 616.1f) does not use it up (CR 609.7b).
    NextTime,
}

/// What a waiting player-control effect (`EffectKind::ControlNext`) controls the player for, once it begins (CR 724.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlWindow {
    /// "During that player's next turn": the whole of it. `then_extra_turn` is "After that turn, that player takes an extra
    /// turn" (Emrakul, the Promised End), which each such effect gives, an overwritten one too (Emrakul's ruling), and one
    /// whose controller has left the game too.
    Turn { then_extra_turn: bool },
    /// "During their next combat phase": from the beginning of combat step to the end of combat step, an additional combat
    /// phase included only if it is the next one taken (Secret of Bloodbending).
    CombatPhase,
    /// "While that spell is resolving" (CR 724.2, 608.2): from the moment the effect's `affected` object, a spell on the stack,
    /// begins to resolve - not if it doesn't resolve because its every target is illegal (CR 608.2b) - until it finishes
    /// resolving (CR 608.2n, 608.3). The effect waits on that spell and ends with it if the spell leaves the stack any other
    /// way (CR 400.7). Word of Command's "if the chosen card is cast as a spell, you control the player while that spell is
    /// resolving".
    Resolution,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Duration {
    /// Until the cleanup step (CR 514.2).
    EndOfTurn,
    /// "This combat" (CR 506.1, 511.3): until the combat phase it began in ends - so an additional combat phase that turn
    /// (CR 500.8, Aurelia, the Warleader) begins without it; one made outside combat ends with the turn's cleanup at the
    /// latest. Ursine Monstrosity's "attacks that player this combat if able".
    EndOfCombat,
    /// Until the current step ends (CR 500.4, 611.2a), including when an effect ends the turn/combat early.
    EndOfStep,
    /// Until the next matching step begins (CR 500.4). A skipped step never begins. `None` means any player's.
    /// Erhnam Djinn, Gabriel Angelfire and Xenic Poltergeist name their controller's next upkeep.
    UntilNextStepOf { step: Step, player: Option<PlayerId> },
    /// Until the affected permanent's controller's next actual untap step begins (CR 500.4, 611.2a).
    UntilItsControllersNextUntapStep,
    /// Through the next matching step (CR 611.2a). Becomes `EndOfStep` when it begins; Halfdane's next upkeep.
    UntilEndOfNextStepOf { step: Step, player: Option<PlayerId> },
    /// As long as the affected object stays where it is.
    Indefinite,
    /// "For as long as [the source] remains on the battlefield" (CR 611.2b): it ends the moment the effect's source is no
    /// longer the permanent it was, on the battlefield, or phases out (CR 702.26f) - as that event happens, in the middle of
    /// a cost being paid or a resolution as much as anywhere, not when the state-based actions are next checked.
    WhileSourceOnBattlefield,
    /// Until the next turn of this player begins (CR 611.2b): "until your next turn".
    UntilNextTurnOf(PlayerId),
    /// "Until the end of your next turn" (CR 611.2a, 514.2): the effect lasts through the next turn of this player to begin, whether
    /// or not it is the turn it began in, and ends in that turn's cleanup step. It becomes `EndOfTurn` as that turn begins; a player
    /// who has left the game would have begun it and the effect ends then (CR 800.4k, 800.4m). Evil's Thrall's "gain control of
    /// that creature until the end of your next turn".
    EndOfNextTurnOf(PlayerId),
    /// "During that turn" (CR 500.7, 611.2a): an effect made before an extra turn that is about that turn only, the one with this
    /// id (`ExtraTurn::id`, `Turn::extra`), and about the whole of it, its cleanup step's priority included. It applies to nothing
    /// before that turn, nor in any other extra turn or the turn it was made in, and ends as the next turn begins - or as it would
    /// have begun, if the turn is never taken because its player has left the game (CR 800.4k-m). Only a reader that asks whether
    /// that turn is the current one (`Turn::extra`) makes the effect wait for it, so only an effect such a reader reads may last
    /// so: `EffectKind::CantActivatePowerUp`, in `activation_barred`. Kang the Conqueror's "during that turn, power-up abilities
    /// can't be activated".
    EndOfExtraTurn(u32),
    /// "During that combat phase" (CR 500.8, 611.2a): an effect made before an additional combat phase that is about that phase
    /// only, the one with this id (`Turn::phase_id`, as `Game::add_phases` returned it). It applies to nothing before that phase
    /// begins, and ends as that combat phase ends, or with the turn if the phase never comes (CR 514.2). Only a reader that asks
    /// whether that phase is the current one makes the effect wait for it, so only an effect such a reader reads may last so:
    /// `LastingRuleKind::CantAttack`, as attackers are declared (CR 508.1c). Bumi, Unleashed's "only land creatures can attack
    /// during that combat phase".
    DuringCombatPhase(u32),
    /// "During its controller's next turn" (CR 611.2a): the effect does something only during the first turn the affected
    /// object's controller - whoever controls it then - begins after both the turn they gained it and the turn the effect
    /// began in, `began`, which the core
    /// sets as the effect begins (a card passes `Duration::DURING_ITS_CONTROLLERS_NEXT_TURN`). The turn it began in is never
    /// that turn. A change of control before the creature has had its chance to attack makes it the new controller's next
    /// turn instead (Gideon, Battle-Forged's ruling); once its chance has come - attackers declared, or the turn's cleanup
    /// - the effect lasts until end of turn and no further, whoever controls the creature next. Every declare attackers
    /// step of that turn is under it (CR 508.1d). Until then it waits, however long. Only the declaration of attackers
    /// reads whether it is that turn, so only an effect on it may last so (`EffectKind::MustAttackAt`, Gideon,
    /// Battle-Forged; `EffectKind::CantAttack`, Wall of Dust's "can't attack during its controller's next turn").
    DuringControllersNextTurn(u32),
    /// "Until this card is cast from exile" (CR 611.2a, 400.7): until this object, a card in exile, becomes cast (CR
    /// 601.2i) - after its costs are paid, so a mana ability the effect grants may help pay for it. A card that leaves
    /// exile any other way is a new object (CR 400.7) that can never be cast as this one, so the effect then lasts as long
    /// as its affected object does. Emrakul, the Exigent Doom and Streets of New Capenna's Glamorous Outlaw cycle.
    UntilCastFromExile(ObjectId),
    /// "For as long as it has a [kind] counter on it" (CR 611.2b): it ends the moment the affected object has no counter
    /// of that kind, and does not begin if it has none then; a counter put on later does not bring it back. Eluge, the
    /// Shoreless Sea, Aquitect's Will, Quicksilver Fountain and Xolatoyac, the Smiling Flood ("it's an Island ... for as
    /// long as it has a flood counter on it"), Aven Mimeomancer, Mathas, Fiend Seeker.
    WhileCounter(CounterKind),
    /// "For as long as it remains tapped" (CR 611.2b): it ends the moment the affected permanent untaps, and does not
    /// begin if it is untapped then. Braided Net; Rust Tick, Amber Prison and the other "doesn't untap ... for as long as"
    /// cards word theirs about their own source instead.
    WhileTapped,
    /// "For as long as [the source] remains tapped" (CR 611.2b). The source must remain present on the battlefield
    /// and tapped continuously from its activation's final {T} cost (or creation on the stack). An interval broken
    /// before resolution does not restart unless the complete condition starts again DURING that resolution.
    /// Ashnod's Battle Gear, Tawnos's Weaponry, Zelyon Sword, Spirit Shield, Willow Satyr and Seasinger print this.
    WhileSourceTapped,
    /// "For as long as you control [the source] and [it] remains tapped" (CR 611.2b), as on Rubinia Soulsinger (Master Thief and
    /// Merieke Ri Berit use the same uninterrupted source-control condition). "You" is the effect's controller. Losing control ends it even if control comes back later;
    /// the tap interval follows the final {T} cost, while control follows the ability's creation on the stack.
    WhileSourceTappedAndControlled,
    /// "For as long as [condition]" (CR 611.2b), the condition the card's own: the `index`th of its `lasting` list, asked of
    /// the effect whenever the state-based actions are checked. It ends the first time the condition is false, and does
    /// nothing if it is false as the effect would begin; it never comes back. Old Man of the Sea's "for as long as this
    /// creature remains tapped and that creature's power remains less than or equal to this creature's power".
    AsLongAs(CardId, u8),
    /// "During its controller's next untap step" (CR 502.3, 611.2a): until the end of the next untap step of the player who
    /// controls the affected object then - whoever that is by then, so a permanent that changes controllers first is under it
    /// in its new controller's next untap step (the Frost Titan, Tamiyo, the Moon Sage and Hands of Binding rulings). It
    /// ends with that untap step, whatever it did: a permanent untapped as that step began is under it no more (the Frost
    /// Titan ruling). About an object, so only an effect on one lasts so (`EffectKind::DoesntUntap`).
    DuringItsControllersNextUntapStep,
    /// During the affected permanent's controller's next N untap steps (CR 502.3, 611.2a): Telekinesis (2),
    /// Frost Breath (1). Each actual matching untap step consumes one, even if the permanent was already untapped.
    /// Follows its current controller, works through ability loss, and is independent of other such durations.
    DuringControllersNextUntapSteps(u32),
    /// "During [that player's] next untap step" (CR 502.3, 611.2a): until the end of this player's next untap step, and a
    /// rule it makes about untapping applies in that untap step alone (Exhaustion's "their next untap step"; Sleep's "that
    /// player's next untap step") - another player's untap step a permanent untaps in is not it (the Exhaustion ruling). A
    /// player who has left the game would have begun their turn, and it ends then (CR 800.4m).
    DuringNextUntapStepOf(PlayerId),
    /// "For as long as you control [the source]" (CR 611.2b). The effect's controller must control the same source
    /// continuously from the ability's creation on the stack. A lapse before resolution prevents the duration from
    /// starting, unless control returns during resolution itself. Aladdin, Merieke Ri Berit and Orcish Squatters print it.
    WhileSourceControlled,
    /// "Until [this spell or ability] finishes resolving" (CR 608.2n, 608.3): until the resolution of the stack item with this
    /// serial (`StackItem::serial`) is over - after its last instruction and its leaving the stack, whatever its instructions
    /// did with it on the way (CR 608.2m). Only player control lasts so (`EffectKind::ControlsPlayer`, CR 724.2): Word of
    /// Command's "you control that player until Word of Command finishes resolving", and "while that spell is resolving".
    UntilResolved(u32),
}

impl Duration {
    /// "During its controller's next turn", the turn it began in set as the effect begins (`DuringControllersNextTurn`).
    pub const DURING_ITS_CONTROLLERS_NEXT_TURN: Duration = Duration::DuringControllersNextTurn(0);

    /// Whether an effect of this duration on `affected` still lasts as far as the object itself goes (CR 611.2b): false
    /// once the condition a "for as long as" duration names about it is no longer true.
    pub fn holds_for(self, affected: &Obj) -> bool {
        match self {
            Duration::WhileCounter(kind) => affected.counters(kind) > 0,
            Duration::WhileTapped => affected.tapped,
            _ => true,
        }
    }
}

/// When a permission to play a card ends (CR 611.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Expiry {
    /// For as long as the card stays where it is: a card that changes zones is a new object (CR 400.7).
    Never,
    /// "This turn": the cleanup step (CR 514.2).
    EndOfTurn,
    /// "Until the end of your next turn": the cleanup step of the permitted player's next turn.
    EndOfYourNextTurn,
    /// "Until your next end step" (CR 500.4): ends as the holder's next end step begins, before its triggers.
    UntilYourNextEndStep,
    /// Until the holder's next step of this kind begins (CR 500.4): Elkin Bottle's next upkeep. Skipped steps don't expire it.
    UntilYourNextStep(Step),
    /// "For as long as you control [this permanent]" (CR 611.2b): it lasts while the holder controls this object on the
    /// battlefield, and ends for good the first time they don't - the permanent leaves (a returned one is a new object,
    /// CR 400.7), phases out (CR 702.26f) or changes controller, though it come back - and it does nothing if that is
    /// already so as it would begin. Transforming it ends nothing: it is the same object (CR 712.15). Gwen Stacy and
    /// Lightning, Security Sergeant (exile the top card of your library, play it) print it; Victor Mancha, Runaway, Taster
    /// of Wares, Hama, the Bloodbender and Kotose, the Silent Spider word theirs about other cards they exile.
    WhileControls(ObjectId),
    /// "Until [a player's] next turn" (CR 611.2a): it ends as that player's next turn begins, whoever holds it, as
    /// `Duration::UntilNextTurnOf` ends an effect. The player is the one the effect's words name (its controller's "your"), which
    /// is not always the holder: Memory Vessel lets each player play the cards they exiled until its controller's next turn.
    UntilNextTurnOf(PlayerId),
    /// "Until you exile another card with [this]" (CR 611.2a): it lasts until its holder exiles another card with this same
    /// object, and so ends as that card's own permission of this kind is given (`Game::allow_play`), the two coming together
    /// from the one instruction. Nothing else ends it: not the object leaving the battlefield, and not a new object for its
    /// card (CR 400.7), which is not "this" one. Superior Foes of Spider-Man and Furious Rise print it.
    UntilAnotherExiledWith(ObjectId),
}

impl Expiry {
    /// The permanent a "for as long as you control" permission is about (`Expiry::WhileControls`), if it is one.
    pub fn controlled(self) -> Option<ObjectId> {
        match self {
            Expiry::WhileControls(source) => Some(source),
            _ => None,
        }
    }
}

/// What a permission to play a card is, apart from who holds it and for which card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayGrant {
    /// The cost paid instead of the card's mana cost (CR 118.9): `Some(ManaCost::ZERO)` casts it for free.
    pub instead: Option<ManaCost>,
    /// The {X} of `instead` is one the text that gives the permission defines as the mana value of the spell cast (CR 107.3c,
    /// 202.3): Hama, the Bloodbender's "waterbending {X} rather than paying its mana cost, where X is its mana value". It is
    /// read of the spell, not the card where it is, once the face it is cast as is chosen (CR 601.2b) and before its total
    /// cost is determined (CR 601.2f): a split card cast as one half has that half's mana value alone (CR 709.3b, 202.3d,
    /// 709.4b), an adventurer card cast as its Adventure the Adventure's (CR 716.3b), a modal double-faced card cast as its
    /// back face the back face's (CR 712.8b-c), and an {X} of the spell's own mana cost is 0 (CR 107.3b; Hama's ruling) -
    /// `instead_for`. No one announces this X, and the cost contains {X} at any value (CR 601.2f; Rosheen Meanderer's ruling:
    /// "A spell's total cost includes ... its alternative cost").
    pub x_is_mana_value: bool,
    /// "Play", not "cast" (CR 305.1): a land among them may be played as a land play too.
    pub lands: bool,
    pub expiry: Expiry,
    /// Mana of any type can be spent to cast it (CR 609.4b, 118.14): any mana pays any symbol of its cost, which is not
    /// changed (`ManaCost::paid_with_any_type`).
    pub any_type: bool,
    /// Mana may be spent as though it were mana of any color to cast it (CR 609.4b): any mana pays a colored or hybrid
    /// symbol of its cost, which is not changed, and a {C} symbol still takes colorless mana, which no color stands for
    /// (`ManaCost::paid_with_any_color`). Robber of the Rich's.
    pub any_color: bool,
    /// Generic mana added to what casting it costs (CR 601.2f): Elite Spellbinder's "costs {2} more to cast".
    pub more: u8,
    /// It may be played only on a turn after the one it was granted on: warp's "cast this card from exile on a later
    /// turn" (CR 702.185a).
    pub later_turns: bool,
    /// It is flashback (CR 702.34a): an alternative cost, the card's mana cost unless `instead` names another, and a spell
    /// cast this way is exiled instead of put anywhere else any time it would leave the stack. A flashback granted by
    /// Snapcaster Mage or Flashback.
    pub flashback: bool,
    /// It is harmonize (CR 702.180a): an alternative cost, the card's mana cost unless `instead` names another, of which an
    /// untapped creature the caster controls may be tapped for its power off the generic mana (CR 702.180b), and a spell cast
    /// this way is exiled instead of put anywhere else any time it would leave the stack (CR 702.180a). Songcrafter Mage's
    /// "target instant or sorcery card in your graveyard gains harmonize until end of turn".
    pub harmonize: bool,
    /// "If that spell would be put into your graveyard, exile it instead" (CR 614.1a): no alternative cost, and only a move
    /// to the graveyard is replaced (`ExileInstead`). Jace, Telepath Unbound's "you may cast target instant or sorcery card
    /// from your graveyard this turn".
    pub exile_instead: ExileInstead,
    /// It may be played only while this holds (CR 611.2, 601.3): "during any turn you attacked with a Rogue".
    pub when: Option<PlayCondition>,
    /// It is cast only at sorcery speed, whatever it is (CR 702.170d): plot's "cast it as a sorcery".
    pub sorcery_speed: bool,
    /// "Each land played this way enters tapped" (CR 305.1, 614.1c): a replacement effect on the land's entering, made by
    /// the effect that gave the permission and ordered with the others that would change the same entry (CR 616.1).
    /// Lightstall Inquisitor.
    pub enters_tapped: bool,
    /// It may be cast only as its Adventure (CR 716.3, 716.3d): Mosswood Dreadknight's "you may cast it from your graveyard as
    /// an Adventure". Its card as itself, or another face, is not cast by this permission.
    pub adventure_only: bool,
    /// A spell cast by it is paid for with life equal to its mana value rather than its mana cost (CR 118.9, 119.4): Inside
    /// Information's "pay life equal to its mana value rather than pay its mana cost", as Bolas's Citadel's rule pays for the
    /// top of a library. An X in its cost is 0 (CR 107.3), and no other alternative cost may be used with it (CR 118.9a).
    pub life_for_mana_value: bool,
    /// The generic mana of the cost it names instead (`instead`) is a waterbend cost (CR 701.67a-b): "you may cast it by
    /// waterbending {X} rather than paying its mana cost" (Hama, the Bloodbender). It is the alternative cost (CR 118.9),
    /// paid as a waterbend cost is, an untapped artifact or creature tapped for each of its generic mana and no other.
    pub waterbend: bool,
}

/// "If [that spell] would be put into your graveyard, exile it instead" (CR 614.1a): the replacement effect an effect that
/// lets a spell be cast, or casts it, makes of that spell. It replaces only the spell's move from the stack to its owner's
/// graveyard - resolving, countered, or with its targets gone - and not a move to a hand or a library, which flashback's
/// "instead of putting it anywhere else" replaces too (CR 702.34a, `StackItem::flashback`). It is ordered with the other
/// replacement effects that would change the same move by the spell's controller (CR 616.1). "Your graveyard" is the
/// owner's: each card that says it has the spell cast from its controller's own graveyard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ExileInstead {
    /// No such effect.
    #[default]
    Never,
    /// "If that spell would be put into your graveyard, exile it instead", whatever the spell is: Dreadhorde Arcanist, Jace,
    /// Telepath Unbound.
    Spell,
    /// "If an instant or sorcery spell cast this way would be put into your graveyard, exile it instead": only while the
    /// spell is an instant or a sorcery, judged as it would be put there (Bilbo, Thief in the Night, whose cast may be an
    /// artifact spell).
    InstantOrSorcery,
    /// "Exile that card with a dream counter on it instead of putting it into your graveyard as it resolves", whatever the
    /// spell is (Goliath Daydreamer): the counter is put on the card as it arrives in exile (CR 122.1, 614.1a), by the
    /// spell's controller. Set after the cast, by the effect that has the spell go to exile (`Game::exile_spell_instead`).
    Dream,
    /// "Exile that spell instead of putting it into your graveyard as it resolves. If you do, it becomes plotted" (Lilah,
    /// Undefeated Slickshot): exiled in place of its move to the graveyard, and, once there, plotted (CR 702.170a, `PlayGrant::PLOT`).
    /// As the resolution alone (CR 701.6a), the way `Dream` is.
    Plot,
    /// "If that spell would be put into a graveyard, put it on the bottom of its owner's library instead" (Kylox's Voltstrider): its
    /// move to the graveyard is replaced by one to the bottom of its owner's library (CR 401.4), whatever the spell is. The name
    /// is of the family: each "instead of the graveyard" rider of a spell's cast is one of these, ordered alike (CR 616.1).
    BottomOfLibrary,
}

/// The "exile it instead" replacements a spell is subject to as it leaves the stack (`ExileInstead`), each its own effect:
/// the one the effect that had it cast made, and those effects since have made of it (Goliath Daydreamer's, Lilah's). Each
/// is offered as its own replacement of the move to the graveyard, and its controller chooses which applies (CR 616.1); once
/// one has exiled the card, the others no longer apply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct ExileInsteads(u8);

impl ExileInsteads {
    /// No such effect.
    pub const NONE: ExileInsteads = ExileInsteads(0);
    /// Every effect there is: a replacement's index among a spell's is its place here (`replace`).
    pub const ALL: [ExileInstead; 5] = [ExileInstead::Spell, ExileInstead::InstantOrSorcery, ExileInstead::Dream, ExileInstead::Plot, ExileInstead::BottomOfLibrary];

    fn bit(e: ExileInstead) -> u8 {
        match e {
            ExileInstead::Never => 0,
            ExileInstead::Spell => 1,
            ExileInstead::InstantOrSorcery => 2,
            ExileInstead::Dream => 4,
            ExileInstead::Plot => 8,
            ExileInstead::BottomOfLibrary => 16,
        }
    }

    /// Just this effect (none for `ExileInstead::Never`).
    pub fn of(e: ExileInstead) -> ExileInsteads {
        ExileInsteads(Self::bit(e))
    }

    /// These and this one.
    pub fn with(self, e: ExileInstead) -> ExileInsteads {
        ExileInsteads(self.0 | Self::bit(e))
    }

    /// These without this one.
    pub fn without(self, e: ExileInstead) -> ExileInsteads {
        ExileInsteads(self.0 & !Self::bit(e))
    }

    pub fn contains(self, e: ExileInstead) -> bool {
        e != ExileInstead::Never && self.0 & Self::bit(e) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn iter(self) -> impl Iterator<Item = ExileInstead> {
        Self::ALL.into_iter().filter(move |&e| self.contains(e))
    }
}

/// A condition on a standing permission to play a card, worked out whenever the permission is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlayCondition {
    /// A creature of this type was declared as an attacker by the permitted player this turn (CR 508.1): Robber of the Rich.
    AttackedWithThisTurn(Subtype),
    /// The permitted player controls a permanent of this subtype now (CR 205.3, 110.2): Flameshape's "you may play them if you
    /// control a Wizard". Asked as the card would be played (CR 601.3, 305.1); losing the permanent once a spell is cast does
    /// not undo it (ruling 2026-06-29).
    ControlsSubtype(Subtype),
    /// The permitted player put a counter of this kind on this object this turn (CR 122.1): Summon: Brynhildr's "during any
    /// turn you put a lore counter on this Saga". The object is the one that existed then (CR 400.7), so a Saga that left and
    /// came back is another object, and counters put on it do not count. Asked of this turn's history, so the counter
    /// being removed or the object leaving later that turn does not undo it.
    PutCounterOnThisTurn(ObjectId, CounterKind),
    /// It is the permitted player's own turn (CR 500.1): Hama, the Bloodbender's "you may cast the exiled card during your turn".
    DuringYourTurn,
}

impl PlayGrant {
    /// "It becomes plotted" (CR 702.170a, 702.170d): its owner may cast it without paying its mana cost, as a sorcery, on a later turn.
    pub const PLOT: PlayGrant = PlayGrant { instead: Some(ManaCost::ZERO), later_turns: true, sorcery_speed: true, ..PlayGrant::CAST };
    /// "You may cast it": for as long as it stays where it is, for its mana cost.
    pub const CAST: PlayGrant = PlayGrant { instead: None, x_is_mana_value: false, lands: false, expiry: Expiry::Never, any_type: false, any_color: false, more: 0, later_turns: false, flashback: false, harmonize: false, exile_instead: ExileInstead::Never, when: None, sorcery_speed: false, enters_tapped: false, adventure_only: false, life_for_mana_value: false, waterbend: false };

    /// The cost it names instead of the mana cost (CR 118.9) for a spell whose mana value is `mana_value` - the face cast
    /// (`x_is_mana_value`) - its {X} that much generic mana, which no one announces (CR 107.3c). None where it names none.
    pub fn instead_for(&self, mana_value: u32) -> Option<ManaCost> {
        let instead = self.instead?;
        Some(if self.x_is_mana_value { ManaCost { generic: instead.generic + u32::from(instead.x) * mana_value, x: 0, ..instead } } else { instead })
    }
}

/// A standing permission to play or cast one card from a zone it could not be played from (CR 601.3, 305.1): "until
/// the end of your next turn, you may play that card", airbend's "may cast it for {2}".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PlayPermission {
    /// The card or cards it lets be played.
    pub what: Playable,
    pub player: PlayerId,
    pub grant: PlayGrant,
    /// The spell or ability whose effect gave it (CR 601.3): what a cast or land play by it is recorded as made by, and
    /// how an action names it among several permissions for the same card.
    pub by: Grant,
    /// The turn it was granted on, for `Expiry::EndOfYourNextTurn`.
    pub turn: u32,
}

/// What a play permission lets be played (CR 601.3, 305.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Playable {
    /// This card, from where it is: the object it is now, so the permission ends as the card moves (CR 400.7).
    Card(ObjectId),
    /// "Until end of turn, you may play [a card | cards] exiled with [this object]" (CR 607.2a, 611.2c): every card in exile
    /// linked to `by` (`ExileLink::is_by`), whenever it was exiled. The permission changes no object, so it is a rule of the
    /// game that reaches the cards `by`'s linked ability exiles after it began, for as long as it lasts (CR 611.2c), and it
    /// is a resolved effect, so it goes on when `by` leaves the battlefield (CR 611.2a). A `by` that leaves and comes back is
    /// a new object (CR 400.7), whose cards it never covers (Raphael, Most Attitude's ruling). `one` is "a card": the
    /// permission is used up by the first card played by it (Raphael, Most Attitude; Lobelia, Defender of Bag End's "you
    /// may play a card exiled with Lobelia without paying its mana cost"); without it, "cards" (Kayla's Music Box, Urianger
    /// Augurelt). A card copy in exile is not exiled with anything. `PlayGrant::enters_tapped` is not read for it: no
    /// printed permission of this kind says so.
    ExiledWith { by: Linked, one: bool },
}

impl Playable {
    /// The card, for a permission to play one card.
    pub fn card(self) -> Option<ObjectId> {
        match self {
            Playable::Card(card) => Some(card),
            Playable::ExiledWith { .. } => None,
        }
    }
}

/// A value chosen as a spell or ability resolved (CR 607.2d): a card name (CR 201.3), a color or a number. A permanent's
/// resolving ability remembers it on the permanent with the ability that chose it (`Game::remember_chosen`, kept as a
/// `Kept`), for that permanent's linked abilities; a delayed triggered ability the same resolution creates carries the one
/// that resolution chose with it (`Delayed::chosen`, `Game::delayed_trigger_carrying`), being no ability of the permanent
/// and existing apart from it (CR 603.7, 113.7a). Chromatic Armor's "choose a color", Shapeshifter's "you may choose a
/// number between 0 and 7", The Clone Saga's "Choose a card name. Whenever a creature with the chosen name ...". Choosing
/// it does not make it copiable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChosenValue {
    Color(Color),
    Number(u32),
    Name(CardId),
}

impl ChosenValue {
    /// The card name it is, if it is one.
    pub fn card(self) -> Option<CardId> {
        match self { ChosenValue::Name(card) => Some(card), _ => None }
    }

    /// The color it is, if it is one.
    pub fn color(self) -> Option<Color> {
        match self { ChosenValue::Color(color) => Some(color), _ => None }
    }

    /// The number it is, if it is one.
    pub fn number(self) -> Option<u32> {
        match self { ChosenValue::Number(number) => Some(number), _ => None }
    }
}

/// A triggered ability that has triggered and waits to be put on the stack (CR 603.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PendingTrigger {
    /// The event that triggered it: what "whenever a creature you control attacking causes a triggered ability of that
    /// creature to trigger" reads (CR 603.2). None for an ability that no event triggered: a state trigger (CR 603.8) or a
    /// reflexive one (CR 603.12).
    pub cause: Option<TriggerCause>,
    pub source: ObjectId,
    pub ability: AbilityRef,
    pub controller: PlayerId,
    /// What the event was about (the player or object "it" and "that player" refer to): no target, never checked.
    pub subject: Target,
    pub data: [u32; 2],
    /// Bounded total frozen from matched damage events. None for legacy payloads.
    pub event_amount: Option<u32>,
    /// The batch it was triggered by, for a "one or more" ability (CR 603.2c).
    pub members: Span,
    /// For a reflexive triggered ability whose effect counts what its first part did ("tap up to that many target
    /// creatures", CR 603.12): that number. A `TargetSpec::COUNTED` bound reads it, and it is the stack item's `x`.
    pub count: Option<u32>,
    /// For a delayed triggered ability, the history's head when it was created (`Delayed::since`), which its stack item
    /// keeps (CR 701.27g); none for any other, whose item takes the head as it is put on the stack.
    pub since: Option<u32>,
    /// How its source acquired the ability (CR 607.5): its stack item's `acquired`.
    pub acquired: Acquired,
    /// Which instance of the ability it is (CR 113.2c), as "this ability triggers only N times each turn" counts it
    /// (`History::triggerings`) and a state trigger is held back while it waits (CR 603.8): `acquired`, except for one of its source's
    /// own text that an effect of its source gave it: linked abilities count it as of that text, and it is that effect's
    /// (`layers::acquired_instance`).
    pub instance: Acquired,
    /// The words of the text it is an ability of, where that is not its source's as it is put on the stack: a reflexive
    /// ability's are those of the resolving ability that made it trigger (CR 603.12, 113.7a), a delayed ability's those of
    /// the text that created it (`Delayed::words`, CR 603.7). Its stack item's `words`; None for the source's then.
    pub words: Option<Words>,
    /// For a delayed triggered ability, the value it carries (`Delayed::chosen`), which its stack item keeps; none for any other.
    pub chosen: Option<ChosenValue>,
}

impl PendingTrigger {
    /// The ability that triggered, as its conditions, modes and targets are asked and as its stack item will be
    /// (`StackItem::asked`).
    pub const fn asked(&self) -> AbilityInstance {
        AbilityInstance::new(self.ability, self.instance)
    }
}

/// A run of `GameState::members`: object identities kept for a batch's triggered ability (CR 603.2c),
/// or an object's last-known combat relationships (CR 608.2h). Its length is a `u32`, as a group can hold every object of the game (RX-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: u32,
    pub len: u32,
}

/// What a player who left the game had just before they did (CR 800.4i): the permanents they controlled, in battlefield
/// order, then the cards of their hand, then those of their graveyard, one after another in `GameState::members`. A
/// permanent of another player's, which didn't leave with them, is there as an object in no zone that keeps it as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Had {
    start: u32,
    permanents: u32,
    hand: u32,
    graveyard: u32,
}

impl Had {
    pub fn permanents(self) -> Span {
        Span { start: self.start, len: self.permanents }
    }

    pub fn hand(self) -> Span {
        Span { start: self.start + self.permanents, len: self.hand }
    }

    pub fn graveyard(self) -> Span {
        Span { start: self.start + self.permanents + self.hand, len: self.graveyard }
    }

    pub(crate) fn new(start: u32, permanents: usize, hand: usize, graveyard: usize) -> Had {
        Had { start, permanents: permanents as u32, hand: hand as u32, graveyard: graveyard as u32 }
    }
}

/// A delayed triggered ability waiting for its moment (CR 603.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Delayed {
    pub when: DelayedWhen,
    pub source: ObjectId,
    pub controller: PlayerId,
    /// The ability that triggers: a card's delayed ability (`AbilityRef::delayed`).
    pub ability: AbilityRef,
    pub subject: Target,
    /// The objects the ability is about (CR 603.7c), kept in `GameState::members`: a mobilize ability's Warriors, which it
    /// sacrifices together. `StackItem::members` once it triggers.
    pub members: Span,
    /// The history's head when it was created: "since that delayed triggered ability was created" (CR 701.27g).
    pub since: u32,
    /// How the source of the ability that created it acquired that ability (CR 607.5): what it is linked by as it resolves.
    pub acquired: Acquired,
    /// The words of the text that created it, as it did (CR 603.7, 113.7a): the resolving spell's own, or the resolving
    /// ability's as it was put on the stack. It is that text's ability, so what it watches for, what it targets and what it
    /// does read these, whatever becomes of its source's text (`PendingTrigger::words`). None for one the rules make as a
    /// spell is cast or a card moves (warp's, rebound's), which reads its source's words.
    pub words: Option<Words>,
    /// The timestamp of the effect that lets a player stop it from triggering by taking an action before then (CR 116.2c:
    /// "some effects allow a player to take an action at a later time, usually ... to stop a delayed triggered ability
    /// from triggering"), an `EffectKind::PlayerSpecialAction` made with it: taking that action takes it away, and the
    /// effect with it. None for one nothing stops. Nafs Asp's "that player loses 1 life at the beginning of their next
    /// draw step unless they pay {1} before that draw step".
    pub unless: Option<u32>,
    /// The value the resolution that created it chose for it to refer to (CR 607.2d, 603.7): "Choose a card name. Whenever a
    /// creature with the chosen name deals combat damage to a player this turn, draw a card" (The Clone Saga). It is that
    /// resolution's alone - a copy of the creating ability makes its own choice and its own delayed ability (CR 707.10) - and
    /// is kept here, not on the source, which may be gone or have chosen again by then (CR 113.7a). Its matcher reads it
    /// (`Query::delayed_chosen`), and its stack item once it triggers (`StackItem::chosen`). None for one that carries none.
    pub chosen: Option<ChosenValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DelayedWhen {
    /// At the beginning of the next such step, of anyone's turn or one player's. Once.
    Step { step: Step, on_turn_of: Option<PlayerId> },
    /// "At the beginning of each [step] ... for the rest of the game" (CR 603.7, 702.192a): at every such step, of anyone's
    /// turn or one player's, and never used up. It is no ability of an object, so it goes on whatever happens to the object
    /// it came from (paradigm's ruling: "it doesn't matter what happens to the card in exile").
    EachStep { step: Step, on_turn_of: Option<PlayerId> },
    /// "Whenever [event] this turn" (CR 603.7b): triggers each time the ability's own `listens`/`matches` accept an
    /// event, until the cleanup step ends the turn. The ability's `matches` is asked of `source`.
    ThisTurn,
    /// "Whenever [event] this combat" (CR 603.7b): every matching event until this combat phase ends,
    /// including an effect ending the combat phase or turn early. It lasts through the end-of-combat step.
    /// Goblin Flotilla and Melee create these; the ability exists independently of its creating source.
    ThisCombat,
    /// "Whenever [that object] [event] this turn" (CR 603.7b): as `ThisTurn`, except that its `matches` is asked of the
    /// object it was made for, its `subject` (`Delayed::watched`) — no ability of that object's, so nothing it loses or gains
    /// changes it (CR 603.7c), and it goes on watching after that object has left the battlefield. Its conditions are its
    /// source's, the creating spell or ability's (CR 603.7d-e). The Inner Light's "Choose target creature. Whenever it deals
    /// combat damage to a player this turn, you draw that many cards"; A Good Day to Die's watching a creature die.
    WatchingThisTurn,
    /// "Until [event]" (CR 610.3, 603.7): triggers once, the next time its `listens`/`matches` accept an event, whenever that is, and is
    /// then used up. The ability's `matches` is asked of `source`, which may be gone by then.
    UntilEvent,
    /// "Until your next turn, whenever [event]" (CR 603.7b, 611.2b): as `ThisTurn`, until that player's next turn begins.
    UntilNextTurnOf(PlayerId),
    /// "Until your next turn, whenever [that object] [event]" (CR 603.7b-e, 400.7): as `WatchingThisTurn` - its `matches` is
    /// asked of the object it was made for, its `subject` (`Delayed::watched`), and its conditions of its source, the creating
    /// spell or ability's - for as long as `UntilNextTurnOf`, through every other player's turn until that player's next turn
    /// begins (or would have, for a player who has left, CR 800.4m). It is no ability of its source or of the object it
    /// watches: it goes on after its source has left the battlefield, it watches the same object whoever controls it, and
    /// once that object has left its zone what comes back is a new object it does not watch (CR 400.7). Tamiyo, Field
    /// Researcher's "until your next turn, whenever either of those creatures deals combat damage, you draw a card" and Kang
    /// Dynasty's "until your next turn, whenever any of those creatures deals combat damage to a player, draw a card", one
    /// for each creature, so two dealing combat damage at once trigger it twice (Tamiyo's ruling).
    WatchingUntilNextTurnOf(PlayerId),
    /// "Until the end of your next turn, whenever [event]" (CR 603.7b, 611.2a, 514.2): as `ThisTurn`, through the rest of the
    /// turn it was made in (turn number `after`) and the whole of `player`'s first turn to begin after it, cleanup step
    /// included; it ends as that turn does, or as it would have begun for a player who has left (CR 800.4m). Season of the
    /// Bold's "until the end of your next turn, whenever you cast a spell".
    ThroughNextTurnOf { player: PlayerId, after: u32 },
    /// "When [that object does something], [effect]" with no stated duration (CR 603.7, 603.7b): a delayed triggered ability
    /// that triggers once, the next time its `listens`/`matches` accept an event, whenever that is, and is then used up. Its
    /// `matches` is asked of the object it watches, its `subject` (`Delayed::watched`), judged as it was for an event that
    /// looks back (CR 603.10a); its source is the spell or the source of the ability that created it, and its controller the
    /// player who controlled that spell or ability (CR 603.7d-e), whoever controls the watched object by then. Being a
    /// triggered ability, it is stopped as any other is (Hushbringer, CR 603.2), and nothing the watched object loses or
    /// gains changes it (CR 603.7c). Earthbend's "when that land dies or is put into exile, return it" (CR 701.66a).
    WhenEvent,
    /// "When you next [event] this turn" (CR 603.7b): triggers once, the first time its `listens`/`matches` accept an event
    /// this turn, and is then used up; one that never triggers ends with the turn, as `ThisTurn` does. Each is its own
    /// ability: two made the same turn both trigger on the next such event (Doublecast's ruling). Doublecast, Teach by
    /// Example, Galvanic Iteration, Chandra, the Firebrand, Ral, Storm Conduit and Loki Laufeyson print it.
    NextThisTurn,
    /// "At the beginning of that turn's [step]" for an extra turn an effect created (CR 500.7, 603.7): Final Fortune, Last
    /// Chance, Warrior's Oath. Triggers once, at that step of that turn alone (`Turn::extra`); if that turn ends without
    /// the step (Sundial of the Infinite) or is never taken (skipped, CR 500.11), it never triggers, and it is dropped as
    /// the next turn begins.
    ExtraTurnStep { step: Step, turn: u32 },
    /// "At the beginning of that combat" (CR 500.8, 603.7): the individual phase an effect added.
    PhaseStep { step: Step, phase: u32 },

    /// At this step of the next turn to actually begin, or the named player's next turn (CR 603.7, 614.10a).
    /// Extra occurrences in the current turn do not count; a skipped target step cannot move the trigger to a later turn.
    StepOfNextTurn { step: Step, of: Option<PlayerId> },
    /// "At the beginning of the [step] on [player]'s next turn" (CR 603.7): triggers once, at that step of the first turn of
    /// `player` to begin after turn number `after` (the turn it was made in, so never that turn's, even when it is that
    /// player's). A skipped turn never begins and is not it: the ability waits for the first that isn't skipped (CR 614.10a,
    /// `Player::turn_began`). That turn is the one meant whether or not it has the step: once it has ended without it (Sundial of the
    /// Infinite, CR 725.1e), or would have begun for a player who has left (CR 800.4m), the ability is dropped. Kav
    /// Landseeker's "at the beginning of the end step on your next turn" and Meandering Towershell's "at the beginning of
    /// the declare attackers step on your next turn".
    NextTurnStep { step: Step, player: PlayerId, after: u32 },
    /// "When that mana is spent [to cast a spell ...], [effect]" (CR 603.7a, 106.3): a delayed triggered ability the
    /// mana ability that produced the mana created as it resolved, riding that mana (`ManaFrom::rider`, this number). It
    /// triggers once for each mana of it spent to cast a spell its `listens`/`matches` accept as cast (`Event::SpellCast`;
    /// Path of Ancestry's rulings: two of its mana spent are two triggers, on one spell or two), and is gone once none of
    /// that mana is left in a pool. Path of Ancestry, Pyromancer's Goggles, Primal Wellspring and Second City print it.
    ThatMana(u32),
    /// The next time any captured object leaves the battlefield, trigger once with no event payload (CR 603.7b-e,
    /// 603.10a). The members are exact object identities, captured with `delayed_trigger_about`; all matching
    /// departures have the same outcome. Stangg uses this for its created Twins; Mechtitan Core (not yet implemented)
    /// prints the same "when that token leaves the battlefield".
    AnyOfObjectsLeaves,
}

impl DelayedWhen {
    /// Whether it triggers on events, as many times as they happen, rather than once at a step.
    pub fn is_event(self) -> bool {
        matches!(
            self,
            DelayedWhen::ThisTurn
                | DelayedWhen::ThisCombat
                | DelayedWhen::WatchingThisTurn
                | DelayedWhen::UntilEvent
                | DelayedWhen::UntilNextTurnOf(_)
                | DelayedWhen::WatchingUntilNextTurnOf(_)
                | DelayedWhen::ThroughNextTurnOf { .. }
                | DelayedWhen::NextThisTurn
                | DelayedWhen::WhenEvent
                | DelayedWhen::ThatMana(_)
                | DelayedWhen::AnyOfObjectsLeaves
        )
    }

    /// Whether it triggers on every event of the object it watches for as long as it lasts (CR 603.7b-c): "whenever [that
    /// object] [event] this turn" or "until your next turn" (`WatchingThisTurn`, `WatchingUntilNextTurnOf`). Its `matches`
    /// is asked of that object and its conditions of its source, and its trigger is about that object unless its event says
    /// otherwise.
    pub fn watching(self) -> bool {
        matches!(self, DelayedWhen::WatchingThisTurn | DelayedWhen::WatchingUntilNextTurnOf(_))
    }

    /// The player whose next turn beginning ends it, for one that lasts "until your next turn" (CR 611.2a, 603.7b).
    pub fn until_next_turn_of(self) -> Option<PlayerId> {
        match self {
            DelayedWhen::UntilNextTurnOf(p) | DelayedWhen::WatchingUntilNextTurnOf(p) => Some(p),
            _ => None,
        }
    }

    /// Whether the first event it triggers on uses it up (CR 603.7b): "until", "when you next" and "when [event]".
    pub fn once(self) -> bool {
        matches!(self, DelayedWhen::UntilEvent | DelayedWhen::NextThisTurn | DelayedWhen::WhenEvent | DelayedWhen::AnyOfObjectsLeaves)
    }
}

impl Delayed {
    /// The object whose events its ability's `matches` is asked about: the object a "when [event]" or "whenever [it] … this
    /// turn" or "until your next turn" ability watches, its `subject` (`DelayedWhen::WhenEvent`, `DelayedWhen::watching`);
    /// for any other, its source.
    pub fn watched(&self) -> ObjectId {
        match self.subject {
            Target::Object(id) if self.when == DelayedWhen::WhenEvent || self.when.watching() => id,
            _ => self.source,
        }
    }
}

/// The most abilities an object has at once, printed and granted (`Chars::abilities`, `LastKnown::abilities`): enough for a
/// Locus of Enlightenment or an Agatha's Soul Cauldron's creature to have every activated ability of the cards it takes them
/// from (CR 702.167c), and the width of `Obj::activated_mask`.
pub const MAX_ABILITIES: usize = 32;

/// An object's information as it last existed (CR 608.2h, 603.10, 400.7), including characteristics and combat relationships,
/// kept when it ceases to be that object, or
/// as a spell became cast (`StackItem::cast_known`, CR 601.2i): what the layers compute, which its row cannot give
/// afterwards. The controller is captured too: a same-identity phased-out object's live control may later change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LastKnown {
    pub id: ObjectId,
    /// Commander identities represented by the source when it dealt damage, captured for Commander damage history.
    pub commander_ids: [ObjectId; 8],
    pub card: CardId,
    pub controller: PlayerId,
    /// Its name as it last had it (CR 201.2): a copy's, a face-down permanent's none, or one an effect set (CR 612.8).
    pub name: &'static str,
    /// An effect set its name (`Chars::name_set`).
    pub name_set: bool,
    pub supertypes: Supertypes,
    /// It had no mana cost (`Chars::no_cost`).
    pub no_cost: bool,
    pub types: TypeSet,
    pub subtypes: SubtypeSet,
    pub colors: ColorSet,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// Its base power as it last had it (`Chars::base_power`).
    pub base_power: Option<i32>,
    pub keywords: Keywords,
    /// Its total toxic value as it last had it (CR 702.164b).
    pub toxic: u16,
    pub protection: ColorSet,
    pub protection_colorless: bool,
    pub protection_players: u8,
    pub protection_types: TypeSet,
    /// Its protection from creature types as it last had it (`Chars::protection_subtypes`).
    pub protection_subtypes: SubtypeSet,
    /// Its protection from a mana value at least this, as it last had it (`Chars::protection_mana_value`).
    pub protection_mana_value: Option<u32>,
    pub spell: bool,
    pub protection_colored_spells: bool,
    pub protection_everything: bool,
    pub hexproof_from: HexproofFrom,
    pub must_attack: u32,
    /// It was an attacking creature (CR 506.3) as it last was on the battlefield: combat forgets a permanent that leaves it, so
    /// "whenever an attacking creature you control dies" asks this (CR 603.10a).
    pub attacking: bool,
    /// What it was attacking as it last was on the battlefield (CR 506.4c, 608.2h): the player, planeswalker or battle -
    /// `Target::None` if it was not attacking, or was attacking nothing because what it attacked had been removed from
    /// combat. "The player or planeswalker it was attacking before it left" (Mangara, the Diplomat's ruling) asks this
    /// (`Query::attacked_as_it_left`). Like the other combat relationships here, a record of the past.
    pub attacked: Target,
    /// Whether an Aura enchanted this object as it left or phased out (CR 303.4b, 608.2h).
    pub enchanted: bool,
    /// Whether it was suspected (CR 701.60b) as it left the battlefield (CR 608.2h): the designation ends with the object, so
    /// "if the sacrificed creature was suspected" asks this.
    pub suspected: bool,
    /// Exact incarnations this object was blocking, and creatures blocking it, at this snapshot (CR 608.2h, 113.7a).
    /// Runs of the existing immutable `GameState::members` arena; no fixed blocker limit or per-card remembered state.
    /// Source queries use these only after leaving its expected battlefield zone; current relationships stay separate.
    pub blocked_creatures: Span,
    pub blocking_creatures: Span,
    /// Exact incarnations of the other creatures in the attacking band it was in at this snapshot (CR 702.22c, 608.2h): "all
    /// creatures banded with it" asked of a source that has left (Icatian Skirmishers). A run of the same arena; empty when
    /// it was in no band.
    pub banded_creatures: Span,
    /// Its mana value as it last had it (CR 202.3; on the stack, X counted, CR 202.3e): a cast's is its mana value as it
    /// became cast (`history::Cast::value`).
    pub mana_value: u32,
    /// Its abilities as it last had them, those granted by effects included: a leaves-the-battlefield ability it was given still
    /// triggers (CR 603.10a).
    pub abilities: [Option<AbilityRef>; MAX_ABILITIES],
    /// The words of its text as it last had them (CR 612): an ability of it that resolves after it has gone reads them.
    pub words: Words,
}

/// A player (CR 102).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Player {
    pub life: i32,
    /// The life total the player began the game with (CR 103.4): "half your starting life total".
    pub starting_life: i32,
    /// How many cards the player draws for their opening hand and for each mulligan (CR 103.5): normally seven; a variant
    /// may set it otherwise (CR 103.5a, 902.5), up to `Player::MOST_STARTING_HAND_SIZE`.
    pub starting_hand_size: u8,
    /// The player's maximum hand size before any effect sets it (CR 402.2): normally seven; a variant may set it otherwise
    /// (CR 902.5b). What an effect says replaces it (`permissions::maximum_hand_size`).
    pub maximum_hand_size: u32,
    pub pool: ManaPool,
    /// How much of each kind in the pool lasts past the end of the step (`ManaLasts`; CR 106.4, 500.5a): firebending's mana
    /// until end of combat, Raphael, Ninja Destroyer's until end of turn. Spent last, since the ordinary mana of a kind is
    /// spent first, which is never worse for the player; a count above what the pool holds is stale, and `lasting_mana`
    /// clamps it.
    pub lasting: ManaPool,
    /// Lands played this turn (CR 305.2): the rules' own count, which "may play an additional land" is checked against at
    /// every priority and the loop watch fingerprints with the player, so it is kept here rather than asked of the history.
    pub lands_played: u32,
    /// Drew from an empty library since the last state-based action check (CR 704.5b).
    pub drew_from_empty: bool,
    /// The card currently continuously revealed on top of this library (CR 401.5).
    /// Current visibility, not a record of earlier reveals. Used to renew identity
    /// when that reveal ends without a zone change (CR 401.6).
    pub revealed_library_top: Option<ObjectId>,
    pub lost: bool,
    pub mulligans: u8,
    pub kept: bool,
    /// The number of the turn this player's most recent turn was.
    pub turn_began: u32,
    /// Poison counters (CR 122.1f): ten lose the game (CR 704.5c). Private, as an object's counters are (`Obj::counters`):
    /// read through `poison`, put on only by the put path. Each of a player's counts is 32-bit: a token army entering under
    /// Guide of Souls banks hundreds of energy at once.
    poison: u32,
    /// Energy counters (CR 107.14, 122.1): a player's own store, gained and paid (`pay_energy`).
    energy: u32,
    /// Experience counters (CR 122.1): a player's own store, only ever gained.
    experience: u32,
    /// Rad counters (CR 122.1i, 729.1): gained, and removed by the rules' own triggered ability at the beginning of the
    /// player's precombat main phase or by an effect (`take_off`).
    rad: u32,
    /// The city's blessing (CR 702.131): had for the rest of the game once gained.
    pub citys_blessing: bool,
    /// An enduring story (CR 702.195b): had for the rest of the game once gained.
    pub enduring_story: bool,
    /// The monarch (CR 726): at most one player is, once a game has had one.
    pub monarch: bool,
    /// The player with the initiative (CR 727): at most one.
    pub initiative: bool,
    /// The room this player's venture marker is on (CR 309.4, 701.49), of the dungeon card they own in the command zone, which is
    /// an object of its own there (CR 309.2b): 0 with none, else the room's index plus one.
    pub room: u8,
    /// The player's speed (CR 702.179): none until a rule or effect sets it (CR 702.179b), 1 once they control a
    /// permanent with start your engines! (CR 704.5aa), and up from there to 4. Nothing decreases it.
    pub speed: Option<u8>,
    /// The card with companion this player revealed from outside the game before the game began (CR 103.2b): their chosen
    /// companion, public while it stays there (CR 702.139a). Once it has been put into their hand - by the special action
    /// (CR 116.2g) or by anything else that brings it in - it is a new object (CR 400.7) and this names what it was, so the
    /// action, offered only while this card is still outside the game, is taken at most once.
    pub companion: Option<ObjectId>,
    /// The companion chosen as the deck was built whose condition the starting deck fulfils, dealt into the sideboard and
    /// revealed once the starting player is known (CR 103.2b), when it becomes `companion`. None from then on.
    pub companion_to_reveal: Option<ObjectId>,
    /// The seat playing for this player has said it has no auto-mana (owner ruling 2026-12-06, #3838): a window for mana
    /// abilities whose cost the pool already covers is asked of it, while it could act in it, until it closes it (CR
    /// 601.2g). False - auto-mana, the pool paying such a cost at once and nothing asked - for every seat that never says,
    /// the bots', the search's and a scenario's. Set as the deal says (`Setup::manual_mana`) and changed only by an action
    /// the seat takes with priority that says so (`Action::manual_mana`): written in that action's run, so the game-log
    /// tree, a take-back and a replay of the run carry it as they carry the action.
    pub manual_mana: bool,
}

/// Mana in a player's pool with a restriction on what it may be spent on (CR 106.6): one entry per player and
/// restriction, kept in `GameState::restricted_mana` apart from the player, so that a player stays plain data. How long each
/// of it lasts (`ManaLasts`) is its entries' in `GameState::mana_from` (`GameState::mana_lasting_past`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RestrictedMana {
    pub player: PlayerId,
    pub restriction: ManaRestriction,
    pub pool: ManaPool,
}

/// Where some of the mana in a player's pool came from (CR 106.3): the source that produced it, of one restriction or
/// none (CR 106.6) and lasting past its step or not (`ManaLasts`, CR 106.4). The breakdown of the pools by source, kept in
/// `GameState::mana_from` beside the pools themselves (`Player::pool`, `GameState::restricted_mana`), which the entries of a
/// player add up to: written only by the state's mana methods, which write both. An entry whose mana is all spent is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ManaFrom {
    pub player: PlayerId,
    pub restriction: Option<ManaRestriction>,
    /// The object that produced it (CR 106.3), `ObjectId::NONE` for a player's own mana ability (CR 605.1a).
    pub source: ObjectId,
    /// What that source was as it produced this mana (CR 106.3), of the kinds the cards ask about - snow (CR 107.4h), a
    /// creature, a Treasure, a Cave - and not what it is now: mana one source made as two kinds of thing is two entries.
    pub kinds: SourceKinds,
    /// How long the mana lasts (CR 106.4, 500.5a).
    pub lasts: ManaLasts,
    /// The delayed triggered ability "when that mana is spent" the ability that produced it created (CR 603.7a, 106.3:
    /// Path of Ancestry, Pyromancer's Goggles), its `DelayedWhen::ThatMana` number; 0 for none. Mana of one rider is kept
    /// apart from all other mana, the same source's included.
    pub rider: u32,
    pub pool: ManaPool,
}

impl ManaFrom {
    /// Whether a snow source produced it (CR 107.4h).
    pub fn snow(&self) -> bool {
        self.kinds.has(SourceKind::Snow)
    }
}

/// How long mana added to a pool lasts before it is lost (CR 106.4): as the step it was added in ends (CR 500.4), as the combat
/// phase ends ("until end of combat", CR 500.5a: firebending), or as the turn ends ("until end of turn, you don't lose this
/// mana as steps and phases end": Raphael, Ninja Destroyer). Restricted mana (CR 106.6) lasts as long as it says too, its
/// restriction kept on every step it stays for (Klauth, Unrivaled Ancient). Ordered by how long, so that mana lasts through
/// an ending that is shorter than it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum ManaLasts {
    #[default]
    Step,
    Combat,
    Turn,
}

/// Mana told apart for its payer (CR 106.3, 601.2h): what its source was as it produced it where a rule asks, the source
/// itself where a rule asks whose mana it is, and the "when that mana is spent" delayed ability that rides it
/// (`ManaFrom::rider`, CR 603.7a), 0 for none. Mana alike in all of that is one part, whichever sources it came from.
/// Each rider is told apart from all other mana, its own source's other riders included: each is a delayed ability of its
/// own, created with its own words and at its own moment (CR 603.7, 612: Pyromancer's Goggles' "red" rewritten between two
/// activations), so mana of two riders is never interchangeable, and which of them pays is the payer's choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ManaPart {
    /// The source, where some rule asks whose mana it is ("mana produced by [this]") or a rider does; none where it may be
    /// any source's.
    pub source: Option<ObjectId>,
    pub rider: u32,
    /// What the source was as it produced the mana (`ManaFrom::kinds`), of the kinds in `asked`.
    pub kinds: SourceKinds,
    /// The kinds some rule asks the mana about: a source's mana made as two kinds of thing that nobody asks about is one
    /// part. All of them for the very mana of one entry.
    pub asked: SourceKinds,
}

impl ManaPart {
    /// The part mana of this source, rider and kinds is of, where rules ask about the kinds `asked`, and about the source
    /// itself if `whose`.
    pub fn of(source: ObjectId, kinds: SourceKinds, rider: u32, asked: SourceKinds, whose: bool) -> ManaPart {
        ManaPart { source: (whose || rider != 0).then_some(source), rider, kinds: kinds.among(asked), asked }
    }

    /// Whether mana of this source, rider and kinds is of this part.
    pub fn takes(&self, source: ObjectId, kinds: SourceKinds, rider: u32) -> bool {
        self.source.is_none_or(|s| s == source) && self.rider == rider && self.kinds == kinds.among(self.asked)
    }

    pub fn holds(&self, entry: &ManaFrom) -> bool {
        self.takes(entry.source, entry.kinds, entry.rider)
    }
}

/// Some mana spent out of a pool (`GameState::spend_mana`): how much of one type, the source that produced it and what that
/// was then (CR 106.3), and the delayed ability that rode it (`ManaFrom::rider`); its restriction (CR 106.6) and how long it
/// would have lasted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManaTaken {
    pub source: ObjectId,
    pub mana: Mana,
    pub n: u32,
    pub kinds: SourceKinds,
    pub rider: u32,
    pub restriction: Option<ManaRestriction>,
    pub lasts: ManaLasts,
}

/// Which mana of a kind a spending takes, by its source (CR 106.3) and the delayed ability that rides it.
#[derive(Clone, Copy, Debug)]
pub enum ManaPick<'a> {
    /// Any: the mana that does not last first (`Player::spend_mana`'s order), then in the order it came.
    Any,
    /// Mana of this part.
    From(ManaPart),
    /// Mana of none of these parts.
    Except(&'a [ManaPart]),
    /// Snow mana, or mana that isn't (CR 107.4h), optionally of one part or of none of the parts told apart by a rule.
    Quality { snow: bool, from: Option<ManaPart>, except: &'a [ManaPart] },
}

impl ManaPick<'_> {
    pub fn takes(&self, entry: &ManaFrom) -> bool {
        match self {
            ManaPick::Any => true,
            ManaPick::From(p) => p.holds(entry),
            ManaPick::Except(not) => !not.iter().any(|p| p.holds(entry)),
            ManaPick::Quality { snow, from, except } => *snow == entry.snow() && from.map_or(!except.iter().any(|p| p.holds(entry)), |p| p.holds(entry)),
        }
    }
}

/// A limit on what some mana may be spent on (CR 106.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ManaRestriction {
    /// "This mana can't be spent to cast nonartifact spells": it pays artifact spells and everything that is not a
    /// spell.
    NotNonartifactSpells,
    /// "If that mana is spent on a creature spell, it gains haste until end of turn" (CR 106.6; Arena of Glory): it may
    /// be spent on anything, and does that to a creature spell it pays for.
    GainsHaste,
    /// "If that mana is spent on a [subtype] creature spell, it gains haste until end of turn" (CR 106.6; Carnelian Orb of
    /// Dragonkind's Dragon): an effect of the mana itself, no triggered ability (CR 603.1), so nothing goes on the stack. It
    /// may be spent on anything, as `GainsHaste`'s may, and gives haste only to a creature spell with one of these subtypes as
    /// it is on the stack while the mana is spent (CR 601.2h), the subtypes read through the source's words as the mana is
    /// added (CR 612.2, `restriction_from`) and kept with the mana.
    SubtypeGainsHaste(SubtypeSet),
    /// "Spend this mana only to cast a legendary spell, and that spell can't be countered" (CR 106.6, 701.6; Delighted
    /// Halfling): a limit and an effect, each independent of the other, carried by the mana itself.
    LegendaryUncounterable,
    /// "Spend this mana only to cast a legendary spell" (CR 106.6, 205.4a; Plaza of Heroes): only on casting a spell that is
    /// legendary as it is on the stack, never on an ability, nor on a cost paid for a spell that is not casting it ("unless its
    /// controller pays", CR 118.12). It does nothing to the spell it pays for.
    LegendarySpells,
    /// "Spend this mana only to cast your commander" (CR 106.6, 903.3d): only on casting a spell that is the payer's own
    /// commander - the card was designated a commander and the payer owns it (CR 903.3, 109.2) - never on an ability, nor on
    /// a cost paid for a spell that is not casting it. Queen's Diamond prints it.
    YourCommander,
    /// "Spend this mana only to cast [type] spells" (CR 106.6): only on casting a spell (CR 601.2g) that has one of these
    /// card types - not on an ability, nor on any other spell, nor on a cost paid for a spell that is not casting it
    /// ("unless its controller pays", CR 118.12). A spell with flashback or kicker is still the spell it is.
    /// Artifact spells: Mishra's Workshop, Steelswarm Operator. Instant or sorcery spells: Great Hall of the Biblioplex,
    /// Tablet of Discovery (and the same limit on Abstract Paintmage and Cormela, Glamour Thief). Planeswalker spells:
    /// Gideon's Memorial. Creature spells: Rockface Village ("a creature spell"), Guildmages' Forum's kind.
    /// With no types, "Spend this mana only to cast spells" (`SPELLS`): casting any spell, whatever its types, and only
    /// that - Klauth, Unrivaled Ancient, Leyline Immersion, Piracy.
    Spells(TypeSet),
    /// "Spend this mana only to activate abilities [of [type] sources | of [type]s]" (CR 106.6, 602.2b): only on the cost
    /// of activating an activated ability - a mana ability's included (CR 605.3a) - whose source has one of these card
    /// types as the ability is activated; with no types, of any source. `AbilitiesOf` says where that source may be: in
    /// any zone for "sources" (a land card's channel or cycling in the hand, CR 109.2c), only on the battlefield for
    /// "[type]s" (CR 109.2). Never on a spell, a special action (CR 116.2: turning a face-down permanent face up,
    /// unlocking a door), a triggered ability's cost or "unless ... pays" (CR 118.12).
    /// Any source: Omen Hawker, Pit Automaton, The Enigma Jewel. Land sources: Sunken Citadel, Eumidian Lifeseed.
    /// Artifact sources: Steelswarm Operator; artifacts: Soldevi Machinist. Creature sources: Shang-Chi, Master of Kung Fu.
    Abilities(TypeSet, AbilitiesOf),
    /// "Spend this mana only to cast [type] spells or activate abilities of [type]s | of [type] sources" (CR 106.6, 601.2g,
    /// 602.2b): casting a spell with one of these card types as it is on the stack, or activating an ability (a mana
    /// ability's included, CR 605.3a) of a source with one of them as it is activated - on the battlefield for "[type]s"
    /// (CR 109.2: not a creature card's cycling in the hand, Castle Garenbrig's ruling), in any zone for "[type] sources"
    /// (CR 109.2c). Never a special action, a triggered ability's cost or "unless ... pays" (CR 118.12).
    /// Creature spells or abilities of creatures: Castle Garenbrig, Lukka, Bound to Ruin; of creature sources: Gwenna, Eyes
    /// of Gaea. Artifact spells or abilities of artifacts: Dalakos, Crafter of Wonders, Grand Architect, Hargilde, Kindly
    /// Runechanter, Power Depot, Renowned Weaponsmith, Slobad, Iron Goblin, Vedalken Engineer.
    SpellsOrAbilities(TypeSet, AbilitiesOf),
    /// "Spend this mana only to cast [a] [subtype] [or [subtype]] [creature] spell[s][, and that spell can't be
    /// countered]" (CR 106.6, 205.3): only on casting a spell that has one of these subtypes as it is on the stack (its
    /// characteristics there, CR 601.2g: a changeling creature spell is every creature type, CR 702.73a; a type an effect
    /// gave it or took away counts); where it says so, also on activating an ability of a source with one of them. See
    /// `SubtypeSpells`.
    Subtypes(SubtypeSpells),
    /// "Spend this mana only to unlock doors" (CR 106.6, 709.5e): only on the special action of unlocking a door (CR 116.2),
    /// whatever the Room - never on a spell, an ability, nor any other special action. On its own it is a part of a union
    /// (`ANY_OF`): Creeping Peeper's.
    UnlockDoors,
    /// "Spend this mana only to cast face-down spells" (CR 106.6, 708.4): only on casting a spell that is face down as it is cast
    /// (a morph or disguise card cast face down, CR 702.37c, 702.168b) - not on turning one face up, which is not casting it
    /// (CR 116.2b), nor on any other spell. On its own it is a part of a union (`ANY_OF`): Tin Street Gossip's.
    FaceDownSpells,
    /// "Spend this mana only to cast colorless spells" (CR 106.6, 105.2c, 202.2b): only on casting a spell that is colorless as
    /// it is on the stack (CR 601.2a, 601.2g) - its colors the layers' (CR 105.3, 613.1e): a devoid spell's none (CR 702.114a),
    /// a face-down spell's none (CR 708.2), an effect's color counted - never on an ability, a special action, nor a cost
    /// paid for a spell that is not casting it ("unless its controller pays", CR 118.12). "Colorless" is no color word
    /// (CR 105.4, 612.2), so no text-changing effect changes it. Shrine of the Forsaken Gods; as a part of a union, Sage of
    /// the Unknowable's "a colorless spell or ... an ability" and Cultivator Drone's.
    ColorlessSpells,
    /// "Spend this mana only to turn [permanents | creatures] face up" (CR 106.6, 116.2b, 702.37e, 702.168d, 701.40b, 701.58b): only on the
    /// special action of turning a face-down permanent face up (CR 116.2) - the mana of its morph or disguise cost or of the
    /// mana cost of a manifested or cloaked creature card (the rulings of Creeping Peeper and Overgrown Zealot) - never on a
    /// spell, an ability, nor any other special action, and not on "unless ... pays" (CR 118.12). With `creature`, only a
    /// permanent that is a creature as it is turned up (Tin Street Gossip: "turn creatures face up"); without, any.
    /// Permanents: Overgrown Zealot.
    TurnFaceUp { creature: bool },
    /// "Spend this mana only to cast [a] non[type] spell[s]" (CR 106.6, 205.2a): only on casting a spell (CR 601.2g) that
    /// has none of these card types as it is on the stack - an artifact creature spell is a creature spell, so no
    /// noncreature spell. Never on an ability. Noncreature: Chandra, Chill of Compliance, Narset of the Ancient Way, The
    /// Emperor of Palamecia, Immortus, Master of Eternity, Nardole, Resourceful Cyborg.
    NonSpells(TypeSet),
    /// "Spend this mana only to cast spells with mana value N or greater [or spells with {X} in their mana costs]"
    /// (CR 106.6, 202.3): only on casting a spell whose mana value on the stack is at least N - with each {X} the number
    /// chosen for it (CR 202.3e, 107.3), a face-down spell's 0 (CR 708.4), the cast half's alone (CR 709.3b) - or, where it
    /// says so, whose mana cost has {X} in it. See `ManaValueSpells`.
    ManaValue(ManaValueSpells),
    /// "Spend this mana only to cast spells from [a zone]" (CR 106.6, 601.2a): only on casting a spell that was cast from
    /// a zone of this kind - the zone the card (or a card's copy, CR 707.12, 723.3) was in as it was put on the stack.
    /// Never on an ability, nor on a spell cast from anywhere else. From exile: Interdimensional Web Watch (any spell
    /// cast from exile, its ruling: not only the cards its own ability exiled).
    SpellsFrom(ZoneKind),
    /// "This mana can't be spent to cast spells from your [zone]" (CR 106.6, 601.2a): everything but casting a spell from
    /// a zone of this kind - an ability, or a spell cast from anywhere else. Only the kind of zone is read: "your hand" is
    /// the hand, as no card in the engine lets a player cast from another player's hand (Sen Triplets would, and would need
    /// the hand's owner compared with the payer). From your hand: Heartwood Crafter (its prepare spell's copy is cast from
    /// exile, CR 723.3).
    NotSpellsFrom(ZoneKind),
    /// "Spend this mana only to [do this] or [do that]" (CR 106.6): mana that may be spent on whatever any one of these
    /// restrictions allows - a union of restrictions that each stand on their own. Each is one of `NAMED` without an effect
    /// of its own, and the union is one of `ANY_OF` (`is_known`), the wire naming it by its parts. Artifact spells or any
    /// ability: Purple Dragon Punks. This is for restrictions of different kinds; "any of these subtypes" (Dragon spells or
    /// Omen spells) is the set of subtypes `SubtypeSpells` holds, not a union.
    AnyOf(&'static [ManaRestriction]),
    /// "Spend this mana only to cast [that card]" (CR 106.6, 601.2a, 400.7): only on casting this card - the object it is
    /// where it is cast from, which becomes the spell (`ManaPayment::Spell::card`) - never on an ability, nor on any other
    /// spell, nor on a cost paid for it that is not casting it ("unless its controller pays", CR 118.12). Once the card has
    /// moved it is a new object (CR 400.7) the mana may not be spent on; `ObjectId::NONE`, a card that never was, takes none.
    /// Ice Cauldron's "the last card exiled with this artifact" (CR 607.2a).
    Card(ObjectId),
    /// Mana spent only on cumulative upkeep costs (CR 106.6, 702.24a): Adarkar Unicorn and Snowfall.
    CumulativeUpkeep,
    /// "Spend this mana only on costs that contain {X}" (CR 106.6, 107.3): on any cost the payer spends mana on whose
    /// symbols include an {X} (`ManaPayment::contains_x`) - a spell's total cost, its mana cost or the alternative cost it is
    /// cast for with any additional cost paid, an activation cost, a special action's cost (suspend, morph), a cost paid
    /// as a spell or ability resolves (Condescend's), a cost to attack - on any part of it, not only its {X}, and with X 0
    /// as well (the rulings of Rosheen Meanderer, Nexos and Elementalist's Palette). Rosheen Meanderer.
    XCosts,
}

/// Where the source of an ability that restricted mana may pay for must be (CR 106.6, 109.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AbilitiesOf {
    /// "Abilities of [type] sources", or "abilities" alone: a source in any zone (CR 109.2c) - a permanent, or a card in a
    /// hand, a graveyard or exile whose ability functions there.
    Sources,
    /// "Abilities of [type]s": a permanent of that type on the battlefield (CR 109.2) - never a card in another zone.
    Permanents,
}

impl AbilitiesOf {
    /// Whether an ability whose source is or is not on the battlefield is one this reads.
    pub const fn admits(self, on_battlefield: bool) -> bool {
        match self {
            AbilitiesOf::Sources => true,
            AbilitiesOf::Permanents => on_battlefield,
        }
    }
}

/// "Spend this mana only to cast spells with mana value N or greater [or spells with {X} in their mana costs]"
/// (CR 106.6, 202.3, 107.3). Mana value 4 or greater: Ashling, Rimebound. Mana value 5 or greater or {X}: Troyan, Gutsy
/// Explorer. Creature spells with mana value 4 or greater or with {X} in their mana costs: Helga, Skittish Seer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ManaValueSpells {
    /// The least mana value the spell may have.
    pub at_least: u8,
    /// "... or spells with {X} in their mana costs": a spell whose mana cost has an {X}, whatever its mana value.
    pub or_x: bool,
    /// "... creature spells ...": only a creature spell (CR 302), as it is on the stack (CR 601.2g) - both the mana value and the
    /// {X} are for creature spells alone (Helga, Skittish Seer).
    pub creature: bool,
}

impl ManaValueSpells {
    /// Whether a spell of these card types and this mana value, with or without {X} in its mana cost, may be paid for with the
    /// mana.
    fn admits(self, types: TypeSet, mana_value: u32, x: bool) -> bool {
        (!self.creature || types.has(CardType::Creature)) && (mana_value >= self.at_least as u32 || (self.or_x && x))
    }
}

/// "Spend this mana only to cast [a] [subtype] [or [subtype]] [creature] spell[s]" (CR 106.6, 205.3).
/// Dragon spells: Desolation of Smaug, Sarkhan, Fireblood. A Dragon spell or an Omen spell: Maelstrom of the Spirit
/// Dragon. A creature spell of the chosen type: Unclaimed Territory, Pillar of Origins, and Cavern of Souls, whose spell
/// can't be countered. Elemental spells or abilities of Elemental sources: Flamebraider. A spell or an ability of a source of
/// the chosen type: Eclipsed Realms; a creature spell or an ability of a creature source of the chosen type: Secluded
/// Courtyard. Elemental spells or abilities of Elementals (permanents): Smokebraider; of Myr: Myr Reservoir; of Dragons:
/// Orb of Dragonkind, Crucible of the Spirit Dragon. Colorless Eldrazi spells or abilities of colorless Eldrazi
/// (permanents): Eldrazi Temple.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SubtypeSpells {
    /// The subtypes, any one of which the spell must have. Read through the words of the text that names them (CR 612)
    /// as the mana is added.
    pub subtypes: SubtypeSet,
    /// "Of the chosen type" (CR 205.3m, 607.2a): as the mana is added, `subtypes` becomes the type chosen for the source
    /// as it entered, or nothing at all if none was, which then no spell has.
    pub chosen: bool,
    /// Only a creature spell (CR 302): "a creature spell of the chosen type", "Dragon creature spells"; with `abilities`, only
    /// an ability of a creature source too ("a creature source of the chosen type").
    pub creature: bool,
    /// Only a colorless spell (CR 105.2c, 202.2b): "colorless Eldrazi spells" - colorless as it is on the stack (CR 601.2g),
    /// so a devoid spell is (CR 702.114a) and a changeling or an Eldrazi an effect made colored is not; with `abilities`,
    /// only an ability of a source colorless as the ability is activated ("abilities of colorless Eldrazi").
    pub colorless: bool,
    /// "... and that spell can't be countered" (CR 106.6, 701.6): the effect the mana has on the spell it pays for.
    pub uncounterable: bool,
    /// "... or activate abilities of [subtype] sources | of [subtype]s" (CR 106.6, 602.2b): it pays too for activating an
    /// ability whose source has one of the subtypes as the ability is activated - of a source in any zone, a permanent or a
    /// card in a hand or graveyard (`AbilitiesOf::Sources`: the rulings of Flamebraider and Eclipsed Realms), or only of a
    /// permanent (`AbilitiesOf::Permanents`, CR 109.2: the rulings of Smokebraider and Myr Reservoir) - never a special
    /// action or a triggered ability's cost. None: spells only.
    pub abilities: Option<AbilitiesOf>,
    /// "... or activate equip abilities" (CR 106.6, 602.2b, 702.6a): it pays too for activating an equip ability, whatever
    /// the subtypes of its source - not another ability of an Equipment (a reconfigure cost, an ability of its own) nor a
    /// triggered ability's cost. Ronin, Shadow Stalker's Equipment spells.
    pub equip: bool,
    /// "... and unlock doors" (CR 106.6, 709.5e): it pays too for the special action of unlocking a door, whatever the
    /// subtypes of the permanent - not an ability, nor any other special action. Smoky Lounge's Room spells.
    pub unlock: bool,
}

impl SubtypeSpells {
    /// "Spend this mana only to cast a creature spell of the chosen type."
    pub const CHOSEN_TYPE_CREATURE: SubtypeSpells =
        SubtypeSpells { subtypes: SubtypeSet::NONE, chosen: true, creature: true, colorless: false, uncounterable: false, abilities: None, equip: false, unlock: false };

    /// "Spend this mana only to cast a spell of the chosen type or activate an ability of a source of the chosen type"
    /// (Eclipsed Realms).
    pub const CHOSEN_TYPE_SPELLS_OR_ABILITIES: SubtypeSpells =
        SubtypeSpells { subtypes: SubtypeSet::NONE, chosen: true, creature: false, colorless: false, uncounterable: false, abilities: Some(AbilitiesOf::Sources), equip: false, unlock: false };

    /// "Spend this mana only to cast a creature spell of the chosen type or activate an ability of a creature source of the
    /// chosen type" (Secluded Courtyard): `creature` limits the ability's source as it does the spell.
    pub const CHOSEN_TYPE_CREATURE_SPELLS_OR_ABILITIES: SubtypeSpells =
        SubtypeSpells { subtypes: SubtypeSet::NONE, chosen: true, creature: true, colorless: false, uncounterable: false, abilities: Some(AbilitiesOf::Sources), equip: false, unlock: false };

    /// "Spend this mana only to cast [subtype] spells."
    pub const fn of(subtype: Subtype) -> SubtypeSpells {
        SubtypeSpells { subtypes: SubtypeSet::of(&[subtype]), chosen: false, creature: false, colorless: false, uncounterable: false, abilities: None, equip: false, unlock: false }
    }

    /// "Spend this mana only to cast a [subtype] spell or a [subtype] spell [or ...]": any number of subtypes, any one of
    /// which the spell must have. This is the one way to say "any of these subtypes"; `ManaRestriction::AnyOf` is for a union
    /// of restrictions of different kinds.
    pub const fn of_any(subtypes: &[Subtype]) -> SubtypeSpells {
        SubtypeSpells { subtypes: SubtypeSet::of(subtypes), chosen: false, creature: false, colorless: false, uncounterable: false, abilities: None, equip: false, unlock: false }
    }

    /// "... and that spell can't be countered."
    pub const fn uncounterable(self) -> SubtypeSpells {
        SubtypeSpells { uncounterable: true, ..self }
    }

    /// "... or activate abilities of [subtype] sources": Flamebraider's Elementals.
    pub const fn or_abilities(self) -> SubtypeSpells {
        SubtypeSpells { abilities: Some(AbilitiesOf::Sources), ..self }
    }

    /// "... or activate equip abilities" (CR 702.6a): Ronin, Shadow Stalker's Equipment spells.
    pub const fn or_equip_abilities(self) -> SubtypeSpells {
        SubtypeSpells { equip: true, ..self }
    }

    /// "... and unlock doors" (CR 709.5e): Smoky Lounge's Room spells.
    pub const fn or_unlocking_doors(self) -> SubtypeSpells {
        SubtypeSpells { unlock: true, ..self }
    }

    /// "... or activate abilities of [subtype]s", permanents only (CR 109.2): Smokebraider's Elementals, Myr Reservoir's Myr.
    pub const fn or_abilities_of_permanents(self) -> SubtypeSpells {
        SubtypeSpells { abilities: Some(AbilitiesOf::Permanents), ..self }
    }

    /// "Colorless [subtype] spells [or ... abilities of colorless [subtype]s]" (CR 105.2c): the spell, and the source of an
    /// ability it pays for, must be colorless too. Eldrazi Temple's
    /// `SubtypeSpells::of(Subtype::Eldrazi).colorless().or_abilities_of_permanents()`.
    pub const fn colorless(self) -> SubtypeSpells {
        SubtypeSpells { colorless: true, ..self }
    }

    /// Whether a spell, or the source of an ability, with these card types, subtypes and colors is one the mana is for: a
    /// creature where it says so, colorless where it says so, and with one of the subtypes.
    fn admits(self, types: TypeSet, subtypes: &SubtypeSet, colors: ColorSet) -> bool {
        (!self.creature || types.has(CardType::Creature)) && (!self.colorless || colors.is_empty()) && self.subtypes.intersects(*subtypes)
    }
}

/// What some mana is being spent on, as far as a restriction on it is concerned (CR 106.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ManaPayment {
    /// Casting a spell with these card types (CR 601.2g-h). `x_cost`: whether its total cost contains {X} (CR 601.2f, 107.3):
    /// the mana cost or the alternative cost it is cast for - the one the total includes, not the other - or an additional
    /// cost paid (a kicker with {X} kicked, a waterbend {X}), at any X, 0 included; a reduction leaves the {X} there (the
    /// rulings of Rosheen Meanderer); for the advice whether a card could be cast, the cost judged's. Its subtypes are worked out only where some mana at hand is
    /// restricted by subtype (`ManaRestriction::Subtypes`), and are empty otherwise. `colors` are its colors as it is on the
    /// stack (CR 105.2, 202.2: the layers', a devoid spell's none, an effect's color counted), which "colorless [subtype]
    /// spells" and "colorless spells" read; for the advice whether a card could be cast, as the spell it would be, worked out
    /// where some mana at hand reads them (`ManaRestriction::reads_colors`) and possibly empty otherwise - never read as
    /// colorless then. `mana_value` is its mana value on the
    /// stack (CR 202.3), and `x` whether its mana cost has {X} in it (CR 107.3); for the advice whether a card could be
    /// cast, its mana value with X at 0, which `x` says could be raised.
    /// `from` is the kind of zone it is cast from (CR 601.2a): where the card is, for the advice; where it was, once on
    /// the stack (`Obj::cast_from`).
    /// `commander`: whether the spell is the payer's own commander (CR 903.3, 903.3d) - its card was designated a commander and
    /// the payer owns it.
    /// `card`: the card cast, as the object it was before it was put on the stack (CR 601.2a, 400.7) - the card where it is,
    /// for the advice - which mana limited to one card (`ManaRestriction::Card`) asks; on the stack it is worked out only
    /// where some such mana is at hand, and is `ObjectId::NONE` otherwise.
    /// `face_down`: whether it is a face-down spell (CR 708.4), as it is cast by morph or disguise (CR 702.37c, 702.168b).
    Spell { types: TypeSet, subtypes: SubtypeSet, colors: ColorSet, legendary: bool, mana_value: u32, x: bool, from: ZoneKind, commander: bool, card: ObjectId, face_down: bool, x_cost: bool },
    /// Activating an ability whose source has these card types, subtypes and colors as it is activated (CR 602.2b, 605.3a):
    /// all always filled, from the source's characteristics. `on_battlefield`: whether the source is a permanent (CR
    /// 109.2), not a card in a hand, a graveyard or exile.
    /// `equip`: whether the ability is an equip ability (CR 702.6a). `x_cost`: whether its activation cost contains {X}
    /// (CR 602.2b, 107.3), announced or defined by its text, at any X.
    Ability { source: TypeSet, subtypes: SubtypeSet, colors: ColorSet, on_battlefield: bool, equip: bool, x_cost: bool },
    /// Activating an ability granted to a player; it has no object whose types can satisfy a source restriction.
    /// `x_cost`: whether its activation cost contains {X}.
    PlayerAbility { x_cost: bool },
    /// Unlocking a door (CR 709.5e): a special action (CR 116.2), so no activation, which only restricted mana that says
    /// "unlock doors" may pay. No door's mana cost is printed with {X}.
    UnlockDoor,
    /// Turning a face-down permanent face up (CR 116.2b, 702.37e, 702.168d, 701.40b, 701.58b), a special action: its morph, disguise or
    /// mana cost, which only restricted mana that says "turn face up" may pay. `creature`: whether the permanent is a creature
    /// as it is turned up (CR 708.2: a face-down permanent is a 2/2 creature, until an effect says it is not), which "turn
    /// creatures face up" reads. `x_cost`: whether that cost contains {X} - a disguise {X}{3}{W}, or the mana cost of a
    /// manifested card with {X}, whose X is 0 (CR 701.40b, 107.3h) and still an {X}.
    TurnFaceUp { creature: bool, x_cost: bool },
    /// Anything else: a special action, "unless ... pays", a cost a resolving effect asks for, a cost to attack or to block.
    /// `x_cost`: whether that cost contains {X} (CR 107.3) - a suspend cost's, a resolving "pay {X}" (CR 118.12), a cost to
    /// attack whose {X} its text defines (CR 508.1h, 107.3c) - at any X.
    Other { x_cost: bool },
    /// Paying the cost of cumulative upkeep (CR 702.24a). No cumulative upkeep cost is printed with {X}.
    CumulativeUpkeep,
}

impl ManaPayment {
    /// Anything else (`Other`) whose cost has no {X}: a fixed "unless ... pays {2}", a cost to attack of {2}.
    pub const OTHER: ManaPayment = ManaPayment::Other { x_cost: false };

    /// Whether the cost the mana is spent on contains {X} (CR 107.3, 106.6: Rosheen Meanderer's "costs that contain {X}").
    pub const fn contains_x(&self) -> bool {
        match *self {
            ManaPayment::Spell { x_cost, .. }
            | ManaPayment::Ability { x_cost, .. }
            | ManaPayment::PlayerAbility { x_cost }
            | ManaPayment::TurnFaceUp { x_cost, .. }
            | ManaPayment::Other { x_cost } => x_cost,
            ManaPayment::UnlockDoor | ManaPayment::CumulativeUpkeep => false,
        }
    }
}

/// What mana spent on a spell does to it (CR 106.6), as bits of `ManaRestriction::effects`: it gains haste, it can't be
/// countered.
pub const MANA_GIVES_HASTE: u8 = 1;
pub const MANA_MAKES_UNCOUNTERABLE: u8 = 2;

impl ManaRestriction {
    /// "Spend this mana only to cast spells" (CR 106.6, 601.2g-h): any part of the total cost of casting a spell - its mana
    /// cost or the alternative cost it is cast for, with every additional cost - whatever the spell is, face-down and copies
    /// cast included; never an activated ability (a mana ability's included), a special action (CR 116.2: turning a
    /// permanent face up, unlocking a door, foretelling, suspending), a triggered ability's cost, cumulative upkeep, or a cost
    /// paid as a spell or ability resolves ("unless ... pays", CR 118.12), since none of those is casting a spell. Klauth,
    /// Unrivaled Ancient, Leyline Immersion, Piracy.
    pub const SPELLS: ManaRestriction = ManaRestriction::Spells(TypeSet::NONE);
    pub const ARTIFACT_SPELLS: ManaRestriction = ManaRestriction::Spells(TypeSet::of(&[CardType::Artifact]));
    pub const INSTANT_OR_SORCERY_SPELLS: ManaRestriction =
        ManaRestriction::Spells(TypeSet::of(&[CardType::Instant, CardType::Sorcery]));
    pub const PLANESWALKER_SPELLS: ManaRestriction = ManaRestriction::Spells(TypeSet::of(&[CardType::Planeswalker]));
    pub const ABILITIES: ManaRestriction = ManaRestriction::Abilities(TypeSet::NONE, AbilitiesOf::Sources);
    pub const LAND_ABILITIES: ManaRestriction = ManaRestriction::Abilities(TypeSet::of(&[CardType::Land]), AbilitiesOf::Sources);
    pub const ARTIFACT_ABILITIES: ManaRestriction = ManaRestriction::Abilities(TypeSet::of(&[CardType::Artifact]), AbilitiesOf::Sources);
    /// "Spend this mana only to activate abilities of artifacts" (Soldevi Machinist): artifact permanents only (CR 109.2).
    pub const ABILITIES_OF_ARTIFACTS: ManaRestriction =
        ManaRestriction::Abilities(TypeSet::of(&[CardType::Artifact]), AbilitiesOf::Permanents);
    pub const NONCREATURE_SPELLS: ManaRestriction = ManaRestriction::NonSpells(TypeSet::of(&[CardType::Creature]));
    pub const CREATURE_SPELLS: ManaRestriction = ManaRestriction::Spells(TypeSet::of(&[CardType::Creature]));
    pub const ENCHANTMENT_SPELLS: ManaRestriction = ManaRestriction::Spells(TypeSet::of(&[CardType::Enchantment]));
    pub const UNLOCK_DOORS: ManaRestriction = ManaRestriction::UnlockDoors;
    pub const FACE_DOWN_SPELLS: ManaRestriction = ManaRestriction::FaceDownSpells;
    pub const COLORLESS_SPELLS: ManaRestriction = ManaRestriction::ColorlessSpells;
    pub const TURN_FACE_UP: ManaRestriction = ManaRestriction::TurnFaceUp { creature: false };
    pub const TURN_CREATURES_FACE_UP: ManaRestriction = ManaRestriction::TurnFaceUp { creature: true };
    pub const CREATURE_ABILITIES: ManaRestriction = ManaRestriction::Abilities(TypeSet::of(&[CardType::Creature]), AbilitiesOf::Sources);
    /// "Spend this mana only to cast creature spells or activate abilities of creatures" (Castle Garenbrig, Lukka, Bound to
    /// Ruin): creature permanents' abilities only (CR 109.2).
    pub const CREATURE_SPELLS_OR_ABILITIES_OF_CREATURES: ManaRestriction =
        ManaRestriction::SpellsOrAbilities(TypeSet::of(&[CardType::Creature]), AbilitiesOf::Permanents);
    /// "Spend this mana only to cast creature spells or activate abilities of creature sources" (Gwenna, Eyes of Gaea).
    pub const CREATURE_SPELLS_OR_ABILITIES: ManaRestriction =
        ManaRestriction::SpellsOrAbilities(TypeSet::of(&[CardType::Creature]), AbilitiesOf::Sources);
    /// "Spend this mana only to cast artifact spells or activate abilities of artifacts" (Dalakos, Crafter of Wonders, Grand
    /// Architect, Power Depot, Vedalken Engineer, ...): artifact permanents' abilities only (CR 109.2).
    pub const ARTIFACT_SPELLS_OR_ABILITIES_OF_ARTIFACTS: ManaRestriction =
        ManaRestriction::SpellsOrAbilities(TypeSet::of(&[CardType::Artifact]), AbilitiesOf::Permanents);
    /// "Spend this mana only to cast an artifact spell or activate an ability of an artifact source" (Isolinear Processor).
    pub const ARTIFACT_SPELLS_OR_ABILITIES: ManaRestriction =
        ManaRestriction::SpellsOrAbilities(TypeSet::of(&[CardType::Artifact]), AbilitiesOf::Sources);
    pub const SPELLS_FROM_EXILE: ManaRestriction = ManaRestriction::SpellsFrom(ZoneKind::Exile);
    pub const NOT_SPELLS_FROM_HAND: ManaRestriction = ManaRestriction::NotSpellsFrom(ZoneKind::Hand);
    /// "Spend this mana only to cast an artifact spell or to activate an ability" (Purple Dragon Punks): an ability of any
    /// source, and artifact spells - not a nonartifact spell, nor "unless ... pays".
    pub const ARTIFACT_SPELLS_OR_ANY_ABILITY: ManaRestriction =
        ManaRestriction::AnyOf(&[ManaRestriction::ARTIFACT_SPELLS, ManaRestriction::ABILITIES]);

    /// "Spend this mana only to cast an enchantment spell, unlock a door, or turn a permanent face up" (Creeping Peeper).
    pub const ENCHANTMENT_SPELLS_OR_UNLOCKING_DOORS_OR_TURNING_UP: ManaRestriction =
        ManaRestriction::AnyOf(&[ManaRestriction::ENCHANTMENT_SPELLS, ManaRestriction::UNLOCK_DOORS, ManaRestriction::TURN_FACE_UP]);

    /// "Spend this mana only to cast face-down spells or turn face-down creatures face up" (Tin Street Gossip).
    pub const FACE_DOWN_SPELLS_OR_TURNING_CREATURES_FACE_UP: ManaRestriction =
        ManaRestriction::AnyOf(&[ManaRestriction::FACE_DOWN_SPELLS, ManaRestriction::TURN_CREATURES_FACE_UP]);

    /// The unions the wire has a word for, by their parts (`AnyOf`).
    pub const ANY_OF: [&'static [ManaRestriction]; 3] = [
        &[ManaRestriction::ARTIFACT_SPELLS, ManaRestriction::ABILITIES],
        &[ManaRestriction::ENCHANTMENT_SPELLS, ManaRestriction::UNLOCK_DOORS, ManaRestriction::TURN_FACE_UP],
        &[ManaRestriction::FACE_DOWN_SPELLS, ManaRestriction::TURN_CREATURES_FACE_UP],
    ];

    /// "Spend this mana only to cast spells with mana value `n` or greater."
    pub const fn mana_value_at_least(n: u8) -> ManaRestriction {
        ManaRestriction::ManaValue(ManaValueSpells { at_least: n, or_x: false, creature: false })
    }

    /// "Spend this mana only to cast spells with mana value `n` or greater or spells with {X} in their mana costs."
    pub const fn mana_value_at_least_or_x(n: u8) -> ManaRestriction {
        ManaRestriction::ManaValue(ManaValueSpells { at_least: n, or_x: true, creature: false })
    }

    /// "Spend this mana only to cast creature spells with mana value `n` or greater or creature spells with {X} in their mana
    /// costs" (Helga, Skittish Seer).
    pub const fn creature_mana_value_at_least_or_x(n: u8) -> ManaRestriction {
        ManaRestriction::ManaValue(ManaValueSpells { at_least: n, or_x: true, creature: true })
    }

    /// The restrictions with no subtype or number in them, each with the name a scenario and the dump write it by. Those
    /// of `Subtypes` are named for their subtypes and those of `ManaValue` for their number (`name`). A card naming a
    /// restriction of card types not here fails the build (`Adds::only_for` is checked at compile time), since the host
    /// has no word for it on the wire.
    pub const NAMED: [(ManaRestriction, &'static str); 30] = [
        (ManaRestriction::CumulativeUpkeep, "CumulativeUpkeep"),
        (ManaRestriction::XCosts, "XCosts"),
        (ManaRestriction::NotNonartifactSpells, "NotNonartifactSpells"),
        (ManaRestriction::GainsHaste, "GainsHaste"),
        (ManaRestriction::LegendaryUncounterable, "LegendarySpells, CantBeCountered"),
        (ManaRestriction::LegendarySpells, "LegendarySpells"),
        (ManaRestriction::YourCommander, "YourCommander"),
        (ManaRestriction::ARTIFACT_SPELLS, "ArtifactSpells"),
        (ManaRestriction::INSTANT_OR_SORCERY_SPELLS, "InstantOrSorcerySpells"),
        (ManaRestriction::PLANESWALKER_SPELLS, "PlaneswalkerSpells"),
        (ManaRestriction::ABILITIES, "Abilities"),
        (ManaRestriction::LAND_ABILITIES, "LandAbilities"),
        (ManaRestriction::ARTIFACT_ABILITIES, "ArtifactAbilities"),
        (ManaRestriction::NONCREATURE_SPELLS, "NoncreatureSpells"),
        (ManaRestriction::CREATURE_SPELLS, "CreatureSpells"),
        (ManaRestriction::ENCHANTMENT_SPELLS, "EnchantmentSpells"),
        (ManaRestriction::UNLOCK_DOORS, "UnlockDoors"),
        (ManaRestriction::FACE_DOWN_SPELLS, "FaceDownSpells"),
        (ManaRestriction::COLORLESS_SPELLS, "ColorlessSpells"),
        (ManaRestriction::TURN_FACE_UP, "TurnFaceUp"),
        (ManaRestriction::TURN_CREATURES_FACE_UP, "TurnCreaturesFaceUp"),
        (ManaRestriction::CREATURE_ABILITIES, "CreatureAbilities"),
        (ManaRestriction::SPELLS_FROM_EXILE, "SpellsFromExile"),
        (ManaRestriction::NOT_SPELLS_FROM_HAND, "NotSpellsFromHand"),
        (ManaRestriction::ABILITIES_OF_ARTIFACTS, "AbilitiesOfArtifacts"),
        (ManaRestriction::CREATURE_SPELLS_OR_ABILITIES_OF_CREATURES, "CreatureSpellsOrAbilitiesOfCreatures"),
        (ManaRestriction::CREATURE_SPELLS_OR_ABILITIES, "CreatureSpellsOrAbilities"),
        (ManaRestriction::ARTIFACT_SPELLS_OR_ABILITIES_OF_ARTIFACTS, "ArtifactSpellsOrAbilitiesOfArtifacts"),
        (ManaRestriction::ARTIFACT_SPELLS_OR_ABILITIES, "ArtifactSpellsOrAbilities"),
        (ManaRestriction::SPELLS, "Spells"),
    ];

    const fn same(self, other: ManaRestriction) -> bool {
        match (self, other) {
            (ManaRestriction::NotNonartifactSpells, ManaRestriction::NotNonartifactSpells)
            | (ManaRestriction::CumulativeUpkeep, ManaRestriction::CumulativeUpkeep)
            | (ManaRestriction::XCosts, ManaRestriction::XCosts)
            | (ManaRestriction::GainsHaste, ManaRestriction::GainsHaste)
            | (ManaRestriction::LegendaryUncounterable, ManaRestriction::LegendaryUncounterable)
            | (ManaRestriction::LegendarySpells, ManaRestriction::LegendarySpells)
            | (ManaRestriction::YourCommander, ManaRestriction::YourCommander)
            | (ManaRestriction::FaceDownSpells, ManaRestriction::FaceDownSpells)
            | (ManaRestriction::ColorlessSpells, ManaRestriction::ColorlessSpells)
            | (ManaRestriction::UnlockDoors, ManaRestriction::UnlockDoors) => true,
            (ManaRestriction::TurnFaceUp { creature: a }, ManaRestriction::TurnFaceUp { creature: b }) => a == b,
            (ManaRestriction::Spells(a), ManaRestriction::Spells(b)) | (ManaRestriction::NonSpells(a), ManaRestriction::NonSpells(b)) => {
                a.0 == b.0
            }
            (ManaRestriction::Abilities(a, x), ManaRestriction::Abilities(b, y))
            | (ManaRestriction::SpellsOrAbilities(a, x), ManaRestriction::SpellsOrAbilities(b, y)) => a.0 == b.0 && x as u8 == y as u8,
            (ManaRestriction::SpellsFrom(a), ManaRestriction::SpellsFrom(b))
            | (ManaRestriction::NotSpellsFrom(a), ManaRestriction::NotSpellsFrom(b)) => a as u8 == b as u8,
            (ManaRestriction::Card(a), ManaRestriction::Card(b)) => a.0 == b.0,
            (ManaRestriction::AnyOf(a), ManaRestriction::AnyOf(b)) => {
                if a.len() != b.len() {
                    return false;
                }
                let mut i = 0;
                while i < a.len() {
                    if !a[i].same(b[i]) {
                        return false;
                    }
                    i += 1;
                }
                true
            }
            _ => false,
        }
    }

    /// Whether the wire has a word for it: one of `NAMED`, or any of `ManaValue` or `Subtypes` - but one of creature
    /// spells or abilities of creature permanents of a subtype, which no card prints, and of colorless spells any other way
    /// than "colorless [subtype] spells or abilities of colorless [subtype]s" (Eldrazi Temple's), the one a card prints.
    pub const fn is_known(self) -> bool {
        if let ManaRestriction::Subtypes(SubtypeSpells { creature: true, abilities: Some(AbilitiesOf::Permanents), .. }) = self {
            return false;
        }
        if let ManaRestriction::Subtypes(s) = self
            && s.colorless
        {
            return !s.creature && matches!(s.abilities, Some(AbilitiesOf::Permanents)) && !s.equip && !s.unlock;
        }
        if let ManaRestriction::Subtypes(_) | ManaRestriction::SubtypeGainsHaste(_) | ManaRestriction::ManaValue(_) | ManaRestriction::Card(_) = self {
            return true;
        }
        if let ManaRestriction::AnyOf(_) = self {
            let mut i = 0;
            while i < ManaRestriction::ANY_OF.len() {
                if self.same(ManaRestriction::AnyOf(ManaRestriction::ANY_OF[i])) {
                    return true;
                }
                i += 1;
            }
            return false;
        }
        let mut i = 0;
        while i < ManaRestriction::NAMED.len() {
            if self.same(ManaRestriction::NAMED[i].0) {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Whether it limits mana by the subtypes of the spell it pays for - and with them, where it says so, its colors
    /// (`SubtypeSpells::colorless`) - or by its colors alone (`ColorlessSpells`, as itself or as a part of a union), or does
    /// something only to a spell of some subtypes (`SubtypeGainsHaste`), which only then need working out.
    pub fn reads_subtypes_or_colors(self) -> bool {
        match self {
            ManaRestriction::Subtypes(_) | ManaRestriction::SubtypeGainsHaste(_) | ManaRestriction::ColorlessSpells => true,
            ManaRestriction::AnyOf(parts) => parts.iter().any(|r| r.reads_subtypes_or_colors()),
            _ => false,
        }
    }

    /// Whether it limits mana by the colors of the spell it pays for (CR 105.2c): "colorless [subtype] spells"
    /// (`SubtypeSpells::colorless`) or "colorless spells" (`ColorlessSpells`), as itself or as a part of a union. Only then
    /// does a spell's color need working out.
    pub fn reads_colors(self) -> bool {
        match self {
            ManaRestriction::Subtypes(s) => s.colorless,
            ManaRestriction::ColorlessSpells => true,
            ManaRestriction::AnyOf(parts) => parts.iter().any(|r| r.reads_colors()),
            _ => false,
        }
    }

    /// Whether it limits what the mana may be spent on at all: mana that only does something to what it pays for, and may
    /// pay for anything (`GainsHaste`, `SubtypeGainsHaste`), is spent as ordinary mana is (CR 106.6).
    pub fn limits(self) -> bool {
        !matches!(self, ManaRestriction::GainsHaste | ManaRestriction::SubtypeGainsHaste(_))
    }

    /// The card it limits mana to (`Card`), whose spell is the only one it pays for.
    pub fn names_card(self) -> Option<ObjectId> {
        match self {
            ManaRestriction::Card(card) => Some(card),
            _ => None,
        }
    }

    /// The restrictions a union is of; none for one that is not a union.
    pub fn parts(self) -> &'static [ManaRestriction] {
        match self {
            ManaRestriction::AnyOf(parts) => parts,
            _ => &[],
        }
    }

    /// The least mana value of a spell it pays for, where it limits mana by that (`ManaValue`): what a spell with {X}
    /// still to be announced could reach (advice).
    pub fn least_mana_value(self) -> Option<u8> {
        match self {
            ManaRestriction::ManaValue(m) => Some(m.at_least),
            _ => None,
        }
    }

    /// Whether mana under this restriction may be spent on `payment` (CR 106.6).
    pub fn may_pay(self, payment: &ManaPayment) -> bool {
        match (self, *payment) {
            (ManaRestriction::CumulativeUpkeep, ManaPayment::CumulativeUpkeep) => true,
            // Any part of a cost that contains {X}, whatever it is spent for (Rosheen Meanderer's rulings).
            (ManaRestriction::XCosts, payment) => payment.contains_x(),
            (ManaRestriction::AnyOf(parts), _) => parts.iter().any(|r| r.may_pay(payment)),
            (ManaRestriction::NonSpells(barred), ManaPayment::Spell { types, .. }) => barred.0 & types.0 == 0,
            (ManaRestriction::ManaValue(m), ManaPayment::Spell { types, mana_value, x, .. }) => m.admits(types, mana_value, x),
            // "Can't be spent to cast nonartifact spells": everything but casting a nonartifact spell.
            (ManaRestriction::NotNonartifactSpells, ManaPayment::Spell { types, .. }) => types.has(CardType::Artifact),
            (ManaRestriction::NotNonartifactSpells, _) => true,
            (ManaRestriction::SpellsFrom(zone), ManaPayment::Spell { from, .. }) => from == zone,
            // "Can't be spent to cast spells from your hand": everything but casting a spell from the hand.
            (ManaRestriction::NotSpellsFrom(zone), ManaPayment::Spell { from, .. }) => from != zone,
            (ManaRestriction::NotSpellsFrom(_), _) => true,
            (ManaRestriction::GainsHaste | ManaRestriction::SubtypeGainsHaste(_), _) => true,
            (ManaRestriction::LegendaryUncounterable | ManaRestriction::LegendarySpells, ManaPayment::Spell { legendary, .. }) => legendary,
            (ManaRestriction::YourCommander, ManaPayment::Spell { commander, .. }) => commander,
            (ManaRestriction::Card(only), ManaPayment::Spell { card, .. }) => only != ObjectId::NONE && card == only,
            // No types: any spell (`SPELLS`), as `Abilities` with none is any source's ability.
            (ManaRestriction::Spells(allowed), ManaPayment::Spell { types, .. }) => allowed.0 == 0 || allowed.0 & types.0 != 0,
            (ManaRestriction::SpellsOrAbilities(allowed, _), ManaPayment::Spell { types, .. }) => allowed.0 & types.0 != 0,
            (ManaRestriction::Abilities(allowed, of), ManaPayment::Ability { source, on_battlefield, .. }) => {
                of.admits(on_battlefield) && (allowed.0 == 0 || allowed.0 & source.0 != 0)
            }
            (ManaRestriction::Abilities(allowed, AbilitiesOf::Sources), ManaPayment::PlayerAbility { .. }) => allowed.0 == 0,
            (ManaRestriction::SpellsOrAbilities(allowed, of), ManaPayment::Ability { source, on_battlefield, .. }) => {
                of.admits(on_battlefield) && allowed.0 & source.0 != 0
            }
            (ManaRestriction::Subtypes(s), ManaPayment::Spell { types, ref subtypes, colors, .. }) => s.admits(types, subtypes, colors),
            (ManaRestriction::Subtypes(s), ManaPayment::Ability { source, ref subtypes, colors, on_battlefield, equip, .. }) => {
                (s.equip && equip) || (s.abilities.is_some_and(|of| of.admits(on_battlefield)) && s.admits(source, subtypes, colors))
            }
            (ManaRestriction::Subtypes(s), ManaPayment::UnlockDoor) => s.unlock,
            (ManaRestriction::UnlockDoors, ManaPayment::UnlockDoor) => true,
            (ManaRestriction::FaceDownSpells, ManaPayment::Spell { face_down, .. }) => face_down,
            (ManaRestriction::ColorlessSpells, ManaPayment::Spell { colors, .. }) => colors.is_empty(),
            (ManaRestriction::TurnFaceUp { creature }, ManaPayment::TurnFaceUp { creature: is, .. }) => is || !creature,
            _ => false,
        }
    }

    /// What spending this mana on a spell may do to it (CR 106.6): `MANA_GIVES_HASTE`, `MANA_MAKES_UNCOUNTERABLE`. What it
    /// does to the one it is spent on is `effects_on`.
    pub fn effects(self) -> u8 {
        match self {
            ManaRestriction::GainsHaste | ManaRestriction::SubtypeGainsHaste(_) => MANA_GIVES_HASTE,
            ManaRestriction::LegendaryUncounterable => MANA_MAKES_UNCOUNTERABLE,
            ManaRestriction::Subtypes(s) if s.uncounterable => MANA_MAKES_UNCOUNTERABLE,
            _ => 0,
        }
    }

    /// What spending this mana on `payment` does to it (CR 106.6): `effects`, but for `SubtypeGainsHaste` haste only for a
    /// creature spell with one of its subtypes, as it is on the stack (CR 601.2h) - `payment`'s subtypes filled
    /// (`effects_ask_payment`) - and nothing for anything else.
    pub fn effects_on(self, payment: &ManaPayment) -> u8 {
        match (self, payment) {
            (ManaRestriction::SubtypeGainsHaste(wanted), ManaPayment::Spell { types, subtypes, .. }) => {
                if types.has(CardType::Creature) && wanted.intersects(*subtypes) { MANA_GIVES_HASTE } else { 0 }
            }
            (ManaRestriction::SubtypeGainsHaste(_), _) => 0,
            _ => self.effects(),
        }
    }

    /// Whether what it does depends on what it is spent on (`effects_on`), which is then worked out.
    pub fn effects_ask_payment(self) -> bool {
        matches!(self, ManaRestriction::SubtypeGainsHaste(_))
    }

    /// The name a scenario's `Spend:` and the state dump write it by: the limit and the effect, as the C# engine does.
    /// One of `Subtypes` is its subtypes (spaces left out) and "Spells" ("DragonSpells", "DragonOrOmenSpells", "ElfCreatureSpells",
    /// "ElementalSpellsOrAbilities", "ColorlessEldraziSpellsOrAbilitiesOfPermanents"),
    /// "NoTypeCreatureSpells" for a chosen type never chosen, with ", CantBeCountered" after it for its effect.
    pub fn name(self) -> String {
        if let ManaRestriction::AnyOf(parts) = self {
            return format!("AnyOf({})", parts.iter().map(|r| r.name()).collect::<Vec<_>>().join("+"));
        }
        if let ManaRestriction::ManaValue(m) = self {
            return format!("ManaValue{}OrGreater{}{}Spells", m.at_least, if m.or_x { "OrX" } else { "" }, if m.creature { "Creature" } else { "" });
        }
        // The card is named by whoever can see it (the state dump: "Card Lightning Bolt").
        if let ManaRestriction::Card(_) = self {
            return "Card".to_string();
        }
        // "DragonCreatureSpellsGainHaste".
        if let ManaRestriction::SubtypeGainsHaste(subtypes) = self {
            let types: Vec<String> = subtypes.iter().map(|t| t.name().replace(' ', "")).collect();
            return format!("{}CreatureSpellsGainHaste", types.join("Or"));
        }
        if let ManaRestriction::Subtypes(s) = self {
            let types: Vec<String> = s.subtypes.iter().map(|t| t.name().replace(' ', "")).collect();
            let mut name = if types.is_empty() { "NoType".to_string() } else { types.join("Or") };
            if s.chosen {
                name = "ChosenType".to_string();
            }
            if s.colorless {
                name.insert_str(0, "Colorless");
            }
            name.push_str(if s.creature { "CreatureSpells" } else { "Spells" });
            match s.abilities {
                Some(AbilitiesOf::Sources) => name.push_str("OrAbilities"),
                Some(AbilitiesOf::Permanents) => name.push_str("OrAbilitiesOfPermanents"),
                None => {}
            }
            if s.equip {
                name.push_str("OrEquipAbilities");
            }
            if s.unlock {
                name.push_str("OrUnlockingDoors");
            }
            if s.uncounterable {
                name.push_str(", CantBeCountered");
            }
            return name;
        }
        ManaRestriction::NAMED.iter().find(|(r, _)| *r == self).map_or_else(|| format!("{self:?}"), |(_, n)| n.to_string())
    }

    /// Reads the words of a `Spend:` piece after the mana symbol: each a name of the limit or the effect.
    pub fn parse<'a>(words: impl Iterator<Item = &'a str>) -> Option<ManaRestriction> {
        let text: Vec<String> = words.map(|w| w.trim_matches(',').to_ascii_lowercase()).filter(|w| !w.is_empty()).collect();
        let matches = |name: &str| {
            let own: Vec<String> = name.split(',').map(|w| w.trim().to_ascii_lowercase()).collect();
            own.len() == text.len() && own.iter().all(|w| text.contains(w))
        };
        if let Some((r, _)) = ManaRestriction::NAMED.iter().find(|(_, n)| matches(n)) {
            return Some(*r);
        }
        // A union of restrictions: "AnyOf(ArtifactSpells+Abilities)".
        if let [one] = text.as_slice() {
            let union = ManaRestriction::ANY_OF.iter().map(|&parts| ManaRestriction::AnyOf(parts)).find(|r| r.name().eq_ignore_ascii_case(one));
            if union.is_some() {
                return union;
            }
        }
        // A mana value restriction: "ManaValue4OrGreaterSpells", "ManaValue5OrGreaterOrXSpells".
        if let [one] = text.as_slice()
            && let Some(rest) = one.strip_prefix("manavalue")
        {
            let (rest, creature) = match rest.strip_suffix("creaturespells") {
                Some(rest) => (rest, true),
                None => (rest.strip_suffix("spells")?, false),
            };
            let (n, or_x) = match rest.strip_suffix("orgreaterorx") {
                Some(n) => (n, true),
                None => (rest.strip_suffix("orgreater")?, false),
            };
            return Some(ManaRestriction::ManaValue(ManaValueSpells { at_least: n.parse().ok()?, or_x, creature }));
        }
        // A subtype restriction: "DragonSpells", "DragonOrOmenSpells", "ElfCreatureSpells", with "CantBeCountered"; or the
        // haste of a subtype's creature spells: "DragonCreatureSpellsGainHaste".
        if let [one] = text.as_slice()
            && let Some(body) = one.strip_suffix("creaturespellsgainhaste")
        {
            return Some(ManaRestriction::SubtypeGainsHaste(names(body)?));
        }
        let uncounterable = text.iter().any(|w| w == "cantbecountered");
        if text.len() != 1 + uncounterable as usize {
            return None;
        }
        let limit = text.iter().find(|w| *w != "cantbecountered")?;
        let (limit, unlock) = match limit.strip_suffix("orunlockingdoors") {
            Some(rest) => (rest, true),
            None => (limit.as_str(), false),
        };
        let (limit, equip) = match limit.strip_suffix("orequipabilities") {
            Some(rest) => (rest, true),
            None => (limit, false),
        };
        let (limit, abilities) = match (limit.strip_suffix("orabilities"), limit.strip_suffix("orabilitiesofpermanents")) {
            (Some(rest), _) => (rest, Some(AbilitiesOf::Sources)),
            (None, Some(rest)) => (rest, Some(AbilitiesOf::Permanents)),
            (None, None) => (limit, None),
        };
        let (body, creature) = match limit.strip_suffix("creaturespells") {
            Some(body) => (body, true),
            None => (limit.strip_suffix("spells")?, false),
        };
        // One subtype's name, or any number joined by "Or": read against the names themselves, since a name may hold "or"
        // (Orc, Warrior, Horror).
        fn names(text: &str) -> Option<SubtypeSet> {
            if let Some(one) = Subtype::ALL.into_iter().find(|t| t.name().replace(' ', "").eq_ignore_ascii_case(text)) {
                return Some(SubtypeSet::of(&[one]));
            }
            Subtype::ALL.into_iter().find_map(|first| {
                let rest = text.strip_prefix(first.name().replace(' ', "").to_ascii_lowercase().as_str())?.strip_prefix("or")?;
                Some(names(rest)?.with(first))
            })
        }
        // "ColorlessEldraziSpellsOrAbilitiesOfPermanents": no subtype's name begins with "Colorless".
        let (body, colorless) = match body.strip_prefix("colorless") {
            Some(rest) => (rest, true),
            None => (body, false),
        };
        let subtypes = if body == "notype" { SubtypeSet::NONE } else { names(body)? };
        Some(ManaRestriction::Subtypes(SubtypeSpells { subtypes, chosen: false, creature, colorless, uncounterable, abilities, equip, unlock }))
    }
}

impl Player {
    /// The starting hand size a game has unless a variant says otherwise (CR 103.5).
    pub const STARTING_HAND_SIZE: u8 = 7;

    /// The maximum hand size a game has unless a variant or an effect says otherwise (CR 402.2).
    pub const MAXIMUM_HAND_SIZE: u32 = 7;

    /// The largest starting hand size a variant may set: a player may mulligan until their opening hand would be zero
    /// cards (CR 103.5), and in a multiplayer game one more besides (CR 103.5c), which `mulligans` must still count. Vanguard's
    /// hand modifiers are a few cards either way (CR 902.5); a deal asking for more is refused (`cantrip_host::session`).
    pub const MOST_STARTING_HAND_SIZE: u8 = u8::MAX - 1;

    /// A player as the game begins (CR 103.4, 103.5, 402.2): `life` life, seven-card hands, and nothing else.
    pub fn starting(life: i32) -> Player {
        Player {
            life,
            starting_life: life,
            starting_hand_size: Player::STARTING_HAND_SIZE,
            maximum_hand_size: Player::MAXIMUM_HAND_SIZE,
            ..Player::default()
        }
    }

    /// Poison counters (CR 122.1f).
    pub fn poison(&self) -> u32 {
        self.poison
    }

    /// Energy counters (CR 107.14).
    pub fn energy(&self) -> u32 {
        self.energy
    }

    /// Experience counters (CR 122.1).
    pub fn experience(&self) -> u32 {
        self.experience
    }

    /// Rad counters (CR 122.1i, 729.1).
    pub fn rad(&self) -> u32 {
        self.rad
    }

    /// Pays `n` energy (CR 107.14): energy counters taken off. A player pays only energy they have (CR 118.3, 107.14), which
    /// every caller has checked. Not putting counters.
    pub fn pay_energy(&mut self, n: u32) {
        self.energy -= n;
    }

    /// Takes counters off the player, each kind's number at most what they have: only `cantrip_rules::counters` calls this,
    /// which works out how many come off (`counters::remove_from_player`).
    #[doc(hidden)]
    pub fn take_off(&mut self, poison: u32, energy: u32, experience: u32, rad: u32) {
        self.poison -= poison;
        self.energy -= energy;
        self.experience -= experience;
        self.rad -= rad;
    }

    /// Takes every counter off the player: a normal form, for comparing positions (`cantrip_rules::loops`).
    pub fn clear_counters(&mut self) {
        (self.poison, self.energy, self.experience, self.rad) = (0, 0, 0, 0);
    }

    /// The write of the put path for a player's counters: only `cantrip_rules::counters` calls this (see
    /// `Obj::put_path_add`).
    #[doc(hidden)]
    pub fn put_path_add(&mut self, poison: u32, energy: u32, experience: u32, rad: u32) {
        self.poison += poison;
        self.energy += energy;
        self.experience += experience;
        self.rad += rad;
    }

    /// Spends `n` mana of one kind from the pool, the ordinary mana of that kind before the mana that lasts.
    /// The mana in the pool that lasts past the end of its step.
    pub fn lasting_mana(&self) -> ManaPool {
        let mut lasting = self.lasting;
        for (l, p) in lasting.0.iter_mut().zip(self.pool.0) {
            *l = (*l).min(p);
        }
        lasting
    }

    pub fn spend_mana(&mut self, mana: Mana, n: u8) {
        let at = mana as usize;
        self.pool.0[at] -= u32::from(n);
        self.lasting.0[at] = self.lasting.0[at].min(self.pool.0[at]);
    }
}

/// Where the turn is (CR 500).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Turn {
    pub number: u32,
    pub active: PlayerId,
    pub step_raw: u8,
    pub priority: PlayerId,
    /// Players who have passed in succession with nothing new on the stack (CR 117.4).
    pub passes: u8,
    /// Whether the step's turn-based actions have been done.
    pub began: bool,
    /// The player who took the first turn of the game, who skips their first draw (CR 103.8a).
    pub starting: PlayerId,
    /// Whether combat damage has been dealt this combat; whether attackers were declared at all.
    pub attacked: bool,
    /// Combat damage steps done this combat: 1 after a first-strike step (CR 510.4), 2 after the regular one.
    pub damage_round: u8,
    /// The number of the turn "damage can't be prevented this turn" was made (CR 615.12), 0 for never.
    pub no_prevention_turn: u32,
    /// Day or night (CR 732.1): a fact about the game, kept here with the other facts about its turns.
    pub day_night: DayNight,
    /// The player who took the previous turn (CR 502.2, 732.2): whose spells the untap step counts.
    pub previous: PlayerId,
    /// A phase schedule is active this turn (CR 500.8, 500.10). Ordinary turns need no allocated schedule.
    pub scheduled: bool,
    /// The individual phase underway, named by the schedule; 0 without a schedule.
    pub phase_id: u32,
    /// This is an additional phase, rather than an ordinary phase materialised in the schedule.
    pub phase_additional: bool,
    /// A phase with all steps except this one skipped (CR 500.10); none for a whole phase.
    pub phase_only_step: Option<Step>,
    /// Additional end steps still to come this turn ("there is an additional end step after this step"): each follows the
    /// end step under way, as an end step alone, with no cleanup step between them (Y'shtola Rhul's ruling).
    pub extra_end_steps: u32,
    /// The player whose turn in the ordinary rotation was taken last, while extra turns are being taken (CR 500.7: an
    /// extra turn is taken between turns and does not move the rotation); none while no extra turn has been taken.
    pub rotation: Option<PlayerId>,
    /// An effect has ended the turn (CR 725.1d): the step under way ends with no player given priority again, and the
    /// game skips straight to the cleanup step.
    pub ending: bool,
    /// An effect has ended the combat phase (CR 725.2d): the step under way ends with no player given priority again, and
    /// the game skips straight to the next phase, skipping the end of combat step (725.2e).
    pub combat_ending: bool,
    /// A step of the combat phase under way has begun (CR 507.1, 724.1): a control of the active player "during their next
    /// combat phase" made from here on waits for a later one. Cleared as the combat phase ends.
    pub combat_began: bool,
    /// Players were given priority in this cleanup step (CR 514.3a), so another cleanup step follows it.
    pub cleanup_again: bool,
    /// The extra turn this turn is (CR 500.7), by its `ExtraTurn::id`: what "that turn" names in an ability that created it
    /// (Final Fortune's "at the beginning of that turn's end step"). 0 for a turn of the ordinary rotation.
    pub extra: u32,
}

/// An individual phase in the current turn schedule (CR 500.8, 500.10), with a unique game identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ScheduledPhase {
    pub id: u32,
    pub spec: PhaseSpec,
    pub additional: bool,
}

/// An extra turn waiting to be taken (CR 500.7): whose it is, and the number that names it, unique in the game, by which an
/// effect that created it refers to "that turn" (`DelayedWhen::ExtraTurnStep`, `Turn::extra`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExtraTurn {
    pub player: PlayerId,
    pub id: u32,
}

impl Turn {
    pub fn step(&self) -> Step {
        // Safety of the cast is the enum's own range: steps are only ever written through `set_step`.
        match self.step_raw {
            0 => Step::Untap,
            1 => Step::Upkeep,
            2 => Step::Draw,
            3 => Step::PrecombatMain,
            4 => Step::BeginCombat,
            5 => Step::DeclareAttackers,
            6 => Step::DeclareBlockers,
            7 => Step::CombatDamage,
            8 => Step::EndOfCombat,
            9 => Step::PostcombatMain,
            10 => Step::End,
            _ => Step::Cleanup,
        }
    }

    pub fn set_step(&mut self, step: Step) {
        self.step_raw = step as u8;
    }
}

/// An attacking creature and what it attacks (CR 506.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Attacker {
    pub id: ObjectId,
    /// The player, planeswalker or battle it attacks; `Target::None` once that planeswalker or battle has been removed from
    /// combat (CR 506.4, 506.4c): it is still an attacking creature, attacking nothing, and may be blocked, but unblocked it
    /// assigns no combat damage (CR 510.1b). Cleared as the removal happens (`ops::remove_from_combat`,
    /// `ops::settle_combat`), so a permanent named here is one still being attacked.
    pub target: Target,
    /// Its defending player (CR 508.5): the player it attacks, or the controller of the planeswalker or the protector of the
    /// battle it attacks - fixed while it attacks it, as a change of either removes that permanent from combat (CR 506.4) -
    /// and still that player once the planeswalker or battle has been removed (`target` `Target::None`).
    pub defending: PlayerId,
    /// What the planeswalker or battle it attacks is being attacked as (CR 506.4, 506.4e): of its card types, planeswalker,
    /// battle or both - what it was as it was attacked, kept up to date while it stays attacked (`ops::settle_combat`), so
    /// a change from both to one is told from a change from one to the other. None for a player, or once it attacks nothing.
    pub attacked_as: TypeSet,
    pub blocked: bool,
    /// It had first strike or double strike as this combat's first-strike damage step began (CR 510.4): in the regular
    /// combat damage step it assigns combat damage only if it has double strike then.
    pub first_strike: bool,
    /// The attacking band it is in (CR 702.22c), numbered from 1 in the order they were announced; 0 for none. It lasts the
    /// rest of combat whatever happens to banding (CR 702.22e), and a member removed from combat leaves it (CR 702.22f).
    pub band: u32,
}

impl Attacker {
    /// An attacking creature attacking `target` as `attacked_as`, whose defending player is `defending`: unblocked, in no
    /// band, not yet in any combat damage step.
    pub const fn new(id: ObjectId, target: Target, defending: PlayerId, attacked_as: TypeSet) -> Attacker {
        Attacker { id, target, defending, attacked_as, blocked: false, first_strike: false, band: 0 }
    }
}

/// A blocking creature and the attacker it blocks (CR 509.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Block {
    pub blocker: ObjectId,
    pub attacker: ObjectId,
    /// The blocker had first strike or double strike as this combat's first-strike damage step began (CR 510.4).
    pub first_strike: bool,
}

/// How the game ended, if it has (CR 104).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Outcome {
    #[default]
    InProgress,
    Won(PlayerId),
    Draw,
}

/// The shuffler and roller, in the state so that a game replays exactly (PCG32).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rng {
    pub state: u64,
    pub inc: u64,
    /// Die rolls a script has fixed in advance, five bits each (the face, 1 to 20), the next in the low bits: a scenario
    /// has to be able to say what a die shows. Used up before the generator is.
    pub forced: u64,
    pub forced_len: u8,
    /// Shuffles a script has fixed in advance (`FixedShuffle`), one bit each - set where the shuffle keeps the order, clear
    /// where it reverses it - the next in the low bit: a scenario that must say a shuffle came after a move, or where a card
    /// shuffled in ends, does so by where the fixed shuffle puts the cards, never by where a random shuffle happens to
    /// (`[Shuffles]`). Used up before the generator is.
    pub fixed_shuffles: u32,
    pub fixed_shuffles_len: u8,
}

/// What a shuffle a script fixed in advance does instead of drawing a random order (`Rng::fixed_shuffles`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FixedShuffle {
    /// The cards on top before it end at the bottom.
    Reverse,
    /// Every card stays where it was.
    Keep,
}

impl FixedShuffle {
    /// The most shuffles a script can fix.
    pub const MAX: usize = 32;
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        let mut rng = Rng { state: 0, inc: (seed << 1) | 1, forced: 0, forced_len: 0, fixed_shuffles: 0, fixed_shuffles_len: 0 };
        rng.next_u32();
        rng.state = rng.state.wrapping_add(seed ^ 0x853c_49e6_748f_ea9b);
        rng.next_u32();
        rng
    }

    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// The next die roll, 1 to `sides` (CR 706.2): the next face fixed for the game, if any, else a random one.
    pub fn roll(&mut self, sides: u32) -> u32 {
        if self.forced_len > 0 {
            let face = (self.forced & 0b11111) as u32;
            self.forced >>= 5;
            self.forced_len -= 1;
            return face.clamp(1, sides.max(1));
        }
        self.below(sides) + 1
    }

    /// Uniform in `0..bound`, without modulo bias.
    pub fn below(&mut self, bound: u32) -> u32 {
        if bound <= 1 {
            return 0;
        }
        let threshold = bound.wrapping_neg() % bound;
        loop {
            let r = self.next_u32();
            if r >= threshold {
                return r % bound;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An effect written with the printed words names those a text change made of them (CR 612.2): its subtypes, its colors
    /// and its basic landwalks. A kind that names no word, and printed text, leave it as it is.
    #[test]
    fn an_effect_names_the_words_its_text_has_now() {
        let words = Words::NONE.changed(Word::Subtype(Subtype::Vampire), Word::Subtype(Subtype::Zombie));
        assert_eq!(EffectKind::AddSubtype(Subtype::Vampire).worded(words), EffectKind::AddSubtype(Subtype::Zombie));
        assert_eq!(EffectKind::AddSubtype(Subtype::Elf).worded(words), EffectKind::AddSubtype(Subtype::Elf));
        assert_eq!(EffectKind::AddSubtype(Subtype::Vampire).worded(Words::NONE), EffectKind::AddSubtype(Subtype::Vampire));
        assert_eq!(EffectKind::Pump(1, 1).worded(words), EffectKind::Pump(1, 1));
        let red = Words::NONE.changed(Word::Color(Color::Blue), Word::Color(Color::Red));
        assert_eq!(EffectKind::AddColors(ColorSet::of(Color::Blue).with(Color::White)).worded(red), EffectKind::AddColors(ColorSet::of(Color::Red).with(Color::White)));
        assert_eq!(EffectKind::Protection(ColorSet::of(Color::Blue)).worded(red), EffectKind::Protection(ColorSet::of(Color::Red)));
        // Veil of Summer's "you ... gain hexproof from blue and from black" with "blue" changed to "red".
        let blue_and_black = HexproofFrom::color(Color::Blue).and(HexproofFrom::color(Color::Black));
        let red_and_black = HexproofFrom::color(Color::Red).and(HexproofFrom::color(Color::Black));
        assert_eq!(EffectKind::PlayerHexproofFrom(blue_and_black).worded(red), EffectKind::PlayerHexproofFrom(red_and_black));
        assert_eq!(EffectKind::PlayerHexproofFrom(HexproofFrom::MONOCOLORED).worded(red), EffectKind::PlayerHexproofFrom(HexproofFrom::MONOCOLORED));
        let swamp = Words::NONE.changed(Word::Subtype(Subtype::Island), Word::Subtype(Subtype::Swamp));
        let walks = EffectKind::AddKeywords(Keywords::of(&[Keyword::Islandwalk, Keyword::Flying]));
        assert_eq!(walks.worded(swamp), EffectKind::AddKeywords(Keywords::of(&[Keyword::Swampwalk, Keyword::Flying])));
        let both = EffectKind::AddKeywords(Keywords::of(&[Keyword::Islandwalk, Keyword::Swampwalk]));
        assert_eq!(both.worded(swamp), EffectKind::AddKeywords(Keywords::of(&[Keyword::Swampwalk])));
    }

    /// "The chosen creature" refers to the object chosen as the permanent entered only from an ability linked to the one that
    /// chose it (CR 607.2d, 607.5): of the same text, which the permanent has as its own. One of another text, or one it
    /// acquired by a copy effect or a grant since, even of the same card, refers to nothing.
    #[test]
    fn a_choice_is_read_only_by_an_ability_linked_to_the_one_that_made_it() {
        let chosen = Chosen { value: ObjectId(9), text: CardId(4), acquired: Acquired::OWN, since: 0 };
        let by = |text, acquired| Linked { object: ObjectId(2), text, acquired };
        let copy = Acquired { by: AcquiredBy::Copy, stamp: 7, part: 0, ..Acquired::OWN };
        assert_eq!(chosen.to(by(CardId(4), Acquired::OWN)), Some(ObjectId(9)));
        assert_eq!(chosen.to(by(CardId(5), Acquired::OWN)), None);
        assert_eq!(chosen.to(by(CardId(4), copy)), None);
        assert_eq!(chosen.to(by(CardId(4), Acquired { by: AcquiredBy::Grant, stamp: 7, part: 1, ..Acquired::OWN })), None);
        // A choice an ability a copy effect gave it made is read by that copy effect's abilities alone (CR 607.5).
        let by_copy = Chosen { value: CardId(6), text: CardId(4), acquired: copy, since: 0 };
        assert_eq!(by_copy.to(by(CardId(4), copy)), Some(CardId(6)));
        assert_eq!(by_copy.to(by(CardId(4), Acquired::OWN)), None);
    }

    #[test]
    fn ordered_subtypes_are_typed_linked_and_do_not_enlarge_choices() {
        assert_eq!(std::mem::size_of::<Kept>(), 8);
        assert_eq!(std::mem::size_of::<Choices>(), 96);
        assert_eq!(std::mem::size_of::<Obj>(), 1008);
        let text = CardId(4);
        let own = Linked { object: ObjectId(2), text, acquired: Acquired::OWN };
        let pair = [Subtype::Forest, Subtype::Island];
        let choices = Choices::entered(text, Entered { subtype_pair: Some(pair), card: Some(CardId(9)), ..Default::default() });
        assert_eq!(choices.subtype_pair(own), Some(pair));
        assert_eq!(choices.subtype(own), None);
        assert_eq!(choices.number(own), None);
        assert_eq!(choices.card(own), Some(CardId(9)));
        assert_eq!(choices.entered_raw().1.subtype_pair, Some(pair));
        assert_eq!(choices.subtype_pair(Linked { text: CardId(5), ..own }), None);
        let copy = Acquired { by: AcquiredBy::Copy, stamp: 7, part: 0, ..Acquired::OWN };
        assert_eq!(choices.subtype_pair(Linked { acquired: copy, ..own }), None);
    }

    #[test]
    fn reselected_entry_colors_and_numbers_reuse_their_carriers() {
        let text=CardId(4);let own=Linked {object:ObjectId(2),text,acquired:Acquired::OWN};
        let mut choices=Choices::entered(text,Entered {color:Some(Color::Blue),number:Some(2),card:Some(CardId(9)),..Default::default()});
        assert!(choices.keep(own,Kept::Player(PlayerId(1))),"fill the second kept slot");
        assert!(choices.keep(own,Kept::Color(Color::Red)));assert!(choices.keep(own,Kept::Number(7)));
        assert_eq!(choices.color(own),Some(Color::Red));assert_eq!(choices.number(own),Some(7));
        assert_eq!(choices.card(own),Some(CardId(9)));assert_eq!(choices.player(own),Some(PlayerId(1)));
    }

    #[test]
    fn reselected_values_stay_linked_to_the_ability_that_chose_them() {
        let own=Linked {object:ObjectId(2),text:CardId(4),acquired:Acquired::OWN};
        let grant=Linked {acquired:Acquired {by:AcquiredBy::Grant,stamp:7,part:0, ..Acquired::OWN },..own};
        let mut choices=Choices::entered(own.text,Entered {color:Some(Color::Blue),number:Some(2),..Default::default()});
        assert!(choices.keep(grant,Kept::Color(Color::Red)));assert!(choices.keep(grant,Kept::Number(5)));
        assert_eq!((choices.color(own),choices.number(own)),(Some(Color::Blue),Some(2)));
        assert_eq!((choices.color(grant),choices.number(grant)),(Some(Color::Red),Some(5)));
        assert!(choices.keep(grant,Kept::Color(Color::Green)));assert_eq!(choices.color(grant),Some(Color::Green));
        assert_eq!(choices.color(Linked {text:CardId(8),..grant}),None);
    }

    /// Each ability that chose a name keeps its own (CR 607.2d): a second ability's name doesn't take the first's place, the
    /// same ability choosing again replaces its own, and with every place taken (`CHOSEN_KEPT`) a new one is kept no more.
    #[test]
    fn each_ability_keeps_the_name_it_chose() {
        let entered = <Choices as ChoiceRecord>::entered(CardId(4), Entered { card: Some(CardId(10)), ..Default::default() });
        let own = Linked { object: ObjectId(2), text: CardId(4), acquired: Acquired::OWN };
        let given = Linked { object: ObjectId(2), text: CardId(5), acquired: Acquired { by: AcquiredBy::Grant, stamp: 3, part: 0, ..Acquired::OWN } };
        let other = Linked { object: ObjectId(2), text: CardId(6), acquired: Acquired::OWN };
        let mut choices = entered;
        assert_eq!(choices.card(own), Some(CardId(10)), "the name chosen as it entered");
        assert!(choices.keep(given, Kept::Name(CardId(11))));
        assert_eq!((choices.card(own), choices.card(given)), (Some(CardId(10)), Some(CardId(11))), "each its own");
        assert!(choices.keep(given, Kept::Name(CardId(12))));
        assert_eq!((choices.card(own), choices.card(given)), (Some(CardId(10)), Some(CardId(12))), "the same ability's replaced");
        assert!(!choices.keep(other, Kept::Name(CardId(13))), "every place taken");
        assert_eq!((choices.card(own), choices.card(given), choices.card(other)), (Some(CardId(10)), Some(CardId(12)), None));
    }

    /// An ability keeps an object and a player it chose apart from each other and from a name (CR 607.2d): Zenos yae
    /// Galvus's creature, chosen as an ability of it resolved, and Shinryu's opponent, chosen as it transformed - both of the
    /// one card's text - are each read as what they are, the same ability choosing again replaces only its choice of that
    /// kind, and none is read by an ability of another text. An object or player chosen as it entered comes first.
    #[test]
    fn an_ability_keeps_an_object_and_a_player_it_chose_apart() {
        let own = Linked { object: ObjectId(2), text: CardId(4), acquired: Acquired::OWN };
        let other = Linked { object: ObjectId(2), text: CardId(6), acquired: Acquired::OWN };
        let mut choices = Choices::default();
        assert!(choices.keep(own, Kept::Object(ObjectId(9))));
        assert!(choices.keep(own, Kept::Player(PlayerId(1))));
        assert_eq!((choices.object(own), choices.player(own), choices.card(own)), (Some(ObjectId(9)), Some(PlayerId(1)), None));
        assert_eq!((choices.object(other), choices.player(other)), (None, None), "another text's abilities read neither");
        assert!(choices.keep(own, Kept::Player(PlayerId(2))), "its own place, not a third");
        assert_eq!((choices.object(own), choices.player(own)), (Some(ObjectId(9)), Some(PlayerId(2))), "only the player replaced");
        assert_eq!(choices.objects_raw(), [None, Some(ObjectId(9)), None]);
        assert_eq!(choices.without_objects().objects_raw(), [None, Some(ObjectId::NONE), None], "kept apart, its id gone");
        let entered = <Choices as ChoiceRecord>::entered(CardId(4), Entered { object: Some(ObjectId(7)), player: Some(PlayerId(0)), ..Default::default() });
        let mut both = entered;
        assert!(both.keep(own, Kept::Object(ObjectId(9))));
        assert_eq!((both.object(own), both.player(own)), (Some(ObjectId(7)), Some(PlayerId(0))));
    }

    /// An object chosen anew is chosen from its timestamp; choosing the one that still stands keeps when it was first chosen,
    /// and choosing another, then the first again, starts again (Koh, the Face Stealer's "the last chosen card", `Lent::since`).
    #[test]
    fn a_kept_object_remembers_since_when_it_has_been_chosen() {
        let own = Linked { object: ObjectId(2), text: CardId(4), acquired: Acquired::OWN };
        let (a, c) = (Kept::Object(ObjectId(9)), Kept::Object(ObjectId(10)));
        let mut choices = Choices::default();
        assert!(!choices.holds(own, a));
        assert!(choices.keep_at(own, a, 5));
        assert!(choices.holds(own, a));
        assert!(choices.keep_at(own, a, 6));
        assert_eq!(choices.object_since(own), Some((ObjectId(9), 5)), "still the one chosen at 5");
        assert!(choices.keep_at(own, c, 7));
        assert!(choices.keep_at(own, a, 8));
        assert_eq!(choices.object_since(own), Some((ObjectId(9), 8)), "chosen again after another");
        assert_eq!(choices.object_since(Linked { text: CardId(5), ..own }), None);
        let entered = <Choices as ChoiceRecord>::entered(CardId(4), Entered { object: Some(ObjectId(7)), ..Default::default() });
        assert_eq!(entered.object_since(own), Some((ObjectId(7), 0)), "chosen as it entered");
    }

    #[test]
    fn an_emblem_keeps_the_ability_that_made_it_beside_what_was_chosen() {
        let maker = Linked { object: ObjectId(9), text: CardId(4), acquired: Acquired::OWN };
        let own = Linked { object: ObjectId(2), text: CardId(6), acquired: Acquired::OWN };
        let mut choices = <Choices as ChoiceRecord>::entered(CardId(6), Entered { subtype: Some(Subtype::Elf), ..Default::default() });
        assert_eq!(choices.maker(), None);
        assert!(choices.keep(maker, Kept::Maker(maker.object)));
        assert_eq!(choices.maker(), Some(maker), "every part of the ability, read by no link");
        assert_eq!(choices.subtype(own), Some(Subtype::Elf));
        // It is no object chosen, to the text that made it or to the emblem's own.
        assert_eq!((choices.object(maker), choices.object(own)), (None, None));
        // The loop watch's: it names an object as a chosen one does.
        assert_eq!(choices.objects_raw(), [None, Some(ObjectId(9)), None]);
        assert_eq!(choices.without_objects().objects_raw(), [None, Some(ObjectId::NONE), None]);
        let mut emblem = Obj::new(CardId(6), PlayerId(0), Zone::COMMAND);
        assert!(!emblem.links_an_object());
        emblem.marks.choices = choices;
        assert!(emblem.links_an_object());
    }

    /// Mana for turning a permanent face up, or for unlocking a door, is no help to anything else, and the other way round:
    /// "turn creatures face up" is no help to a permanent that is not a creature as it is turned up (CR 708.2).
    #[test]
    fn special_action_restrictions_pay_only_their_own_action() {
        let turn = |creature| ManaPayment::TurnFaceUp { creature, x_cost: false };
        let spell = ManaPayment::Spell {
            types: TypeSet::of(&[CardType::Enchantment]),
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            legendary: false,
            mana_value: 2,
            x: false,
            from: ZoneKind::Hand,
            commander: false,
            card: ObjectId::NONE,
            face_down: false,
            x_cost: false,
        };
        let ability = ManaPayment::Ability { source: TypeSet::NONE, subtypes: SubtypeSet::NONE, colors: ColorSet::NONE, on_battlefield: true, equip: false, x_cost: false };
        assert!(ManaRestriction::TURN_FACE_UP.may_pay(&turn(true)) && ManaRestriction::TURN_FACE_UP.may_pay(&turn(false)));
        assert!(ManaRestriction::TURN_CREATURES_FACE_UP.may_pay(&turn(true)) && !ManaRestriction::TURN_CREATURES_FACE_UP.may_pay(&turn(false)));
        assert!(ManaRestriction::UNLOCK_DOORS.may_pay(&ManaPayment::UnlockDoor));
        for restriction in [ManaRestriction::TURN_FACE_UP, ManaRestriction::TURN_CREATURES_FACE_UP, ManaRestriction::UNLOCK_DOORS] {
            assert!(!restriction.may_pay(&spell) && !restriction.may_pay(&ability) && !restriction.may_pay(&ManaPayment::OTHER), "{}", restriction.name());
        }
        assert!(!ManaRestriction::TURN_FACE_UP.may_pay(&ManaPayment::UnlockDoor) && !ManaRestriction::UNLOCK_DOORS.may_pay(&turn(true)));
        let union = ManaRestriction::ENCHANTMENT_SPELLS_OR_UNLOCKING_DOORS_OR_TURNING_UP;
        assert!(union.may_pay(&spell) && union.may_pay(&ManaPayment::UnlockDoor) && union.may_pay(&turn(false)));
        assert!(!union.may_pay(&ability) && !union.may_pay(&ManaPayment::OTHER));
    }

    /// Mana for "costs that contain {X}" pays any cost with an {X} - a spell's total cost, an activation cost, a special
    /// action's, a resolving or a combat cost - and no cost without one, whatever it is for (Rosheen Meanderer's rulings).
    #[test]
    fn x_cost_mana_pays_only_costs_that_contain_x() {
        let r = ManaRestriction::XCosts;
        let spell = |x: bool, x_cost: bool| ManaPayment::Spell {
            types: TypeSet::of(&[CardType::Sorcery]),
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            legendary: false,
            mana_value: 1,
            x,
            from: ZoneKind::Hand,
            commander: false,
            card: ObjectId::NONE,
            face_down: false,
            x_cost,
        };
        let ability = |x_cost| ManaPayment::Ability { source: TypeSet::NONE, subtypes: SubtypeSet::NONE, colors: ColorSet::NONE, on_battlefield: true, equip: false, x_cost };
        // The total cost is what counts: an {X} in the mana cost of a spell cast for an alternative cost without one does not.
        assert!(r.may_pay(&spell(true, true)) && r.may_pay(&spell(false, true)) && !r.may_pay(&spell(true, false)));
        assert!(r.may_pay(&ability(true)) && !r.may_pay(&ability(false)));
        assert!(r.may_pay(&ManaPayment::PlayerAbility { x_cost: true }) && !r.may_pay(&ManaPayment::PlayerAbility { x_cost: false }));
        assert!(r.may_pay(&ManaPayment::TurnFaceUp { creature: true, x_cost: true }) && !r.may_pay(&ManaPayment::TurnFaceUp { creature: true, x_cost: false }));
        assert!(r.may_pay(&ManaPayment::Other { x_cost: true }) && !r.may_pay(&ManaPayment::OTHER));
        assert!(!r.may_pay(&ManaPayment::UnlockDoor) && !r.may_pay(&ManaPayment::CumulativeUpkeep));
        // A restriction of its own kind: no other restriction pays a cost for containing {X}.
        assert!(!ManaRestriction::ABILITIES.may_pay(&ManaPayment::Other { x_cost: true }));
        assert_eq!(ManaRestriction::parse(["XCosts"].into_iter()), Some(r));
        assert_eq!(r.name(), "XCosts");
        assert!(r.is_known() && r.limits() && r.effects() == 0);
    }

    /// A subtype restriction's name reads back as the same restriction, whatever its subtypes hold: "or" inside a name
    /// (Orc, Warrior, Horror) and spaces (Time Lord) included.
    #[test]
    fn subtype_restriction_names_read_back() {
        let one = |t| ManaRestriction::Subtypes(SubtypeSpells::of(t));
        let mut all: Vec<ManaRestriction> = Subtype::ALL.into_iter().map(one).collect();
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of_any(&[Subtype::Orc, Subtype::Warrior])));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of_any(&[Subtype::Horror, Subtype::Orc])));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of_any(&[Subtype::Dragon, Subtype::Omen])));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of_any(&[Subtype::Dragon, Subtype::Omen, Subtype::Elf])));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of_any(&[Subtype::Horror, Subtype::Orc, Subtype::Warrior])));
        all.push(ManaRestriction::Subtypes(SubtypeSpells { subtypes: SubtypeSet::of(&[Subtype::Elf]), chosen: false, creature: true, colorless: false, uncounterable: true, abilities: None, equip: false, unlock: false }));
        all.push(ManaRestriction::Subtypes(SubtypeSpells { subtypes: SubtypeSet::NONE, chosen: false, creature: true, colorless: false, uncounterable: false, abilities: None, equip: false, unlock: false }));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Elemental).or_abilities()));
        all.push(ManaRestriction::Subtypes(SubtypeSpells { subtypes: SubtypeSet::of(&[Subtype::Elf]), chosen: false, creature: true, colorless: false, uncounterable: false, abilities: Some(AbilitiesOf::Sources), equip: false, unlock: false }));
        all.push(ManaRestriction::Subtypes(SubtypeSpells { subtypes: SubtypeSet::NONE, chosen: false, creature: false, colorless: false, uncounterable: false, abilities: Some(AbilitiesOf::Sources), equip: false, unlock: false }));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Elemental).or_abilities_of_permanents()));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Myr).or_abilities_of_permanents()));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Equipment).or_equip_abilities()));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Room).or_unlocking_doors()));
        all.push(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi).colorless().or_abilities_of_permanents()));
        all.push(ManaRestriction::mana_value_at_least(4));
        all.push(ManaRestriction::mana_value_at_least_or_x(5));
        all.push(ManaRestriction::mana_value_at_least(12));
        all.push(ManaRestriction::creature_mana_value_at_least_or_x(4));
        all.extend(ManaRestriction::NAMED.map(|(r, _)| r));
        all.extend(ManaRestriction::ANY_OF.map(ManaRestriction::AnyOf));
        for r in all {
            let name = r.name();
            assert_eq!(ManaRestriction::parse(name.split_whitespace()), Some(r), "{name}");
        }
    }

    /// "Spend this mana only to cast creature spells with mana value 4 or greater or creature spells with {X} in their mana costs"
    /// (CR 106.6, 202.3; Helga, Skittish Seer): a creature spell, of any other card types too, with the mana value or the {X} - not a
    /// noncreature spell of any mana value, with or without {X}, nor an ability.
    #[test]
    fn mana_for_creature_spells_of_a_mana_value_or_x_pays_for_only_those() {
        let spell = |types, mana_value, x| ManaPayment::Spell {
            types,
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            legendary: false,
            mana_value,
            x,
            from: ZoneKind::Hand,
            commander: false,
            card: ObjectId::NONE,
            face_down: false,
            x_cost: false,
        };
        let creature = TypeSet::of(&[CardType::Creature]);
        let artifact_creature = TypeSet::of(&[CardType::Artifact, CardType::Creature]);
        let sorcery = TypeSet::of(&[CardType::Sorcery]);
        let helga = ManaRestriction::creature_mana_value_at_least_or_x(4);
        assert!(helga.may_pay(&spell(creature, 4, false)));
        assert!(helga.may_pay(&spell(creature, 7, false)));
        assert!(!helga.may_pay(&spell(creature, 3, false)));
        assert!(helga.may_pay(&spell(creature, 0, true)), "{{X}} in the mana cost, whatever the mana value");
        assert!(helga.may_pay(&spell(artifact_creature, 5, false)));
        assert!(!helga.may_pay(&spell(sorcery, 6, false)));
        assert!(!helga.may_pay(&spell(sorcery, 0, true)));
        assert!(!helga.may_pay(&ManaPayment::OTHER));
        let plain = ManaRestriction::mana_value_at_least_or_x(4);
        assert!(plain.may_pay(&spell(sorcery, 6, false)) && plain.may_pay(&spell(sorcery, 0, true)), "the unlimited kind pays for any card type");
    }

    /// "Spend this mana only to cast a legendary spell" (CR 106.6; Plaza of Heroes): a legendary spell, of any card type,
    /// and nothing else; and unlike Delighted Halfling's, which has the same limit and is mana of its own kind, it does
    /// nothing to the spell.
    #[test]
    fn mana_for_a_legendary_spell_pays_for_only_that_and_does_nothing_to_it() {
        let spell = |types, legendary| ManaPayment::Spell {
            types,
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            legendary,
            mana_value: 2,
            x: false,
            from: ZoneKind::Hand,
            commander: false,
            card: ObjectId::NONE,
            face_down: false,
            x_cost: false,
        };
        let creature = TypeSet::of(&[CardType::Creature]);
        let plaza = ManaRestriction::LegendarySpells;
        let halfling = ManaRestriction::LegendaryUncounterable;
        for r in [plaza, halfling] {
            assert!(r.may_pay(&spell(creature, true)) && r.may_pay(&spell(TypeSet::of(&[CardType::Sorcery]), true)));
            assert!(!r.may_pay(&spell(creature, false)));
            assert!(!r.may_pay(&ManaPayment::Ability {
                source: creature,
                subtypes: SubtypeSet::NONE,
                colors: ColorSet::NONE,
                on_battlefield: true,
                equip: false,
                x_cost: false,
            }));
            assert!(!r.may_pay(&ManaPayment::OTHER));
        }
        assert_eq!(plaza.effects(), 0);
        assert_eq!(halfling.effects(), MANA_MAKES_UNCOUNTERABLE);
        assert!(plaza.is_known() && plaza != halfling);
        assert_eq!(ManaRestriction::parse("LegendarySpells".split_whitespace()), Some(plaza));
        assert_eq!(ManaRestriction::parse("LegendarySpells, CantBeCountered".split_whitespace()), Some(halfling));
    }

    /// "If that mana is spent on a Dragon creature spell, it gains haste until end of turn" (CR 106.6; Carnelian Orb of
    /// Dragonkind): it pays for anything, and gives haste only to a creature spell with the subtype.
    #[test]
    fn mana_that_gives_a_subtypes_creature_spells_haste_pays_for_anything() {
        let spell = |types: &[CardType], subtypes: &[Subtype]| ManaPayment::Spell {
            types: TypeSet::of(types),
            subtypes: SubtypeSet::of(subtypes),
            colors: ColorSet::NONE,
            legendary: false,
            mana_value: 3,
            x: false,
            from: ZoneKind::Hand,
            commander: false,
            card: ObjectId::NONE,
            face_down: false,
            x_cost: false,
        };
        let restriction = ManaRestriction::SubtypeGainsHaste(SubtypeSet::of(&[Subtype::Dragon]));
        let dragon = spell(&[CardType::Creature], &[Subtype::Dragon]);
        let goblin = spell(&[CardType::Creature], &[Subtype::Goblin]);
        let kindred = spell(&[CardType::Kindred, CardType::Sorcery], &[Subtype::Dragon]);
        for payment in [dragon, goblin, kindred, ManaPayment::OTHER, ManaPayment::PlayerAbility { x_cost: false }] {
            assert!(restriction.may_pay(&payment));
        }
        assert_eq!(restriction.effects_on(&dragon), MANA_GIVES_HASTE);
        assert_eq!(restriction.effects_on(&goblin), 0);
        assert_eq!(restriction.effects_on(&kindred), 0);
        assert_eq!(restriction.effects_on(&ManaPayment::OTHER), 0);
        assert_eq!(restriction.effects(), MANA_GIVES_HASTE);
        assert!(restriction.effects_ask_payment() && restriction.reads_subtypes_or_colors() && !restriction.limits());
        assert!(!ManaRestriction::GainsHaste.effects_ask_payment() && !ManaRestriction::GainsHaste.limits());
        assert_eq!(ManaRestriction::GainsHaste.effects_on(&goblin), MANA_GIVES_HASTE);
        assert!(restriction.is_known());
        assert_eq!(restriction.name(), "DragonCreatureSpellsGainHaste");
        assert_eq!(ManaRestriction::parse("DragonCreatureSpellsGainHaste".split_whitespace()), Some(restriction));
    }

    /// "Spend this mana only to cast your commander" (CR 106.6, 903.3d; Queen's Diamond): a spell that is the payer's own
    /// commander, and nothing else - not another player's commander, not an ability, not anything that is not casting it.
    #[test]
    fn mana_for_your_commander_pays_for_only_it() {
        let spell = |commander| ManaPayment::Spell {
            types: TypeSet::of(&[CardType::Artifact]),
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            legendary: false,
            mana_value: 4,
            x: false,
            from: ZoneKind::Hand,
            commander,
            card: ObjectId::NONE,
            face_down: false,
            x_cost: false,
        };
        let restriction = ManaRestriction::YourCommander;
        assert!(restriction.may_pay(&spell(true)));
        assert!(!restriction.may_pay(&spell(false)));
        assert!(!restriction.may_pay(&ManaPayment::Ability {
            source: TypeSet::of(&[CardType::Artifact]),
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            on_battlefield: true,
            equip: false,
            x_cost: false,
        }));
        assert!(!restriction.may_pay(&ManaPayment::OTHER));
        assert_eq!(restriction.effects(), 0);
        assert!(restriction.is_known());
        assert_eq!(ManaRestriction::parse("YourCommander".split_whitespace()), Some(restriction));
    }

    /// "Spend this mana only to cast [that card]" (CR 106.6, 400.7; Ice Cauldron): the spell that card became and nothing
    /// else - not another card's spell, not an ability, not anything that is not casting it; and mana limited to no card
    /// pays for nothing.
    #[test]
    fn mana_for_one_card_pays_for_only_its_spell() {
        let spell = |card| ManaPayment::Spell {
            types: TypeSet::of(&[CardType::Instant]),
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            legendary: false,
            mana_value: 1,
            x: false,
            from: ZoneKind::Exile,
            commander: false,
            card,
            face_down: false,
            x_cost: false,
        };
        let restriction = ManaRestriction::Card(ObjectId(7));
        assert!(restriction.may_pay(&spell(ObjectId(7))));
        assert!(!restriction.may_pay(&spell(ObjectId(8))));
        assert!(!restriction.may_pay(&spell(ObjectId::NONE)));
        assert!(!ManaRestriction::Card(ObjectId::NONE).may_pay(&spell(ObjectId::NONE)));
        assert!(!restriction.may_pay(&ManaPayment::Ability {
            source: TypeSet::of(&[CardType::Artifact]),
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            on_battlefield: true,
            equip: false,
            x_cost: false,
        }));
        assert!(!restriction.may_pay(&ManaPayment::OTHER));
        assert_eq!(restriction.effects(), 0);
        assert!(restriction.is_known() && restriction != ManaRestriction::Card(ObjectId(8)));
        assert_eq!(restriction.names_card(), Some(ObjectId(7)));
    }

    /// A restriction by subtype names any number of them, each exactly: the third of three pays for a spell with it, which a
    /// list cut down to two would have left out (CR 106.6, 205.3).
    #[test]
    fn a_subtype_restriction_of_three_subtypes_admits_a_spell_with_the_third() {
        let restriction = ManaRestriction::Subtypes(SubtypeSpells::of_any(&[Subtype::Dragon, Subtype::Omen, Subtype::Elf]));
        let spell = |subtype| ManaPayment::Spell {
            types: TypeSet::of(&[CardType::Creature]),
            subtypes: SubtypeSet::of(&[subtype]),
            colors: ColorSet::NONE,
            legendary: false,
            mana_value: 2,
            x: false,
            from: ZoneKind::Hand,
            commander: false,
            card: ObjectId::NONE,
            face_down: false,
            x_cost: false,
        };
        for subtype in [Subtype::Dragon, Subtype::Omen, Subtype::Elf] {
            assert!(restriction.may_pay(&spell(subtype)), "{subtype:?}");
        }
        assert!(!restriction.may_pay(&spell(Subtype::Human)));
        assert_eq!(restriction.name(), "DragonOrElfOrOmenSpells");
    }

    /// "Spend this mana only to cast Equipment spells or activate equip abilities" (CR 106.6, 702.6a; Ronin, Shadow Stalker):
    /// an Equipment spell, and an equip ability of any source - not another ability of an Equipment, nor an ability of
    /// anything else, nor a spell that is not an Equipment.
    #[test]
    fn equipment_spells_or_equip_abilities() {
        let restriction = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Equipment).or_equip_abilities());
        let artifact = TypeSet::of(&[CardType::Artifact]);
        let spell = |subtypes| ManaPayment::Spell { types: artifact, subtypes, colors: ColorSet::NONE, legendary: false, mana_value: 2, x: false, from: ZoneKind::Hand, commander: false, card: ObjectId::NONE, face_down: false, x_cost: false };
        let ability = |subtypes, equip| ManaPayment::Ability { source: artifact, subtypes, colors: ColorSet::NONE, on_battlefield: true, equip, x_cost: false };
        let equipment = SubtypeSet::of(&[Subtype::Equipment]);
        assert!(restriction.may_pay(&spell(equipment)));
        assert!(!restriction.may_pay(&spell(SubtypeSet::of(&[Subtype::Vehicle]))));
        assert!(restriction.may_pay(&ability(equipment, true)), "an equip ability of an Equipment");
        assert!(restriction.may_pay(&ability(SubtypeSet::NONE, true)), "an equip ability, whatever its source is");
        assert!(!restriction.may_pay(&ability(equipment, false)), "another ability of an Equipment");
        assert!(!restriction.may_pay(&ability(SubtypeSet::NONE, false)));
        assert!(!restriction.may_pay(&ManaPayment::OTHER));
        assert!(!ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Equipment)).may_pay(&ability(equipment, true)), "Equipment spells alone");
        assert_eq!(restriction.name(), "EquipmentSpellsOrEquipAbilities");
        assert!(restriction.is_known() && restriction.reads_subtypes_or_colors());
    }

    /// "Spend this mana only to cast Room spells and unlock doors" (CR 106.6, 709.5e; Smoky Lounge): a Room spell, and the
    /// special action of unlocking a door - not an ability, nor a spell that is not a Room, nor any other special action.
    #[test]
    fn room_spells_and_unlocking_doors() {
        let restriction = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Room).or_unlocking_doors());
        let enchantment = TypeSet::of(&[CardType::Enchantment]);
        let spell = |subtypes| ManaPayment::Spell { types: enchantment, subtypes, colors: ColorSet::NONE, legendary: false, mana_value: 3, x: false, from: ZoneKind::Hand, commander: false, card: ObjectId::NONE, face_down: false, x_cost: false };
        let room = SubtypeSet::of(&[Subtype::Room]);
        assert!(restriction.may_pay(&spell(room)));
        assert!(!restriction.may_pay(&spell(SubtypeSet::NONE)), "an enchantment that is no Room");
        assert!(restriction.may_pay(&ManaPayment::UnlockDoor));
        assert!(!restriction.may_pay(&ManaPayment::OTHER), "another special action");
        assert!(!restriction.may_pay(&ManaPayment::Ability { source: enchantment, subtypes: room, colors: ColorSet::NONE, on_battlefield: true, equip: false, x_cost: false }), "an ability of a Room");
        assert!(!ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Room)).may_pay(&ManaPayment::UnlockDoor), "Room spells alone");
        assert!(!ManaRestriction::ABILITIES.may_pay(&ManaPayment::UnlockDoor), "an unlock is no ability (CR 116.2)");
        assert_eq!(restriction.name(), "RoomSpellsOrUnlockingDoors");
        assert!(restriction.is_known() && restriction.reads_subtypes_or_colors());
    }

    /// "Spend this mana only to cast colorless Eldrazi spells or activate abilities of colorless Eldrazi" (CR 106.6, 105.2c,
    /// 109.2; Eldrazi Temple): a spell that is both colorless and an Eldrazi, and an ability of a permanent that is both -
    /// not a colored Eldrazi (a changeling, or one an effect made colored), not a colorless spell or permanent that is no
    /// Eldrazi, and not an ability of an Eldrazi source that is not on the battlefield (its ruling).
    #[test]
    fn colorless_eldrazi_spells_or_abilities_of_colorless_eldrazi() {
        let restriction = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi).colorless().or_abilities_of_permanents());
        let creature = TypeSet::of(&[CardType::Creature]);
        let eldrazi = SubtypeSet::of(&[Subtype::Eldrazi]);
        let green = ColorSet::of(Color::Green);
        let spell = |subtypes, colors| ManaPayment::Spell { types: creature, subtypes, colors, legendary: false, mana_value: 4, x: false, from: ZoneKind::Hand, commander: false, card: ObjectId::NONE, face_down: false, x_cost: false };
        let ability = |subtypes, colors, on_battlefield| ManaPayment::Ability { source: creature, subtypes, colors, on_battlefield, equip: false, x_cost: false };
        assert!(restriction.may_pay(&spell(eldrazi, ColorSet::NONE)), "a colorless Eldrazi spell");
        assert!(!restriction.may_pay(&spell(eldrazi, green)), "a colored Eldrazi spell");
        assert!(!restriction.may_pay(&spell(SubtypeSet::NONE, ColorSet::NONE)), "a colorless spell that is no Eldrazi");
        assert!(restriction.may_pay(&ability(eldrazi, ColorSet::NONE, true)), "an ability of a colorless Eldrazi");
        assert!(!restriction.may_pay(&ability(eldrazi, green, true)), "an ability of a colored Eldrazi");
        assert!(!restriction.may_pay(&ability(SubtypeSet::NONE, ColorSet::NONE, true)), "an ability of a colorless permanent that is no Eldrazi");
        assert!(!restriction.may_pay(&ability(eldrazi, ColorSet::NONE, false)), "an ability of an Eldrazi card that is not on the battlefield");
        assert!(!restriction.may_pay(&ManaPayment::PlayerAbility { x_cost: false }) && !restriction.may_pay(&ManaPayment::OTHER));
        // Without `colorless`, the color is not asked.
        let any_color = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi).or_abilities_of_permanents());
        assert!(any_color.may_pay(&spell(eldrazi, green)) && any_color.may_pay(&ability(eldrazi, green, true)));
        // So a face's colors are worked out for the advice where this mana is at hand, and not for mana of a subtype alone.
        assert!(restriction.reads_colors() && !any_color.reads_colors() && !ManaRestriction::Subtypes(SubtypeSpells::CHOSEN_TYPE_CREATURE.uncounterable()).reads_colors());
        assert_eq!(restriction.name(), "ColorlessEldraziSpellsOrAbilitiesOfPermanents");
        assert!(restriction.is_known() && restriction.reads_subtypes_or_colors() && restriction.limits());
        assert_eq!(restriction.effects(), 0);
        // The forms no card prints have no word on the wire.
        assert!(!ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi).colorless()).is_known());
        assert!(!ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi).colorless().or_abilities()).is_known());
    }

    /// "Spend this mana only to cast colorless spells" (CR 106.6, 105.2c; Shrine of the Forsaken Gods): any spell that is
    /// colorless as it is on the stack, of any card type and subtype - an artifact, an Eldrazi, a face-down spell - and no
    /// spell with a color, an artifact included; never an ability, even of a colorless source, nor a special action, nor
    /// "unless ... pays".
    #[test]
    fn colorless_spells() {
        let restriction = ManaRestriction::COLORLESS_SPELLS;
        let artifact = TypeSet::of(&[CardType::Artifact]);
        let creature = TypeSet::of(&[CardType::Creature]);
        let spell = |types, subtypes, colors, face_down| ManaPayment::Spell { types, subtypes, colors, legendary: false, mana_value: 4, x: false, from: ZoneKind::Hand, commander: false, card: ObjectId::NONE, face_down, x_cost: false };
        let none = ColorSet::NONE;
        assert!(restriction.may_pay(&spell(artifact, SubtypeSet::NONE, none, false)), "a colorless artifact spell");
        assert!(restriction.may_pay(&spell(creature, SubtypeSet::of(&[Subtype::Eldrazi]), none, false)), "a colorless Eldrazi spell");
        assert!(restriction.may_pay(&spell(creature, SubtypeSet::NONE, none, true)), "a face-down spell");
        assert!(!restriction.may_pay(&spell(artifact, SubtypeSet::NONE, ColorSet::of(Color::Blue), false)), "a blue artifact spell");
        assert!(!restriction.may_pay(&spell(creature, SubtypeSet::of(&[Subtype::Eldrazi]), ColorSet::of(Color::Green), false)), "a green Eldrazi spell");
        assert!(!restriction.may_pay(&ManaPayment::Ability { source: artifact, subtypes: SubtypeSet::NONE, colors: none, on_battlefield: true, equip: false, x_cost: false }), "an ability of a colorless artifact");
        for other in [ManaPayment::PlayerAbility { x_cost: false }, ManaPayment::OTHER, ManaPayment::UnlockDoor, ManaPayment::TurnFaceUp { creature: true, x_cost: false }, ManaPayment::CumulativeUpkeep] {
            assert!(!restriction.may_pay(&other), "{other:?}");
        }
        assert_eq!(restriction.name(), "ColorlessSpells");
        assert_eq!(ManaRestriction::parse(["ColorlessSpells"].into_iter()), Some(restriction));
        assert!(restriction.is_known() && restriction.limits() && restriction.effects() == 0);
        // Its color is worked out for the advice, alone or as a part of a union (Sage of the Unknowable's "a colorless spell
        // or ... an ability"), or a colored spell would be taken for a colorless one.
        assert!(restriction.reads_subtypes_or_colors() && restriction.reads_colors());
        assert!(ManaRestriction::AnyOf(&[ManaRestriction::COLORLESS_SPELLS, ManaRestriction::ABILITIES]).reads_subtypes_or_colors());
        assert!(ManaRestriction::AnyOf(&[ManaRestriction::COLORLESS_SPELLS, ManaRestriction::ABILITIES]).reads_colors());
        assert!(!ManaRestriction::ARTIFACT_SPELLS_OR_ANY_ABILITY.reads_subtypes_or_colors() && !ManaRestriction::FACE_DOWN_SPELLS.reads_subtypes_or_colors());
        assert!(!ManaRestriction::ARTIFACT_SPELLS_OR_ANY_ABILITY.reads_colors() && !ManaRestriction::XCosts.reads_colors());
    }

    /// "Spend this mana only to cast spells" (CR 106.6, 601.2g-h; Klauth, Unrivaled Ancient, Leyline Immersion, Piracy): the
    /// total cost of casting any spell - of every card type, from any zone, face down, with {X} or not, legendary or not, a
    /// commander - and nothing that is not casting a spell: no activated ability, a mana ability's or a player's included
    /// (CR 602.2b, 605.3a), no special action (turning face up, unlocking a door, and the rest `ManaPayment::Other` is: CR
    /// 116.2), no cumulative upkeep, no "unless ... pays" or other cost paid as a spell or ability resolves (CR 118.12).
    #[test]
    fn spells() {
        let restriction = ManaRestriction::SPELLS;
        let spell = |types: &[CardType], from, face_down, x_cost, legendary, commander| ManaPayment::Spell {
            types: TypeSet::of(types),
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            legendary,
            mana_value: 3,
            x: x_cost,
            from,
            commander,
            card: ObjectId::NONE,
            face_down,
            x_cost,
        };
        for types in [
            &[CardType::Instant][..],
            &[CardType::Sorcery],
            &[CardType::Creature],
            &[CardType::Artifact, CardType::Creature],
            &[CardType::Enchantment],
            &[CardType::Planeswalker],
            &[CardType::Battle],
            &[CardType::Kindred, CardType::Instant],
        ] {
            assert!(restriction.may_pay(&spell(types, ZoneKind::Hand, false, false, false, false)), "{types:?}");
        }
        assert!(restriction.may_pay(&spell(&[CardType::Instant], ZoneKind::Graveyard, false, false, false, false)), "a spell cast from a graveyard");
        assert!(restriction.may_pay(&spell(&[CardType::Sorcery], ZoneKind::Exile, false, true, false, false)), "a spell from exile with {{X}}");
        assert!(restriction.may_pay(&spell(&[CardType::Creature], ZoneKind::Hand, true, false, false, false)), "a face-down spell");
        assert!(restriction.may_pay(&spell(&[CardType::Creature], ZoneKind::Command, false, false, true, true)), "a commander");
        // A spell whose card types an effect took away is still a spell being cast.
        assert!(restriction.may_pay(&spell(&[], ZoneKind::Hand, false, false, false, false)), "a spell with no card type");
        let artifact = TypeSet::of(&[CardType::Artifact]);
        for other in [
            ManaPayment::Ability { source: artifact, subtypes: SubtypeSet::NONE, colors: ColorSet::NONE, on_battlefield: true, equip: false, x_cost: false },
            ManaPayment::Ability { source: TypeSet::of(&[CardType::Instant]), subtypes: SubtypeSet::NONE, colors: ColorSet::NONE, on_battlefield: false, equip: false, x_cost: true },
            ManaPayment::PlayerAbility { x_cost: false },
            ManaPayment::OTHER,
            ManaPayment::Other { x_cost: true },
            ManaPayment::UnlockDoor,
            ManaPayment::TurnFaceUp { creature: true, x_cost: false },
            ManaPayment::CumulativeUpkeep,
        ] {
            assert!(!restriction.may_pay(&other), "{other:?}");
        }
        assert_eq!(restriction.name(), "Spells");
        assert_eq!(ManaRestriction::parse(["Spells"].into_iter()), Some(restriction));
        assert!(restriction.is_known() && restriction.limits() && restriction.effects() == 0 && !restriction.reads_subtypes_or_colors());
        // The restrictions of card types keep their meaning: none of them is any spell.
        assert!(!ManaRestriction::ARTIFACT_SPELLS.may_pay(&spell(&[CardType::Sorcery], ZoneKind::Hand, false, false, false, false)));
        assert!(!ManaRestriction::CREATURE_SPELLS_OR_ABILITIES.may_pay(&spell(&[CardType::Instant], ZoneKind::Hand, false, false, false, false)));
        assert_ne!(restriction, ManaRestriction::ARTIFACT_SPELLS);
    }

    /// "Abilities of [type]s" are a permanent's only (CR 109.2), "abilities of [type] sources" a source's in any zone (CR
    /// 109.2c): a creature card's cycling in the hand is paid by Gwenna's mana, not by Castle Garenbrig's (its ruling), nor
    /// Soldevi Machinist's by an artifact card's unearth, nor Smokebraider's by an Elemental card's.
    #[test]
    fn abilities_of_a_type_are_a_permanents_and_of_a_type_source_any_sources() {
        let creature = TypeSet::of(&[CardType::Creature]);
        let artifact = TypeSet::of(&[CardType::Artifact]);
        let elemental = || SubtypeSet::of(&[Subtype::Elemental]);
        let ability = |source, subtypes, on_battlefield| ManaPayment::Ability { source, subtypes, colors: ColorSet::NONE, on_battlefield, equip: false, x_cost: false };
        let spell = |types| ManaPayment::Spell { types, subtypes: SubtypeSet::NONE, colors: ColorSet::NONE, legendary: false, mana_value: 2, x: false, from: ZoneKind::Hand, commander: false, card: ObjectId::NONE, face_down: false, x_cost: false };
        let castle = ManaRestriction::CREATURE_SPELLS_OR_ABILITIES_OF_CREATURES;
        assert!(castle.may_pay(&spell(creature)));
        assert!(!castle.may_pay(&spell(artifact)));
        assert!(castle.may_pay(&ability(creature, SubtypeSet::NONE, true)));
        assert!(!castle.may_pay(&ability(creature, SubtypeSet::NONE, false)));
        assert!(!castle.may_pay(&ability(artifact, SubtypeSet::NONE, true)));
        assert!(!castle.may_pay(&ManaPayment::OTHER));
        let gwenna = ManaRestriction::CREATURE_SPELLS_OR_ABILITIES;
        assert!(gwenna.may_pay(&ability(creature, SubtypeSet::NONE, false)));
        assert!(!gwenna.may_pay(&ability(artifact, SubtypeSet::NONE, false)));
        assert!(gwenna.may_pay(&spell(creature)));
        let artifacts = ManaRestriction::ARTIFACT_SPELLS_OR_ABILITIES_OF_ARTIFACTS;
        assert!(artifacts.may_pay(&spell(artifact)) && artifacts.may_pay(&ability(artifact, SubtypeSet::NONE, true)));
        assert!(!artifacts.may_pay(&ability(artifact, SubtypeSet::NONE, false)) && !artifacts.may_pay(&spell(creature)));
        let soldevi = ManaRestriction::ABILITIES_OF_ARTIFACTS;
        assert!(soldevi.may_pay(&ability(artifact, SubtypeSet::NONE, true)));
        assert!(!soldevi.may_pay(&ability(artifact, SubtypeSet::NONE, false)) && !soldevi.may_pay(&spell(artifact)));
        assert!(ManaRestriction::ARTIFACT_ABILITIES.may_pay(&ability(artifact, SubtypeSet::NONE, false)));
        assert!(ManaRestriction::ABILITIES.may_pay(&ability(TypeSet::NONE, SubtypeSet::NONE, false)));
        let smokebraider = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Elemental).or_abilities_of_permanents());
        assert!(smokebraider.may_pay(&ability(creature, elemental(), true)));
        assert!(!smokebraider.may_pay(&ability(creature, elemental(), false)));
        let flamebraider = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Elemental).or_abilities());
        assert!(flamebraider.may_pay(&ability(creature, elemental(), false)));

        // Purple Dragon Punks: an artifact spell or any ability, whatever its source - not a nonartifact spell (CR 106.6).
        let punks = ManaRestriction::ARTIFACT_SPELLS_OR_ANY_ABILITY;
        assert!(punks.may_pay(&spell(artifact)) && !punks.may_pay(&spell(creature)));
        assert!(punks.may_pay(&ability(creature, elemental(), false)) && punks.may_pay(&ability(TypeSet::NONE, SubtypeSet::NONE, true)));
        assert_eq!(punks.parts(), &[ManaRestriction::ARTIFACT_SPELLS, ManaRestriction::ABILITIES]);
        assert!(punks.is_known() && !ManaRestriction::AnyOf(&[ManaRestriction::ABILITIES]).is_known());
    }

    #[test]
    fn player_ability_does_not_inherit_the_granting_objects_types() {
        assert!(ManaRestriction::ABILITIES.may_pay(&ManaPayment::PlayerAbility { x_cost: false }));
        assert!(!ManaRestriction::CREATURE_ABILITIES.may_pay(&ManaPayment::PlayerAbility { x_cost: false }));
        assert!(!ManaRestriction::ARTIFACT_ABILITIES.may_pay(&ManaPayment::PlayerAbility { x_cost: false }));
        assert!(!ManaRestriction::CREATURE_SPELLS_OR_ABILITIES.may_pay(&ManaPayment::PlayerAbility { x_cost: false }));
    }
}

#[cfg(test)]
mod copiable_tests {
    use super::*;

    /// Every `Obj` holds an `Option<Copiable>`, so a copy's exceptions are packed: the yes-or-no ones and a stated loyalty
    /// take three bytes, and an object pays nothing for them. Each reads back as it was set, a later one over an earlier.
    /// On x86-64 the published i32-stat layout is 176 bytes; the additional keyword bits require a u128 set, whose 16-byte
    /// alignment makes the combined `Option<Copiable>` 192 bytes. A merged permanent's run of other components (`merged`,
    /// CR 702.140e) took the last word. Per-text CDA exclusions use three more bytes (24 bits); 32-bit instance counts cost
    /// four bytes per slot. The subtypes one face alone has (`one_face_subtypes`) are a four-byte key.
    #[test]
    fn copy_exceptions_stay_compact_and_read_back() {
        assert!(std::mem::size_of::<Option<Copiable>>() <= 224, "Option<Copiable> is {} bytes", std::mem::size_of::<Option<Copiable>>());
        let plain = Copiable::of(CardId(1));
        let high_keyword = plain.with_keyword(Keyword::Desertwalk);
        assert!(high_keyword.extra_keywords.has(Keyword::Desertwalk));
        assert!(!high_keyword.extra_keywords.has(Keyword::AssignsDamageByToughness));
        assert!(high_keyword.has_exceptions());
        assert!(!plain.has_exceptions() && plain.legendary_stated().is_none() && plain.stated_loyalty().is_none());
        let ob = plain.nonlegendary().with_loyalty(0);
        assert!(ob.has_exceptions() && !ob.types_stated() && !ob.has_no_cost());
        assert_eq!((ob.legendary_stated(), ob.stated_loyalty()), (Some(false), Some(0)));
        let again = ob.legendary().with_loyalty(-3).costless();
        assert_eq!((again.legendary_stated(), again.stated_loyalty(), again.has_no_cost()), (Some(true), Some(-3), true));
        assert_eq!(again.nonlegendary().legendary_stated(), Some(false));
        // A stated power and toughness, and the faces of a double-faced object (no exception, CR 707.8a), read back.
        assert_eq!((plain.pt(), plain.sized(4, -1).pt()), (None, Some((4, -1))));
        let faces = plain.from_faces(Some(CardId(7)), true);
        assert!(!faces.has_exceptions() && faces.back_up() && !faces.is_own_faces());
        assert_eq!((faces.faces(), faces.from_faces(None, true).faces()), (Some(CardId(7)), None));
        assert!(plain.own_faces_of(CardId(7)).is_own_faces() && !plain.own_faces_of(CardId(7)).has_exceptions());
        assert!(!plain.own_faces_of(CardId(7)).from_faces(Some(CardId(7)), false).is_own_faces());
        // A copy effect's values over both faces are told apart from the object's own, and that is no exception either.
        let over = faces.over_both_faces();
        assert!(over.is_over_both_faces() && !faces.is_over_both_faces() && !over.has_exceptions() && over.back_up());
        assert!(!over.from_faces(Some(CardId(7)), false).is_over_both_faces() && !over.own_faces_of(CardId(7)).is_over_both_faces());
    }

    /// The subtypes one face alone has (`one_face_subtypes`) are an exception, read back as they were set, equal where the sets
    /// are - `Hash` too, whatever was interned first - and an exception that states the creature types or the whole type line
    /// replaces them.
    #[test]
    fn the_subtypes_one_face_alone_has_read_back_and_a_later_exception_replaces_them() {
        use std::hash::BuildHasher;
        let set = |subtypes: &[Subtype]| SubtypesKey::of(SubtypeSet::of(subtypes));
        let with = |subtypes: &[Subtype]| Copiable { one_face_subtypes: set(subtypes), ..Copiable::of(CardId(1)) };
        let both = with(&[Subtype::Zombie, Subtype::Equipment]);
        assert!(both.has_exceptions() && !with(&[]).has_exceptions());
        assert_eq!(set(&[]), SubtypesKey::NONE);
        assert_eq!(both.one_face_subtypes.set(), SubtypeSet::of(&[Subtype::Zombie, Subtype::Equipment]));
        assert_eq!(both, with(&[Subtype::Equipment, Subtype::Zombie]));
        assert_ne!(both, with(&[Subtype::Zombie]));
        let hasher = std::hash::BuildHasherDefault::<std::collections::hash_map::DefaultHasher>::default();
        assert_eq!(hasher.hash_one(both.one_face_subtypes), hasher.hash_one(SubtypeSet::of(&[Subtype::Zombie, Subtype::Equipment])));
        assert_eq!(both.creature_typed(SubtypeSet::of(&[Subtype::Frog])).one_face_subtypes, set(&[Subtype::Equipment]));
        assert_eq!(both.typed(TypeSet::of(&[CardType::Creature]), SubtypeSet::NONE).one_face_subtypes, SubtypesKey::NONE);
    }

    /// A seventh distinct ability added by exceptions to a copy that holds six: not taken, the six and their counts left as
    /// they were, and no panic (it panicked).
    #[test]
    fn a_seventh_exception_ability_is_not_taken_and_nothing_panics() {
        let ability = |index: u8| AbilityRef { card: CardId(7), index };
        let mut six = Copiable::of(CardId(1));
        for index in 0..Copiable::EXTRA_ABILITIES as u8 {
            six = six.with_ability(ability(index));
        }
        six = six.with_ability(ability(0));
        let seventh = six.with_ability(ability(Copiable::EXTRA_ABILITIES as u8));
        assert_eq!(seventh, six, "a full list takes no more");
        assert_eq!(seventh.extra_instances().count(), Copiable::EXTRA_ABILITIES + 1);
    }

    /// An exception's text (`with_text`) is an exception, read by `extra_texts` once for each instance (CR 113.2c) and never
    /// as an ability by `extra_instances`; the abilities around it keep their order.
    #[test]
    fn an_exception_text_is_read_as_a_text_not_an_ability() {
        let first = AbilityRef { card: CardId(7), index: 0 };
        let values = Copiable::of(CardId(1)).with_ability(first).with_text(CardId(9)).with_text(CardId(9));
        assert!(values.has_exceptions() && values.adds_text(CardId(9)) && !values.adds_text(CardId(7)));
        assert!(!values.adds_ability(AbilityRef { card: CardId(9), index: ExtraAbility::TEXT }));
        assert_eq!(values.extra_texts().collect::<Vec<_>>(), [CardId(9), CardId(9)]);
        assert_eq!(values.extra_instances().collect::<Vec<_>>(), [first]);
        assert!(Copiable::of(CardId(1)).with_text(CardId(9)).has_exceptions());
    }

    /// Stage copying itself as Lotus Field, untapped each time by Kiora's Follower with Illusionist's Bracers, can gain
    /// more than 255 instances (CR 113.2c, 707.9a). Counts, and both walks, must preserve them without spending new slots.
    #[test]
    fn repeated_copy_abilities_and_exception_texts_keep_more_than_255_instances() {
        let ability = AbilityRef { card: CardId(7), index: 0 };
        let text = CardId(9);
        let mut values = Copiable::of(CardId(1));
        for n in 1..=512u32 {
            values = values.with_ability(ability).with_text(text);
            assert_eq!(values.extra_abilities[0].instances, n);
            assert_eq!(values.extra_abilities[1].instances, n);
        }
        assert_eq!(values.extra_abilities[2], ExtraAbility::NONE, "repeated instances share a slot");
        assert_eq!(values.extra_instances().collect::<Vec<_>>(), vec![ability; 512]);
        assert_eq!(values.extra_texts().collect::<Vec<_>>(), vec![text; 512]);
        let replaced = values.sized(7, 7).with_text(text);
        assert_eq!(replaced.extra_texts_with_exclusions().collect::<Vec<_>>(),
            std::iter::repeat_n((text, CdaExclusions::PT), 512).chain([(text, CdaExclusions::NONE)]).collect::<Vec<_>>());
        assert_eq!(replaced.extra_instances().count(), 512, "a replacement does not exclude activated abilities");
    }

    /// CR 707.9a, 707.9d: later acquisitions of the same quoted text are not instances of the earlier, excluded CDA.
    #[test]
    fn cda_exclusions_belong_to_each_text_acquisition() {
        let values = Copiable::of(CardId(1)).sized(7, 7).with_text(CardId(9)).colored(ColorSet::of(Color::Black)).with_text(CardId(9));
        assert_eq!(values.excluded_cdas(), CdaExclusions::PT.union(CdaExclusions::COLOR));
        assert_eq!(values.extra_texts_with_exclusions().collect::<Vec<_>>(), [
            (CardId(9), CdaExclusions::COLOR), (CardId(9), CdaExclusions::NONE),
        ]);
        assert_eq!(values.with_text(CardId(9)).extra_texts_with_exclusions().collect::<Vec<_>>(), [
            (CardId(9), CdaExclusions::COLOR), (CardId(9), CdaExclusions::NONE), (CardId(9), CdaExclusions::NONE),
        ]);
        let replaced = values.sized(4, 4);
        assert_eq!(replaced.extra_texts_with_exclusions().collect::<Vec<_>>(), [
            (CardId(9), CdaExclusions::COLOR.union(CdaExclusions::PT)), (CardId(9), CdaExclusions::PT),
        ]);
    }

    /// All six exception slots, including the highest packed bits, keep every exclusion; a new merge clears only the
    /// old merged group's mask after it has been distributed into its components (`rechain_merged`).
    #[test]
    fn every_exception_slot_preserves_all_cda_exclusions() {
        let mut values = Copiable { merged: 1, ..Copiable::of(CardId(1)) };
        for i in 0..Copiable::EXTRA_ABILITIES {
            values = values.with_text(CardId(i as u16 + 10));
        }
        values = values.typed(TypeSet::of(&[CardType::Creature]), SubtypeSet::NONE).colored(ColorSet::of(Color::Black)).sized(4, 4);
        let all = CdaExclusions::TYPES.union(CdaExclusions::COLOR).union(CdaExclusions::PT);
        assert_eq!(values.excluded_cdas(), all);
        assert_eq!(values.merged_excluded_cdas(), all);
        assert_eq!(values.extra_texts_with_exclusions().collect::<Vec<_>>(), (0..Copiable::EXTRA_ABILITIES).map(|i| (CardId(i as u16 + 10), all)).collect::<Vec<_>>());
        let top = values.unmerged();
        assert_eq!(top.merged_excluded_cdas(), CdaExclusions::NONE);
        assert_eq!(top.excluded_cdas(), all);
        assert_eq!(top.extra_texts_with_exclusions().collect::<Vec<_>>(), values.extra_texts_with_exclusions().collect::<Vec<_>>());
    }
}
