//! Computed characteristics (CR 613): what an object is once every continuous effect has been applied.

use cantrip_state::*;
use crate::{CardDef, CardTable};


/// One object's characteristics as the layer system computed them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chars {
    /// The card whose name and printed values it has: its own, or the one it copies.
    pub card: CardId,
    /// Its name: the card's, or the one a copy effect says it has (CR 707.9b).
    pub name: &'static str,
    pub types: TypeSet,
    pub supertypes: Supertypes,
    pub subtypes: SubtypeSet,
    pub colors: ColorSet,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// Its base power: its power as layers 7a and 7b leave it (CR 613.4a, 613.4b; the rulings of the cards that ask), before
    /// what modifies it (7c, counters among them) and what switches it (7d). The layers note it as 7c begins, so it is
    /// settled in the finished characteristics and in a read from 7c on; a static ability's read in an earlier layer finds
    /// the copiable value. `None` where `power` is none for having no power at all (CR 208.3).
    pub base_power: Option<i32>,
    pub keywords: Keywords,
    /// Protection from these colors (CR 702.16a), from instances that remove every Aura with the color (CR 702.16c). The
    /// colors of the instances that spare some Auras are `protection_spared`'s; `protection_colors` is every color.
    pub protection: ColorSet,
    /// Protection whose instances don't remove some Auras (CR 702.16n): Black Ward's "This effect doesn't remove this Aura",
    /// Spectra Ward's "doesn't remove Auras". Protection in every other respect (`protected_from`); only the Aura state-based
    /// action reads what it spares (`protection_removes_aura`).
    pub protection_spared: SparedProtection,
    /// Protection from colorless (CR 702.16a).
    pub protection_colorless: bool,
    /// Protection from players (CR 702.16a): a bit per seat, every seat a game deals (`MAX_SEATS`).
    pub protection_players: u8,
    /// Protection from objects of these card types (CR 702.16a): "protection from creatures", "protection from instants".
    pub protection_types: TypeSet,
    /// Protection from objects with any of these subtypes (CR 702.16a): "protection from Demons and from Dragons", a source
    /// that is a creature of one of those types.
    pub protection_subtypes: SubtypeSet,
    /// Protection from objects with this mana value or more (CR 702.16a): "protection from mana value 3 or greater". With
    /// several, the least covers the others' sources.
    pub protection_mana_value: Option<u32>,
    /// It is a spell on the stack (CR 112.1), not a card or a permanent: what "protection from spells" is about.
    pub spell: bool,
    /// Protection from spells that are one or more colors (CR 702.16a): Emrakul, the Aeons Torn.
    pub protection_colored_spells: bool,
    /// Protection from everything (CR 702.16e): from every source, whatever it is.
    pub protection_everything: bool,
    /// Its "hexproof from [quality]" abilities (CR 702.11d). Each is a hexproof ability (702.11e): what takes hexproof away
    /// takes them, and what lets a player target as though there were no hexproof lets them target past these too.
    pub hexproof_from: HexproofFrom,
    /// How many times it has "attacks each combat if able" (CR 508.1d): each instance of the ability, printed or gained, is a
    /// requirement of its own on a declaration of attackers.
    pub must_attack: u32,
    /// Its total toxic value (CR 702.164b): the sum of the N of every toxic N it has, printed and granted, 0 for none.
    /// Combat damage it deals a player gives that many poison counters as well (CR 702.164c, 120.3g).
    pub toxic: u16,
    /// How many instances of riot it has (CR 702.136b), printed and granted: each one is a replacement of its own as it
    /// enters (CR 702.136a, 614.12), its choice made separately.
    pub riot: u16,
    pub abilities: [Option<AbilityRef>; MAX_ABILITIES],
    /// It has no mana cost (CR 118.6, 707.9b): a copy that says so, whatever the card it copies prints. Its mana
    /// value is 0.
    pub no_cost: bool,
    /// A continuous effect set its name (CR 612.8): it has `name` alone, and none of the names it had (a split card's halves,
    /// a Room's doors).
    pub name_set: bool,
    /// It lost all its abilities in layer 6 (CR 613.1f): its own static abilities apply no more, from the point the loss
    /// applied, and none of the rules its card prints (`Query::lost_all_abilities`). Abilities granted after keep it.
    pub lost_all: bool,
    /// Another's effect set its land subtypes (CR 305.7): it lost the abilities its rules text and copy effects give it,
    /// from the point the effect applied in layer 4 (`set_land_subtypes`).
    pub text_lost: bool,
}

/// The words `id`'s text has now (CR 612): the ones its copiable values changed (a token made by changed text, its printed
/// text, CR 612.4, 707.2), then the text-changing effects on it in the order they apply to its text (`text_changes`).
/// Printed, for nearly every object. An object that has ceased to be itself - changed zones or ceased to exist - has the
/// words it last had (CR 400.7, 113.7a, 608.2h): a fetch land sacrificed to its own ability searches for the land types
/// its text named, and the delayed ability of a High Tide whose "Island" was changed to "Swamp" watches Swamps once High
/// Tide is in the graveyard.
pub fn words(cards: &CardTable, state: &GameState, id: ObjectId) -> Words {
    cantrip_state::seen::read_values(id, cantrip_state::Aspects::VALUES);
    if let Some(last) = state.last_known(id).or_else(|| state.phased_last_known(id)) {
        return last.words;
    }
    current_words(cards, state, id)
}

/// Current words for projected characteristics, separate from a phased-out source's expected-zone information.
pub fn current_words(cards: &CardTable, state: &GameState, id: ObjectId) -> Words {
    let obj = state.obj(id);
    let copy = if obj.face_down_values().is_some() { None } else { obj.copy.as_ref() };
    let base = copy.map_or(Words::NONE, |c| c.words);
    if !state.text_changed {
        return base;
    }
    after(base, text_changes(cards, state, id, cards.current(obj), copy))
}

/// `changes` after the copiable values' words `base`.
fn after(base: Words, changes: Words) -> Words {
    if changes.is_printed() {
        base
    } else if base.is_printed() {
        changes
    } else {
        base.then(changes)
    }
}

/// The text-changing effects on `id` (`EffectKind::ChangeText`, CR 612.1, layer 3) in the order they apply to its text
/// (CR 613.7, 613.8, `Words::ordered`), when `card` is the definition it has and `copy` its copiable values: they are judged
/// on the words of that text (`CardTable::text_words`) as the copiable values' words make them, and apply after those
/// (CR 612.4, 707.2: a token's text is what the text that made it said, its printed text, no change in the order). The one
/// order of an object's text changes: `current_words` reads its words through it, and the layers change its type line and
/// the words of its printed keywords with it in layer 3 (CR 613.1c), so the two never read the object two ways.
///
/// Free in a game with no text change, and nearly so for an object with one, or with changes none of which could depend
/// on another (none's word is another's): the text is read only where the order could turn on it.
pub fn text_changes(cards: &CardTable, state: &GameState, id: ObjectId, card: CardId, copy: Option<&Copiable>) -> Words {
    if !state.text_changed {
        return Words::NONE;
    }
    let mut first = None;
    let mut changes: Vec<(u32, Word, Word)> = Vec::new();
    for e in &state.effects {
        if let EffectKind::ChangeText { from, to } = e.kind
            && e.affected == id
        {
            match first {
                None => first = Some((e.timestamp, from, to)),
                Some(one) => {
                    if changes.is_empty() {
                        changes.push(one);
                    }
                    changes.push((e.timestamp, from, to));
                }
            }
        }
    }
    let Some((_, from, to)) = first else { return Words::NONE };
    if changes.is_empty() {
        return Words::NONE.changed(from, to);
    }
    // CR 613.7: timestamp order, the effects made at once in the order made.
    changes.sort_by_key(|&(timestamp, _, _)| timestamp);
    let pairs: Vec<(Word, Word)> = changes.iter().map(|&(_, from, to)| (from, to)).collect();
    // A change can wait only for one whose word is its own or makes its own (`Words::ordered`).
    let could_wait = pairs.iter().enumerate().any(|(i, a)| pairs.iter().enumerate().any(|(j, b)| i != j && (a.0 == b.0 || a.0 == b.1)));
    if !could_wait {
        return pairs.iter().fold(Words::NONE, |words, &(from, to)| words.changed(from, to));
    }
    let obj = state.obj(id);
    Words::NONE.ordered(cards.text_words(state, obj, card, copy), &pairs)
}

/// The card types an object of `def` has with copiable values `copy` (CR 707.2): the card's, or those a copy effect's
/// exception states instead ("except it's a 6/6 green Dinosaur creature", CR 707.9b, 205.1a; an instant or sorcery stays one),
/// with those an exception adds. One that states its creature types alone ("except it's a 4/4 black Zombie") leaves them. What
/// the layers start an object from (`cantrip_rules::layers`).
pub fn copiable_types(def: &CardDef, copy: Option<&Copiable>) -> TypeSet {
    let Some(c) = copy else { return def.types };
    TypeSet(kept_types(def, c).0 | c.extra_types.0)
}

/// The card types of `def`'s own the copy exceptions of `c` leave it (CR 205.1a): all of them, or, where one states its card
/// types, an instant's or sorcery's alone.
fn kept_types(def: &CardDef, c: &Copiable) -> TypeSet {
    if c.types_stated() { TypeSet(def.types.0 & TypeSet::of(&[CardType::Instant, CardType::Sorcery]).0) } else { def.types }
}

/// The subtypes of the type line an object of `def` has with copiable values `copy` (CR 707.2, 612.1): the card's, as the
/// copiable values' words make them (CR 612.4), or, where a copy effect's exception states the card types instead ("except
/// it's a 6/6 green Dinosaur creature", CR 707.9b), an instant's or sorcery's spell types alone, or, where it states the creature
/// types alone ("except it's a 4/4 black Zombie", CR 205.1a), all but its creature types; and those an exception adds that correspond
/// to a card type it has (`copiable_types`) - CR 205.3d, 707.9b: one that corresponds to none is not gained, and is not
/// part of its copiable values (a Glasspool Mimic that copies a crewed Vehicle is no Shapeshifter Rogue, even once it is
/// crewed itself, its ruling). What the layers start an object from, and the type line its text changes are judged on
/// (`text_changes`).
pub fn copiable_subtypes(def: &CardDef, copy: Option<&Copiable>) -> SubtypeSet {
    let Some(c) = copy else { return def.subtypes };
    let kept = if c.types_stated() {
        if def.types.0 & TypeSet::of(&[CardType::Instant, CardType::Sorcery]).0 != 0 {
            def.subtypes.iter().filter(|s| !s.is_creature_type()).fold(SubtypeSet::NONE, SubtypeSet::with)
        } else {
            SubtypeSet::NONE
        }
    } else if c.creature_types_stated() {
        c.words.subtypes(def.subtypes).minus(SubtypeSet::CREATURE_TYPES)
    } else {
        c.words.subtypes(def.subtypes)
    };
    let all = corresponding(c.extra_subtypes, copiable_types(def, copy)).union(kept);
    // Those only one of its faces gained are that face's by its own card types (`Copiable::one_face_subtypes`).
    if c.one_face_subtypes.is_empty() { all } else { corresponding(c.one_face_subtypes.set(), kept_types(def, c)).union(all) }
}

/// The subtypes of `set` that correspond to one of `types` (CR 205.3d).
fn corresponding(set: SubtypeSet, types: TypeSet) -> SubtypeSet {
    set.iter().filter(|s| s.card_types().0 & types.0 != 0).fold(SubtypeSet::NONE, SubtypeSet::with)
}

/// `values` as a copy of them has them, without the subtypes their exceptions couldn't give (CR 205.3d, 707.9b: "an object
/// can't gain a subtype that doesn't correspond to one of that object's types", so it is no part of their copiable values and
/// no later exception's card type brings it back): Glasspool Mimic as a copy of a Vehicle is no Shapeshifter Rogue, and
/// Applied Geometry's Fractal creature copy of that Mimic is none either. `faces` are the definitions the values are over:
/// both of a double-faced object's own faces, each judged by itself (CR 707.8a), or the one definition they copy. A
/// subtype every face gained stays an exception over all of them, one that only one face gained becomes that face's
/// (`Copiable::one_face_subtypes`), and one that none did is gone.
///
/// Judged of the copiable values alone: a card type an effect gives or takes in the layers (a crewed Vehicle's, an animated
/// land's) is no part of them and counts for nothing (CR 707.2). Done as the values are taken for the next copy
/// (`Query::copiable_values`), where the exceptions that made them are all in and the next one's none, so the order one
/// exception names its types in never decides it.
pub fn settled_subtypes(values: Copiable, faces: &[&CardDef]) -> Copiable {
    if values.extra_subtypes.is_empty() && values.one_face_subtypes.is_empty() {
        return values;
    }
    let named = values.extra_subtypes.union(values.one_face_subtypes.set());
    // What each face has of them: those it gained, as it reads them.
    let gained = faces.iter().map(|def| {
        corresponding(values.extra_subtypes, copiable_types(def, Some(&values))).union(corresponding(values.one_face_subtypes.set(), kept_types(def, &values)))
    });
    let (mut every, mut any) = (named, SubtypeSet::NONE);
    for face in gained {
        every = every.minus(named.minus(face));
        any = any.union(face);
    }
    Copiable { extra_subtypes: every, one_face_subtypes: SubtypesKey::of(any.minus(every)), ..values }
}

/// Whether `id`, about to enter the battlefield, is a permanent spell becoming the permanent it becomes as it resolves
/// (CR 608.3), whose effects on it are those that permanent keeps (CR 400.7a):
/// - a card's spell on the stack whose own resolution is under way (a `FrameKind::Resolve` of its stack item in the agenda,
///   on the stack still or just taken off it): a permanent spell resolving (CR 608.3a), a bestowed Aura spell that
///   resolves as a creature spell (CR 702.103e, 608.3b), a mutating spell that does not merge (CR 608.3b). Not a spell
///   an effect puts onto the battlefield from the stack (Desertion's), a new object that keeps none of them (CR 400.7);
/// - or the token a copy of a permanent spell becomes (CR 608.3f), not yet in any zone, which the copy's effects were carried
///   to as it was made (`ops::token_entries`, for `ops::resolve_copy_as_token` alone): no other effect can name an
///   object not yet made (CR 611.2c), so a token an effect creates has none.
///
/// The one answer for whatever judges or makes the entering object (`ops::arrive`), its guards, and `words_for_entry`.
pub fn enters_as_spell(state: &GameState, id: ObjectId) -> bool {
    let obj = state.obj(id);
    if obj.token {
        return obj.zone.is(ZoneKind::Gone);
    }
    if !obj.zone.is(ZoneKind::Stack) {
        return false;
    }
    // Its stack item: on the stack, or the last it had there if its resolution has taken it off (`GameState::left_stack`).
    let item = state.stack.iter().find(|i| i.kind == StackKind::Spell && i.object == id).or_else(|| state.left_stack(id));
    item.is_some_and(|item| state.agenda.iter().any(|frame| matches!(frame.kind, FrameKind::Resolve { serial } if serial == item.serial)))
}

/// The words of the permanent as it would enter: its prospective copy values, then the text changes it carries as a
/// permanent spell (CR 400.7a, `enters_as_spell`), as every effect that changes its characteristics carries
/// (`ops::carry_effects`), never its old copy's words twice, in the order they apply to the text it enters with
/// (`text_changes`). Other old-zone text changes do not affect the new object.
pub fn words_for_entry(cards: &CardTable, state: &GameState, entering: &crate::Entering) -> Words {
    cantrip_state::seen::everything();
    let obj = state.obj(entering.object);
    let copy = if obj.face_down_values().is_some() { None } else { entering.copy.or(obj.copy) };
    let base = copy.map_or(Words::NONE, |c| c.words);
    if !state.text_changed || state.effects.is_empty() || !enters_as_spell(state, entering.object) {
        return base;
    }
    // The definition it enters with (`CardTable::current`, with the prospective copy values): a face-down one has its
    // face-down values', no text at all (CR 708.2a).
    let card = match (obj.face_down_values(), copy) {
        (Some(values), _) => values,
        (None, Some(c)) if !obj.own_faces(&c) => c.card,
        _ => cards.face(obj.card, obj.transformed),
    };
    let card = if obj.bestowed { cards.bestowed_as(obj, card) } else { card };
    after(base, text_changes(cards, state, entering.object, card, copy.as_ref()))
}

/// The copy values of a token of `card` (`def`) that a text with `words` makes (CR 612.4, 707.2): the colors and subtypes
/// the changed text names, and the name of a token named for its subtypes (CR 111.4, 612.2a). `None` for printed words: the
/// token is its definition. A double-faced token's own definition (an Incubator, CR 111.10i) keeps both faces, each under
/// the changed words. What a token creation is made with (`ops::create_tokens`), and what a replacement effect that makes
/// a token instead, or as well, sets with it (`Query::token_copy`, `TokenCreation::copy`).
pub fn token_values(def: &CardDef, card: CardId, words: Words) -> Option<Copiable> {
    if words.is_printed() {
        return None;
    }
    let values = Copiable { words, name: def.token_name_under(words), ..Copiable::of(card) };
    Some(if def.back.is_some() { values.own_faces_of(card) } else { values })
}

thread_local! {
    /// While the layers work out which object put each ability of one object's there (`noting_lent`): the abilities a
    /// physical donor lent it (`Chars::grant_ability_lent`), by the characteristics they went into, their slot and the
    /// lending.
    static LENT: std::cell::RefCell<Option<Vec<(usize, usize, Lent)>>> = const { std::cell::RefCell::new(None) };
}

/// Runs `f`, noting which slots of the characteristics at `chars` (an address) an ability lent by a physical donor filled
/// (`Chars::grant_ability_lent`), with the lending: what the layers keep in the acquisition of an ability another object
/// lent (`Acquired::lent`, CR 607.5: Agatha's Soul Cauldron, Koh, the Face Stealer), read only while they work it out, so
/// no characteristics carry it.
pub fn noting_lent(chars: usize, f: impl FnOnce()) -> Vec<(usize, Lent)> {
    let outer = LENT.with(|l| l.replace(Some(Vec::new())));
    f();
    let lent = LENT.with(|l| l.replace(outer)).unwrap_or_default();
    lent.into_iter().filter(|&(at, _, _)| at == chars).map(|(_, slot, lent)| (slot, lent)).collect()
}

impl Chars {
    /// What a player has of an object's characteristics: nothing, until their protection is written on it (CR 702.16,
    /// `PlayerProtectionRule::apply`). Only its protection is ever read.
    pub const PLAYER: Chars = Chars {
        card: CardId(0),
        name: "",
        types: TypeSet::NONE,
        supertypes: Supertypes { basic: false, legendary: false, snow: false, world: false },
        subtypes: SubtypeSet::NONE,
        colors: ColorSet::NONE,
        power: None,
        toughness: None,
        base_power: None,
        keywords: Keywords::NONE,
        protection: ColorSet::NONE,
        protection_spared: SparedProtection::NONE,
        protection_colorless: false,
        protection_players: 0,
        protection_types: TypeSet::NONE,
        protection_subtypes: SubtypeSet::NONE,
        protection_mana_value: None,
        spell: false,
        protection_colored_spells: false,
        protection_everything: false,
        hexproof_from: HexproofFrom::NONE,
        must_attack: 0,
        toxic: 0,
        riot: 0,
        abilities: [None; MAX_ABILITIES],
        no_cost: true,
        name_set: false,
        lost_all: false,
        text_lost: false,
    };

    /// Gives one ability with its physical donor, lent for as long as that object exists (`Lent::of`), preserving equal
    /// definitions as independent instances.
    pub fn grant_ability_from(&mut self, ability: AbilityRef, origin: ObjectId) {
        self.grant_ability_lent(ability, Lent::of(origin));
    }

    /// Gives one ability another object lends (`Lent`): an instance of its own (CR 113.2c), and with the other abilities of
    /// the same lending, a linked group of its own (CR 607.5). With every slot taken it is given no more.
    pub fn grant_ability_lent(&mut self, ability: AbilityRef, lent: Lent) {
        if let Some(slot) = self.abilities.iter().position(Option::is_none) {
            self.abilities[slot] = Some(ability);
            if lent.is_some() {
                let at = self as *const Chars as usize;
                LENT.with(|l| {
                    if let Some(noted) = l.borrow_mut().as_mut() {
                        noted.push((at, slot, lent));
                    }
                });
            }
        }
    }
    /// The complete characteristics `last` kept (CR 400.7, 608.2h): expected-zone information, including a spell as it
    /// became cast (601.2i) and a permanent just before phasing out (702.26b).
    pub fn as_known(mut self, last: &LastKnown) -> Chars {
        self.card = last.card;
        self.name = last.name;
        self.name_set = last.name_set;
        self.supertypes = last.supertypes;
        self.no_cost = last.no_cost;
        self.types = last.types;
        self.subtypes = last.subtypes;
        self.colors = last.colors;
        self.power = last.power;
        self.toughness = last.toughness;
        self.base_power = last.base_power;
        self.keywords = last.keywords;
        self.toxic = last.toxic;
        // What an instance spares matters to an Aura attached to it alone (CR 702.16n), never to what was: its last-known
        // protection is every quality it had (`ops::last_known_from`).
        self.protection = last.protection;
        self.protection_spared = SparedProtection::NONE;
        self.protection_colorless = last.protection_colorless;
        self.protection_players = last.protection_players;
        self.protection_types = last.protection_types;
        self.protection_subtypes = last.protection_subtypes;
        self.protection_mana_value = last.protection_mana_value;
        self.spell = last.spell;
        self.protection_colored_spells = last.protection_colored_spells;
        self.protection_everything = last.protection_everything;
        self.hexproof_from = last.hexproof_from;
        self.must_attack = last.must_attack;
        self.abilities = last.abilities;
        self
    }

    pub fn is(&self, t: CardType) -> bool {
        self.types.has(t)
    }

    /// "With power greater than its base power": Kutzil, Malamet Exemplar, Ms. Marvel, Elastic Ally and Baird, Argivian
    /// Recruiter print it. An object with no power has neither.
    pub fn power_above_base(&self) -> bool {
        matches!((self.power, self.base_power), (Some(power), Some(base)) if power > base)
    }

    pub fn has(&self, k: Keyword) -> bool {
        self.keywords.has(k)
    }

    /// Whether it has any protection (CR 702.16a) - a quality `protected_from` or `protected_from_by` reads: from a color,
    /// colorless, a player, a card type, colored spells or everything.
    pub fn has_protection(&self) -> bool {
        self.protection_reads_source() || self.protection_players != 0 || self.protection_everything
    }

    /// Whether some of its protection is from a characteristic of the source (CR 702.16a), which only the source's own
    /// characteristics answer: not from a player or from everything alone (`protected_from_all_of`).
    pub fn protection_reads_source(&self) -> bool {
        !self.protection.is_empty()
            || !self.protection_spared.is_empty()
            || self.protection_colorless
            || self.protection_types != TypeSet::NONE
            || self.protection_subtypes != SubtypeSet::NONE
            || self.protection_mana_value.is_some()
            || self.protection_colored_spells
    }

    /// Whether its protection covers every source `controller` controls, whatever its characteristics: from everything (CR
    /// 702.16j) or from that player (CR 702.16k).
    pub fn protected_from_all_of(&self, controller: PlayerId) -> bool {
        self.protection_everything || self.protection_players & (1 << controller.0) != 0
    }

    /// Whether its protection covers a source with these characteristics (CR 702.16a): a color it is protected
    /// from, colorless, a card type, a subtype, or a mana value. `mana_value` is the source's, worked out only when
    /// the protection reads it.
    pub fn protected_from(&self, source: &Chars, mana_value: impl FnOnce() -> u32) -> bool {
        self.covers(self.protection_colors(), self.protection_card_types(), source, mana_value)
    }

    /// Whether protection from `colors` and `types` and its other qualities covers `source` (CR 702.16a).
    fn covers(&self, colors: ColorSet, types: TypeSet, source: &Chars, mana_value: impl FnOnce() -> u32) -> bool {
        self.protection_everything
            || colors.intersects(source.colors)
            || (self.protection_colorless && source.colors.is_empty())
            || types.0 & source.types.0 != 0
            || self.protection_subtypes.intersects(source.subtypes)
            || self.protection_mana_value.is_some_and(|least| mana_value() >= least)
            || (self.protection_colored_spells && source.spell && !source.colors.is_empty())
    }

    /// Whether its protection covers a source with these characteristics controlled by `controller` (CR 702.16a):
    /// its colors, colorless, or the player controlling it.
    pub fn protected_from_by(&self, source: &Chars, mana_value: impl FnOnce() -> u32, controller: PlayerId) -> bool {
        self.protected_from(source, mana_value) || self.protection_players & (1 << controller.0) != 0
    }

    /// Whether its protection puts the Aura `aura`, with these characteristics and controlled by `controller`, into its
    /// owner's graveyard as a state-based action (CR 702.16c, 704.5m): `protected_from_by`, less the instances that don't
    /// remove it (CR 702.16n) - another instance from the same quality still does.
    pub fn protection_removes_aura(&self, aura: ObjectId, source: &Chars, mana_value: impl FnOnce() -> u32, controller: PlayerId) -> bool {
        let (colors, types) = self.protection_spared.removing(aura);
        self.covers(ColorSet(self.protection.0 | colors.0), TypeSet(self.protection_types.0 | types.0), source, mana_value)
            || self.protection_players & (1 << controller.0) != 0
    }

    /// Every color it has protection from (CR 702.16a), whichever Auras the instances remove.
    pub fn protection_colors(&self) -> ColorSet {
        ColorSet(self.protection.0 | self.protection_spared.colors().0)
    }

    /// Every card type it has protection from (CR 702.16a), whichever Auras the instances remove.
    pub fn protection_card_types(&self) -> TypeSet {
        TypeSet(self.protection_types.0 | self.protection_spared.types().0)
    }

    /// Protection from `colors` and `types` that doesn't remove `spares` (CR 702.16n, layer 6): "Enchanted creature has
    /// protection from black. This effect doesn't remove this Aura."
    pub fn protect_sparing(&mut self, colors: ColorSet, types: TypeSet, spares: Spares) {
        self.protection_spared.add(colors, types, spares);
    }

    /// Protection from mana value `least` or greater (CR 702.16a, layer 6), beside any it has (CR 702.16j): a source covered
    /// by any instance has a mana value at least the least of them, so the least is the whole of what they cover together.
    pub fn protect_from_mana_value_at_least(&mut self, least: u32) {
        self.protection_mana_value = Some(self.protection_mana_value.map_or(least, |had| had.min(least)));
    }

    /// "Loses all abilities" (CR 613.1f): every ability it has now goes, keywords, protections and "hexproof from"
    /// included. What is granted after it, in timestamp order, it keeps (CR 613.7).
    pub fn lose_all_abilities(&mut self) {
        self.clear_abilities();
        self.lost_all = true;
    }

    fn clear_abilities(&mut self) {
        self.keywords = Keywords::NONE;
        self.protection = ColorSet::NONE;
        self.protection_spared = SparedProtection::NONE;
        self.protection_colorless = false;
        self.protection_players = 0;
        self.protection_types = TypeSet::NONE;
        self.protection_subtypes = SubtypeSet::NONE;
        self.protection_mana_value = None;
        self.protection_colored_spells = false;
        self.protection_everything = false;
        self.hexproof_from = HexproofFrom::NONE;
        self.must_attack = 0;
        self.toxic = 0;
        self.riot = 0;
        self.abilities = [None; MAX_ABILITIES];
    }

    /// "[This land] is a [basic land type]" (CR 305.7, layer 4): an effect that sets a land's subtype to basic land
    /// types. It has `types`' land types and no other (its other subtypes, an animated land's creature types, stay), and it
    /// loses the abilities its rules text and copy effects give it - every ability it has in layer 4, before any effect
    /// grants one in layer 6. The mana ability of each basic land type follows from the type in layer 6 (CR 305.6), and
    /// abilities other effects grant come after. Its card types and supertypes are not changed. For a static ability made
    /// with `sets_land_subtypes`, whose `apply` this is, and for a resolved effect's `EffectKind::SetLandType`, which the layers
    /// apply with it: the layers read that flag to know which lands lost their rules
    /// text, and so which of their static abilities, replacement effects and other printed rules no longer apply.
    /// Called from any other static ability, the land would lose the abilities among its abilities but keep those rules.
    /// Nothing for an object that is not a land: land types belong to lands (CR 205.3d).
    pub fn set_land_subtypes(&mut self, types: SubtypeSet) {
        if !self.is(CardType::Land) {
            return;
        }
        self.subtypes = self.subtypes.minus(SubtypeSet::LAND_TYPES).union(types);
        self.clear_abilities();
        self.text_lost = true;
    }

    /// The most creatures that may block it (CR 509.1b): one for "can't be blocked by more than one creature", otherwise
    /// any number (`usize::MAX`: any count of creatures there can be). With a minimum above it (menace as well), it can't be
    /// blocked at all.
    pub fn maximum_blockers(&self) -> usize {
        if self.has(Keyword::CantBeBlockedByMoreThanOne) { 1 } else { usize::MAX }
    }

    /// The fewest creatures that may block it (CR 509.1b): menace's two, "except by three or more creatures"'s three,
    /// otherwise one. A creature blocked by fewer, but at least one, is not blocked legally.
    pub fn minimum_blockers(&self) -> usize {
        if self.has(Keyword::CantBeBlockedExceptByThreeOrMore) {
            3
        } else if self.has(Keyword::Menace) {
            2
        } else {
            1
        }
    }

    pub fn has_subtype(&self, s: Subtype) -> bool {
        self.subtypes.has(s)
    }

    pub fn abilities(&self) -> impl Iterator<Item = AbilityRef> + '_ {
        self.abilities.iter().flatten().copied()
    }

    /// Which instance of its ability the `nth` of `abilities()` is: how many before it are that same ability (0 for the
    /// first). Two instances of one ability work apart where the rules say so (CR 702.154d, `Event::PaidToAttack`).
    pub fn instance(&self, nth: usize) -> u8 {
        let Some(this) = self.abilities().nth(nth) else { return 0 };
        u8::try_from(self.abilities().take(nth).filter(|a| *a == this).count()).unwrap_or(u8::MAX)
    }

    pub fn ability_count(&self) -> usize {
        self.abilities.iter().flatten().count()
    }
}
