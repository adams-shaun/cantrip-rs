//! Characteristics (CR 613), computed when asked: the copiable values (layer 1, CR 707), then the continuous
//! effects that apply to the object in timestamp order or as they depend on each other (CR 613.7, 613.8), then counters
//! (layer 7c).
//!
//! Characteristics are not cached per object: a game has a few dozen objects and a handful of effects. What is shared
//! is what does not depend on the object: a card's own values (`CardTable::printed`) and the list of static-ability
//! sources, found once per position (`GameState::epoch`, which every write and undo moves).
//!
//! Every entry point takes the event history beside the state (`log`): a static ability's condition may ask about the
//! past ("as long as you've lost life this turn", `LayerQuery::history`), and its effect is not locked in (CR 611.3a), so it
//! is read afresh with everything else. Recording an event does not move the epoch, and nothing cached here depends on the
//! history: which permanents have static abilities is a question of the state alone.

use cantrip_api::footprint::{Acts, Footprint};
use cantrip_api::*;
use cantrip_state::{CdaExclusions, ContinuousEffect, RetainedStatic, StaticDefinition};

pub fn chars(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId) -> Chars {
    chars_before(cards, state, log, id, Layer::End)
}

/// Expected-zone source information (CR 113.7a, 608.2h, 702.15c): a phased-out permanent is read as it most recently
/// existed phased in. `chars` remains the live projected calculation; phase-in drops this snapshot link.
pub fn source_chars(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId) -> Chars {
    match state.phased_last_known(id) {
        Some(last) => initial(cards, last.card, None).as_known(last),
        None => chars(cards, state, log, id),
    }
}

/// How many threads are working out an object's abilities' givers now (`ability_givers`): read first, so the layers pay one
/// relaxed load per entry for the watching the rest of the time.
static WATCHING: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

thread_local! {
    /// The object whose abilities' givers are being worked out (`ability_givers`), `ObjectId::NONE` the rest of the time.
    static WATCHED: std::cell::Cell<ObjectId> = const { std::cell::Cell::new(ObjectId::NONE) };
    /// For each of the watched object's ability slots, the object whose effect put the ability there.
    static GIVERS: std::cell::Cell<[Giver; cantrip_state::MAX_ABILITIES]> = const { std::cell::Cell::new([Giver::NONE; cantrip_state::MAX_ABILITIES]) };
}

/// What gave an object one of its abilities (`ability_givers`): the other object whose effect did, and the effect, by how
/// the object acquired the ability (CR 607.5). `Giver::NONE` for one of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Giver {
    pub object: ObjectId,
    pub acquired: Acquired,
    /// The entry of the layers that put the ability there, its object and its effect, even where linked abilities count it
    /// as of the object's own text (an effect of its own giving it an ability printed within that text, CR 607.1a): whose
    /// text the ability is (`granted_words`). `ObjectId::NONE` and `Acquired::OWN` for one no entry gave.
    pub from: ObjectId,
    /// The effect, as it is named before the object lost any of what it gives (`GivenAbility::by`).
    pub by: Acquired,
    /// `by` as limits know the ability now (`GameState::named`).
    pub named: Acquired,
    /// The timestamp of the entry that put it there (CR 613.7a), which orders it and names nothing.
    pub timestamp: u32,
    /// With `worded`, the words of the text the ability is printed in, where they are not its giver's: for one a donor lent, as
    /// the donor had it when the layers lent it (`lent_words`); for one put there by a static ability an effect gave its object,
    /// that static ability's (`given_text`), whose text quotes it (CR 612.3).
    pub words: WordsKey,
    pub worded: bool,
    pub static_grant: bool,
}

impl Giver {
    pub const NONE: Giver = Giver { object: ObjectId::NONE, acquired: Acquired::OWN, from: ObjectId::NONE, by: Acquired::OWN, named: Acquired::OWN, timestamp: 0, words: WordsKey::PRINTED, worded: false, static_grant: false };

    /// The giver `object`'s effect `acquired` is, applied at `timestamp`, which put the ability there.
    const fn entry(object: ObjectId, acquired: Acquired, timestamp: u32) -> Giver {
        Giver { object, acquired, from: object, by: acquired, named: acquired, timestamp, words: WordsKey::PRINTED, worded: false, static_grant: false }
    }

    /// The giver of a resolved effect that gave an object an ability (`EffectKind::AddAbility`): its source, as the effect's
    /// entry gives it (`GEntry::giver`).
    fn of_effect(e: &ContinuousEffect) -> Giver {
        Giver::entry(e.source, Acquired { by: AcquiredBy::Grant, stamp: e.timestamp, ..Acquired::OWN }, e.timestamp)
    }

    /// Which instance of the ability it is (CR 113.2c), as a limit of the ability ("only once each turn") counts it and a state
    /// trigger is held back, `text` being how its object acquired the text it has (`GameState::copy_acquired`): the text's - its own, or
    /// each copy effect's anew (Lazav, the Multifarious's ruling: "copying that card a second time will allow you to activate the
    /// new instance of that ability") - for one of that text, else the effect's that gave it, even where linked abilities count it as
    /// of the object's own text (`from`).
    fn instance(&self, text: Acquired) -> Acquired {
        if self.from == ObjectId::NONE { text } else { self.named }
    }
}

/// Whether `ability` is of the text an object whose characteristics are `chars` has (CR 607.1, 607.1a-b): the card's it is
/// now, its face's or a copy effect's, read as a whole card (`CardTable::linked_card`).
fn own_text(cards: &CardTable, chars: &Chars, ability: AbilityRef) -> bool {
    cards.linked_card(ability.card) == cards.linked_card(chars.card)
}

/// `ability`, an ability `giver` gave `holder`, as linked abilities know it (CR 607.1, 607.5): of its card's text, acquired
/// by that effect - or, given by none, or by an effect of `holder`'s own and printed within its text (CR 607.1a), of the
/// text `holder` has, as `ability_givers` counts it (`acquired`).
fn given_ability(cards: &CardTable, state: &GameState, holder: ObjectId, ability: AbilityRef, giver: Giver) -> Linked {
    let text = cards.linked_card(ability.card);
    // One another object lent is that lending's, even of a card of the same name as `holder`'s (CR 607.5).
    let own = giver.object == ObjectId::NONE || (giver.object == holder && giver.by.donor == ObjectId::NONE && text == cards.linked_to(state, holder).text);
    let acquired = if own { state.copy_acquired(holder, text) } else { state.named(holder, text, giver.by, ability) };
    Linked { object: holder, text, acquired }
}

/// For each of `id`'s abilities (`Chars::abilities`, slot for slot), the other object whose effect gave it the ability (CR
/// 113.2c, 613.1f): the static ability's source (Chromatic Lantern, an Equipment), or the source of the resolved spell or
/// ability that did; `ObjectId::NONE` for one of its own (printed, copied, its own static's, a basic land type's). Its
/// characteristics are worked out again, watching each entry of layer 6 that applies to it: asked only of an object that has
/// an ability another card's, which is rare, so nothing is paid for it the rest of the time.
pub fn ability_givers(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId) -> [Giver; cantrip_state::MAX_ABILITIES] {
    /// Ends the watch however `chars` returns, a panic included, so the layers never go on paying for it.
    struct Watch(ObjectId);
    impl Drop for Watch {
        fn drop(&mut self) {
            WATCHING.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            WATCHED.with(|w| w.set(self.0));
        }
    }
    GIVERS.with(|g| g.set([Giver::NONE; cantrip_state::MAX_ABILITIES]));
    let watch = Watch(WATCHED.with(|w| w.replace(id)));
    WATCHING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    // Abilities are settled by layer 6: the layers after it give and take none.
    let chars = chars_before(cards, state, log, id, Layer::PtDefine);
    drop(watch);
    named(cards, state, id, &chars, GIVERS.with(|g| g.get()))
}

/// `givers`, of the abilities `id` has in `chars`, each with how linked abilities and limits know the ability: one the object lost
/// and has again is another than the effect gave it before (CR 607.5, `GameState::given`).
fn named(cards: &CardTable, state: &GameState, id: ObjectId, chars: &Chars, mut givers: [Giver; cantrip_state::MAX_ABILITIES]) -> [Giver; cantrip_state::MAX_ABILITIES] {
    if state.given.is_empty() {
        return givers;
    }
    for slot in 0..givers.len() {
        let (Some(ability), by) = (chars.abilities[slot], givers[slot].by) else { continue };
        if by.by != AcquiredBy::Grant {
            continue;
        }
        let named = state.named(id, cards.linked_card(ability.card), by, ability);
        let giver = &mut givers[slot];
        giver.named = named;
        if giver.object != ObjectId::NONE {
            giver.acquired = named;
        }
    }
    givers
}

/// The abilities effects give `id` now, slot for slot, each by the effect as it is named before the object lost any of what it
/// gives: what `given` follows. A phased-out object is worked out as on the battlefield (`initial`), though no other object's ability
/// reaches it (CR 702.26b): it has of these only what its own abilities and resolved effects give it.
pub(crate) fn given_now(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId) -> Vec<(AbilityRef, Acquired)> {
    let chars = chars(cards, state, log, id);
    if (0..cantrip_state::MAX_ABILITIES).all(|slot| surely_its_text(cards, &chars, slot)) {
        return Vec::new();
    }
    let givers = ability_givers(cards, state, log, id);
    let phased = state.obj(id).marks.phased.is_some();
    let mut now: Vec<(AbilityRef, Acquired)> = Vec::new();
    for (ability, giver) in chars.abilities.iter().zip(givers) {
        if let Some(ability) = *ability
            && giver.by.by == AcquiredBy::Grant
            && (!phased || giver.by.source == id || giver.by.source == ObjectId::NONE)
        {
            now.push((ability, giver.by));
        }
    }
    now
}

/// The other object whose effect gave `by.object` the ability `by` names (CR 113.2c, 613.1f, 607.5): of its abilities now,
/// the one of `by`'s text acquired as `by` was (`given_ability`), and its giver (`ability_givers`) - an Equipment for the
/// ability it gives the creature, the source of the resolved spell or ability that granted it. None for an ability of the
/// object's own text or of its own effect, or one it no longer has. Worked out only when asked (`Query::ability_giver`).
pub fn ability_giver(cards: &CardTable, state: &GameState, log: &[Record], by: Linked) -> Option<ObjectId> {
    let holder = by.object;
    let chars = chars(cards, state, log, holder);
    let givers = ability_givers(cards, state, log, holder);
    chars
        .abilities
        .iter()
        .zip(givers)
        .find(|(a, giver)| a.is_some_and(|a| cards.linked_card(a.card) == by.text) && giver.acquired == by.acquired)
        .map(|(_, giver)| giver.object)
        .filter(|&giver| giver != ObjectId::NONE && giver != holder)
}

/// Whether an object could now have an ability by anything but its own text (CR 607.5): a copy effect applied to a permanent
/// after it entered (`EffectKind::RestoreCopy`), a resolved effect that gives an ability, or a static ability that gives
/// other objects abilities. With none, every ability is of its object's own text, and nothing is worked out.
pub fn acquisition_possible(cards: &CardTable, state: &GameState) -> bool {
    // A merged permanent's other components' abilities are printed on other cards than the text it has (CR 702.140e). What a card
    // entered as a copy of, covered by another copy effect for a while, it has anew (`GameState::given`).
    !state.merges.is_empty()
        || !state.given.is_empty()
        || state.effects.iter().any(|e| matches!(e.kind, EffectKind::RestoreCopy(_) | EffectKind::AddAbility(_)))
        || ability_granting_present(cards, state)
}

/// Whether the ability in `slot` of `chars`, an object's characteristics, is surely one of the text it has (CR 607.5), with
/// nothing worked out: of the face that is up (`Chars::card`) or a door of the Room it is, or the rules' own, with no other
/// ability of the object the same and none of its abilities lost, so no effect can have given it (an ability given an
/// object that has the same one printed is a second one, CR 113.2c). An ability of the other face of a transforming card,
/// though that face is the same text (CR 607.1b), can only have been given (Agatha's Soul Cauldron lending Jacob Hauken's
/// to an animated Hauken's Insight), and is worked out.
pub(crate) fn surely_its_text(cards: &CardTable, chars: &Chars, slot: usize) -> bool {
    let Some(ability) = chars.abilities.get(slot).copied().flatten() else { return true };
    // One its card only lists to give (`CardDef::delayed`) it has only because an effect gave it: whose, is worked out.
    if ability.is_delayed() {
        return false;
    }
    let of_face_up = ability.card == chars.card
        || cards.halves.get(chars.card.0 as usize).copied().flatten().is_some_and(|(left, right)| ability.card == left || ability.card == right);
    ability.card == cards.intrinsic
        || (of_face_up && !chars.lost_all && !chars.text_lost && chars.abilities.iter().filter(|a| **a == Some(ability)).count() == 1)
}

/// How `id` has the ability in `slot` of `chars`, its characteristics now, if it is of its text (`GameState::copy_acquired`).
fn text_acquired(cards: &CardTable, state: &GameState, id: ObjectId, chars: &Chars, slot: usize) -> Acquired {
    let card = chars.abilities.get(slot).copied().flatten().map_or(chars.card, |ability| ability.card);
    state.copy_acquired(id, cards.linked_card(card))
}

/// How `id` acquired the ability in `slot` of `chars`, its characteristics now (CR 607.5): by the text it has (its own, or the
/// latest copy effect's, `GameState::copy_acquired`), or by the effect that granted it (`ability_givers`). Worked out only
/// where an effect could have given it the ability; what a stack item, a pending trigger and an exile link remember.
pub fn acquired(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, chars: &Chars, slot: usize) -> Acquired {
    acquired_instance(cards, state, log, id, chars, slot).0
}

/// `acquired`, and which instance of the ability it is (CR 113.2c), as "this ability triggers only N times each turn" counts
/// it (`PendingTrigger::instance`, `Giver::instance`).
pub fn acquired_instance(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, chars: &Chars, slot: usize) -> (Acquired, Acquired) {
    if !acquisition_possible(cards, state) {
        return (Acquired::OWN, Acquired::OWN);
    }
    let text = text_acquired(cards, state, id, chars, slot);
    if surely_its_text(cards, chars, slot) {
        return (text, text);
    }
    let giver = ability_givers(cards, state, log, id)[slot];
    (if giver.object == ObjectId::NONE { text } else { giver.acquired }, giver.instance(text))
}

/// Exact activation identity, without changing the group that links related abilities (CR 607).
/// Slot numbers are only used while deriving it; removal of another donor does not change this donor's key.
pub fn instance(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, chars: &Chars, slot: usize) -> AbilityAcquisition {
    let givers = (!surely_its_text(cards, chars, slot) && acquisition_possible(cards, state))
        .then(|| ability_givers(cards, state, log, id));
    let base = |at: usize| {
        let giver = givers.as_ref().map_or(Giver::NONE, |g| g[at]);
        AbilityAcquisition {
            acquired: giver.instance(text_acquired(cards, state, id, chars, at)),
            origin: giver.by.donor,
            granter: giver.object,
            ordinal: 0,
            static_grant: giver.static_grant,
        }
    };
    let mut key = base(slot);
    key.ordinal = (0..slot).filter(|&at| chars.abilities[at] == chars.abilities[slot] && base(at) == key).count() as u8;
    key
}

/// The words of the text `ability`, an ability `id` has that `giver` put there (`ability_givers`), is printed in, where that
/// is not `id`'s own text (CR 612.1, 612.3): for one a resolved effect granted (`EffectKind::AddAbility`), the words the
/// granting text had as it did (`ContinuousEffect::words`, CR 611.2c), whatever has changed `id`'s text or the effect's
/// source's since; for one a donor lends, whichever object's effect lends it, the words the donor has it in (`Giver::words`:
/// Koh, the Face Stealer's, of the card exiled with Koh, and Marvin, Murderous Mimic's, of the creatures you control: a text
/// change on Koh or Marvin changes none of it, one on the creature does, as layer 3 applies before the layer 6 that lends it, CR
/// 613.1c, 613.1f); for another one another object's static ability grants, that object's words now (or as it last had them), as
/// its static ability is (Antagonist Incorporator's quoted ability: a text change on the holder changes none of it, one on the
/// Incorporator does) - or the words of that static ability, where it was itself given its object (`Giver::words`). None
/// for an ability of `id`'s own text.
pub fn granted_words(cards: &CardTable, state: &GameState, id: ObjectId, ability: AbilityRef, giver: Giver) -> Option<Words> {
    if giver.by.by != AcquiredBy::Grant {
        return None;
    }
    if let Some(e) = state.effects.iter().find(|e| e.timestamp == giver.by.stamp && e.affected == id && e.kind == EffectKind::AddAbility(ability)) {
        return Some(e.words);
    }
    if giver.worded {
        return Some(giver.words.words());
    }
    (giver.from != ObjectId::NONE && giver.from != id).then(|| cantrip_api::words(cards, state, giver.from))
}

/// The words of the text the `index`th ability `id` has in `chars`, its characteristics now, is: the giving or lending text's, for
/// one an effect gave it (`granted_words`), else `id`'s own.
pub fn nth_ability_words(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, chars: &Chars, index: usize) -> Words {
    let slot = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).nth(index).map_or(0, |(slot, _)| slot);
    granted_words_at(cards, state, log, id, chars, slot).unwrap_or_else(|| cantrip_api::words(cards, state, id))
}

/// `granted_words` for the layers to ask a static ability `giver` gave `holder` in (`View::as_given`): nothing until a text has
/// been changed (`GameState::text_changed`), when every text is as printed.
fn given_text(cards: &CardTable, state: &GameState, holder: ObjectId, ability: AbilityRef, giver: Giver) -> Option<WordsKey> {
    if !state.text_changed {
        return None;
    }
    granted_words(cards, state, holder, ability, giver).map(|words| words.key())
}

/// `granted_words` of the ability in `slot` of `chars`, `id`'s characteristics now, working out its giver only where it may
/// have one (`acquired`).
pub fn granted_words_at(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, chars: &Chars, slot: usize) -> Option<Words> {
    let ability = chars.abilities.get(slot).copied().flatten()?;
    if !acquisition_possible(cards, state) || surely_its_text(cards, chars, slot) {
        return None;
    }
    granted_words(cards, state, id, ability, ability_givers(cards, state, log, id)[slot])
}

/// `ability`, an ability `id` has, acquired `acquired` (`acquired`), as linked abilities know it (CR 607.1, 607.5), where that
/// differs from an ability of the text it has (`CardTable::linked_to`): one an effect gave it. None for one of its text.
pub fn given_link(cards: &CardTable, state: &GameState, id: ObjectId, ability: AbilityRef, acquired: Acquired) -> Option<Linked> {
    let by = Linked { object: id, text: cards.linked_card(ability.card), acquired };
    (by != cards.linked_to(state, id)).then_some(by)
}

/// How an object has one of its abilities, as `acquisitions` keeps it for a look back (CR 603.10a).
#[derive(Clone, Copy, Debug)]
pub struct Acquisition {
    /// `acquired_instance`.
    pub acquired: Acquired,
    pub instance: Acquired,
    /// The words of the text it is printed in, where that is not the object's own (`granted_words`).
    pub words: Option<Words>,
}

/// How an object has each of `chars`'s abilities, slot for slot, as it is now: none worked out (`None`) where every one is
/// surely of its text, which is nearly always.
pub fn acquisitions(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, chars: &Chars) -> Option<Box<[Acquisition; cantrip_state::MAX_ABILITIES]>> {
    if (0..cantrip_state::MAX_ABILITIES).all(|slot| surely_its_text(cards, chars, slot)) {
        return None;
    }
    let givers = ability_givers(cards, state, log, id);
    Some(Box::new(std::array::from_fn(|slot| {
        let giver = givers[slot];
        let text = text_acquired(cards, state, id, chars, slot);
        Acquisition {
            acquired: if giver.object == ObjectId::NONE { text } else { giver.acquired },
            instance: giver.instance(text),
            words: chars.abilities[slot].and_then(|ability| granted_words(cards, state, id, ability, giver)),
        }
    })))
}

/// `ability_givers` within a pass (`chars_in`).
fn givers_in(cx: &Ctx, id: ObjectId) -> [Giver; cantrip_state::MAX_ABILITIES] {
    let mut chars = None;
    let givers = watched_within(id, || chars = Some(chars_in(cx, id, Layer::PtDefine)));
    chars.map_or(givers, |chars| named(cx.cards, cx.state, id, &chars, givers))
}

/// The words of the text each ability `lent` to an object is printed in, as its donor has it at `stage`, where `view` reads the
/// donor as the entry that lends it does. An ability the donor has twice is lent twice, in the order the donor has them, so the
/// `n`th lent is its `n`th. It is the donor's own text, or, for one the donor was itself given, the giving text
/// (`granted_words`: Marvin, Murderous Mimic with the ability an Equipment gives another creature). One the donor has no more
/// (a creature card's, in a graveyard where cards lose all abilities) is lent as the card prints it, in the card's own words.
fn lent_words(view: &View, abilities: &[Option<AbilityRef>; cantrip_state::MAX_ABILITIES], lent: &[(usize, ObjectId)]) -> Vec<(usize, WordsKey)> {
    // Nothing is looked up until a text has been changed.
    if !view.state.text_changed {
        return Vec::new();
    }
    let (cards, state) = (view.cards, view.state);
    let mut out = Vec::new();
    for (at, &(slot, donor)) in lent.iter().enumerate() {
        let Some(ability) = abilities[slot] else { continue };
        let same = |&&(earlier, other): &&(usize, ObjectId)| other == donor && abilities[earlier] == Some(ability);
        let nth = lent[..at].iter().filter(same).count();
        let chars = view.chars(donor);
        let its = (0..chars.abilities.len()).filter(|&s| chars.abilities[s] == Some(ability)).nth(nth);
        let given = its.filter(|&s| !surely_its_text(cards, &chars, s)).and_then(|s| granted_words(cards, state, donor, ability, view.givers(donor)[s]));
        out.push((slot, given.unwrap_or_else(|| cantrip_api::words(cards, state, donor)).key()));
    }
    out
}

/// The givers noted of `id`'s abilities while `f` works its characteristics out within a pass, whatever object is being
/// watched meanwhile.
fn watched_within(id: ObjectId, f: impl FnOnce()) -> [Giver; cantrip_state::MAX_ABILITIES] {
    struct Watch(ObjectId);
    impl Drop for Watch {
        fn drop(&mut self) {
            WATCHING.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
            WATCHED.with(|w| w.set(self.0));
        }
    }
    let outer = GIVERS.with(|g| g.replace([Giver::NONE; cantrip_state::MAX_ABILITIES]));
    let watch = Watch(WATCHED.with(|w| w.replace(id)));
    WATCHING.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    f();
    drop(watch);
    GIVERS.with(|g| g.replace(outer))
}

/// The givers noted so far, where `id`'s are being worked out.
fn watched_givers(id: ObjectId) -> Option<[Giver; cantrip_state::MAX_ABILITIES]> {
    if WATCHING.load(std::sync::atomic::Ordering::Relaxed) == 0 {
        return None;
    }
    (WATCHED.with(|w| w.get()) == id).then(|| GIVERS.with(|g| g.get()))
}

/// Applies `f`, an entry of the layers, to `id`'s characteristics, and while its abilities' givers are being worked out
/// (`ability_givers`), notes `giver` beside each ability the entry put there (an ability the entry only moved keeps its
/// giver). One `id`'s own effect gave it is of its own text only if it is printed within that text (CR 607.1a: "{1}: This
/// creature gains '...'"); one of another card's text its own effect gave it is acquired by that effect (CR 607.5:
/// Quicksilver Elemental gaining Sisters of Stone Death's abilities).
fn watching_givers(view: &View, id: ObjectId, giver: Giver, chars: &mut Chars, f: impl FnOnce(&mut Chars)) {
    let cards = view.cards;
    let Some(givers) = watched_givers(id) else { return f(chars) };
    let before = chars.abilities;
    // The donor of each ability there so far, as the earlier entries noted it; then what this entry lent.
    let origins: [ObjectId; cantrip_state::MAX_ABILITIES] = std::array::from_fn(|slot| if before[slot].is_some() { givers[slot].by.donor } else { ObjectId::NONE });
    let at = &*chars as *const Chars as usize;
    let lent = cantrip_api::noting_lent(at, || f(chars));
    let mut now = origins;
    for (slot, ability) in chars.abilities.iter().enumerate() {
        if ability.is_none() || *ability != before[slot] { now[slot] = ObjectId::NONE; }
    }
    for &(slot, donor) in &lent {
        now[slot] = donor;
    }
    let mut words = [WordsKey::PRINTED; cantrip_state::MAX_ABILITIES];
    for (slot, key) in lent_words(view, &chars.abilities, &lent) {
        words[slot] = key;
    }
    let mut after = givers;
    // An ability that left a slot and is now in another was moved (the abilities kept by "loses all abilities except mana
    // abilities", packed together): it keeps its giver. Any other new one is the entry's.
    let mut moved = [false; cantrip_state::MAX_ABILITIES];
    for (slot, ability) in chars.abilities.iter().enumerate() {
        if *ability == before[slot] && now[slot] == origins[slot] {
            continue;
        }
        let from = (0..before.len()).find(|&from| !moved[from] && before[from].is_some() && before[from] == *ability && chars.abilities[from] != before[from]);
        after[slot] = match from {
            Some(from) => {
                moved[from] = true;
                now[slot] = origins[from];
                givers[from]
            }
            None if giver.object == id && now[slot] == ObjectId::NONE && ability.is_some_and(|a| own_text(cards, chars, a)) => Giver { from: giver.from, by: giver.by, named: giver.by, timestamp: giver.timestamp, static_grant: giver.static_grant, ..Giver::NONE },
            // One another object lent is another acquisition than one of another donor of the same name (CR 607.5).
            None => {
                let (by, lent) = (Acquired { donor: now[slot], ..giver.by }, now[slot] != ObjectId::NONE);
                Giver { acquired: by, by, named: by, words: if lent { words[slot] } else { giver.words }, worded: lent || giver.worded, ..giver }
            }
        };
    }
    GIVERS.with(|g| g.set(after));
}

/// An object's characteristics as if it were the face `face` of its card (CR 716.4, 709.3, 712.6a, 721.3): a card in hand
/// judged as the Adventure, Omen, half or back face it would be cast as - a spell with that face's values, worked out through
/// the layers with every effect that applies to the card where it is (Painter's Servant's color among them) and none that
/// applies only to the card (CR 400.7). Where the stack itself must be read, `ops::as_cast` puts it there.
pub fn chars_as_face(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, face: CardId) -> Chars {
    let was = state.judged_as.replace(Some((id, face)));
    let chars = chars(cards, state, log, id);
    state.judged_as.set(was);
    chars
}

/// Token characteristics at creation: copiable values and intrinsic type abilities, without battlefield or
/// stack effects (CR 614.12, 707.2). A token-creation replacement reads this, the token as it is created, never as it
/// would enter: Draconic Visitor's ruling (2026-08-21) has it ignore a nonartifact token Mycosynth Lattice would make an
/// artifact as it enters (scenario draconic-visitor-ignores-a-token-mycosynth-lattice-makes-an-artifact).
pub fn token_chars(cards: &CardTable, card: CardId, copy: Option<Copiable>) -> Chars {
    let def = cards.get(card);
    let mut chars = initial(cards, card, copy.as_ref());
    if chars.is(CardType::Land) {
        intrinsic_mana(cards, def, &mut chars);
    }
    if chars.is(CardType::Battle) {
        intrinsic_siege(cards, &mut chars);
    }
    intrinsic_keyword_abilities(cards, &mut chars);
    chars
}

/// While the value lives, the face-down card `card` outside the battlefield and the stack (CR 406.3a) is judged as the card
/// it is: what playing it would be, asked of the resulting spell or land (CR 406.3a-b, 601.3, 305.1), for a player who may
/// play it. The card is turned face up only as it is played (`ops::turn_up_to_play`); until then it has no characteristics
/// for every other purpose. Nothing for any other object.
///
/// The layers' pass is kept apart while a card is judged (`PassKey::judged`); the static-ability sources (`static_sources`)
/// are not keyed on it: a face-down card in exile is never one, judged or not. A face-down permanent judged as it would be
/// face up (`Query::chars_if_face_up`) is not one either - its face-up static abilities are not applied to that judgement,
/// which no printed card with morph or disguise reaches (none has a static ability that takes its own abilities).
///
/// It does not ask whether the player may look at the card (`seen_by`): every permission that lets a face-down card be played
/// today comes from the effect that exiled it and let its player look. A permission to cast "spells with certain qualities
/// from among face-down cards in exile" must check that first (CR 406.3b, 601.3f).
pub struct JudgedFaceUp<'a> {
    state: &'a GameState,
    was: Option<Option<ObjectId>>,
}

pub fn judged_face_up(state: &GameState, card: ObjectId) -> JudgedFaceUp<'_> {
    let was = state.obj(card).face_down_card().then(|| state.judged_face_up.replace(Some(card)));
    JudgedFaceUp { state, was }
}

impl Drop for JudgedFaceUp<'_> {
    fn drop(&mut self) {
        if let Some(was) = self.was {
            self.state.judged_face_up.set(was);
        }
    }
}

/// What a static ability's functions read: other objects through the layers before the one being applied, or, while a
/// layer is being applied (`stage`), as that layer's entries applied so far leave them (CR 613.8: the order of a layer's
/// effects is judged on the whole game as it stands at each step). A static ability applied at step `k` of a layer reads
/// every other object at step `k`, so the reads go to strictly earlier steps and end.
#[derive(Clone, Copy)]
struct View<'a> {
    cards: &'a CardTable,
    state: &'a GameState,
    /// The event history (`cantrip_api::history`), which a static ability's condition may ask about the past.
    log: &'a [Record],
    stop: Layer,
    stage: Option<Stage<'a>>,
    /// The objects read through `chars` while a dependency is judged (CR 613.8a: applying one effect changes what another
    /// does when it changes an object the other reads).
    reads: Option<&'a std::cell::RefCell<Vec<ObjectId>>>,
    /// The pass a `stage` is of, if the one asking has it at hand.
    pass: Option<&'a Pass>,
    /// In layer 2, who controls each object as the control-changing effects applied so far leave it (`control_order`).
    controllers: Option<&'a std::collections::HashMap<ObjectId, PlayerId, Quick>>,
    /// The static ability whose functions are being asked, where an effect gave it its object (`GKind::Given`,
    /// `GKind::Granted`): as linked abilities know it (CR 607.5), what `linked_to` of that object answers. Its own and a copy
    /// effect's are the text the object has (`CardTable::linked_to`).
    asking: Option<Linked>,
    /// The card the static ability being asked is printed on, where it is one of a merged permanent's components other than
    /// the one it has now (CR 702.140e; `LayerQuery::text_of`), with `asking` that component's link.
    text: Option<CardId>,
    /// The words of the text the static ability being asked is (CR 612.3), with `asking` where an effect gave it its object
    /// (`given_text`), which `words` of that object answers: a given ability's own, not those of the object that has it. None
    /// where they are that object's, and in a game no text has been changed in.
    given_words: Option<WordsKey>,
}

impl<'a> View<'a> {
    fn new(cards: &'a CardTable, state: &'a GameState, log: &'a [Record], stop: Layer) -> View<'a> {
        View { cards, state, log, stop, stage: None, reads: None, pass: None, controllers: None, asking: None, text: None, given_words: None }
    }

    /// This view, asking as a static ability an effect gave an object: linked as `by` (CR 607.5), in the words of the text it is
    /// (`given_text`, CR 612.3).
    fn as_given(&self, by: Linked, words: Option<WordsKey>) -> View<'a> {
        View { asking: Some(by), given_words: words, ..*self }
    }

    /// This view, asking as a static ability printed on another component of a merged permanent (`by`, CR 702.140e) where it
    /// is one: linked by that card, giving what that card lists.
    fn as_text(&self, by: Option<(Linked, CardId)>) -> View<'a> {
        match by {
            Some((link, card)) => View { asking: Some(link), text: Some(card), ..*self },
            None => *self,
        }
    }

    /// An object with the layers before `stop` done, in the pass at hand or the position's.
    fn before(&self, id: ObjectId, stop: Layer) -> Chars {
        match self.pass {
            Some(pass) => chars_in(&Ctx { cards: self.cards, state: self.state, log: self.log, pass }, id, stop),
            None => chars_before(self.cards, self.state, self.log, id, stop),
        }
    }

    /// An object at `stage`, in the pass at hand or the position's.
    fn at(&self, id: ObjectId, stage: &Stage) -> Chars {
        let owned;
        let pass = match self.pass {
            Some(pass) => pass,
            None => {
                owned = pass(self.cards, self.state, self.log);
                &owned
            }
        };
        let mut chars = chars_at(&Ctx { cards: self.cards, state: self.state, log: self.log, pass }, id, stage, false).chars;
        noncreature_permanent_pt(self.state, id, LAYERS[stage.li], &mut chars);
        chars
    }
}

impl View<'_> {
    /// The givers of `id`'s abilities (`ability_givers`) as the view reads the object (`LayerQuery::chars`).
    fn givers(&self, id: ObjectId) -> [Giver; cantrip_state::MAX_ABILITIES] {
        let owned;
        let pass = match self.pass {
            Some(pass) => pass,
            None => {
                owned = pass(self.cards, self.state, self.log);
                &owned
            }
        };
        let cx = Ctx { cards: self.cards, state: self.state, log: self.log, pass };
        watched_within(id, || match &self.stage {
            Some(stage) => {
                let _ = chars_at(&cx, id, stage, true);
            }
            None => {
                let _ = chars_in(&cx, id, self.stop);
            }
        })
    }
}

impl LayerQuery for View<'_> {
    fn state(&self) -> &GameState {
        self.state
    }

    /// The static ability being asked, where an effect gave it `source` (CR 607.5: linked only to the abilities that effect
    /// gave it); else an ability of the text `source` has.
    fn linked_to(&self, source: ObjectId) -> Linked {
        match self.asking {
            Some(by) if by.object == source => by,
            _ => self.cards.linked_to(self.state, source),
        }
    }

    fn text_of(&self, source: ObjectId) -> CardId {
        match (self.asking, self.text) {
            (Some(by), Some(card)) if by.object == source => card,
            _ => self.cards.current(self.state.obj(source)),
        }
    }

    fn cards(&self) -> &CardTable {
        self.cards
    }

    fn history(&self) -> History<'_> {
        History::with_receipts(self.log, self.state.turn.number, &self.state.cost_receipts)
    }

    fn chars(&self, id: ObjectId) -> Chars {
        if let Some(reads) = self.reads {
            reads.borrow_mut().push(id);
        }
        match &self.stage {
            Some(stage) => self.at(id, stage),
            None => self.before(id, self.stop),
        }
    }

    /// Another object with its own characteristic-defining abilities of power and toughness applied (layer 7a): read at the
    /// stage where the layer being applied is 7a or earlier - what 7a makes of an object is not yet made in an earlier layer,
    /// and in 7a an object's own such abilities are its layer's start - and as 7a left it after.
    fn chars_with_defined_pt(&self, id: ObjectId) -> Chars {
        if let Some(reads) = self.reads {
            reads.borrow_mut().push(id);
        }
        let seventh = LAYERS.iter().position(|&l| l == Layer::PtDefine).unwrap_or(0);
        // An object whose own characteristic-defining abilities of 7a are being applied, asked again from within them (two
        // such abilities each reading the other's object - no printed card does): it is answered as it stands before them,
        // so the question ends.
        if DEFINING.with(|d| d.borrow().contains(&id)) {
            return self.before(id, Layer::PtDefine);
        }
        match (self.stop.cmp(&Layer::PtDefine), &self.stage) {
            (std::cmp::Ordering::Greater, _) => self.before(id, Layer::PtSet),
            (_, Some(stage)) => self.at(id, stage),
            (std::cmp::Ordering::Equal, None) => {
                let start = Stage { li: seventh, entries: &[], order: &[], len: 0, extra: None, keep: true };
                self.at(id, &start)
            }
            (_, None) => self.before(id, self.stop),
        }
    }

    fn controller(&self, id: ObjectId) -> PlayerId {
        match self.controllers.and_then(|c| c.get(&id)) {
            Some(&who) => who,
            None => self.state.obj(id).controller,
        }
    }

    /// The words of an object's text (CR 612), a read of the object like any other (recorded as `chars` records). The words come
    /// from the text-changing effects of the state in the order they apply to its text (`cantrip_api::words`,
    /// `text_changes`), which no entry of a layer after 3 changes, so they are the same at every stage that reads them.
    fn words(&self, id: ObjectId) -> Words {
        if let Some(reads) = self.reads {
            reads.borrow_mut().push(id);
        }
        // The static ability being asked reads its own text, which is not its object's where an effect gave it (CR 612.3).
        if let (Some(words), Some(by)) = (self.given_words, self.asking)
            && by.object == id
        {
            return words.words();
        }
        cantrip_api::words(self.cards, self.state, id)
    }
}

const LAYERS: [Layer; 8] =
    [Layer::Text, Layer::Type, Layer::Color, Layer::Ability, Layer::PtDefine, Layer::PtSet, Layer::PtModify, Layer::PtSwitch];

/// The characteristics with every layer before `stop` applied (CR 613.1): the copiable values, then each layer's
/// static abilities and other continuous effects in turn, in the order the layer's pass gives them (CR 613.7, 613.8).
pub fn chars_before(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, stop: Layer) -> Chars {
    let mut chars = worked_out(cards, state, log, id, stop, object(cards, state, id));
    noncreature_permanent_pt(state, id, stop, &mut chars);
    chars
}

/// An object's characteristics as `source_chars` gives them, borrowed where they are its card's own values that nothing
/// changes (`Object::Bare`, the printed values made once per card), and worked out as `source_chars` works them out
/// otherwise: the same values, without copying a card's printed values for a read of them.
pub enum CharsRef<'a> {
    Printed(&'a Chars),
    Worked(Chars),
}

impl std::ops::Deref for CharsRef<'_> {
    type Target = Chars;

    #[inline]
    fn deref(&self) -> &Chars {
        match self {
            CharsRef::Printed(chars) => chars,
            CharsRef::Worked(chars) => chars,
        }
    }
}

/// `source_chars`, borrowed where nothing changes the card's own values (`CharsRef`).
pub fn source_chars_ref<'a>(cards: &'a CardTable, state: &GameState, log: &[Record], id: ObjectId) -> CharsRef<'a> {
    if state.phased_last_known(id).is_some() {
        return CharsRef::Worked(source_chars(cards, state, log, id));
    }
    chars_ref(cards, state, log, id)
}

/// `chars`, borrowed where nothing changes the card's own values (`CharsRef`): `bare`'s values, taken in place where the
/// printed row's `spell` is the object's, and where CR 208.3 takes nothing off them (`noncreature_permanent_pt`).
pub fn chars_ref<'a>(cards: &'a CardTable, state: &GameState, log: &[Record], id: ObjectId) -> CharsRef<'a> {
    let found = chars_ref_of(cards, state, log, id);
    // With `CANTRIP_VERIFY`, every answer is what `chars` works out.
    if verifying() {
        assert!(*found == chars(cards, state, log, id), "the characteristics read in place are other than the layers work out");
    }
    found
}

/// `chars_ref`, unchecked.
#[inline(always)]
fn chars_ref_of<'a>(cards: &'a CardTable, state: &GameState, log: &[Record], id: ObjectId) -> CharsRef<'a> {
    let stop = Layer::End;
    match object(cards, state, id) {
        Object::Bare(card, spell) if printed(cards, card, stop > Layer::Ability).spell == spell => {
            let chars = printed(cards, card, stop > Layer::Ability);
            if clears_noncreature_pt(state, id, stop, chars) {
                let mut chars = *chars;
                noncreature_permanent_pt(state, id, stop, &mut chars);
                return CharsRef::Worked(chars);
            }
            CharsRef::Printed(chars)
        }
        o => {
            let mut chars = worked_out(cards, state, log, id, stop, o);
            noncreature_permanent_pt(state, id, stop, &mut chars);
            CharsRef::Worked(chars)
        }
    }
}

/// CR 208.3: "A noncreature permanent has no power or toughness, even if it's a card with a power and toughness printed on
/// it (such as a Vehicle)." What every read of the object sees once layer 4 has settled its types: the power and toughness
/// the layers worked out are kept in the pass, not here, so an effect that sets or modifies them, and its counters, still
/// apply the moment it is a creature again (CR 208.3a). A noncreature object off the battlefield keeps what it prints (CR
/// 208.3), as the layers give it. An object that has ceased to be one is as it last was (`LastKnown`, taken through here).
#[inline]
fn noncreature_permanent_pt(state: &GameState, id: ObjectId, stop: Layer, chars: &mut Chars) {
    if clears_noncreature_pt(state, id, stop, chars) {
        chars.power = None;
        chars.toughness = None;
        chars.base_power = None;
    }
}

/// Whether `noncreature_permanent_pt` takes the power and toughness off `chars`.
#[inline]
fn clears_noncreature_pt(state: &GameState, id: ObjectId, stop: Layer, chars: &Chars) -> bool {
    if stop <= Layer::Type || chars.is(CardType::Creature) || (chars.power.is_none() && chars.toughness.is_none()) {
        return false;
    }
    let obj = state.obj(id);
    (obj.zone.is(ZoneKind::Battlefield) || obj.zone.is(ZoneKind::PhasedOut)) && obj.became.is_none() && obj.last_known.is_none()
}

/// `chars_before` as the layers work it out, before what CR 208.3 makes of it (`noncreature_permanent_pt`).
#[inline(always)]
fn worked_out(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId, stop: Layer, object: Object) -> Chars {
    let layers = LAYERS.iter().take_while(|&&l| l < stop).count();
    match object {
        Object::Fixed(chars) => *chars,
        Object::Bare(card, spell) => bare(cards, card, spell, stop),
        Object::Full(o) => {
            if layers == 0 {
                return o.start(cards);
            }
            let pass = pass(cards, state, log);
            let cx = Ctx { cards, state, log, pass: &pass };
            // While its abilities' givers are being worked out (`ability_givers`), the object is worked out afresh, watched.
            let watch = watched_givers(id).is_some();
            // Nothing in any layer: what the rules give the object alone, nothing kept.
            if layers_with_entries(&cx) == 0 {
                let mut snap = Snap { chars: o.start(cards), parts: Vec::new() };
                for li in 0..layers {
                    through(&cx, &o, li, &mut snap, watch);
                }
                return snap.chars;
            }
            let reads = cantrip_api::history::reads_total();
            let chars = before(&cx, &o, layers, watch).chars;
            // A static ability asked about the past: what the pass holds is for this history.
            if cantrip_api::history::reads_total() != reads && pass.log.get().is_none() {
                pass.log.set(Some(log.len()));
            }
            if verifying() && !watch {
                cross_check(cards, state, log, &o, layers, &chars, pass.built_at != state.epoch);
            }
            chars
        }
    }
}

/// `chars_before` within a pass: what every read inside the layers uses, so that a pass of its own (`cross_check`) is fresh
/// all through.
fn chars_in(cx: &Ctx, id: ObjectId, stop: Layer) -> Chars {
    let layers = LAYERS.iter().take_while(|&&l| l < stop).count();
    let mut chars = match object(cx.cards, cx.state, id) {
        Object::Fixed(chars) => *chars,
        Object::Bare(card, spell) => bare(cx.cards, card, spell, stop),
        Object::Full(o) if layers == 0 => o.start(cx.cards),
        Object::Full(o) => before(cx, &o, layers, watched_givers(id).is_some()).chars,
    };
    noncreature_permanent_pt(cx.state, id, stop, &mut chars);
    chars
}

/// With `CANTRIP_VERIFY`, one answer in `CROSS_CHECK_STRIDE`, and every answer from a pass made at another `epoch`, is worked
/// out again in a pass of its own, from nothing kept: the characteristics an object has are a function of the position,
/// whatever was asked of the pass before.
fn cross_check(cards: &CardTable, state: &GameState, log: &[Record], o: &ObjCtx, layers: usize, kept: &Chars, reused: bool) {
    const CROSS_CHECK_STRIDE: u32 = 16;
    thread_local! {
        static COUNT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        static CHECKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    // Every answer from a pass made at another `epoch` - kept across writes `Undo::layered` calls no change to a
    // characteristic - is checked, so a write misclassified there is found.
    if CHECKING.with(|c| c.get()) || (!reused && !COUNT.with(|c| c.replace(c.get().wrapping_add(1))).is_multiple_of(CROSS_CHECK_STRIDE)) {
        return;
    }
    CHECKING.with(|c| c.set(true));
    let fresh = Pass::new(PassKey::of(state), state.epoch);
    let again = before(&Ctx { cards, state, log, pass: &fresh }, o, layers, false).chars;
    CHECKING.with(|c| c.set(false));
    assert!(again == *kept, "the layers' pass kept other characteristics for {:?} than a pass of its own works out", o.id);
}

/// An object no continuous effect, counter or static ability could act on: the card's own values, made once (as
/// `chars_before` gives them before `stop`).
fn bare(cards: &CardTable, card: CardId, spell: bool, stop: Layer) -> Chars {
    let mut chars = *printed(cards, card, stop > Layer::Ability);
    chars.spell = spell;
    chars
}

/// What an object is to the layers.
enum Object<'a> {
    /// Characteristics nothing changes: a card exiled face down (none, CR 406.3a), or an object that has ceased to be
    /// itself (as it last was, CR 400.7, 608.2h, 603.10).
    Fixed(Box<Chars>),
    /// Nothing acts on it: its card's own values (`bare`).
    Bare(CardId, bool),
    Full(ObjCtx<'a>),
}

/// The object being worked out, and what about it the layers read again and again.
struct ObjCtx<'a> {
    id: ObjectId,
    obj: &'a Obj,
    card: CardId,
    def: &'static CardDef,
    copy: Option<&'a Copiable>,
    /// The colors of the values beneath `copy` where it doesn't copy color (`Copiable::uncopied_color`, CR 707.9c).
    kept_colors: Option<ColorSet>,
    /// The values of a merged permanent's other components (CR 702.140e), whose abilities it has: those its copiable values
    /// carry (`Copiable::merged`).
    sources: &'a [Copiable],
    room: bool,
    spell: bool,
    on_battlefield: bool,
    /// A card in exile or a graveyard, read as itself (CR 400.7): no continuous effect reaches one there but a resolved
    /// effect's grant of an ability (CR 113.6b, 613.1f), which is all that is applied to it.
    in_exile_or_graveyard: bool,
    has_counters: bool,
    has_hone: bool,
}

impl ObjCtx<'_> {
    /// The copiable values (CR 707.2), with the Room's doors (CR 709.5).
    fn start(&self, cards: &CardTable) -> Chars {
        let mut chars = match self.copy {
            Some(c) => initial(cards, self.card, Some(c)),
            None => *printed(cards, self.card, false),
        };
        chars.spell = self.spell;
        if self.room {
            doors(cards, self.card, self.obj.marks.doors, self.copy, &mut chars);
        }
        if let Some(colors) = self.kept_colors {
            chars.colors = colors;
        }
        if !self.sources.is_empty() {
            merged_abilities(cards, self.sources, self.copy.map_or(CdaExclusions::NONE, Copiable::merged_excluded_cdas), &mut chars);
        }
        chars
    }
}

/// The Aura bestow's effects make `id` (CR 702.103b): a bestowed spell or permanent (`CardTable::bestowed_aura`), or a card judged
/// as the bestowed spell it would be cast as (`chars_as_face`, CR 702.103d).
fn bestowed_aura(cards: &CardTable, state: &GameState, id: ObjectId) -> Option<CardId> {
    aura_judged(cards, state.obj(id), state.judged_as.get().filter(|&(card, _)| card == id).map(|(_, face)| face))
}

/// `bestowed_aura` of `obj`, judged as the face `judged_as` where it is.
fn aura_judged(cards: &CardTable, obj: &Obj, judged_as: Option<CardId>) -> Option<CardId> {
    match judged_as {
        Some(face) => Some(face).filter(|_| cards.auras[obj.card.0 as usize] == Some(face)),
        None => cards.bestowed_aura(obj),
    }
}

/// A merged permanent's copiable values (CR 731.2a, 702.140e): its topmost component's characteristics, which `chars` holds,
/// and every ability of each of its other components, `sources` - each instance its own (CR 113.2c), as many as an object
/// holds (`MAX_ABILITIES`): the abilities its text lists, its keywords (toxic adding up, CR 702.164c), its protections and
/// hexproofs from qualities. A characteristic-defining ability among them defines what it defines (CR 604.3, 613.3: the
/// release notes' Boneyard Mycodrax), as a static ability of the permanent's (`texts`); changeling is applied again.
fn merged_abilities(cards: &CardTable, sources: &[Copiable], excluded: CdaExclusions, chars: &mut Chars) {
    let mut n = chars.abilities.iter().take_while(|a| a.is_some()).count();
    for values in sources {
        let mut other = initial(cards, values.card, Some(values));
        if excluded.contains(CdaExclusions::TYPES) {
            other.keywords.0 &= !Keywords::of(&[Keyword::Changeling]).0;
        }
        chars.keywords = Keywords(chars.keywords.0 | other.keywords.0);
        chars.toxic += other.toxic;
        chars.riot += other.riot;
        chars.protection = ColorSet(chars.protection.0 | other.protection.0);
        chars.hexproof_from = chars.hexproof_from.and(other.hexproof_from);
        for ability in other.abilities.iter().flatten() {
            if n < MAX_ABILITIES {
                chars.abilities[n] = Some(*ability);
                n += 1;
            }
        }
    }
    changeling(chars);
}

fn object<'a>(cards: &CardTable, state: &'a GameState, id: ObjectId) -> Object<'a> {
    let obj = state.obj(id);
    // CR 406.3a: a card exiled face down has no characteristics, unless a player who may play it is being asked whether
    // they could (`judged_face_up`).
    if obj.face_down_card() && state.judged_face_up.get() != Some(id) {
        return Object::Fixed(Box::new(*printed(cards, cards.no_characteristics, false)));
    }
    // A card judged as the face it would be cast as (`chars_as_face`): a spell with that face's values.
    let judged_as = state.judged_as.get().filter(|&(card, _)| card == id).map(|(_, face)| face);
    let bestowed = aura_judged(cards, obj, judged_as);
    let spell = obj.zone.is(ZoneKind::Stack) || judged_as.is_some();
    // The copiable values (CR 707.2): a copy effect's (layer 1a) under a face-down permanent's face-down values (layer 1b,
    // CR 613.2b), or the face of the card that is up (CR 711.2).
    // The face-down values are a card's own printed values (no exceptions), so a face-down permanent starts from that card
    // as an object with no copy effect does. A face-down permanent judged as it would be face up (`Query::chars_if_face_up`) has
    // its normal copiable values, under the effects that apply to it (CR 708.8).
    let face_down_as = obj.marks.face_down_as.filter(|_| state.judged_face_up.get() != Some(id));
    let copy: Option<&Copiable> = if face_down_as.is_some() || judged_as.is_some() { None } else { obj.copy.as_ref() };
    // A double-faced token's own copy values (CR 707.8a) are its card's faces, the one up, under its exceptions.
    let card = match (judged_as, face_down_as, copy) {
        // Judged as it would be cast bestowed, it is the card, with bestow's effects on it (CR 702.103b).
        (Some(_), _, _) if bestowed.is_some() => obj.card,
        (Some(face), _, _) => face,
        (None, Some(values), _) => values,
        (None, None, Some(c)) if !obj.own_faces(c) => c.card,
        (None, None, _) => cards.face(obj.card, obj.transformed),
    };
    let def = cards.get(card);
    // A Room on the battlefield (CR 709.5): the name, mana cost and abilities of its unlocked doors alone, which no
    // card-only cache can hold, as they are the object's. In every other zone the card has both halves (CR 709.4).
    let room = def.is_room() && obj.zone.is(ZoneKind::Battlefield);
    let sources = crate::merge::sources(state, copy);
    // A copy effect that doesn't copy color leaves the colors of the values beneath it (CR 707.9c, 613.2a).
    let kept_colors = copy.filter(|c| c.color_uncopied()).map(|c| values_colors(cards, state, id, Some(c), u32::MAX));
    let o = ObjCtx { id, obj, card, def, copy, kept_colors, sources, room, spell, on_battlefield: false, in_exile_or_graveyard: false, has_counters: false, has_hone: false };
    // An object that has ceased to be itself - changed zones or ceased to exist - is as it last was (CR 400.7, 608.2h,
    // 603.10).
    if let Some(last) = state.last_known(id) {
        return Object::Fixed(Box::new(o.start(cards).as_known(last)));
    }
    // A phased-out permanent keeps its counters and the effects on it (CR 702.26d, 702.26f), so it is worked out as it is on
    // the battlefield, though no rule asks while it is phased out: what it shows, and what it is again as it phases in.
    let on_battlefield = (obj.zone.is(ZoneKind::Battlefield) || obj.zone.is(ZoneKind::PhasedOut)) && obj.became.is_none();
    // A card in exile or a graveyard is as its card is, but for an ability an effect gave it there (CR 113.6b, 613.1f: Q,
    // Stacking the Deck's; Cursecloth Wrappings' embalm; `given_off_the_battlefield`). The effects list holds only what is live,
    // so the grant ends with its duration, and an object that has become another (CR 400.7) is read as it last was, before
    // any of this (`last_known`), so nothing follows a card across zones.
    let in_exile_or_graveyard = (obj.zone.is(ZoneKind::Exile) || obj.zone.is(ZoneKind::Graveyard)) && obj.became.is_none();
    let granted_off_the_battlefield = in_exile_or_graveyard && state.effects.iter().any(|e| e.affected == id && given_off_the_battlefield(&e.kind));
    // What could apply at all, found once: most objects have no effects, no statics touch them, and no counters.
    // A spell's text can be changed too (CR 612.1: "target spell or permanent").
    // The effects on a card do not follow it to the stack (CR 400.7): a card judged as a spell has none.
    let has_effects = (on_battlefield || spell || granted_off_the_battlefield) && judged_as.is_none() && state.effects.iter().any(|e| e.affected == id);
    // P/T counters also modify creature cards in other zones (CR 122.1a). A hypothetical spell is a new object, not
    // the card whose counters these are; departed objects use their last-known characteristics above.
    let has_counters = judged_as.is_none() && obj.became.is_none() && obj.has_counters();
    let has_own = !def.statics.is_empty() || sources.iter().any(|v| !cards.get(v.card).statics.is_empty());
    // `statics_seen` is set by hone counters as well (CR 122.1j), which need no card with a static ability.
    let (any_sources, has_hone) = if state.statics_seen {
        let found = static_sources(cards, state);
        let has_hone = on_battlefield && found.honed.iter().any(|&e| state.obj(e).attached_to == Some(id));
        (!found.list.is_empty() || !found.granted.is_empty() || found.retained_layers != 0, has_hone)
    } else {
        (false, false)
    };
    if !has_effects && !has_counters && !has_own && !any_sources && !has_hone && bestowed.is_none() {
        if copy.is_none() && !spell && !room {
            return Object::Bare(card, false);
        }
        if copy.is_none() && !room {
            return Object::Bare(card, true);
        }
    }
    Object::Full(ObjCtx { on_battlefield, in_exile_or_graveyard, has_counters, has_hone, ..o })
}

/// The effects that apply to a card in exile or a graveyard: an ability an effect gave it there (CR 113.6b, 613.1f) - one
/// written out (Q, Stacking the Deck's, Cursecloth Wrappings' embalm) or a
/// keyword (Delay's and Epochrasite's "it gains suspend", CR 702.62a).
fn given_off_the_battlefield(kind: &EffectKind) -> bool {
    matches!(kind, EffectKind::AddAbility(_) | EffectKind::AddKeywords(_))
}

// --- The layer pass (CR 613.7, 613.8) ------------------------------------------------------------------------------------

/// The layers' work for one position and history: each layer's application order, fixed once over every object (CR 613.8:
/// "an effect is said to depend on another if ... applying the other would change ... what it applies to, or what it does
/// to any of the things it applies to"; that is a question about the game, not about one object), and the characteristics
/// worked out with it. Made when first needed, kept on the state (`GameState::layer_pass`) for as long as the position and
/// history are the same. A copy of the state starts with none (`LayerCache`'s `Clone`): no pass is shared between
/// games.
struct Pass {
    key: PassKey,
    /// The state's `epoch` the pass was made at: a pass used at another is checked under `CANTRIP_VERIFY` (`chars_before`).
    built_at: u64,
    /// The length of the history it is for, once anything worked out in it has asked the past: until then it is for any.
    log: std::cell::Cell<Option<usize>>,
    plans: std::cell::RefCell<[Option<std::rc::Rc<Plan>>; LAYERS.len()]>,
    /// The layers whose plans are being made, by index.
    building: std::cell::Cell<u16>,
    /// The layers some entry could be in, by index, once found (`layers_with_entries`).
    occupied: std::cell::Cell<Option<u16>>,
    /// The bestowed objects and the Aura each is (`bestowed_aura`), found with `occupied`.
    bestowed: std::cell::RefCell<Vec<(ObjectId, CardId)>>,
    /// Whether anything could take an object's abilities, once found (`strips`).
    strips: std::cell::Cell<Option<bool>>,
    /// Characteristics worked out: (object, layer index, step, entry applied beyond the step) to what they are there, and
    /// (object, LAYERS.len() + layers done, 0, 0) to what they are once that many layers are done.
    memo: std::cell::RefCell<Memo>,
    /// For each object, what it is once each number of layers is done.
    done: std::cell::RefCell<std::collections::HashMap<ObjectId, [Option<std::rc::Rc<Snap>>; LAYERS.len() + 1], Quick>>,
    /// For each object and layer index, the furthest step kept in `memo`.
    furthest: std::cell::RefCell<std::collections::HashMap<(ObjectId, u8), u32, Quick>>,
}

/// A quick hash for the pass's small keys (the default one guards against inputs chosen to collide, which these are not).
#[derive(Clone, Copy, Default)]
struct Quick;

impl std::hash::BuildHasher for Quick {
    type Hasher = QuickHasher;
    fn build_hasher(&self) -> QuickHasher {
        QuickHasher(0)
    }
}

struct QuickHasher(u64);

impl std::hash::Hasher for QuickHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b as u64);
        }
    }
    fn write_u8(&mut self, n: u8) {
        self.write_u64(n as u64);
    }
    fn write_u16(&mut self, n: u16) {
        self.write_u64(n as u64);
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64);
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

impl Pass {
    fn new(key: PassKey, built_at: u64) -> Pass {
        Pass {
            key,
            built_at,
            log: std::cell::Cell::new(None),
            plans: std::cell::RefCell::new(Default::default()),
            building: std::cell::Cell::new(0),
            occupied: std::cell::Cell::new(None),
            bestowed: std::cell::RefCell::new(Vec::new()),
            strips: std::cell::Cell::new(None),
            memo: std::cell::RefCell::new(std::collections::HashMap::default()),
            furthest: std::cell::RefCell::new(std::collections::HashMap::default()),
            done: std::cell::RefCell::new(std::collections::HashMap::default()),
        }
    }
}

/// The counts in these keys - a layer's entries, its steps - are `u32`: no layer of a game the engine plays to its end
/// (`MAX_GAME_EVENTS`, 2^21 events, RX-1) can have as many entries as that holds, so they never wrap.
/// The pass's characteristics worked out, by (object, layer, step, entry beyond the step).
type Memo = std::collections::HashMap<(ObjectId, u8, u32, u32), std::rc::Rc<Snap>, Quick>;

/// What a pass is made for: the position as the layers read it (`GameState::chars_epoch`, which every write and undo that
/// could change a characteristic moves), and the face-down card being judged as the card it is, if one is
/// (`judged_face_up`): what is worked out while it is judged is kept apart. The history is the pass's `log`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct PassKey {
    epoch: u64,
    judged: Option<ObjectId>,
    judged_as: Option<(ObjectId, CardId)>,
    /// The permanent being judged as it would exist on the battlefield as it enters (`GameState::judged_entering`), which
    /// devotion does not count there: what is worked out for that question is kept apart.
    entering: Option<ObjectId>,
}

impl PassKey {
    /// The key of a pass made for `state` as it stands now.
    fn of(state: &GameState) -> PassKey {
        PassKey { epoch: state.chars_epoch, judged: state.judged_face_up.get(), judged_as: state.judged_as.get(), entering: state.judged_entering.get() }
    }
}

/// An object's characteristics at a point of the layers, with the parts of effects (CR 613.6) that began to apply to it.
#[derive(Clone, PartialEq)]
struct Snap {
    chars: Chars,
    parts: Vec<(ObjectId, *const StaticDef)>,
}

/// One layer's entries, in timestamp order (CR 613.7), and the order the layer applies them in (CR 613.8).
struct Plan {
    entries: Vec<GEntry>,
    order: Vec<u32>,
}

/// The work under way: the state, the history, and the pass for them.
struct Ctx<'a> {
    cards: &'a CardTable,
    state: &'a GameState,
    log: &'a [Record],
    pass: &'a Pass,
}

/// A point of a layer: `len` entries of `order` applied, and then `extra` (an entry a dependency is judged with) if any.
#[derive(Clone, Copy)]
struct Stage<'a> {
    li: usize,
    entries: &'a [GEntry],
    order: &'a [u32],
    len: usize,
    extra: Option<u32>,
    /// Whether what is worked out here may be kept: not in a plan made only for a question asked while the layer's own plan
    /// was being made.
    keep: bool,
}

/// Whether `CANTRIP_VERIFY` is set: the layers check themselves.
pub(crate) fn verifying() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("CANTRIP_VERIFY").is_some())
}

/// The pass for this position and history, made if there is none.
fn pass(cards: &CardTable, state: &GameState, log: &[Record]) -> std::rc::Rc<Pass> {
    let _ = cards;
    let key = PassKey::of(state);
    {
        let cache = state.layer_pass.0.borrow();
        for kept in cache.iter().rev() {
            if let Ok(found) = std::rc::Rc::downcast::<Pass>(kept.clone())
                && found.key == key
                && found.log.get().is_none_or(|len| len == log.len())
            {
                // What the pass holds was worked out asking the past: using it again asks the past again, though nothing
                // reads the history this time - which the rules that find a loop of passes count (`note_read`, `loops`).
                if found.log.get().is_some() {
                    cantrip_api::history::note_read();
                }
                return found;
            }
        }
    }
    let made = std::rc::Rc::new(Pass::new(key, state.epoch));
    let mut cache = state.layer_pass.0.borrow_mut();
    // Passes for other positions are of no more use; those for other lengths of the history are kept beside this one.
    cache.retain(|kept| std::rc::Rc::downcast::<Pass>(kept.clone()).is_ok_and(|p| p.key.epoch == key.epoch));
    // A handful at most: one per history length the layers were asked about at this position.
    if cache.len() >= 8 {
        cache.remove(0);
    }
    cache.push(made.clone());
    made
}

/// The object with its first `layers` layers done (`chars_before` of the layer after them): from the furthest layer kept,
/// each layer in turn, and only the last kept.
fn before(cx: &Ctx, o: &ObjCtx, layers: usize, watch: bool) -> std::rc::Rc<Snap> {
    let mut from = 0;
    let mut snap = None;
    if !watch && let Some(kept) = cx.pass.done.borrow().get(&o.id) {
        for k in (1..=layers).rev() {
            if let Some(found) = &kept[k] {
                from = k;
                snap = Some(found.clone());
                break;
            }
        }
    }
    if from == layers
        && let Some(snap) = snap
    {
        return snap;
    }
    let mut snap = snap.map_or_else(|| Snap { chars: o.start(cx.cards), parts: Vec::new() }, |s| (*s).clone());
    for li in from..layers {
        through(cx, o, li, &mut snap, watch);
    }
    let snap = std::rc::Rc::new(snap);
    if !watch && layers > 0 {
        cx.pass.done.borrow_mut().entry(o.id).or_insert_with(Default::default)[layers] = Some(snap.clone());
    }
    snap
}

/// The object through layer `li`, from `snap`, what the layers before it left it.
fn through(cx: &Ctx, o: &ObjCtx, li: usize, snap: &mut Snap, watch: bool) {
    starting(cx, o, li, snap);
    let plan = plan(cx, li);
    if !plan.order.is_empty() {
        let stage = Stage { li, entries: &plan.entries, order: &plan.order, len: plan.order.len(), extra: None, keep: true };
        apply_steps(cx, o, &stage, 0, snap, watch);
    }
    // CR 702.147a, 116.2b, 709.5e: what the rules give an object for what layer 6 left it.
    if LAYERS[li] == Layer::Ability {
        intrinsic_keyword_abilities(cx.cards, &mut snap.chars);
        if o.obj.face_down && !o.obj.face_down_card() && cx.state.judged_face_up.get() != Some(o.id) {
            turn_face_up_actions(cx.cards, o.obj, &mut snap.chars);
        }
        if o.room {
            unlock_actions(cx.cards, o.obj.marks.doors, &mut snap.chars);
        }
    }
}

/// Any object at `stage` of its layer (what `View::chars` reads while the layer is applied or judged).
fn chars_at(cx: &Ctx, id: ObjectId, stage: &Stage, watch: bool) -> std::rc::Rc<Snap> {
    match object(cx.cards, cx.state, id) {
        Object::Fixed(chars) => std::rc::Rc::new(Snap { chars: *chars, parts: Vec::new() }),
        Object::Bare(card, spell) => std::rc::Rc::new(Snap { chars: bare(cx.cards, card, spell, LAYERS[stage.li]), parts: Vec::new() }),
        Object::Full(o) => at(cx, &o, stage, watch),
    }
}

/// The object at `stage`: as the layers before left it, with what the rules give it at the layer's start and its own
/// characteristic-defining abilities (CR 613.3), and then the entries of the stage that apply to it, each as it stands.
fn at(cx: &Ctx, o: &ObjCtx, stage: &Stage, watch: bool) -> std::rc::Rc<Snap> {
    let keep = stage.keep && !watch;
    let key = |len: usize, extra: Option<u32>| (o.id, stage.li as u8, len as u32, extra.map_or(0, |e| e + 1));
    if keep && let Some(found) = cx.pass.memo.borrow().get(&key(stage.len, stage.extra)) {
        return found.clone();
    }
    // From the furthest step kept no further than the stage, or the layer's start.
    let mut from = 0;
    let mut snap = None;
    if keep {
        let furthest = cx.pass.furthest.borrow().get(&(o.id, stage.li as u8)).copied();
        if let Some(len) = furthest {
            let len = (len as usize).min(stage.len);
            if let Some(found) = cx.pass.memo.borrow().get(&key(len, None)) {
                from = len;
                snap = Some((**found).clone());
            }
        }
    }
    let mut snap = match snap {
        Some(snap) => snap,
        None => {
            let mut start = (*before(cx, o, stage.li, watch)).clone();
            starting(cx, o, stage.li, &mut start);
            if keep {
                cx.pass.memo.borrow_mut().insert(key(0, None), std::rc::Rc::new(start.clone()));
                cx.pass.furthest.borrow_mut().entry((o.id, stage.li as u8)).or_insert(0);
            }
            start
        }
    };
    // Every step on the way is kept, so a later stage starts where this one ends.
    if keep && stage.extra.is_none() {
        for j in from..stage.len {
            let here = Stage { len: j + 1, ..*stage };
            apply_steps(cx, o, &Stage { len: j + 1, ..*stage }, j, &mut snap, watch);
            let _ = here;
            cx.pass.memo.borrow_mut().insert(key(j + 1, None), std::rc::Rc::new(snap.clone()));
        }
        let mut furthest = cx.pass.furthest.borrow_mut();
        let kept = furthest.entry((o.id, stage.li as u8)).or_insert(0);
        *kept = (*kept).max(stage.len as u32);
        drop(furthest);
        return cx.pass.memo.borrow().get(&key(stage.len, None)).cloned().unwrap_or_else(|| std::rc::Rc::new(snap));
    }
    apply_steps(cx, o, stage, from, &mut snap, watch);
    let snap = std::rc::Rc::new(snap);
    if keep {
        cx.pass.memo.borrow_mut().insert(key(stage.len, stage.extra), snap.clone());
    }
    snap
}
/// Applies the entries of `stage` from step `from` on, and its extra entry, to the object.
fn apply_steps(cx: &Ctx, o: &ObjCtx, stage: &Stage, from: usize, snap: &mut Snap, watch: bool) {
    // A card outside the game is affected by nothing but its own characteristic-defining abilities (CR 400.11c).
    if o.obj.zone.is(ZoneKind::Sideboard) {
        return;
    }
    let noting = cx.state.statics_seen && static_sources(cx.cards, cx.state).continuing;
    for j in from..stage.len {
        let entry = &stage.entries[stage.order[j] as usize];
        let here = Stage { len: j, extra: None, ..*stage };
        apply_entry(cx, o, entry, &here, snap, noting, watch);
    }
    if let Some(extra) = stage.extra {
        let here = Stage { extra: None, ..*stage };
        apply_entry(cx, o, &stage.entries[extra as usize], &here, snap, noting, false);
    }
}

/// The object as the layers before `li` leave it (`snap`), with what the rules give it as layer `li` begins (a basic land type's
/// mana ability and a Siege's defeat ability in layer 6, counters in 7c) and its own characteristic-defining abilities of the
/// layer, which apply first (CR 613.3).
fn starting(cx: &Ctx, o: &ObjCtx, li: usize, snap: &mut Snap) {
    let layer = LAYERS[li];
    let chars = &mut snap.chars;
    // CR 612.1, 613.1c, 613.8: the text-changing effects on a permanent or a spell, all together in the order they apply to
    // its text - the one order its words are read in (`cantrip_api::text_changes`). They depend on one another alone, and
    // nothing else in layer 3 on them.
    if layer == Layer::Text && cx.state.text_changed && (o.on_battlefield || o.spell) {
        let words = cantrip_api::text_changes(cx.cards, cx.state, o.id, o.card, o.copy);
        if !words.is_printed() {
            change_text(&words, chars);
        }
    }
    // CR 305.6: the abilities a basic land type carries follow from the types layer 4 settled, as the object's
    // own from the start of layer 6.
    if layer == Layer::Ability && chars.is(CardType::Land) {
        intrinsic_mana(cx.cards, o.def, chars);
    }
    if layer == Layer::Ability && chars.is(CardType::Battle) {
        intrinsic_siege(cx.cards, chars);
    }
    // CR 613.4a, 613.4b: layers 7a and 7b are done, and nothing of 7c has applied: this is its base power. A creature neither
    // they nor its card gave a value is 0/0 (CR 208.5), which its counters and the rest of 7c modify.
    if layer == Layer::PtModify {
        if chars.is(CardType::Creature) {
            chars.power.get_or_insert(0);
            chars.toughness.get_or_insert(0);
        }
        chars.base_power = chars.power;
    }
    if o.has_counters && layer == Layer::PtModify {
        counters(o.obj, chars);
    }
    if o.has_hone && layer == Layer::PtModify {
        let honed = static_sources(cx.cards, cx.state).honed.clone();
        hone(cx, o.id, &honed, chars);
    }
    own_statics(cx, o, layer, chars);
}

thread_local! {
    /// The objects whose own characteristic-defining abilities of layer 7a are being applied (`View::chars_with_defined_pt`).
    static DEFINING: std::cell::RefCell<Vec<ObjectId>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The object's own characteristic-defining abilities of `layer` (CR 604.3, 613.3): they apply first, and depend only on
/// one another (CR 613.8a(c)).
fn own_statics(cx: &Ctx, o: &ObjCtx, layer: Layer, chars: &mut Chars) {
    // Exception text is the object's own too (CR 604.3a, 707.9a); a merged component's text, including its exceptions,
    // keeps its component link (CR 702.140e). Only state with extra texts needs the additional walk.
    let others: Vec<_> = if o.sources.is_empty() && o.copy.is_none_or(|c| c.extra_abilities[0].instances == 0) {
        Vec::new()
    } else {
        cx.cards.texts_linked_with_exclusions_of(cx.state, o.id, o.card, o.copy).skip(1).collect()
    };
    let excluded = match layer {
        Layer::Type => CdaExclusions::TYPES,
        Layer::Color => CdaExclusions::COLOR,
        Layer::PtDefine => CdaExclusions::PT,
        _ => CdaExclusions::NONE,
    };
    let primary_excluded = o.copy.is_some_and(|c| c.excluded_cdas().contains(excluded));
    let mut own = o.def.statics.iter().filter(|_| !primary_excluded).map(|st| (st, None, true))
        .chain(others.iter().filter(|(_, _, e)| !e.contains(excluded)).flat_map(|&(card, link, _)| {
            cx.cards.get(card).statics.iter().map(move |st| (st, link.map(|l| (l, card)), false))
        }))
        .filter(|(s, _, _)| s.own && s.layer == layer)
        .peekable();
    if own.peek().is_none() {
        return;
    }
    let view = View { pass: Some(cx.pass), ..View::new(cx.cards, cx.state, cx.log, layer) };
    // CR 604.3, 613.1f: its own characteristic-defining abilities are static abilities, so layer 6 takes them away, and the layers
    // after it (a power and toughness one, 613.4a) find them gone. Those of layers 4 and 5 were applied before, and stay (CR 613.6).
    // CR 305.7: a land whose subtype an effect sets has lost them in layer 4, after its own characteristic-defining
    // abilities of layer 4 applied first (CR 613.3).
    let lost = (layer >= Layer::Ability && chars.lost_all) || (layer > Layer::Type && chars.text_lost);
    let defining = layer == Layer::PtDefine;
    if defining {
        DEFINING.with(|d| d.borrow_mut().push(o.id));
    }
    for (st, by, primary) in own {
        if lost {
            // A lost CDA does not redefine the copied box. Only the primary card's star-valued box needs its
            // CR 208.2a fallback; an exception or a component never supplies the merged permanent's box.
            if primary && let Some((power, toughness)) = st.lost_pt {
                chars.power = Some(power);
                chars.toughness = Some(toughness);
            }
        } else if layer == Layer::Type {
            let (types, subtypes) = (chars.types, chars.subtypes);
            (st.apply)(&view.as_text(by), o.id, chars);
            subtypes_follow_types(types, subtypes, chars);
        } else {
            (st.apply)(&view.as_text(by), o.id, chars);
        }
    }
    if defining {
        DEFINING.with(|d| d.borrow_mut().pop());
    }
}


/// Each kind of keyword counter on the object (CR 122.1b) as the layer-6 effect it is, "gains [keyword]", at the timestamp
/// of its counters (CR 613.7c), put among the effects in timestamp order.
fn keyword_counters(state: &GameState, id: ObjectId, obj: &Obj, fx: &mut Vec<ContinuousEffect>) {
    for kind in CounterKind::KEYWORDS {
        if obj.counters(kind) > 0
            && let Some(k) = kind.keyword()
        {
            let timestamp = state.counter_stamp(id, kind);
            let at = fx.partition_point(|e| e.timestamp <= timestamp);
            fx.insert(
                at,
                ContinuousEffect {
                    source: id,
                    controller: obj.controller,
                    timestamp,
                    affected: id,
                    kind: EffectKind::AddKeywords(Keywords::of(&[k])),
                    duration: Duration::Indefinite,
                    words: Words::NONE,
                },
            );
        }
    }
}

/// The abilities the rules give an object for a keyword it has once layer 6 is done, whether the keyword is printed, granted
/// or a counter's: decayed's triggered ability (CR 702.147a; its static half, "this creature can't block", is read off the
/// keyword by the blocking rule), and suspend's two triggered abilities, which function in exile (CR 702.62a; its static
/// one is the printed special action that exiles the card from the hand, `cantrip_mechanics::suspend`). One with as many
/// abilities as it can hold is given no more.
fn intrinsic_keyword_abilities(cards: &CardTable, chars: &mut Chars) {
    use cantrip_api::intrinsic::{DECAYED, SUSPEND_CAST, SUSPEND_UPKEEP};
    let given: &[u8] = match (chars.keywords.has(Keyword::Decayed), chars.keywords.has(Keyword::Suspend)) {
        (false, false) => return,
        (true, false) => &[DECAYED],
        (false, true) => &[SUSPEND_UPKEEP, SUSPEND_CAST],
        (true, true) => &[DECAYED, SUSPEND_UPKEEP, SUSPEND_CAST],
    };
    for &index in given {
        let Some(slot) = chars.abilities.iter().position(|a| a.is_none()) else { return };
        chars.abilities[slot] = Some(AbilityRef { card: cards.intrinsic, index });
    }
}

/// Turning a face-down permanent face up is a special action the rules give it (CR 116.2b, 701.40b, 701.58b, 702.37e,
/// 702.168d), not an ability it has, so an effect that takes its abilities ("creatures lose all abilities": Humility, Dress
/// Down) does not take it (Whisperwood Elemental's ruling). Its face-down values carry each one it may be turned up by
/// (`CardTable::turn_up`), which layer 6 may have removed: they are given back once layer 6 is done.
fn turn_face_up_actions(cards: &CardTable, obj: &Obj, chars: &mut Chars) {
    let Some(values) = obj.marks.face_down_as else { return };
    for index in 0..cards.get(values).abilities.len() as u8 {
        let action = AbilityRef { card: values, index };
        if !cards.turns_face_up(action) || chars.abilities.contains(&Some(action)) {
            continue;
        }
        if let Some(slot) = chars.abilities.iter().position(|a| a.is_none()) {
            chars.abilities[slot] = Some(action);
        }
    }
}

/// The static abilities effects have given the object (CR 613.1f) that it has once layer 6 is done, oldest first, each with the
/// timestamp its effect has (CR 613.7a): the later of the object's own and that of the effect that granted the ability.
/// "Loses all abilities" (CR 613.1f) at a later timestamp takes the ones granted before it, and a static ability that took
/// abilities away has taken them from `chars` already: only what the object still has is kept. A grant of the same ability
/// twice is two effects, each with its own timestamp. Guarded on the object's own effects, so an object nothing granted
/// anything to costs nothing here.
fn granted_statics(cards: &CardTable, object_timestamp: u32, fx: &[ContinuousEffect], chars: &Chars) -> Vec<(u32, &'static StaticDef, AbilityRef, Giver)> {
    // Its own: one that affects other objects applies from it as a source (`granted_to_others`).
    effect_grants(object_timestamp, fx.iter(), |ability| matches!(cards.ability(ability), AbilityDef::Static(s) if s.own))
        .into_iter()
        .filter(|(_, ability, _)| chars.abilities.contains(&Some(*ability)))
        .filter_map(|(timestamp, ability, giver)| match cards.ability(ability) {
            AbilityDef::Static(s) => Some((timestamp, s, ability, giver)),
            _ => None,
        })
        .collect()
}

/// The abilities `fx`, an object's own effects in timestamp order, granted it (`EffectKind::AddAbility`, CR 613.1f) that a
/// later "loses all abilities" effect has not taken (CR 613.7), of those `wanted` accepts, oldest first: each with the
/// timestamp its effect has (CR 613.7a: the later of the object's, `object_timestamp`, and the granting effect's) and the
/// effect as its giver. A grant of the same ability twice is two. What a static ability took is not looked at: the caller
/// asks the object's abilities for that. The granted static abilities the layers apply (`granted_statics`,
/// `granted_to_others`) and a given play rule's or way's timestamp (`permissions::rule_timestamp`) are read from here.
pub(crate) fn effect_grants<'a>(
    object_timestamp: u32,
    fx: impl Iterator<Item = &'a ContinuousEffect>,
    mut wanted: impl FnMut(AbilityRef) -> bool,
) -> Vec<(u32, AbilityRef, Giver)> {
    let mut granted: Vec<(u32, AbilityRef, Giver)> = Vec::new();
    for e in fx {
        match e.kind {
            EffectKind::AddAbility(ability) if wanted(ability) => granted.push((e.timestamp.max(object_timestamp), ability, Giver::of_effect(e))),
            EffectKind::LoseAllAbilities => granted.clear(),
            _ => {}
        }
    }
    granted
}

/// The permanents (and graveyard cards) whose static abilities could apply to anything, for the state's current epoch:
/// found once per position, whatever the number of questions asked of it.
/// Whether a permanent (or other source) whose static abilities function now gives other objects abilities (layer 6):
/// a source that has not lost its abilities to a resolved effect, whose card - or the card it copies, or its face - has such
/// a static ability.
pub(crate) fn ability_grants_present(cards: &CardTable, state: &GameState) -> bool {
    static_sources(cards, state).list.iter().any(|&(id, _, lost)| !lost && cards.texts(state, state.obj(id)).any(|c| cards.ability_grants[c.0 as usize]))
}

/// The permanents on the battlefield, then (`emblems`) the emblems in the command zone, whose texts list rules of one of
/// `kinds` (`RuleList::set`) beside their abilities, each in its zone's order (`StaticSources::rules`): every object a walk of
/// those zones for such rules would find them on, and no other, whatever abilities each has lost - which the asker judges
/// as it asks. Found with the layers' sources for the position, so once per position; empty, so unallocated, while none has
/// them.
pub(crate) fn rule_sources(cards: &CardTable, state: &GameState, kinds: u64, emblems: bool) -> Vec<ObjectId> {
    let made = static_sources(cards, state);
    let on = |list: &[(ObjectId, u64)]| list.iter().filter(|&&(_, k)| k & kinds != 0).map(|&(id, _)| id).collect::<Vec<_>>();
    let mut found = on(&made.rules);
    if emblems && !made.emblem_rules.is_empty() {
        found.extend(on(&made.emblem_rules));
    }
    // With `CANTRIP_VERIFY`, every answer is the walk's it stands for: the permanents, then the emblems, whose texts list a kind.
    if verifying() {
        let lists = |id: ObjectId| cards.texts_linked(state, id).any(|(c, _)| cards.rule_lists[c.0 as usize] & kinds != 0);
        let command = state.zone(Zone::COMMAND).iter().copied().filter(|&id| emblems && cards.is_emblem(state.obj(id)));
        let walked: Vec<ObjectId> = state.battlefield().iter().copied().chain(command).filter(|&id| lists(id)).collect();
        assert!(walked == found, "the layers' sources list other permanents with rules of kinds {kinds:#x} than a walk finds");
    }
    found
}

fn static_sources<'a>(cards: &CardTable, state: &'a GameState) -> std::cell::Ref<'a, cantrip_state::StaticSources> {
    {
        let have = state.static_sources.borrow();
        if have.epoch == state.epoch {
            return have;
        }
    }
    {
        let mut made = state.static_sources.borrow_mut();
        made.list.clear();
        made.strippers.clear();
        made.setters.clear();
        made.controllers.clear();
        made.honed.clear();
        made.targeting.clear();
        made.rules.clear();
        made.emblem_rules.clear();
        // The kinds of rules beside its abilities every text of an object lists (`RuleList`), as `static_rules` and the casts
        // walk them (`CardTable::texts_linked`).
        let rule_kinds = |source: ObjectId| cards.texts_linked(state, source).fold(0u64, |set, (c, _)| set | cards.rule_lists[c.0 as usize]);
        // A permanent that has lost all its abilities to an effect keeps the effects its static abilities had applied in
        // layers 1 to 5 by the time layer 6 took them (CR 613.6, Humility with Magus of the Moon); from layer 6 on it has
        // none (CR 613.1f, 613.8a).
        let note = |list: &mut Vec<(ObjectId, ZoneKind, bool)>, source: ObjectId, from: ZoneKind| {
            let sobj = state.obj(source);
            if cards.texts(state, sobj).any(|c| cards.statics[c.0 as usize]) && live(state, source) {
                list.push((source, from, state.lost_all_abilities_to_an_effect(source)));
            }
        };
        for &source in state.battlefield() {
            note(&mut made.list, source, ZoneKind::Battlefield);
            // CR 122.1j: hone counters act on what their permanent is attached to, abilities or none.
            if state.obj(source).counters(CounterKind::Hone) > 0 && live(state, source) {
                made.honed.push(source);
            }
            if cards.texts(state, state.obj(source)).any(|c| cards.targeting_rules[c.0 as usize]) && live(state, source) {
                made.targeting.push(source);
            }
            let kinds = rule_kinds(source);
            if kinds != 0 {
                made.rules.push((source, kinds));
            }
        }
        // An emblem's static abilities function in the command zone (CR 113.6p, 114.4), as a permanent's do on the battlefield.
        // A card there (a commander) has only those that say they function there (`StaticDef::from`, CR 113.6b); its others
        // function on the battlefield alone (CR 113.6), so one with none of the command zone's is no source.
        for &source in state.zone(Zone::COMMAND) {
            if cards.is_emblem(state.obj(source)) {
                note(&mut made.list, source, ZoneKind::Battlefield);
                let kinds = rule_kinds(source);
                if kinds != 0 {
                    made.emblem_rules.push((source, kinds));
                }
            } else if statics_of(cards, state, source).any(|s| s.from == ZoneKind::Command) {
                note(&mut made.list, source, ZoneKind::Command);
            }
        }
        if cards.graveyard_statics {
            for p in state.seats() {
                for &source in state.zone(Zone::graveyard(p)) {
                    note(&mut made.list, source, ZoneKind::Graveyard);
                }
            }
        }
        // A card encoded on a creature functions in exile (CR 702.99a).
        if cards.exile_statics {
            for p in state.seats() {
                // A card exiled face down has no abilities (CR 406.3a).
                for &source in state.zone(Zone::exile(p)).iter().filter(|&&source| !state.obj(source).face_down) {
                    note(&mut made.list, source, ZoneKind::Exile);
                }
            }
        }
        // CR 613.7: static abilities apply in the timestamp order of the objects that have them.
        made.list.sort_by_key(|&(source, _, _)| state.obj(source).timestamp);
        let (mut strippers, mut setters, mut controllers) = (Vec::new(), Vec::new(), Vec::new());
        for &(source, from, lost) in &made.list {
            let statics = || statics_of(cards, state, source);
            // CR 613.1b: a control-changing ability applies in layer 2, before layer 6 could take it.
            if from == ZoneKind::Battlefield && state.obj(source).zone.is(ZoneKind::Battlefield) && statics().any(|s| s.layer == Layer::Control) {
                controllers.push(source);
            }
            if !lost && statics().any(|s| s.loses_all && s.from == from) {
                strippers.push((source, from));
            }
            // CR 305.7, 613.6: an ability that sets land subtypes applies in layer 4, whatever its source loses in layer 6.
            if statics().any(|s| s.sets_land_subtypes && s.from == from) {
                setters.push((source, from));
            }
        }
        made.strippers = strippers;
        made.continuing = made.list.iter().any(|&(source, _, _)| statics_of(cards, state, source).any(|s| s.continues));
        made.setters = setters;
        made.controllers = controllers;
        made.granted.clear();
        for e in &state.effects {
            if let EffectKind::AddAbility(ability) = e.kind
                && matches!(cards.ability(ability), AbilityDef::Static(s) if !s.own)
                && live(state, e.affected)
                && state.obj(e.affected).zone.is(ZoneKind::Battlefield)
                && !made.granted.contains(&e.affected)
            {
                made.granted.push(e.affected);
            }
        }
        made.lingering = made.list.iter().any(|&(source, _, _)| statics_of(cards, state, source).any(|st| st.lingers_until_end_of_turn));
        made.retained_layers = 0;
        made.retained_loses_all = false;
        for e in &state.effects {
            if let Some((st, _, _)) = retained_static(cards, e) {
                if let Some(li) = LAYERS.iter().position(|&layer| layer == st.layer) {
                    made.retained_layers |= 1 << li;
                }
                made.retained_loses_all |= st.loses_all;
                made.continuing |= st.continues;
            }
        }
        made.epoch = state.epoch;
    }
    state.static_sources.borrow()
}

/// The colors the copiable values `id` has give it in layer 1 (CR 613.2a, 707.2): what a copy of it copies as its color
/// (`Query::copiable_colors`).
pub fn copiable_colors(cards: &CardTable, state: &GameState, id: ObjectId) -> ColorSet {
    values_colors(cards, state, id, state.obj(id).copy.as_ref(), u32::MAX)
}

/// The colors `values`, held at `level` of `id`'s copy chain (`GameState::copy_beneath`), give it in layer 1 - `None` its
/// own: as `object` and `ObjCtx::start` read them, but where a copy effect doesn't copy color (CR 707.9c), the colors of
/// the values beneath it, as they are now (CR 613.2a, 613.7).
fn values_colors(cards: &CardTable, state: &GameState, id: ObjectId, values: Option<&Copiable>, level: u32) -> ColorSet {
    let obj = state.obj(id);
    if values.is_some_and(Copiable::color_uncopied) {
        return match state.copy_beneath(id, level) {
            Some((prior, at)) => values_colors(cards, state, id, prior.as_ref(), at),
            None => values_colors(cards, state, id, None, 0),
        };
    }
    let card = match values {
        Some(c) if !obj.own_faces(c) => c.card,
        _ => cards.face(obj.card, obj.transformed),
    };
    let mut chars = initial(cards, card, values);
    if cards.get(card).is_room() && obj.zone.is(ZoneKind::Battlefield) {
        doors(cards, card, obj.marks.doors, values, &mut chars);
    }
    chars.colors
}

/// The copiable values of `card` as an object has them before any layer applies: the card's own, or a copy effect's
/// (`copy`), with the abilities the card prints.
fn initial(cards: &CardTable, card: CardId, copy: Option<&Copiable>) -> Chars {
    let def = cards.get(card);
    let (extra_keywords, colors, pt, no_cost, copy_name, words) = match copy {
        Some(c) => (c.extra_keywords, c.colors, c.pt(), c.has_no_cost(), c.name, c.words),
        None => (Keywords::NONE, None, None, false, None, Words::NONE),
    };
    // "Except it's legendary" or "except it isn't legendary" (CR 707.9b).
    let legendary = copy.and_then(|c| c.legendary_stated()).unwrap_or(def.supertypes.legendary);
    // "Except it's red in addition to its other colors" (CR 707.9d, `Copiable::with_color`): a card's other colors are its mana
    // cost's, its color indicator and color-defining abilities left behind; a token's are what the text that made it gave it
    // (CR 111.4, 707.2), no indicator.
    let colors = match copy {
        Some(c) if c.colors_added() => {
            let others = if !def.oracle { words.colors(def.colors()) } else if no_cost { ColorSet::NONE } else { def.cost.colors() };
            c.colors.map(|added| ColorSet(others.0 | added.0))
        }
        _ => colors,
    };
    // "Except it's a 6/6 green Dinosaur creature" (CR 707.9b, 205.1a): the types and subtypes the exception states, instead of
    // the card's; an instant or sorcery stays one, with its spell types. "Except it's a 4/4 black Zombie": the creature types
    // alone. Changeling, which defines the subtypes it replaced, is not copied (CR 707.9d), though an exception may give it again.
    let types = cantrip_api::copiable_types(def, copy);
    // The type line its copiable values give it, the one its text changes are judged on (`cantrip_api::text_changes`).
    let subtypes = cantrip_api::copiable_subtypes(def, copy);
    let printed_keywords = def.printed_keywords();
    let printed_keywords = if copy.is_some_and(|c| c.excluded_cdas().contains(CdaExclusions::TYPES)) {
        Keywords(printed_keywords.0 & !Keywords::of(&[Keyword::Changeling]).0)
    } else {
        printed_keywords
    };
    let mut abilities = [None; MAX_ABILITIES];
    let mut n = 0;
    // A dungeon or the rules' own card has more abilities than any object does; nothing reads them as an object's.
    for index in 0..def.abilities.len().min(MAX_ABILITIES) {
        abilities[n] = Some(AbilityRef { card, index: index as u8 });
        n += 1;
    }
    for extra in copy.iter().flat_map(|c| c.extra_instances()).take(MAX_ABILITIES - n) {
        abilities[n] = Some(extra);
        n += 1;
    }
    // An Aura's printed enchant ability (CR 702.5a), after the abilities its text lists so their positions stay.
    if def.enchant.is_some() && n < MAX_ABILITIES {
        abilities[n] = Some(AbilityRef::enchant(card));
    }
    let mut chars = Chars {
        card,
        // A token's name is its definition's, or the one the changed text that made it gave it (`CardDef::token_name_under`).
        name: copy_name.unwrap_or(def.name),
        types,
        supertypes: Supertypes { legendary, ..def.supertypes },
        // CR 612.4: a token's subtypes are what the text that made it named.
        subtypes,
        // CR 707.9b: a copy that says what it is gets that, not what the card it copies is (707.9d). A token's color
        // words are its text's (CR 612.4).
        colors: colors.unwrap_or_else(|| words.colors(def.colors())),
        power: pt.map(|(p, _)| p).or(def.power),
        toughness: pt.map(|(_, t)| t).or(def.toughness),
        // Until layer 7c notes what 7a and 7b made it (`starting`), and for good on an object nothing acts on (`bare`).
        base_power: pt.map(|(p, _)| p).or(def.power),
        // CR 612.4: the land type of a token's landwalk is the text's that made it (CR 612.2).
        keywords: Keywords(words.keywords(printed_keywords).0 | extra_keywords.0),
        // CR 612.4: a color word of a token's text is the text's that made it.
        protection: words.colors(def.protection),
        protection_spared: SparedProtection::NONE,
        protection_colorless: false,
        protection_players: 0,
        protection_types: TypeSet::NONE,
        protection_subtypes: SubtypeSet::NONE,
        protection_mana_value: None,
        spell: false,
        protection_colored_spells: false,
        protection_everything: false,
        hexproof_from: worded_hexproof(def.hexproof_from, words),
        must_attack: 0,
        // Printed toxic N (CR 702.164a): the card's, or the one it copies.
        toxic: def.toxic,
        // Printed riot (CR 702.136a): one instance, the card's or the one it copies.
        riot: u16::from(def.riot),
        abilities,
        no_cost,
        name_set: false,
        lost_all: false,
        text_lost: false,
    };
    changeling(&mut chars);
    chars
}

/// Printed "hexproof from [quality]" with the color words of its text as `words` has them (CR 612.2).
fn worded_hexproof(printed: HexproofFrom, words: Words) -> HexproofFrom {
    if printed.colors().is_empty() || words.is_printed() {
        return printed;
    }
    printed.with_colors(words.colors(printed.colors()))
}

/// Changeling (CR 702.73a): "This object is every creature type", a characteristic-defining ability that works in every
/// zone (CR 604.3) and applies first in layer 4 (CR 613.3). It gives only what the object can have: creature types
/// belong to creatures and kindreds (CR 205.3d, 205.3m). Printed changeling or one acquired as part of a copy effect is
/// characteristic-defining (CR 604.3a); one granted in layer 6 gives nothing. A non-creature, non-Kindred object with Changeling that later
/// becomes a creature is not given the types: no printed card can reach that case (Firdoch Core is a Kindred).
fn changeling(chars: &mut Chars) {
    if chars.keywords.has(Keyword::Changeling) && (chars.is(CardType::Creature) || chars.is(CardType::Kindred)) {
        chars.subtypes = chars.subtypes.union(SubtypeSet::CREATURE_TYPES);
    }
}

/// What a Room's unlocked designations leave of it (CR 709.5): "as long as this permanent doesn't have the 'left half
/// unlocked' designation, it doesn't have the name, mana cost, or rules text of this object's left half", and the same of
/// the right. The name is that of the unlocked doors (none, one, or both), unless a copy effect's exception says what it
/// is (CR 707.9b: "except its name is X"), which is no half's name for the rule to take away. Its colors are those of
/// the unlocked doors' mana costs unless a copy effect says otherwise (CR 707.9b), and its abilities the unlocked doors',
/// then any a copy effect added. The unlock special action (CR 709.5e) is no ability of it: the rules give it once
/// layer 6 is done (`unlock_actions`).
fn doors(cards: &CardTable, card: CardId, unlocked: u8, copy: Option<&Copiable>, chars: &mut Chars) {
    let def = cards.get(card);
    let (left, right) = def.split.expect("a Room has two doors");
    let (left_id, right_id) = cards.halves[card.0 as usize].expect("a Room's doors are in the card table");
    if copy.is_none_or(|c| c.name.is_none()) {
        chars.name = match unlocked & (DOOR_LEFT | DOOR_RIGHT) {
            0 => "",
            DOOR_LEFT => left.name,
            DOOR_RIGHT => right.name,
            _ => def.name,
        };
    }
    match copy.and_then(|c| c.colors.map(|colors| (colors, c.colors_added()))) {
        None => chars.colors = def.room_cost(unlocked).colors(),
        // A Room's mana cost is its unlocked doors' (CR 709.5): the colors an "in addition" exception adds join those.
        Some((added, true)) => chars.colors = ColorSet(def.room_cost(unlocked).colors().0 | added.0),
        Some((_, false)) => {}
    }
    let mut abilities = [None; MAX_ABILITIES];
    let mut n = 0;
    let mut push = |ability: AbilityRef| {
        if n < MAX_ABILITIES {
            abilities[n] = Some(ability);
            n += 1;
        }
    };
    for (door, half, id) in [(DOOR_LEFT, left, left_id), (DOOR_RIGHT, right, right_id)] {
        if unlocked & door != 0 {
            for index in 0..half.abilities.len() {
                push(AbilityRef { card: id, index: index as u8 });
            }
        }
    }
    for ability in chars.abilities.into_iter().flatten() {
        push(ability);
    }
    chars.abilities = abilities;
}

/// Unlocking a Room's locked door is a special action the rules give its controller (CR 709.5e, 116.2m), not an ability
/// the permanent has, so an effect that takes its abilities (Humility over an Opalescence-animated Room) does not take
/// it. It is carried as `intrinsic::UNLOCK_LEFT`/`UNLOCK_RIGHT`, one per door still locked, given once layer 6 is done,
/// as turning a face-down permanent face up is (`turn_face_up_actions`).
fn unlock_actions(cards: &CardTable, unlocked: u8, chars: &mut Chars) {
    for (door, index) in [(DOOR_LEFT, cantrip_api::intrinsic::UNLOCK_LEFT), (DOOR_RIGHT, cantrip_api::intrinsic::UNLOCK_RIGHT)] {
        let action = AbilityRef { card: cards.intrinsic, index };
        if unlocked & door != 0 || chars.abilities.contains(&Some(action)) {
            continue;
        }
        if let Some(slot) = chars.abilities.iter().position(|a| a.is_none()) {
            chars.abilities[slot] = Some(action);
        }
    }
}

/// A card's characteristics with no copy effect and nothing acting on it, made once per card (`CardTable::printed`):
/// with `rules`, the abilities the rules give a land by its basic land types and a Siege (layer 6) too. `spell` is not
/// set: it is the object's, not the card's.
fn printed(cards: &CardTable, card: CardId, rules: bool) -> &Chars {
    cards.printed[card.0 as usize][rules as usize].get_or_init(|| {
        let def = cards.get(card);
        let mut chars = initial(cards, card, None);
        if rules {
            if chars.is(CardType::Land) {
                intrinsic_mana(cards, def, &mut chars);
            }
            if chars.is(CardType::Battle) {
                intrinsic_siege(cards, &mut chars);
            }
            intrinsic_keyword_abilities(cards, &mut chars);
        }
        Box::new(chars)
    })
}

/// The parts of effects in parts (`StaticDef::continues`, CR 613.6) that began to apply to an object are kept with it
/// (`Snap::parts`): each static ability's source and the part that applied. "If an effect starts to apply in one layer ...,
/// it will continue to be applied to the same set of objects in each other applicable layer": a later part applies to the
/// object exactly when its first part did, and so to the objects that part's words named then, though they no longer fit
/// those words ("all noncreature artifacts become 2/2 artifact creatures", CR 613.6's third example). Noted only while some
/// static-ability source has an effect in parts (`StaticSources::continuing`).
///
/// A static ability of `source` applied to `id`: its effect, or its effect on that object (`StaticDef::apply_each`).
fn apply_static(st: &StaticDef, view: &View, source: ObjectId, id: ObjectId, chars: &mut Chars) {
    let world = chars.supertypes.world;
    match st.apply_each {
        Some(apply) => apply(view, source, id, chars),
        None => (st.apply)(view, source, chars),
    }
    // The World intervals are kept only where something can make a World (`world::sync`): one that does is marked so
    // (`StaticDef::makes_world`).
    debug_assert!(st.makes_world || !chars.supertypes.world || world, "{}: a static ability that makes a World is marked makes_world()", st.text);
}

/// Every static ability `source`'s card lists (`CardDef::statics`): those of the definition it has, then, for a merged
/// permanent, those of each of its other components (CR 702.140e, `CardTable::texts`).
fn statics_of<'a>(cards: &'a CardTable, state: &'a GameState, source: ObjectId) -> impl Iterator<Item = &'static StaticDef> + use<'a> {
    cards.texts(state, state.obj(source)).flat_map(|c| cards.get(c).statics.iter())
}

/// The first part of the effect `statics[i]` is a part of (CR 613.6): itself, unless it continues the one before it.
fn first_part(statics: &[StaticDef], mut i: usize) -> usize {
    while i > 0 && statics[i].continues {
        i -= 1;
    }
    i
}

fn retained_definition(cards: &CardTable, definition: StaticDefinition) -> &'static StaticDef {
    &cards.get(definition.card).statics[definition.index as usize]
}

fn retained_static(cards: &CardTable, effect: &ContinuousEffect) -> Option<(&'static StaticDef, &'static StaticDef, RetainedStatic)> {
    let EffectKind::RetainedStatic(binding) = effect.kind else { return None };
    Some((retained_definition(cards, binding.definition), retained_definition(cards, binding.first), binding))
}

/// The static ability whose effect `effect` is, outlasting its source (CR 611.3a, `departing_statics`); none for any other.
pub(crate) fn outlasting(cards: &CardTable, effect: &ContinuousEffect) -> Option<&'static StaticDef> {
    retained_static(cards, effect).map(|(st, _, _)| st)
}

/// Effects whose stated lifetime survives their source's departure (CR 611.3a). Keep the definition,
/// original timestamp and linked text, rather than freezing the objects it currently affects.
/// A first part that exists before its layer applies continues through the later layers even if
/// layer 6 takes the source's abilities (CR 613.6).
pub(crate) fn departing_statics(cards: &CardTable, state: &GameState, log: &[Record], leaving: &[ObjectId]) -> Vec<ContinuousEffect> {
    if leaving.is_empty() || !has_lingering_statics(cards, state) {
        return Vec::new();
    }
    let pass = pass(cards, state, log);
    let cx = Ctx { cards, state, log, pass: &pass };
    let mut kept = Vec::new();
    // A lingering effect's first part is a layer-4 one (`StaticDef::lingers_until_end_of_turn`).
    let li = 1;
    debug_assert!(LAYERS[li] == Layer::Type);
    let plan = plan(&cx, li);
    for (at, &index) in plan.order.iter().enumerate() {
        let entry = plan.entries[index as usize];
        let GKind::Static { source, st, by, .. } = entry.kind else { continue };
        if !st.lingers_until_end_of_turn || !leaving.contains(&source) || !state.obj(source).zone.is(ZoneKind::Battlefield) {
            continue;
        }
        let stage = Stage { li, entries: &plan.entries, order: &plan.order, len: at, extra: None, keep: true };
        let snap = chars_at(&cx, source, &stage, false);
        let view = View { stage: Some(stage), pass: Some(&pass), ..View::new(cards, state, log, LAYERS[li]) };
        if !exists(&view, source, source, &snap) {
            continue;
        }
        let giver = entry.giver(cards, state);
        for (card, _) in cards.texts_linked(state, source) {
            let definitions = cards.get(card).statics;
            let Some(first) = definitions.iter().position(|s| std::ptr::eq(s, st)) else { continue };
            let first_definition = StaticDefinition { card, index: first as u32 };
            for (part, _) in definitions.iter().enumerate().skip(first)
                .take_while(|&(part, s)| part == first || s.continues) {
                kept.push(ContinuousEffect {
                    source, controller: state.obj(source).controller, timestamp: entry.timestamp,
                    affected: source,
                    kind: EffectKind::RetainedStatic(RetainedStatic {
                        definition: StaticDefinition { card, index: part as u32 },
                        first: first_definition, by, acquired: giver.by,
                    }),
                    duration: Duration::EndOfTurn, words: cantrip_api::words(cards, state, source),
                });
            }
            break;
        }
    }
    kept
}

/// Guard departure bookkeeping before allocating a list of departing objects.
pub(crate) fn has_lingering_statics(cards: &CardTable, state: &GameState) -> bool {
    state.statics_seen && static_sources(cards, state).lingering
}

/// One continuous effect of a layer, over the whole game.
#[derive(Clone, Copy)]
struct GEntry {
    kind: GKind,
    /// Its timestamp (CR 613.7), and which kind of entry it is at that timestamp: a permanent's static abilities, then
    /// those effects granted others, then resolved effects, then abilities granted an object itself (CR 613.7n: an object's
    /// own static ability is earlier than an effect created with it).
    timestamp: u32,
    seq: u8,
}

#[derive(Clone, Copy)]
enum GKind {
    /// An effect kept by its stated lifetime, with its original source's linked text and timestamp.
    Retained { effect: ContinuousEffect, st: &'static StaticDef, first: *const StaticDef, binding: RetainedStatic },
    /// A static ability of `source` (its own, or one an effect granted it) that applies to the objects it says; `first` is
    /// the first part of its effect (CR 613.6), itself unless it `continues` one, and then it applies to the objects that
    /// part applied to (`Snap::parts`), whatever its words say of them by now.
    Static { source: ObjectId, st: &'static StaticDef, first: *const StaticDef, continues: bool, by: Option<(Linked, CardId)> },
    /// A static ability `holder` was given that affects other objects (CR 613.1f, 613.7a). `ability` is the ability, where
    /// it was given in this very layer (layer 6): it applies only once `holder` has it.
    /// `since` is the stamp of what gave it (`Acquired::stamp`), and `words` are those of its text (`given_text`).
    Given { holder: ObjectId, st: &'static StaticDef, ability: Option<AbilityRef>, by: Linked, since: u32, words: Option<WordsKey> },
    /// A resolved spell's or ability's (CR 611.2), which names the object; a keyword counter's (CR 122.1b, 613.7c). The
    /// effect's parts in this layer on that object (`Parts`: one instruction's changes, `Game::effect_scope`), the first
    /// made of which it is.
    Effect(ContinuousEffect, Parts),
    /// A static ability `holder` was granted that applies to it alone (CR 613.7a), with it as its source; `ability` and
    /// `words` as for `Given`.
    Granted { holder: ObjectId, st: &'static StaticDef, ability: Option<AbilityRef>, by: Linked, since: u32, words: Option<WordsKey> },
    /// What bestow makes of `object` while it is bestowed (CR 702.103b): the card types and subtypes of `aura`, in place of its own
    /// (CR 205.1a, layer 4), and its enchant ability (layer 6).
    Bestow { object: ObjectId, aura: CardId },
}

/// Where the parts of one resolved effect in a layer are among the game's effects (`GameState::effects`): from index `at`
/// on, the `n` effects with its timestamp, source and object that apply in the layer (CR 613.6, 613.7b: the changes one
/// instruction makes, `Game::effect_scope`). One part, the effect itself, for an effect made alone and for a keyword
/// counter's. `guarded`: a part does something only to an object that has something (`part_applies`); `off`: a part is given
/// a card in exile or a graveyard (`given_off_the_battlefield`).
#[derive(Clone, Copy)]
struct Parts {
    at: u32,
    n: u32,
    guarded: bool,
    off: bool,
}

impl Parts {
    const ONE: Parts = Parts { at: 0, n: 1, guarded: false, off: false };
}

/// Whether `b` is a part of the effect `a` is a part of: made with its timestamp (CR 613.7b), by the same source, on the
/// same object. Two effects made apart never share a timestamp.
fn one_effect(a: &ContinuousEffect, b: &ContinuousEffect) -> bool {
    a.timestamp == b.timestamp && a.source == b.source && a.affected == b.affected
}

/// Whether a resolved effect's change of `kind` does something to an object with `chars`: "all creature types" and a set
/// creature type only on a creature or a Kindred, an added subtype only
/// on an object with a card type it corresponds to (CR 205.3d: a "Spider Hero in addition to its other types" only while
/// it is a creature or a Kindred), a set land type only on a land (CR 305.7). Every other change does what it says to
/// whatever it is applied to.
fn part_applies(kind: &EffectKind, chars: &Chars) -> bool {
    match *kind {
        EffectKind::AddAllCreatureTypes | EffectKind::SetCreatureType(_) => chars.is(CardType::Creature) || chars.is(CardType::Kindred),
        EffectKind::AddSubtype(s) => s.card_types().0 & chars.types.0 != 0,
        EffectKind::SetLandType(_) => chars.is(CardType::Land),
        _ => true,
    }
}

/// Whether what a change of `kind` does depends on the object it is applied to (`part_applies`).
fn guarded(kind: &EffectKind) -> bool {
    matches!(
        kind,
        EffectKind::AddAllCreatureTypes
            | EffectKind::SetCreatureType(_)
            | EffectKind::AddSubtype(_)
            | EffectKind::SetLandType(_)
    )
}

/// Where a change comes among the parts of one effect in its layer (CR 613.6). One effect's parts are simultaneous: "becomes
/// a green Elk creature" makes the object a creature and an Elk at once, not in the order the card's code wrote them. So
/// they apply by what each does, not by the order made: first what sets the card types (dropping the subtypes of the types
/// lost, CR 205.1a); then what takes away (supertypes, subtypes, abilities, keywords) or sets the colors; then what adds card
/// types or supertypes; then what sets a family of subtypes, judged on the types the effect made (CR 205.3d: an Elk only if
/// it is now a creature); last what adds. The parts of one rank are in the order made, and commute in everything a printed
/// effect does (two adds; two removals; a creature type and a land type set): only two settings of one characteristic in
/// one effect - which no effect prints - or the order of two abilities granted together would tell the order apart.
fn part_rank(kind: &EffectKind) -> u8 {
    match kind {
        EffectKind::SetTypes(_) => 0,
        EffectKind::LoseSupertypes(_)
        | EffectKind::LoseAllCreatureTypes
        | EffectKind::LoseSubtypesOf(_)
        | EffectKind::LoseAllAbilities
        | EffectKind::LoseKeywords(_)
        | EffectKind::LoseBandsWithOthers
        | EffectKind::LoseEnchant(_)
        | EffectKind::SetColors(_) => 1,
        EffectKind::AddTypes(_) | EffectKind::AddSupertypes(_) => 2,
        EffectKind::SetCreatureType(_) | EffectKind::SetLandType(_) => 3,
        _ => 4,
    }
}
const PART_RANKS: u8 = 5;

/// The parts of the effect `e` is the first of (`Parts`) in `layer`, from the game's effects, in the order made.
fn parts_of<'s>(state: &'s GameState, e: ContinuousEffect, parts: Parts, layer: Layer) -> impl Iterator<Item = &'s ContinuousEffect> + 's {
    let from = state.effects.get(parts.at as usize..).unwrap_or(&[]);
    from.iter().filter(move |p| one_effect(&e, p) && entry_layer(p.kind) == Some(layer)).take(parts.n as usize)
}

/// Whether a part of one effect does something to an object in its zone (`given_off_the_battlefield`) with `chars`, as the
/// parts before it left it (`part_applies`).
fn part_applies_to(o: &ObjCtx, part: &ContinuousEffect, chars: &Chars) -> bool {
    (o.on_battlefield || o.spell || given_off_the_battlefield(&part.kind)) && part_applies(&part.kind, chars)
}

/// Applies the parts of one effect in `layer` to an object (CR 613.6), by rank (`part_rank`): each part that does something
/// to it as the parts before it left it (`part_applies_to`).
fn apply_parts(cards: &CardTable, state: &GameState, o: &ObjCtx, e: ContinuousEffect, parts: Parts, layer: Layer, chars: &mut Chars) {
    for rank in 0..PART_RANKS {
        for part in parts_of(state, e, parts, layer).filter(|p| part_rank(&p.kind) == rank) {
            if part_applies_to(o, part, chars) {
                apply_effect(cards, part, layer, chars);
            }
        }
    }
}

/// Whether one effect's parts in `layer` apply differently to an object as it is (`here`) and as another effect would leave
/// it (`there`): the dependency system's question of an effect of several parts (CR 613.8a: applying the other changes what
/// a part applies to), each part judged where it comes in the effect, on the object as the effect's parts before it left it.
fn parts_apply_differently(cards: &CardTable, state: &GameState, o: &ObjCtx, e: ContinuousEffect, parts: Parts, layer: Layer, here: &Chars, there: &Chars) -> bool {
    let (mut here, mut there) = (*here, *there);
    for rank in 0..PART_RANKS {
        for part in parts_of(state, e, parts, layer).filter(|p| part_rank(&p.kind) == rank) {
            let (on_here, on_there) = (part_applies_to(o, part, &here), part_applies_to(o, part, &there));
            if on_here != on_there {
                return true;
            }
            if on_here {
                apply_effect(cards, part, layer, &mut here);
                apply_effect(cards, part, layer, &mut there);
            }
        }
    }
    false
}

impl GEntry {
    /// What it says, for a message.
    fn text(&self) -> &'static str {
        match self.kind {
            GKind::Static { st, .. } | GKind::Given { st, .. } | GKind::Granted { st, .. } | GKind::Retained { st, .. } => st.text,
            GKind::Effect(..) => "a resolved effect",
            GKind::Bestow { .. } => "bestow",
        }
    }

    /// The object whose effect it is, and the effect, for the abilities' givers (`ability_givers`), named as `Acquired` has it: a
    /// resolved effect by its timestamp; a static ability by its source, by which of its source's it is, so two are two effects (CR
    /// 607.5), and by what gave its source that ability - its own text, or the copy effect that gave it that text
    /// (`GameState::copied_by`: an object that becomes a copy of a granter a second time grants a new ability, though no moment
    /// parts the two copies), or the effect that granted it. A timestamp that only orders the entry (CR 613.7a, 613.7e-g) is none of
    /// it, and when the object lost what it gives is kept apart (`GameState::given`).
    fn giver(&self, cards: &CardTable, state: &GameState) -> Giver {
        let grant = |source: ObjectId, stamp: u32, part: usize| Acquired { by: AcquiredBy::Grant, stamp, part: u8::try_from(part).unwrap_or(u8::MAX), source, donor: ObjectId::NONE };
        let part_of = |source: ObjectId, st: &'static StaticDef| {
            let obj = state.obj(source);
            match cards.halves.get(cards.current(obj).0 as usize).copied().flatten() {
                // A Room's doors count alike whichever is locked (CR 709.5).
                Some((left, right)) => [left, right].into_iter().flat_map(|door| cards.get(door).statics).position(|s| std::ptr::eq(s, st)),
                None => statics_of(cards, state, source).position(|s| std::ptr::eq(s, st)),
            }
            .unwrap_or(0)
        };
        match self.kind {
            GKind::Retained { effect, binding, .. } => Giver {
                static_grant: true,
                ..Giver::entry(effect.source, binding.acquired, self.timestamp)
            },
            GKind::Static { source, st, .. } => {
                let stamp = state.copied_by(source).stamp;
                Giver { static_grant: true, ..Giver::entry(source, grant(source, stamp, part_of(source, st)), self.timestamp) }
            }
            GKind::Given { holder, st, since, words, .. } | GKind::Granted { holder, st, since, words, .. } => Giver { words: words.unwrap_or(WordsKey::PRINTED), worded: words.is_some(), static_grant: true, ..Giver::entry(holder, grant(holder, since, part_of(holder, st)), self.timestamp) },
            GKind::Effect(e, _) => Giver::entry(e.source, grant(ObjectId::NONE, self.timestamp, 0), self.timestamp),
            // "Enchant creature" is its own: its bestow ability's.
            GKind::Bestow { .. } => Giver::NONE,
        }
    }

    /// Whether another effect could change whether it applies to an object or what it does there (CR 613.8a(b)), which is
    /// what the dependency system judges: a static ability's reach and effect ("other creatures", "each land", "+1/+1 for
    /// each artifact"), and the resolved effects that do something only to an object that has something - a text change,
    /// only where its word is (CR 612.1); "all creature types", a creature type set and a subtype added, only to an object
    /// of a card type it corresponds to (CR 205.3d). Every other resolved effect names the objects it applies to (CR
    /// 611.2c) and does the same to each whatever was done before it. Every static ability is judged - a later part of an
    /// effect too, which applies to the set its first part did (CR 613.6) but may do what other objects decide, and an
    /// ability granted an object, to it alone. A resolved effect of several parts in the layer is judged if any part is
    /// (`Parts::guarded`).
    fn dependent(&self) -> bool {
        match self.kind {
            // A later part applies to the set its first part did (CR 613.6), but what it does may still depend on others.
            GKind::Static { .. } | GKind::Given { .. } | GKind::Granted { .. } | GKind::Retained { .. } => true,
            GKind::Effect(e, parts) => if parts.n > 1 { parts.guarded } else { guarded(&e.kind) },
            GKind::Bestow { .. } => false,
        }
    }
}

/// The plan of layer `li`, made if there is none, once per pass.
fn plan(cx: &Ctx, li: usize) -> std::rc::Rc<Plan> {
    if let Some(plan) = cx.pass.plans.borrow()[li].clone() {
        return plan;
    }
    let bit = 1u16 << li;
    // Unreachable, an invariant of the reads the layers make: while layer `li` is being ordered, every read is of an earlier
    // layer (`chars_in` with a `stop` at or before it: a layer's start, collect_entries' holders through layer 6 only for
    // the layers after it, `hone` through layer 4) or of `li` itself at a stage (`View` with a stage, and
    // `View::chars_with_defined_pt`, which reads 7a at the stage until 7a is done). Nothing asks for the whole of a layer
    // that is being ordered.
    if cx.pass.building.get() & bit != 0 {
        unreachable!("the layers asked for layer {:?} while ordering it", LAYERS[li]);
    }
    if layers_with_entries(cx) & bit == 0 {
        let plan = std::rc::Rc::new(Plan { entries: Vec::new(), order: Vec::new() });
        cx.pass.plans.borrow_mut()[li] = Some(plan.clone());
        return plan;
    }
    cx.pass.building.set(cx.pass.building.get() | bit);
    let mut entries = collect_entries(cx, li);
    let order = order_entries(cx, li, &mut entries);
    cx.pass.building.set(cx.pass.building.get() & !bit);
    let plan = std::rc::Rc::new(Plan { entries, order });
    cx.pass.plans.borrow_mut()[li] = Some(plan.clone());
    plan
}

/// The layers some entry could be in, by index: those of the static abilities of every source, of the resolved effects, of
/// keyword counters (layer 6), and of granted static abilities (layers 7a on, where they are worked out). Found once a pass.
fn layers_with_entries(cx: &Ctx) -> u16 {
    if let Some(mask) = cx.pass.occupied.get() {
        return mask;
    }
    let (cards, state) = (cx.cards, cx.state);
    let bit = |layer: Layer| LAYERS.iter().position(|&l| l == layer).map_or(0, |i| 1u16 << i);
    let mut mask = 0u16;
    let mut granting = false;
    if state.statics_seen {
        let found = static_sources(cards, state);
        mask |= found.retained_layers;
        for &(source, _, _) in &found.list {
            for st in statics_of(cards, state, source) {
                mask |= bit(st.layer);
            }
        }
        granting = !found.granted.is_empty();
    }
    // Static abilities a static ability gives (CR 613.1f) apply from layer 6 on.
    granting |= state.statics_seen && static_grants_present(cards, state);
    if granting {
        mask |= bit(Layer::Ability);
    }
    for e in &state.effects {
        if let Some(layer) = effect_layer(e.kind) {
            mask |= bit(layer);
        }
        granting |= matches!(e.kind, EffectKind::AddAbility(_));
    }
    if granting {
        for layer in [Layer::PtDefine, Layer::PtSet, Layer::PtModify, Layer::PtSwitch] {
            mask |= bit(layer);
        }
    }
    let mut bestowed = cx.pass.bestowed.borrow_mut();
    bestowed.clear();
    let mut note = |id: ObjectId| bestowed.extend(bestowed_aura(cards, state, id).map(|aura| (id, aura)));
    let mut counters = false;
    // A card judged as a spell is noted below, wherever it is.
    let judged = state.judged_as.get().map(|(id, _)| id);
    for &id in state.battlefield().iter().chain(state.zone(Zone::PHASED_OUT)) {
        let obj = state.obj(id);
        counters |= obj.has_counters();
        if obj.bestowed && judged != Some(id) {
            note(id);
        }
    }
    state.zone(Zone::STACK).iter().for_each(|&id| note(id));
    if let Some((id, _)) = state.judged_as.get().filter(|&(id, _)| !state.obj(id).zone.is(ZoneKind::Stack)) {
        note(id);
    }
    if counters {
        mask |= bit(Layer::Ability);
    }
    if !bestowed.is_empty() {
        mask |= bit(Layer::Type) | bit(Layer::Ability);
    }
    cx.pass.occupied.set(Some(mask));
    mask
}

/// How a static ability printed on `text`, one of `source`'s texts (`CardTable::texts_linked`), is asked: by a merged
/// component's link where it is one (CR 702.140e); by `source`'s own link but naming `text` where `text` is an unlocked
/// door rather than the Room's text (CR 709.5, 607.1: a door's abilities are linked as the Room's, but what one gives -
/// "the card's delayed ability" - is printed on the door); else as `source`'s own text.
fn asked_as(cards: &CardTable, state: &GameState, source: ObjectId, text: CardId, link: Option<Linked>) -> Option<(Linked, CardId)> {
    match link {
        Some(link) => Some((link, text)),
        None if text != cards.current(state.obj(source)) => Some((cards.linked_to(state, source), text)),
        None => None,
    }
}

/// Every continuous effect of layer `li` over the whole game, in timestamp order (CR 613.7): the static abilities of the
/// permanents (and cards that function elsewhere) that have them still, those effects granted permanents to give others,
/// resolved effects and keyword counters, and those effects granted objects themselves.
fn collect_entries(cx: &Ctx, li: usize) -> Vec<GEntry> {
    let layer = LAYERS[li];
    let (cards, state) = (cx.cards, cx.state);
    let mut entries = Vec::new();
    if state.statics_seen {
        let (list, granted_holders) = {
            let found = static_sources(cards, state);
            (found.list.clone(), found.granted.clone())
        };
        // Whether each still exists - its source has not lost it - is judged as the layer applies (`exists`).
        for (source, from, _) in list {
            // A merged permanent's other components' static abilities are its own (CR 702.140e), at its timestamp.
            for (text, link) in cards.texts_linked(state, source) {
                let statics = cards.get(text).statics;
                for (i, st) in statics.iter().enumerate() {
                    if st.own || st.layer != layer || st.from != from {
                        continue;
                    }
                    let first = &statics[first_part(statics, i)];
                    let by = asked_as(cards, state, source, text, link);
                    let kind = GKind::Static { source, st, first, continues: st.continues, by };
                    entries.push(GEntry { kind, timestamp: state.obj(source).timestamp, seq: 0 });
                }
            }
        }
        // The static abilities effects gave permanents that affect other objects, in their timestamp order (CR 613.7a).
        for holder in granted_holders {
            for (timestamp, holder, st, by, since, words) in granted_to_others(cx, holder, layer) {
                entries.push(GEntry { kind: GKind::Given { holder, st, ability: None, by, since, words }, timestamp, seq: 1 });
            }
        }
    }
    // The parts of one effect in this layer on one object are one entry (CR 613.6, 613.8b: an effect that depends on it
    // waits for all of it): the effects made with one timestamp by one source (`one_effect`, `Game::effect_scope`), which
    // are among the entries
    // this loop has pushed under that timestamp.
    let resolved = entries.len();
    for (i, e) in state.effects.iter().enumerate().filter(|(_, e)| entry_layer(e.kind) == Some(layer)) {
        let part_of = entries[resolved..]
            .iter_mut()
            .rev()
            .take_while(|entry| entry.timestamp == e.timestamp)
            .find_map(|entry| match &mut entry.kind {
                GKind::Effect(first, parts) if one_effect(first, e) => Some(parts),
                _ => None,
            });
        match part_of {
            Some(parts) => {
                parts.n += 1;
                parts.guarded |= guarded(&e.kind);
                parts.off |= given_off_the_battlefield(&e.kind);
            }
            None => {
                let at = u32::try_from(i).unwrap_or(u32::MAX);
                let parts = Parts { at, n: 1, guarded: guarded(&e.kind), off: given_off_the_battlefield(&e.kind) };
                entries.push(GEntry { kind: GKind::Effect(*e, parts), timestamp: e.timestamp, seq: 2 });
            }
        }
    }
    for e in &state.effects {
        if let Some((st, first, binding)) = retained_static(cards, e)
            && st.layer == layer
        {
            entries.push(GEntry { kind: GKind::Retained { effect: *e, st, first, binding }, timestamp: e.timestamp, seq: 0 });
        }
    }
    // What bestow makes of an object is the effect of a static ability of its own (CR 702.103a), so it has the timestamp the object
    // has (CR 613.7a), and a new one with it: as the permanent enters (CR 613.7d) and each time the Aura becomes attached (CR
    // 613.7e). A card judged as the spell it would be has the one it would get as that is put on the stack, later than any.
    if matches!(layer, Layer::Type | Layer::Ability) {
        for &(object, aura) in cx.pass.bestowed.borrow().iter() {
            let timestamp = if state.judged_as.get().is_some_and(|(card, _)| card == object) { u32::MAX } else { state.obj(object).timestamp };
            entries.push(GEntry { kind: GKind::Bestow { object, aura }, timestamp, seq: 0 });
        }
    }
    // CR 122.1b, 613.1f, 613.7c: the ability a keyword counter gives applies in layer 6 at the timestamp of its counters, in
    // timestamp order with the effects there, so "loses all abilities" takes it from counters put on before it and not from
    // those put on after.
    if layer == Layer::Ability {
        for zone in [Zone::BATTLEFIELD, Zone::PHASED_OUT] {
            for &id in state.zone(zone) {
                let obj = state.obj(id);
                if obj.became.is_none() && obj.has_counters() {
                    let mut fx = Vec::new();
                    keyword_counters(state, id, obj, &mut fx);
                    for e in fx {
                        entries.push(GEntry { kind: GKind::Effect(e, Parts::ONE), timestamp: e.timestamp, seq: 2 });
                    }
                }
            }
        }
    }
    // The static abilities effects have granted objects that they still have once layer 6 is done, each with its timestamp
    // (CR 613.7a), applying to the object alone.
    if layer >= Layer::PtDefine {
        let mut holders: Vec<ObjectId> = Vec::new();
        for e in &state.effects {
            if let EffectKind::AddAbility(ability) = e.kind
                && matches!(cards.ability(ability), AbilityDef::Static(s) if s.own && s.layer == layer)
                && !holders.contains(&e.affected)
            {
                holders.push(e.affected);
            }
        }
        for holder in holders {
            let obj = state.obj(holder);
            let on_battlefield = (obj.zone.is(ZoneKind::Battlefield) || obj.zone.is(ZoneKind::PhasedOut)) && obj.became.is_none();
            if !(on_battlefield || obj.zone.is(ZoneKind::Stack)) || state.last_known(holder).is_some() {
                continue;
            }
            let fx: Vec<ContinuousEffect> = state.effects.iter().filter(|e| e.affected == holder).copied().collect();
            let chars = chars_in(cx, holder, Layer::PtDefine);
            for (timestamp, st, ability, giver) in granted_statics(cards, obj.timestamp, &fx, &chars) {
                if st.layer == layer {
                    let by = given_ability(cards, state, holder, ability, giver);
                    let words = given_text(cards, state, holder, ability, giver);
                    entries.push(GEntry { kind: GKind::Granted { holder, st, ability: None, by, since: giver.by.stamp, words }, timestamp, seq: 3 });
                }
            }
        }
        // The static abilities a static ability gave a permanent (CR 613.1f), each at the later of the permanent's
        // timestamp and its giver's (CR 613.7a): found among the abilities each permanent has once layer 6 is done, where
        // some static ability could give abilities.
        if static_grants_present(cards, state) {
            for &holder in state.battlefield() {
                let chars = chars_in(cx, holder, Layer::PtDefine);
                let statics: Vec<(usize, AbilityRef, &'static StaticDef)> = chars
                    .abilities
                    .iter()
                    .enumerate()
                    .filter_map(|(slot, a)| match a.map(|a| (a, cards.ability(a))) {
                        Some((a, AbilityDef::Static(st))) if st.layer == layer => Some((slot, a, st)),
                        _ => None,
                    })
                    .collect();
                if statics.is_empty() {
                    continue;
                }
                let by_effect =
                    |a: AbilityRef| state.effects.iter().any(|e| e.affected == holder && e.kind == EffectKind::AddAbility(a));
                let mut givers = None;
                for (slot, ability, st) in statics {
                    if by_effect(ability) {
                        continue;
                    }
                    let givers = *givers.get_or_insert_with(|| givers_in(cx, holder));
                    if givers[slot].object == ObjectId::NONE {
                        continue;
                    }
                    let timestamp = state.obj(holder).timestamp.max(state.obj(givers[slot].object).timestamp);
                    let by = given_ability(cards, state, holder, ability, givers[slot]);
                    let words = given_text(cards, state, holder, ability, givers[slot]);
                    let since = givers[slot].by.stamp;
                    let kind = if st.own { GKind::Granted { holder, st, ability: None, by, since, words } } else { GKind::Given { holder, st, ability: None, by, since, words } };
                    entries.push(GEntry { kind, timestamp, seq: if st.own { 3 } else { 1 } });
                }
            }
        }
    }
    entries.sort_by_key(|e| (e.timestamp, e.seq));
    entries
}

/// Whether `entry`, at `stage`, applies to the object as `snap` has it.
fn applies(view: &View, o: &ObjCtx, entry: &GEntry, snap: &Snap) -> bool {
    let id = o.id;
    match entry.kind {
        GKind::Retained { effect, st, first, binding } => {
            o.on_battlefield
                && if st.continues {
                    snap.parts.iter().any(|&(source, part)| source == effect.source && std::ptr::eq(part, first))
                } else {
                    (st.affects)(&view.as_text(binding.by), effect.source, id, &snap.chars)
                }
        }
        GKind::Static { source, st, first, continues, by } => {
            let applies = (o.on_battlefield || st.everywhere)
                && if continues {
                    snap.parts.iter().any(|&(s, part)| s == source && std::ptr::eq(part, first))
                } else {
                    exists(view, source, id, snap) && (st.affects)(&view.as_text(by), source, id, &snap.chars)
                };
            if applies && verifying() {
                verify_reach(view.cards, view.state, source, id, st);
            }
            applies
        }
        GKind::Given { holder, st, ability, by, words, .. } => {
            o.on_battlefield
                && ability.is_none_or(|a| view.chars(holder).abilities.contains(&Some(a)))
                && (st.affects)(&view.as_given(by, words), holder, id, &snap.chars)
        }
        // One part alone: where its zone and the object admit it (`part_applies`).
        GKind::Effect(e, parts) if parts.n <= 1 => {
            e.affected == id
                && (o.on_battlefield || o.spell || (o.in_exile_or_graveyard && given_off_the_battlefield(&e.kind)))
                && part_applies(&e.kind, &snap.chars)
        }
        // Several: to its object, where its zone admits any part; each part is judged where it comes in the effect
        // (`apply_parts`), and the dependency system asks of every part (`parts_apply_differently`).
        GKind::Effect(e, parts) => e.affected == id && (o.on_battlefield || o.spell || (o.in_exile_or_graveyard && parts.off)),
        GKind::Granted { holder, ability, .. } => holder == id && ability.is_none_or(|a| snap.chars.abilities.contains(&Some(a))),
        GKind::Bestow { object, .. } => object == id,
    }
}

/// What `st`, a static ability of `source`, does as timestamps order it (`Footprint`, read from its text), kept for the checks.
fn footprint_of(cards: &CardTable, state: &GameState, source: ObjectId, st: &'static StaticDef) -> Footprint {
    thread_local! {
        static READ: std::cell::RefCell<std::collections::HashMap<*const StaticDef, Footprint>> = std::cell::RefCell::default();
    }
    READ.with(|read| *read.borrow_mut().entry(st).or_insert_with(|| Footprint::of_static(st, cards.get(cards.current(state.obj(source))).name)))
}

/// Holds a static ability to what its text was read as acting on (`Footprint::of_static`), by which no one is asked the order of
/// two timestamps (CR 613.7m, `timestamp_order`): one said to act on its own object, or on what that is attached to, acts on nothing
/// else.
fn verify_reach(cards: &CardTable, state: &GameState, source: ObjectId, affected: ObjectId, st: &'static StaticDef) {
    let does = footprint_of(cards, state, source, st);
    let own = does.own.is_none() || source == affected;
    let host = does.host.is_none() || state.obj(source).attached_to == Some(affected);
    assert!(own && host, "{:?} of {} was read as acting on {} alone, and acts on {affected:?}", st.text, cards.get(state.obj(source).card).name, if own { "its host" } else { "itself" });
}

/// Holds an effect found to depend on another (CR 613.8a) to what its text was read as reading (`Footprint::reads`): one that
/// is said to read nothing its own layer adds depends on nothing that only adds there. What takes its ability away is another
/// matter, which `Footprint::against` asks about by itself.
fn verify_reads(cards: &CardTable, state: &GameState, a: &GEntry, b: &GEntry) {
    let does = |entry: &GEntry| match entry.kind {
        GKind::Static { source, st, .. } => Some((footprint_of(cards, state, source, st), st)),
        GKind::Given { holder, st, .. } => Some((footprint_of(cards, state, holder, st), st)),
        _ => None,
    };
    let (Some((a, text)), Some((b, _))) = (does(a), does(b)) else { return };
    let acts = |does: Footprint| does.wide.with(does.host).with(does.own);
    let both = Acts(acts(a).0 & acts(b).0);
    let addition = both == Acts::GIVE && !acts(b).has(Acts::TAKE) || both == Acts::CHANGE_PT || both == Acts::LAND_TYPES || both == Acts::ADD_COLOR;
    assert!(!addition || a.reads.meets(both), "{:?} was read as reading nothing that its layer adds, and depends on what does", text.text);
}

/// Whether a static ability of `source` that has not begun to apply (CR 613.6) exists at this stage: its source has not lost
/// it, to "loses all abilities" in layer 6 (CR 613.1f), or with the rest of its rules text to another's effect setting its
/// land subtypes in layer 4 (CR 305.7, including what a copy effect gave it). Each of those changes the existence of the
/// abilities it takes (CR 613.8a), so it is judged where the layer stands: one that applies first takes them, one that
/// applies after them does not undo what they did. Asked of the source as it stands at the stage (a read, for the
/// dependency system); free where nothing on the battlefield or among the effects takes abilities.
fn exists(view: &View, source: ObjectId, id: ObjectId, snap: &Snap) -> bool {
    if view.stop < Layer::Type || !strips(view) {
        return true;
    }
    let chars = if source == id { snap.chars } else { view.chars(source) };
    !(chars.text_lost || (view.stop >= Layer::Ability && chars.lost_all))
}

/// Whether anything in the game could take an object's abilities: a "loses all abilities" static ability or one that sets
/// land subtypes among the static-ability sources, or a resolved "loses all abilities" or "is a [basic land type]".
fn strips(view: &View) -> bool {
    match view.pass {
        Some(pass) => {
            if let Some(found) = pass.strips.get() {
                return found;
            }
            let found = strippers_present(view.cards, view.state);
            pass.strips.set(Some(found));
            found
        }
        None => strippers_present(view.cards, view.state),
    }
}

fn strippers_present(cards: &CardTable, state: &GameState) -> bool {
    state.effects.iter().any(|e| matches!(e.kind, EffectKind::LoseAllAbilities | EffectKind::SetLandType(_)))
        || (state.statics_seen && abilities_may_be_lost(cards, state))
}

/// What `entry` does to the object, which it applies to: what it says (`apply_written`), and in layer 4 what that leaves of
/// the object's subtypes (`subtypes_follow_types`).
fn apply_raw(view: &View, layer: Layer, o: &ObjCtx, entry: &GEntry, chars: &mut Chars) {
    if layer != Layer::Type {
        return apply_written(view, layer, o, entry, chars);
    }
    let (types, subtypes) = (chars.types, chars.subtypes);
    apply_written(view, layer, o, entry, chars);
    subtypes_follow_types(types, subtypes, chars);
}

/// The subtypes an object's card types allow, the one place the layers decide it (CR 205.3d, 205.1a), asked after each
/// change of layer 4 (`apply_raw`, `own_statics`) and of a copy effect's exceptions (`initial`), with `types` and
/// `subtypes` what the object had before the change. CR 205.3d: "An object can't gain a subtype that doesn't correspond
/// to one of that object's types": a subtype the change gave that no card type of the object's corresponds to is not
/// gained. CR 205.1a: "If an object's card type is removed, the subtypes correlated with that card type will remain if
/// they are also the subtypes of a card type the object currently has; otherwise, they are also removed for the entire
/// time the object's card type is removed": the change that takes a card type takes those subtypes. What the change left
/// alone stays. Kept step by step as the layer applies, the layer-4 result keeps it whatever the order of the effects; a
/// later effect that gives the card type back does not give back what was removed, and an effect that adds a subtype
/// waits for one that gives it the card type, by dependency (CR 613.8a: `part_applies`, `Judge::depends`). An effect that
/// takes a card type waits for nothing by it: what it takes with the type, it takes from whatever came before it (CR 613.7).
fn subtypes_follow_types(types: TypeSet, subtypes: SubtypeSet, chars: &mut Chars) {
    let lost = TypeSet(types.0 & !chars.types.0);
    let gained = chars.subtypes.minus(subtypes);
    if lost.0 == 0 && gained.is_empty() {
        return;
    }
    let lost_with = if lost.0 == 0 { SubtypeSet::NONE } else { subtypes_of(lost) };
    chars.subtypes = chars.subtypes.minus(gained.union(lost_with).minus(subtypes_of(chars.types)));
}

/// Every subtype that corresponds to one of `types` (CR 205.3d, 205.3g-q), by `Subtype::card_types`, gathered once per card
/// type.
fn subtypes_of(types: TypeSet) -> SubtypeSet {
    static OF: std::sync::OnceLock<[SubtypeSet; 16]> = std::sync::OnceLock::new();
    let of = OF.get_or_init(|| {
        let mut of = [SubtypeSet::NONE; 16];
        for s in Subtype::ALL {
            for t in CardType::ALL {
                if s.card_types().has(t) {
                    of[t as usize] = of[t as usize].with(s);
                }
            }
        }
        of
    });
    let mut all = SubtypeSet::NONE;
    let mut bits = types.0;
    while bits != 0 {
        all = all.union(of[bits.trailing_zeros() as usize]);
        bits &= bits - 1;
    }
    all
}

/// What `entry` says it does to the object, which it applies to.
fn apply_written(view: &View, layer: Layer, o: &ObjCtx, entry: &GEntry, chars: &mut Chars) {
    let id = o.id;
    match entry.kind {
        GKind::Retained { effect, st, binding, .. } => apply_static(st, &view.as_text(binding.by), effect.source, id, chars),
        GKind::Static { source, st, by, .. } => apply_static(st, &view.as_text(by), source, id, chars),
        GKind::Given { holder, st, by, words, .. } => apply_static(st, &view.as_given(by, words), holder, id, chars),
        GKind::Effect(e, parts) if parts.n <= 1 => apply_effect(view.cards, &e, layer, chars),
        // Every part of one effect in this layer, together (CR 613.6).
        GKind::Effect(e, parts) => apply_parts(view.cards, view.state, o, e, parts, layer, chars),
        GKind::Granted { st, by, words, .. } => (st.apply)(&view.as_given(by, words), id, chars),
        GKind::Bestow { aura, .. } if layer == Layer::Type => {
            let aura = view.cards.get(aura);
            (chars.types, chars.subtypes) = (aura.types, aura.subtypes);
        }
        // An object with as many abilities as it can hold is given no more.
        GKind::Bestow { aura, .. } => {
            if let Some(slot) = chars.abilities.iter_mut().find(|a| a.is_none()) {
                *slot = Some(AbilityRef::enchant(aura));
            }
        }
    }
}

/// Applies `entry` at `stage` to the object, if it applies to it, noting a static ability that began to apply, and its
/// giver while the object's abilities' givers are being worked out (`watch`).
fn apply_entry(cx: &Ctx, o: &ObjCtx, entry: &GEntry, stage: &Stage, snap: &mut Snap, noting: bool, watch: bool) {
    let view = View { stage: Some(*stage), pass: Some(cx.pass), ..View::new(cx.cards, cx.state, cx.log, LAYERS[stage.li]) };
    if !applies(&view, o, entry, snap) {
        return;
    }
    let layer = LAYERS[stage.li];
    let text_lost = snap.chars.text_lost;
    if watch {
        watching_givers(&view, o.id, entry.giver(cx.cards, cx.state), &mut snap.chars, |chars| apply_raw(&view, layer, o, entry, chars));
    } else {
        apply_raw(&view, layer, o, entry, &mut snap.chars);
    }
    // A land whose own ability sets its own land subtypes ("this land is the chosen type": Multiversal Passage) keeps that
    // ability applying, and loses no rules text to it: it is another's effect that takes a land's text (CR 305.7).
    if let GKind::Static { source, st, .. } = entry.kind
        && st.sets_land_subtypes
        && source == o.id
    {
        snap.chars.text_lost = text_lost;
    }
    if noting && let GKind::Static { source, st, continues: false, .. } = entry.kind {
        snap.parts.push((source, st));
    }
    if noting && let GKind::Retained { effect, st, .. } = entry.kind
        && !st.continues
    {
        snap.parts.push((effect.source, st));
    }
}

/// The objects an entry could apply to: a static ability's, every permanent (a phased-out one is treated as though it
/// doesn't exist, CR 702.26b), and for one that functions everywhere, every object in a zone of the game; a resolved
/// effect's, the object it names; a granted ability's, its holder.
fn candidates(cx: &Ctx, entry: &GEntry) -> Vec<ObjectId> {
    let state = cx.state;
    match entry.kind {
        GKind::Static { st, .. } if st.everywhere => state
            .zones
            .iter()
            .flatten()
            .copied()
            .filter(|&id| {
                let obj = state.obj(id);
                !obj.zone.is(ZoneKind::Sideboard) && !obj.zone.is(ZoneKind::PhasedOut) && obj.became.is_none()
            })
            .collect(),
        GKind::Static { .. } | GKind::Given { .. } | GKind::Retained { .. } => state.battlefield().to_vec(),
        GKind::Effect(e, _) => vec![e.affected],
        GKind::Granted { holder, .. } => vec![holder],
        GKind::Bestow { object, .. } => vec![object],
    }
}

/// The order layer `li` applies `entries` in (CR 613.8): an entry depends on another if applying the other would change
/// whether it applies to an object, or what it does to one it applies to (613.8a(b)), judged on the whole game as the
/// entries applied so far leave it (613.8c); it waits until everything it depends on has applied (613.8b). A dependency
/// loop is broken by timestamp order among its members, and every other dependency is kept (`docs/rules-exceptions.md`,
/// RX-3): an entry is ready once every entry it depends on that has not applied is in a loop with it, and the earliest
/// ready entry applies next. With nothing that could depend on anything, the order is the timestamp order.
///
/// Within layer 6 an entry can come into being: a static ability one entry gives an object (Rune of Flight's "equipped
/// creature has flying", given to an Equipment) exists once that entry has applied (CR 613.1f, 613.7a), and joins the
/// entries still to apply at the later of its holder's timestamp and its giver's.
fn order_entries(cx: &Ctx, li: usize, entries: &mut Vec<GEntry>) -> Vec<u32> {
    let n = entries.len();
    let grants = LAYERS[li] == Layer::Ability && grants_in_layer_six(cx);
    if !grants && (n < 2 || !entries.iter().any(GEntry::dependent)) {
        return (0..n as u32).collect();
    }
    let mut remaining: Vec<u32> = (0..n as u32).collect();
    let mut order: Vec<u32> = Vec::with_capacity(n);
    while !remaining.is_empty() {
        // The judge follows the layer step by step, asking again only of the objects each step changes (613.8c); made anew
        // when entries come into being (`appear`).
        let mut judge = Judge::new(cx, li, &entries[..], std::mem::take(&mut order));
        // What depends on what among `remaining`, once judged: kept while the entries applied since changed nothing.
        let mut judged: Option<Vec<Vec<bool>>> = None;
        let mut given = None;
        while !remaining.is_empty() {
            let m = remaining.len();
            // The earliest entry is ready if nothing could make it wait.
            // The earliest entry is ready if nothing could make it wait, or if it waits for nothing.
            let earliest_free = || (1..m).all(|b| !judge.depends(remaining[0], remaining[b]));
            let next = if !judge.entries[remaining[0] as usize].dependent() || (judged.is_none() && earliest_free()) {
                0
            } else {
                let direct = match judged.take() {
                    Some(direct) => direct,
                    None => {
                        let mut direct = vec![vec![false; m]; m];
                        for a in 0..m {
                            if !judge.entries[remaining[a] as usize].dependent() {
                                continue;
                            }
                            for b in 0..m {
                                if a != b {
                                    direct[a][b] = judge.depends(remaining[a], remaining[b]);
                                }
                            }
                        }
                        direct
                    }
                };
                // Which each depends on through others: a loop is a set of entries that each depend on the others this way.
                let mut through = direct.clone();
                for k in 0..m {
                    let via = through[k].clone();
                    for row in through.iter_mut() {
                        if row[k] {
                            for (cell, &on) in row.iter_mut().zip(&via) {
                                *cell |= on;
                            }
                        }
                    }
                }
                let next = (0..m).find(|&a| (0..m).all(|b| !direct[a][b] || through[b][a])).unwrap_or(0);
                judged = Some(direct);
                next
            };
            let chosen = remaining.remove(next);
            // CR 613.8c: worked out again after each, unless applying it changed nothing.
            let changed = judge.advance(chosen);
            judged = match judged.take() {
                Some(mut direct) if !changed => {
                    direct.remove(next);
                    for row in direct.iter_mut() {
                        row.remove(next);
                    }
                    Some(direct)
                }
                _ => None,
            };
            if grants && changed {
                given = Some(chosen);
                break;
            }
        }
        order = judge.order;
        if let Some(e) = given {
            appear(cx, li, entries, &order[..order.len() - 1], e, &mut remaining);
        }
    }
    order
}
/// Whether a static ability could give an object a static ability (CR 613.1f): a source on the battlefield whose card has a
/// static ability to give (Rune of Flight's "equipped creature has flying", in its `delayed` list).
fn static_grants_present(cards: &CardTable, state: &GameState) -> bool {
    state.statics_seen
        && static_sources(cards, state).list.iter().any(|&(source, _, _)| {
            cards.texts(state, state.obj(source)).any(|card| {
                let card = cards.get(card);
                card.statics.iter().any(|s| !s.own && s.layer == Layer::Ability) && card.delayed.iter().any(|a| matches!(a, AbilityDef::Static(_)))
            })
        })
}

/// Whether a static ability could be given in layer 6 an object that applies in layer 6: an effect gives one, or a static
/// ability that gives abilities functions.
fn grants_in_layer_six(cx: &Ctx) -> bool {
    let (cards, state) = (cx.cards, cx.state);
    state.effects.iter().any(|e| matches!(e.kind, EffectKind::AddAbility(a) if matches!(cards.ability(a), AbilityDef::Static(st) if st.layer == Layer::Ability)))
        || static_grants_present(cards, state)
}

/// Entry `e` applies after `order`: the static abilities of layer 6 it gave objects come into being (CR 613.1f), each an
/// entry at the later of its holder's timestamp and `e`'s (CR 613.7a), put among `remaining` in timestamp order. Whether
/// any did.
fn appear(cx: &Ctx, li: usize, entries: &mut Vec<GEntry>, order: &[u32], e: u32, remaining: &mut Vec<u32>) -> bool {
    let found: Vec<GEntry> = {
        let judge = Judge::new(cx, li, entries, order.to_vec());
        let stage = judge.stage();
        let after = Stage { extra: Some(e), ..stage };
        let mut found = Vec::new();
        for &holder in judge.reach(e).iter() {
            let Object::Full(o) = object(cx.cards, cx.state, holder) else { continue };
            let snap = at(cx, &o, &after, false);
            for ability in snap.chars.abilities.into_iter().flatten() {
                let AbilityDef::Static(st) = cx.cards.ability(ability) else { continue };
                let known = |g: &GEntry| match g.kind {
                    GKind::Given { holder: h, ability: a, .. } | GKind::Granted { holder: h, ability: a, .. } => h == holder && a == Some(ability),
                    _ => false,
                };
                if st.layer != Layer::Ability || entries.iter().any(known) || found.iter().any(known) {
                    continue;
                }
                let timestamp = cx.state.obj(holder).timestamp.max(entries[e as usize].timestamp);
                let giver = entries[e as usize].giver(cx.cards, cx.state);
                let by = given_ability(cx.cards, cx.state, holder, ability, giver);
                let words = given_text(cx.cards, cx.state, holder, ability, giver);
                let since = giver.by.stamp;
                let (kind, seq) = if st.own {
                    (GKind::Granted { holder, st, ability: Some(ability), by, since, words }, 3)
                } else {
                    (GKind::Given { holder, st, ability: Some(ability), by, since, words }, 1)
                };
                found.push(GEntry { kind, timestamp, seq });
            }
        }
        found
    };
    let any = !found.is_empty();
    for entry in found {
        let index = entries.len() as u32;
        entries.push(entry);
        let at = remaining.partition_point(|&r| {
            let g = &entries[r as usize];
            (g.timestamp, g.seq) <= (entry.timestamp, entry.seq)
        });
        remaining.insert(at, index);
    }
    any
}

/// What an entry does at a stage to one object it could apply to: whether it applies, what it makes of the object as it
/// is, and which other objects the question read (sorted).
#[derive(Clone)]
struct Eval {
    id: ObjectId,
    here: std::rc::Rc<Snap>,
    applies: bool,
    did: Chars,
    reads: Vec<ObjectId>,
}

/// An entry asked of every object it could apply to, by object, with the objects whose question read each other object.
struct EvalSet {
    /// Sorted by object.
    list: Vec<Eval>,
    readers: std::collections::HashMap<ObjectId, Vec<u32>, Quick>,
}

impl EvalSet {
    fn new(mut list: Vec<Eval>) -> EvalSet {
        list.sort_unstable_by_key(|v| v.id);
        let mut readers: std::collections::HashMap<ObjectId, Vec<u32>, Quick> = Default::default();
        for (i, v) in list.iter().enumerate() {
            for &r in v.reads.iter().filter(|&&r| r != v.id) {
                readers.entry(r).or_default().push(i as u32);
            }
        }
        EvalSet { list, readers }
    }

    fn index(&self, id: ObjectId) -> Option<usize> {
        self.list.binary_search_by_key(&id, |v| v.id).ok()
    }
}

/// The dependency system's questions as a layer is ordered (CR 613.8a): what each entry applies to at the stage reached
/// (`order`, the entries applied so far), and whether applying one would change whether another applies to an object or
/// what it does there. What it has asked is kept from step to step, and asked again only of the objects a step changed and
/// of those whose question read one of them (613.8c).
struct Judge<'a> {
    cx: &'a Ctx<'a>,
    li: usize,
    entries: &'a [GEntry],
    order: Vec<u32>,
    reaches: std::cell::RefCell<std::collections::HashMap<u32, std::rc::Rc<Vec<ObjectId>>>>,
    evals: std::cell::RefCell<std::collections::HashMap<u32, (usize, std::rc::Rc<EvalSet>)>>,
    /// The objects each step changed, in order: what an entry asked at an earlier step must be asked again of.
    steps: Vec<Vec<ObjectId>>,
}

impl<'a> Judge<'a> {
    fn new(cx: &'a Ctx<'a>, li: usize, entries: &'a [GEntry], order: Vec<u32>) -> Judge<'a> {
        Judge { cx, li, entries, order, reaches: Default::default(), evals: Default::default(), steps: Vec::new() }
    }

    fn stage(&self) -> Stage<'_> {
        Stage { li: self.li, entries: self.entries, order: &self.order, len: self.order.len(), extra: None, keep: true }
    }

    fn view<'v>(&'v self, stage: Stage<'v>, reads: Option<&'v std::cell::RefCell<Vec<ObjectId>>>) -> View<'v> {
        View { stage: Some(stage), reads, pass: Some(self.cx.pass), ..View::new(self.cx.cards, self.cx.state, self.cx.log, LAYERS[self.li]) }
    }

    /// Entry `entry` asked of the object `o` at this stage.
    fn eval_one(&self, entry: &GEntry, o: &ObjCtx) -> Eval {
        let stage = self.stage();
        let reads = std::cell::RefCell::new(Vec::new());
        let here = at(self.cx, o, &stage, false);
        let (applies, did) = {
            let view = self.view(stage, Some(&reads));
            let applies = applies(&view, o, entry, &here);
            let mut did = here.chars;
            if applies {
                apply_raw(&view, LAYERS[self.li], o, entry, &mut did);
            }
            (applies, did)
        };
        let mut reads = reads.into_inner();
        reads.sort_unstable();
        reads.dedup();
        Eval { id: o.id, here, applies, did, reads }
    }

    /// Entry `e` asked of every object it could apply to at this stage.
    fn eval(&self, e: u32) -> std::rc::Rc<EvalSet> {
        let entry = &self.entries[e as usize];
        let kept = self.evals.borrow().get(&e).cloned();
        if let Some((at_step, found)) = kept {
            if at_step == self.steps.len() {
                return found;
            }
            // Asked again of the objects changed since, and of those whose question read one of them.
            let mut touched: Vec<ObjectId> = self.steps[at_step..].iter().flatten().copied().collect();
            touched.sort_unstable();
            touched.dedup();
            let again: Vec<Eval> = found
                .list
                .iter()
                .map(|v| {
                    let stale = touched.binary_search(&v.id).is_ok() || v.reads.iter().any(|r| touched.binary_search(r).is_ok());
                    match (stale, object(self.cx.cards, self.cx.state, v.id)) {
                        (true, Object::Full(o)) => self.eval_one(entry, &o),
                        _ => v.clone(),
                    }
                })
                .collect();
            let found = std::rc::Rc::new(EvalSet::new(again));
            self.evals.borrow_mut().insert(e, (self.steps.len(), found.clone()));
            return found;
        }
        let found: Vec<Eval> = candidates(self.cx, entry)
            .into_iter()
            .filter_map(|id| match object(self.cx.cards, self.cx.state, id) {
                Object::Full(o) => Some(self.eval_one(entry, &o)),
                _ => None,
            })
            .collect();
        let found = std::rc::Rc::new(EvalSet::new(found));
        self.evals.borrow_mut().insert(e, (self.steps.len(), found.clone()));
        found
    }

    /// The objects entry `e` applies to at this stage, sorted: asked of each object whether it applies, no more.
    fn reach(&self, e: u32) -> std::rc::Rc<Vec<ObjectId>> {
        if let Some(found) = self.reaches.borrow().get(&e) {
            return found.clone();
        }
        let entry = &self.entries[e as usize];
        let stage = self.stage();
        let view = self.view(stage, None);
        let mut found: Vec<ObjectId> = candidates(self.cx, entry)
            .into_iter()
            .filter(|&id| match object(self.cx.cards, self.cx.state, id) {
                Object::Full(o) => applies(&view, &o, entry, &at(self.cx, &o, &stage, false)),
                _ => false,
            })
            .collect();
        found.sort_unstable();
        let found = std::rc::Rc::new(found);
        self.reaches.borrow_mut().insert(e, found.clone());
        found
    }

    /// Entry `e` applies: the stage moves on. What was asked is asked again of the objects `e` changed and of those whose
    /// question read one of them; the rest stands. Whether `e` changed anything.
    fn advance(&mut self, e: u32) -> bool {
        let touched: Vec<ObjectId> = {
            let stage = self.stage();
            let after = Stage { extra: Some(e), ..stage };
            self.reach(e)
                .iter()
                .copied()
                .filter(|&id| match object(self.cx.cards, self.cx.state, id) {
                    Object::Full(o) => {
                        let (was, is) = (at(self.cx, &o, &stage, false), at(self.cx, &o, &after, false));
                        was.chars != is.chars || was.parts != is.parts
                    }
                    _ => false,
                })
                .collect()
        };
        self.order.push(e);
        // An entry applied is asked nothing more; the rest are asked again when next asked (`eval`).
        self.evals.borrow_mut().remove(&e);
        let changed = !touched.is_empty();
        if changed {
            self.reaches.borrow_mut().clear();
            let mut touched = touched;
            touched.sort_unstable();
            self.steps.push(touched);
        }
        changed
    }

    /// Whether entry `a` depends on entry `b` (CR 613.8a): applying `b` would change, for some object, whether `a` applies
    /// to it, or - judged on what `a` would do to the object as it is, so that two effects that each set the same thing do
    /// not depend on each other through it (CR 613.9's flying and "loses flying") - what `a` does there. Only the objects
    /// `b` applies to can be changed by it: `a` is asked of those, and of any object whose question read one of them.
    fn depends(&self, a: u32, b: u32) -> bool {
        let depends = self.found_to_depend(a, b);
        if depends && verifying() {
            verify_reads(self.cx.cards, self.cx.state, &self.entries[a as usize], &self.entries[b as usize]);
        }
        depends
    }

    fn found_to_depend(&self, a: u32, b: u32) -> bool {
        let changed = self.reach(b);
        if changed.is_empty() {
            return false;
        }
        let entry = &self.entries[a as usize];
        let stage = self.stage();
        let other = Stage { extra: Some(b), ..stage };
        let layer = LAYERS[self.li];
        let set = self.eval(a);
        // The objects `b` applies to, and those whose question read one of them.
        let mut asked: Vec<usize> = changed.iter().filter_map(|&id| set.index(id)).collect();
        for id in changed.iter() {
            if let Some(readers) = set.readers.get(id) {
                asked.extend(readers.iter().map(|&i| i as usize));
            }
        }
        asked.sort_unstable();
        asked.dedup();
        for v in asked.into_iter().map(|i| &set.list[i]) {
            let on_it = changed.binary_search(&v.id).is_ok();
            let read_changed = v.reads.iter().any(|r| *r != v.id && changed.binary_search(r).is_ok());
            if !on_it && !read_changed {
                continue;
            }
            let Object::Full(o) = object(self.cx.cards, self.cx.state, v.id) else { continue };
            let there = if on_it { at(self.cx, &o, &other, false) } else { v.here.clone() };
            // `b` changes nothing of this object, and nothing else the question read.
            if there.chars == v.here.chars && !read_changed {
                continue;
            }
            let view_b = self.view(other, None);
            let is = applies(&view_b, &o, entry, &there);
            if v.applies != is {
                return true;
            }
            if is {
                // An effect of several parts: whether each part applies, judged where it comes in the effect, is what it
                // applies to (CR 613.8a), part by part.
                if let GKind::Effect(e, parts) = entry.kind
                    && parts.n > 1
                    && parts.guarded
                    && parts_apply_differently(self.cx.cards, self.cx.state, &o, e, parts, layer, &v.here.chars, &there.chars)
                {
                    return true;
                }
                let mut does = v.here.chars;
                apply_raw(&view_b, layer, &o, entry, &mut does);
                // The contract of a static ability's `apply` (`StaticApply`): it reads no value from the object it is given
                // except to guard, so what it does is judged on the object as it stands. Checked on a scratch copy, never
                // kept: applied to the object as `b` left it too, each field must come out the same, or change the same
                // way, or be untouched.
                if verifying() && on_it && there.chars != v.here.chars {
                    let mut after = there.chars;
                    apply_raw(&view_b, layer, &o, entry, &mut after);
                    if let Some(field) = takes_from_its_object(&v.here.chars, &does, &there.chars, &after, false) {
                        panic!(
                            "an effect of layer {:?} ({}) read its object's {field} through its `chars` and not `view.chars(id)`",
                            LAYERS[self.li],
                            entry.text()
                        );
                    }
                }
                if does != v.did {
                    return true;
                }
                // CR 613.8a, 205.3d: a subtype a change of layer 4 gives is gained only by an object of a card type it
                // corresponds to (`subtypes_follow_types`), which `b` can change: `a` depends on `b` if, applied to the
                // object as `b` leaves it, it would gain a subtype that it cannot gain here, or the other way round
                // ("equipped creature is a Wizard" on a Vehicle that a crew effect makes a creature) - what it does
                // there. The subtypes `a` takes with a card type it takes (CR 205.1a) are no such question: `a` takes the
                // type whatever `b` gave, and that the object as `b` leaves it has more to lose is `a` overwriting `b`,
                // which timestamps order (CR 613.7: Kitesail Larcenist's Treasure, then Donatello's Robot creature).
                if layer == Layer::Type && on_it && there.chars.types != v.here.chars.types {
                    let not_gained = |c: &Chars| {
                        let mut written = *c;
                        apply_written(&view_b, layer, &o, entry, &mut written);
                        written.subtypes.minus(c.subtypes).minus(subtypes_of(written.types))
                    };
                    if not_gained(&v.here.chars) != not_gained(&there.chars) {
                        return true;
                    }
                }
            }
        }
        false
    }
}

/// One field of `Chars` as the contract check compares it.
#[derive(PartialEq, Clone)]
enum Field {
    /// A set of bits: the same change is the same bits flipped.
    Bits(Vec<u64>),
    /// A number: the same change is the same difference.
    Number(Option<i32>),
    /// The abilities: the same change is the same ones added and removed, as multisets (CR 113.2c: an ability given twice
    /// is two instances).
    Abilities(Vec<AbilityRef>),
    /// Anything else, which changes only by being set.
    Plain(u64),
}

fn fields(c: &Chars) -> [(&'static str, Field); 23] {
    use std::hash::{Hash, Hasher};
    let plain = |v: &dyn Fn(&mut std::collections::hash_map::DefaultHasher)| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        v(&mut h);
        Field::Plain(h.finish())
    };
    let bits = |v: u64| Field::Bits(vec![v]);
    [
        ("types", bits(c.types.0.into())),
        ("supertypes", bits(u64::from(c.supertypes.basic) | u64::from(c.supertypes.legendary) << 1 | u64::from(c.supertypes.snow) << 2)),
        ("subtypes", Field::Bits(c.subtypes.0.to_vec())),
        ("colors", bits(c.colors.0.into())),
        ("power", Field::Number(c.power)),
        ("toughness", Field::Number(c.toughness)),
        ("keywords", Field::Bits(vec![c.keywords.0 as u64, (c.keywords.0 >> 64) as u64])),
        ("protection", bits(c.protection.0.into())),
        // Each instance adds bits only (`SparedProtection`).
        ("protection sparing Auras", Field::Bits(c.protection_spared.bits())),
        ("protection from types", bits(c.protection_types.0.into())),
        ("protection from subtypes", Field::Bits(c.protection_subtypes.0.to_vec())),
        ("protection from mana value", Field::Number(c.protection_mana_value.map(|v| v as i32))),
        ("protection from players", bits(c.protection_players.into())),
        ("hexproof from", bits(c.hexproof_from.0.into())),
        ("abilities", Field::Abilities(c.abilities.iter().flatten().copied().collect())),
        ("name", plain(&|h| c.name.hash(h))),
        (
            "protections",
            bits(
                u64::from(c.protection_colorless)
                    | u64::from(c.protection_colored_spells) << 1
                    | u64::from(c.protection_everything) << 2,
            ),
        ),
        // A count: the same change is the same instances added (an audit's field).
        ("must_attack", Field::Number(Some(c.must_attack as i32))),
        // The total toxic value (CR 702.164b), a sum of instances as `must_attack` is.
        ("toxic", Field::Number(Some(i32::from(c.toxic)))),
        // Its instances of riot (CR 702.136b), a count as `must_attack` is.
        ("riot", Field::Number(Some(i32::from(c.riot)))),
        ("losses", bits(u64::from(c.lost_all) | u64::from(c.text_lost) << 1)),
        ("marks", bits(u64::from(c.spell) | u64::from(c.no_cost) << 1 | u64::from(c.name_set) << 2)),
        ("card", plain(&|h| c.card.hash(h))),
    ]
}

/// The change from `from` to `to` of one field, where a change has a shape (`Field`).
fn change(from: &Field, to: &Field) -> Option<Field> {
    match (from, to) {
        (Field::Bits(a), Field::Bits(b)) => Some(Field::Bits(a.iter().zip(b).map(|(a, b)| a ^ b).collect())),
        (Field::Number(Some(a)), Field::Number(Some(b))) => Some(Field::Number(Some((*b).saturating_sub(*a)))),
        (Field::Abilities(a), Field::Abilities(b)) => {
            let mut added = b.clone();
            let mut removed = Vec::new();
            for x in a {
                match added.iter().position(|y| y == x) {
                    Some(at) => {
                        added.remove(at);
                    }
                    None => removed.push(*x),
                }
            }
            added.sort_by_key(|a| (a.card.0, a.index));
            removed.sort_by_key(|a| (a.card.0, a.index));
            added.push(AbilityRef { card: CardId(u16::MAX), index: 0 });
            added.extend(removed);
            Some(Field::Abilities(added))
        }
        _ => None,
    }
}

/// Whether an effect applied to `x` (making `ax`) and to `y` (making `ay`) did, field by field, what one instruction does to
/// any object: the same result, or the same change, or - in a field `x` and `y` agree in, where only a guard on another
/// field can have told them apart - nothing on one side. Nothing on one side in a field they differ in does not excuse a
/// value worked out from it ("+X/+0, where X is its power" does nothing to a 0-power object). Where `x` and `y` differ in
/// more than one field (`strict` off: two objects as the game made them), nothing on one side is excused as well if they
/// differ in another field, which a guard may have read. The field that breaks it, if one does: the effect took a value
/// from the object it was applied to.
fn takes_from_its_object(x: &Chars, ax: &Chars, y: &Chars, ay: &Chars, strict: bool) -> Option<&'static str> {
    let (fx, fax, fy, fay) = (fields(x), fields(ax), fields(y), fields(ay));
    for i in 0..fx.len() {
        let (name, x_i) = &fx[i];
        let (ax_i, y_i, ay_i) = (&fax[i].1, &fy[i].1, &fay[i].1);
        if ax_i == ay_i {
            continue;
        }
        // A set of bits is judged bit by bit: each bit is a thing of its own an instruction sets, clears or leaves.
        if let (Field::Bits(x_b), Field::Bits(ax_b), Field::Bits(y_b), Field::Bits(ay_b)) = (x_i, ax_i, y_i, ay_i) {
            let others = !strict && (0..fx.len()).any(|j| j != i && fx[j].1 != fy[j].1);
            let fine = (0..x_b.len()).all(|w| {
                (0..64).all(|k| {
                    let bit = |v: &Vec<u64>| (v[w] >> k) & 1;
                    let (x, ax, y, ay) = (bit(x_b), bit(ax_b), bit(y_b), bit(ay_b));
                    ax == ay || (x ^ ax) == (y ^ ay) || ((ax == x || ay == y) && (x == y || others))
                })
            });
            if fine {
                continue;
            }
            return Some(name);
        }
        if let (Some(dx), Some(dy)) = (change(x_i, ax_i), change(y_i, ay_i))
            && dx == dy
        {
            continue;
        }
        // Nothing on both sides: the effect does not touch the field.
        if ax_i == x_i && ay_i == y_i {
            continue;
        }
        let nothing = ax_i == x_i || ay_i == y_i;
        // A power or toughness an object does not have is not changed (CR 208.3): nothing there is a guard.
        let undefined = matches!(x_i, Field::Number(None)) || matches!(y_i, Field::Number(None));
        let guarded = x_i == y_i || undefined || (!strict && (0..fx.len()).any(|j| j != i && fx[j].1 != fy[j].1));
        if nothing && guarded {
            continue;
        }
        return Some(name);
    }
    None
}

/// The objects the contract of `apply` (`StaticApply`) is checked on: `base` against copies differing from it in one field
/// each, every field `fields` lists in turn, power and toughness by two amounts.
fn contract_pairs(base: Chars, ability: AbilityRef) -> Vec<(Chars, Chars)> {
    let mut pairs = Vec::new();
    let mut vary = |f: &dyn Fn(&mut Chars)| {
        let mut y = base;
        f(&mut y);
        if y != base {
            pairs.push((base, y));
        }
    };
    // types
    vary(&|c| c.types = c.types.with(CardType::Artifact));
    vary(&|c| c.types = c.types.with(CardType::Creature));
    vary(&|c| c.types = c.types.with(CardType::Land));
    vary(&|c| c.types = TypeSet(c.types.0 & !TypeSet::of(&[CardType::Creature]).0));
    vary(&|c| c.types = TypeSet(c.types.0 & !TypeSet::of(&[CardType::Land]).0));
    // supertypes
    vary(&|c| c.supertypes.basic = !c.supertypes.basic);
    vary(&|c| c.supertypes.legendary = !c.supertypes.legendary);
    vary(&|c| c.supertypes.snow = !c.supertypes.snow);
    // subtypes
    vary(&|c| c.subtypes = c.subtypes.with(Subtype::Goblin));
    vary(&|c| c.subtypes = c.subtypes.with(Subtype::Swamp));
    vary(&|c| c.subtypes = c.subtypes.with(Subtype::Equipment));
    vary(&|c| c.subtypes = SubtypeSet::NONE);
    // colors
    vary(&|c| c.colors = ColorSet::of(Color::Black));
    vary(&|c| c.colors = ColorSet::NONE);
    // power and toughness, by two amounts
    for amount in [1, 10] {
        vary(&|c| c.power = Some(c.power.unwrap_or(0) + amount));
        vary(&|c| c.toughness = Some(c.toughness.unwrap_or(0) + amount));
    }
    // keywords
    vary(&|c| c.keywords = c.keywords.with(Keyword::Flying));
    vary(&|c| c.keywords = Keywords::NONE);
    vary(&|c| c.keywords = Keywords(u128::MAX));
    // protection
    vary(&|c| c.protection = ColorSet::of(Color::Red));
    vary(&|c| c.protect_sparing(ColorSet::of(Color::White), TypeSet::NONE, Spares::Aura(ObjectId(7))));
    vary(&|c| c.protect_sparing(ColorSet::NONE, TypeSet::of(&[CardType::Enchantment]), Spares::Auras));
    vary(&|c| c.protection_types = TypeSet::of(&[CardType::Creature]));
    vary(&|c| c.protection_subtypes = SubtypeSet::of(&[Subtype::Demon]));
    vary(&|c| c.protection_mana_value = Some(3));
    vary(&|c| c.protection_players = 0b10);
    vary(&|c| c.hexproof_from = HexproofFrom(1));
    // abilities
    vary(&|c| {
        if let Some(slot) = c.abilities.iter().position(|a| a.is_none()) {
            c.abilities[slot] = Some(ability);
        }
    });
    vary(&|c| c.abilities = [None; MAX_ABILITIES]);
    // name
    vary(&|c| c.name = "Another Name");
    // the other protections and attack requirement
    vary(&|c| c.protection_colorless = !c.protection_colorless);
    vary(&|c| c.protection_colored_spells = !c.protection_colored_spells);
    vary(&|c| c.protection_everything = !c.protection_everything);
    vary(&|c| c.must_attack += 1);
    vary(&|c| c.toxic += 1);
    vary(&|c| c.riot += 1);
    // losses
    vary(&|c| c.lost_all = !c.lost_all);
    vary(&|c| c.text_lost = !c.text_lost);
    // the rest
    vary(&|c| c.spell = !c.spell);
    vary(&|c| c.no_cost = !c.no_cost);
    vary(&|c| c.name_set = !c.name_set);
    pairs
}

/// The raw state a static ability's effect may check before it does anything, varied: the source attached to the object or
/// not, a counter of every kind on both, the source at its highest class level and with choices made (a creature type, a
/// color, a player, and two ordered basic land types), the object under the other player's control, and life totals high; a crowded game (another of the
/// source's card, another of the object's - for a creature, one that shares its creature types - an artifact, a black and a
/// white permanent, a Goblin, two Forests, a snow land, a Mountain/Forest, an Equipment attached to the source, creature cards
/// and an instant card in the graveyards and cards in hand), with a history; and the source in a hand.
///
/// The crowded game's history is of this turn: the source, the object and the other of its card entered, and then the creatures
/// among them were declared as attackers. The other scenes have none.
const SCENES: usize = 7;

fn contract_scene(cards: &'static CardTable, card: CardId, target: CardId, scene: usize) -> (GameState, Vec<Record>, ObjectId, ObjectId) {
    let mut state = GameState::new(2, 0);
    let mut log = Vec::new();
    let mut source = Obj::new(card, PlayerId(0), Zone::BATTLEFIELD);
    source.timestamp = 1;
    let mut object = Obj::new(target, PlayerId(if scene == 3 { 1 } else { 0 }), Zone::BATTLEFIELD);
    object.timestamp = 2;
    if scene == 4 {
        source.class_level = 3;
        // Made by the source's own text, as an entering permanent's own `enters` makes them.
        let made = cantrip_state::Entered { subtype: Some(Subtype::Goblin), subtype_pair: Some([Subtype::Forest, Subtype::Island]), color: Some(Color::Black), player: Some(PlayerId(1)), ..Default::default() };
        source.marks.choices = <cantrip_state::Choices as cantrip_state::ChoiceRecord>::entered(cards.linked_card(card), made);
    }
    let source = state.push_obj(source);
    state.zone_push(Zone::BATTLEFIELD, source);
    let object = state.push_obj(object);
    state.zone_push(Zone::BATTLEFIELD, object);
    // On the objects once they exist: a new object has none (`GameState::push_obj`, CR 400.7).
    if scene == 2 {
        let every = [1; CounterKind::COUNT];
        for id in [source, object] {
            state.update_obj(id, |o| crate::counters::hypothetical(o, &every));
        }
    }
    if scene != 1 {
        state.update_obj(source, |o| o.attached_to = Some(object));
    }
    if scene == 4 {
        for p in [PlayerId(0), PlayerId(1)] {
            state.update_player(p, |pl| pl.life = 40);
        }
    }
    if scene == 5 {
        let mut put = |name_or: Option<CardId>, zone: Zone, attached: Option<ObjectId>| {
            name_or.map(|c| {
                let mut o = Obj::new(c, PlayerId(0), zone);
                o.timestamp = 3;
                o.attached_to = attached;
                let id = state.push_obj(o);
                state.zone_push(zone, id);
                id
            })
        };
        put(Some(card), Zone::BATTLEFIELD, None);
        let another = put(Some(target), Zone::BATTLEFIELD, None);
        // Mons's Goblin Raiders: what a copy made a Goblin beside its own types (`contract_pairs`) shares a type with and the object
        // doesn't, so a count of the creatures that share one (Coat of Arms) is 1 for the object and 2 for the copy. With the
        // other Bear alone it would be 1 and 0, and an effect that does nothing to one of two objects passes for a guard.
        for name in ["Sol Ring", "Bloodghast", "White Knight", "Mons's Goblin Raiders", "Forest", "Forest", "Snow-Covered Forest", "Taiga"] {
            put(cards.find(name), Zone::BATTLEFIELD, None);
        }
        put(cards.find("Colossus Hammer"), Zone::BATTLEFIELD, Some(source));
        // A creature card with an activated ability, whatever the object is: what an ability that reads the graveyards' cards
        // (Necrotic Ooze's "all activated abilities of all creature cards in all graveyards") has to find there.
        let graveyard_card = cards.find("Llanowar Elves").unwrap_or(target);
        // Lightning Bolt: a noncreature, nonland card, for what counts those in its controller's graveyard (Xande, Dark Mage).
        let noncreature_card = cards.find("Lightning Bolt");
        for p in [PlayerId(0), PlayerId(1)] {
            for _ in 0..8 {
                put(Some(graveyard_card), Zone::graveyard(p), None);
            }
            put(noncreature_card, Zone::graveyard(p), None);
            for _ in 0..3 {
                put(Some(target), Zone::hand(p), None);
            }
        }
        state.see_statics();
        (state, log) = contract_history(cards, state, &[Some(source), Some(object), another]);
    }
    if scene == 6 {
        state.zone_remove(Zone::BATTLEFIELD, source);
        state.update_obj(source, |o| o.zone = Zone::hand(PlayerId(0)));
        state.zone_push(Zone::hand(PlayerId(0)), source);
    }
    state.see_statics();
    (state, log, source, object)
}

/// `state` with the history of a turn in which `permanents` entered and then those that are creatures attacked the other
/// player: each event with the last-known row it names, made as the game makes it (`ops::entered_event`, the declaration of
/// attackers).
fn contract_history(cards: &'static CardTable, state: GameState, permanents: &[Option<ObjectId>]) -> (GameState, Vec<Record>) {
    let mut game = crate::Game::new(cards, &crate::Setup { decks: vec![Vec::new(); 2], ..Default::default() });
    game.state = state;
    let mut cx = crate::Cx { g: &mut game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    // Every row first, as the game makes a batch's rows before it records any of the batch.
    let ids: Vec<ObjectId> = permanents.iter().flatten().copied().collect();
    let mut events: Vec<Event> = ids.iter().map(|&id| crate::ops::entered_event(&mut cx, id)).collect();
    for &id in &ids {
        let chars = cx.chars(id);
        if chars.is(CardType::Creature) {
            let row = crate::ops::last_known_from(&mut cx, id, &chars);
            let defending = PlayerId(1 - row.controller.0);
            let known = cx.st().last_known_push(row);
            events.push(Event::Attacks { attacker: id, defender: Target::Player(defending), known, defending });
        }
    }
    for event in events {
        cx.record(event);
    }
    (game.state, game.log)
}

/// What the contract check of every static ability in a card table found (`apply_contract_check`).
pub struct ApplyContract {
    /// One line for each static ability whose effect takes a value from the object it is given.
    pub breaches: Vec<String>,
    /// One line for each that changed nothing on any object, raw state or pair it was tried on: its contract went untested.
    pub inert: Vec<String>,
}

/// The contract of every static ability's `apply` in `cards` (`StaticApply`), checked on synthetic objects (`contract_pairs`):
/// the static abilities cards print and those they give, each applied with its source on the battlefield, in each raw state
/// of `contract_scene`, to a creature, a land and an artifact and to copies differing from each in one field.
pub fn apply_contract_check(cards: &'static CardTable) -> ApplyContract {
    let mut breaches = Vec::new();
    let mut inert = Vec::new();
    let objects: Vec<CardId> =
        ["Grizzly Bears", "Llanowar Elves", "Taiga", "Forest", "Sol Ring", "Mox Ruby"].iter().filter_map(|name| cards.find(name)).collect();
    let bases: Vec<Chars> = objects.iter().map(|&card| *printed(cards, card, true)).collect();
    let ability = AbilityRef { card: cards.intrinsic, index: Mana::W as u8 };
    for (index, def) in cards.cards.iter().enumerate() {
        let card = CardId(index as u16);
        let statics: Vec<&'static StaticDef> = def
            .statics
            .iter()
            .chain(def.abilities.iter().chain(def.delayed).filter_map(|a| match a {
                AbilityDef::Static(st) => Some(st),
                _ => None,
            }))
            .collect();
        for st in statics {
            // A control-changing ability's reach reads control through the view (`LayerQuery::controller`), which in layer 2
            // is the controller the effects applied so far leave: asked with the stored controllers swapped and the view's
            // held, its answer must not move.
            if st.layer == Layer::Control {
                for scene in 0..SCENES {
                    let (mut state, log, source, object) = contract_scene(cards, card, objects.first().copied().unwrap_or(card), scene);
                    let first = chars_before(cards, &state, &log, object, Layer::Control);
                    // Every permanent of the scene is in the held map - the source and the object
                    // under different players, any other under its own - and each one's stored
                    // controller is flipped in turn: a reach that reads a third permanent's
                    // controller ("as long as you control a Wizard") must read it from the map too.
                    let permanents: Vec<ObjectId> = state.zone(Zone::BATTLEFIELD).to_vec();
                    let held: std::collections::HashMap<ObjectId, PlayerId, Quick> = permanents
                        .iter()
                        .map(|&id| (id, if id == object { PlayerId(1) } else if id == source { PlayerId(0) } else { state.obj(id).controller }))
                        .chain([(source, PlayerId(0)), (object, PlayerId(1))])
                        .collect();
                    let ask = |state: &GameState| {
                        let view = View { controllers: Some(&held), ..View::new(cards, state, &log, Layer::Control) };
                        (st.affects)(&view, source, object, &first)
                    };
                    let before = ask(&state);
                    let flip = |p: PlayerId| PlayerId(1 - p.0.min(1));
                    let mut moved = false;
                    for &id in permanents.iter().chain([source, object].iter()) {
                        let was = state.obj(id).controller;
                        state.update_obj(id, |x| x.controller = flip(was));
                        moved |= ask(&state) != before;
                        state.update_obj(id, |x| x.controller = was);
                    }
                    // Then every one at once: a reach that asks whether any of several permanents is
                    // controlled by someone changes with none of them alone.
                    let all: Vec<ObjectId> = permanents.iter().chain([source, object].iter()).copied().collect();
                    let stored: Vec<PlayerId> = all.iter().map(|&id| state.obj(id).controller).collect();
                    for (&id, &was) in all.iter().zip(&stored) {
                        state.update_obj(id, |x| x.controller = flip(was));
                    }
                    moved |= ask(&state) != before;
                    for (&id, &was) in all.iter().zip(&stored) {
                        state.update_obj(id, |x| x.controller = was);
                    }
                    if moved {
                        breaches.push(format!("{} ({}): its reach read the stored controller, not `LayerQuery::controller`", def.name, st.text));
                        break;
                    }
                }
                continue;
            }
            let mut changed = false;
            let mut broke = None;
            'scenes: for scene in 0..SCENES {
                for &target in objects.iter().take(1) {
                    let (state, log, source, object) = contract_scene(cards, card, target, scene);
                    let view = View::new(cards, &state, &log, st.layer);
                    let id = if st.own { source } else { object };
                    let apply = |c: &Chars| {
                        let mut c = *c;
                        match st.apply_each {
                            Some(each) => each(&view, source, id, &mut c),
                            None => (st.apply)(&view, if st.own { id } else { source }, &mut c),
                        }
                        c
                    };
                    for &base in &bases {
                        for (x, y) in contract_pairs(base, ability) {
                            let (ax, ay) = (apply(&x), apply(&y));
                            changed |= ax != x || ay != y;
                            if let Some(field) = takes_from_its_object(&x, &ax, &y, &ay, true) {
                                broke = Some(field);
                                break 'scenes;
                            }
                        }
                    }
                }
            }
            if let Some(field) = broke {
                breaches.push(format!("{} ({}): its object's {field}", def.name, st.text));
            } else if !changed {
                inert.push(format!("{} ({})", def.name, st.text));
            }
        }
    }
    breaches.sort();
    breaches.dedup();
    inert.sort();
    inert.dedup();
    ApplyContract { breaches, inert }
}

/// Whether an object could now have a play rule it was given (`AbilityDef::PlayRule`, CR 613.1f). The guard of
/// `permissions::each_play_rule`'s look at what each permanent has: with none, only printed play rules are read.
pub(crate) fn play_rules_given_possible(cards: &CardTable, state: &GameState) -> bool {
    cards.any_granted_play_rules && given_possible(cards, state, &cards.grants_play_rules, |a| matches!(a, AbilityDef::PlayRule(_)))
}

/// Whether an object could now have a rule it was given that makes abilities trigger again (`AbilityDef::TriggersAgain`, CR
/// 603.2d, 613.1f). The guard of `settle::TriggerStatics::additional`'s look at what each permanent has: with none, only
/// printed rules are read.
///
/// Of the game as it is now: for a look back (CR 603.10a) it is asked just before the events (`settle::Then`), as what gave one
/// may leave with them.
pub(crate) fn trigger_rules_given_possible(cards: &CardTable, state: &GameState) -> bool {
    cards.any_granted_additional_triggers && given_possible(cards, state, &cards.grants_additional_triggers, |a| matches!(a, AbilityDef::TriggersAgain(_)))
}

/// Whether an object could now have a way of casting cards it was given (`AbilityDef::GrantedWay`, CR 613.1f). The guard of
/// `permissions::granted_ways_of`'s look at what each permanent has: with none, only printed ways are read.
pub(crate) fn ways_given_possible(cards: &CardTable, state: &GameState) -> bool {
    cards.any_granted_ways && given_possible(cards, state, &cards.grants_ways, |a| matches!(a, AbilityDef::GrantedWay(_)))
}

/// Whether an ability in the game could now trigger on an event of the kind `of` is about (CR 603.2): the guard of an event few
/// cards listen for, so a game with none (nearly every one) doesn't look for what it triggers - a triggered ability being put
/// on the stack (`Event::TriggerOnStack`, CR 603.3b), which is recorded too only while one could, and a spell or ability
/// resolving (`Event::Resolved`, CR 608.2n), always recorded. Read of the game state as it is, so it follows undo and redo
/// and every way an ability comes and goes: an object on the battlefield (a phased-out one is not there, CR 702.26b) or in the
/// command zone whose texts print one (`CardTable::texts`: a copy has the copied card's, a face-down permanent none, CR 707.2,
/// 708.2) or whose copy effect's exceptions add one (CR 707.9a), a card in another zone it functions in (CR 113.6), a delayed
/// one waiting for an event (CR 603.7), or one an effect gave or a static ability could give (CR 613.1f), of its own card's or
/// lent from another object (`listener_given_possible`). An object that has lost its abilities (CR 613.1f) still counts here,
/// which costs only a look for triggers that finds none. Firebender Ascension's is about the ability going on the stack now; no ability asks the history for earlier ones.
pub(crate) fn listened(cards: &CardTable, state: &GameState, of: &Listeners) -> bool {
    if !of.any {
        return false;
    }
    let listens = |a: &AbilityDef| of.listens(a);
    let zones = |c: CardId| of.prints[c.0 as usize];
    let prints = |id: &ObjectId| {
        let obj = state.obj(*id);
        cards.texts(state, obj).any(|c| zones(c).0 != 0) || obj.copy.is_some_and(|c| c.extra_instances().any(|a| listens(cards.ability(a))))
    };
    let prints_here = |id: &ObjectId| {
        let obj = state.obj(*id);
        cards.texts(state, obj).any(|c| zones(c).contains(obj.zone.kind()))
    };
    let elsewhere = of.elsewhere;
    state.battlefield().iter().any(prints)
        || state.zone(Zone::COMMAND).iter().any(prints)
        || (elsewhere.0 != 0
            && state
                .seats()
                .flat_map(|p| [Zone::hand(p), Zone::graveyard(p), Zone::exile(p), Zone::library(p)])
                .chain(std::iter::once(Zone::STACK))
                .filter(|z| elsewhere.contains(z.kind()))
                .any(|z| state.zone(z).iter().any(prints_here)))
        || state.delayed.iter().any(|d| d.when.is_event() && listens(cards.ability(d.ability)))
        || state.effects.iter().any(|e| matches!(e.kind, EffectKind::AddAbility(a) if listens(cards.ability(a))))
        || listener_given_possible(cards, state, of, prints)
}

/// Whether a static ability could now give an object an ability `of` is about (CR 613.1f): one that gives abilities functions
/// (`ability_granting_present`), and there is one for it to give - its own card lists one (`CardDef::delayed`), or another object
/// has one it may lend (Koh, the Face Stealer's "has all activated and triggered abilities of the last chosen card"), which no
/// list on its card says. `prints` is whether an object's text has one. What a static ability lends are abilities of an object
/// whose characteristics are there to be read: on the battlefield or in the command zone, which the caller has looked at, on the
/// stack, in a graveyard, face up in exile (CR 406.3a), or on top of a library that is played revealed (Skill Borrower). A card in
/// a hidden zone doesn't count, so that an event recorded only while one listens (`Event::TriggerOnStack`) never says what a
/// hidden card is.
fn listener_given_possible(cards: &CardTable, state: &GameState, of: &Listeners, prints: impl Fn(&ObjectId) -> bool) -> bool {
    if !ability_granting_present(cards, state) {
        return false;
    }
    let lists = |c: CardId| of.grants[c.0 as usize];
    static_sources(cards, state).list.iter().any(|&(source, _, _)| cards.texts(state, state.obj(source)).any(|c| cards.ability_statics[c.0 as usize] && lists(c)))
        || state.effects.iter().any(|e| matches!(e.kind, EffectKind::AddAbility(a) if lists(a.card)))
        || state.zone(Zone::STACK).iter().any(&prints)
        || state.seats().any(|p| {
            state.zone(Zone::graveyard(p)).iter().any(&prints)
                || state.zone(Zone::exile(p)).iter().any(|id| !state.obj(*id).face_down && prints(id))
                || state.player(p).revealed_library_top.iter().any(&prints)
        })
}

/// Whether an object could now have one of the abilities of kind `kind` that only a card's list to give has (`CardDef::delayed`,
/// CR 613.1f) - a play rule, a rule that makes abilities trigger again, a way of casting, none of which a card prints among its
/// `abilities`: a resolved effect gave one, or a static ability whose card (`grants`) lists one to give functions, or a granted
/// static ability could give one. A static ability that lends another object's abilities lends activated and triggered ones
/// (Koh, the Face Stealer, Marvin, Murderous Mimic), never one of these; a triggered one is `listened`'s.
fn given_possible(cards: &CardTable, state: &GameState, grants: &[bool], kind: impl Fn(&AbilityDef) -> bool) -> bool {
    state.effects.iter().any(|e| matches!(e.kind, EffectKind::AddAbility(a) if a.is_delayed() && kind(cards.ability(a))))
        || (state.statics_seen && {
            let found = static_sources(cards, state);
            !found.granted.is_empty()
                || found.list.iter().any(|&(source, _, _)| {
                    cards.texts(state, state.obj(source)).any(|card| cards.ability_statics[card.0 as usize] && grants[card.0 as usize])
                })
        })
}

/// Whether a static ability that could give an object an ability functions anywhere now (CR 613.1f): one of layer 6 that
/// affects other objects, of a permanent, an emblem or a card in a graveyard or exile, or one an effect gave a permanent.
pub fn ability_granting_present(cards: &CardTable, state: &GameState) -> bool {
    state.statics_seen && {
        let found = static_sources(cards, state);
        !found.granted.is_empty() || found.list.iter().any(|&(source, _, _)| cards.texts(state, state.obj(source)).any(|c| cards.ability_statics[c.0 as usize]))
    }
}



/// One control-changing effect of layer 2 (CR 613.1b).
#[derive(Clone, Copy)]
enum Control {
    /// A static ability of `source` ("you control enchanted creature"): its source's controller controls what it affects.
    Static { source: ObjectId, st: &'static StaticDef, by: Option<(Linked, CardId)> },
    /// A resolved effect: `to` controls `affected`.
    Effect { affected: ObjectId, to: PlayerId },
}

/// Layer 2 (CR 613.1b): who controls each permanent, on the battlefield or phased out, as the control-changing effects leave
/// it, and whether any applied to it. The effects - control-changing static abilities and resolved control effects - apply
/// in the layer's order (CR 613.7, 613.8): one depends on another if applying the other changes what it applies to or whom
/// it gives control to (its source's controller), each judged on the objects as layer 1 made them and the controllers the
/// effects applied so far leave (`LayerQuery::controller`), so "you control all creatures" does not reach a land a layer-4
/// effect animates. A dependency loop is broken by timestamp order among its members, every other dependency kept
/// (`docs/rules-exceptions.md`, RX-3). Each permanent starts from whoever controlled it before any effect did
/// (`Marks::control_base`). A source whose controller has left the game gives them nothing (CR 800.4a), and none applies to
/// its own source.
pub fn control_order(cards: &CardTable, state: &GameState, log: &[Record]) -> Vec<(ObjectId, PlayerId, bool)> {
    control_order_waiting(cards, state, log, &|_, _| false).order
}

/// Layer 2 as `control_order_waiting` leaves it.
pub struct ControlOrder {
    /// Each permanent, the player who controls it, and whether a control-changing effect applies to it.
    pub order: Vec<(ObjectId, PlayerId, bool)>,
    /// Each permanent whose `Marks::control_applied` moves on, and to what: the latest timestamp up to which every effect
    /// that reached it applied.
    pub applied: Vec<(ObjectId, u32)>,
    /// Whether an effect waits that `waits` stopped.
    pub waiting: bool,
}

/// `control_order`, with each control-changing effect that has never applied to a permanent (CR 101.2, 613.1b) - one later
/// than its `Marks::control_applied` - left out of it while `waits` says the player it would give control to can't gain
/// control of it (`ops::control_settled`): it waits, unapplied, and what reads that permanent's controller - an effect
/// whose source it is - reads it as the effects that do apply leave it. An effect at or before the mark has applied to the
/// permanent, and goes on applying whatever forbids a player gaining control: the prohibition stops an effect being
/// applied, never one that applies (Guardian Beast, the owner's ruling of 2026-12-04). Which is read of the effects as
/// layer 2 has them: their timestamps (CR 613.7), against the one mark on the permanent.
pub fn control_order_waiting(
    cards: &CardTable,
    state: &GameState,
    log: &[Record],
    waits: &dyn Fn(ObjectId, PlayerId) -> bool,
) -> ControlOrder {
    let objects: Vec<ObjectId> =
        state.battlefield().iter().chain(state.zone(Zone::PHASED_OUT)).copied().filter(|&id| live(state, id)).collect();
    let fresh = |id: ObjectId, timestamp: u32| timestamp > state.obj(id).marks.control_applied;
    let stopped = |id: ObjectId, who: PlayerId, timestamp: u32| fresh(id, timestamp) && waits(id, who);
    let base = |id: ObjectId| {
        let o = state.obj(id);
        o.marks.control_base.unwrap_or(o.controller)
    };
    let mut entries: Vec<(u32, u8, Control)> = Vec::new();
    if state.statics_seen {
        for source in static_sources(cards, state).controllers.clone() {
            for (text, link) in cards.texts_linked(state, source) {
                for st in cards.get(text).statics.iter().filter(|s| s.layer == Layer::Control) {
                    entries.push((state.obj(source).timestamp, 0, Control::Static { source, st, by: asked_as(cards, state, source, text, link) }));
                }
            }
        }
    }
    for e in &state.effects {
        if let EffectKind::Control(to) = e.kind
            && objects.contains(&e.affected)
        {
            entries.push((e.timestamp, 2, Control::Effect { affected: e.affected, to }));
        }
    }
    entries.sort_by_key(|&(timestamp, seq, _)| (timestamp, seq));
    let mut controllers: std::collections::HashMap<ObjectId, PlayerId, Quick> = objects.iter().map(|&id| (id, base(id))).collect();
    let mut affected: Vec<ObjectId> = Vec::new();
    // Each object as layer 1 made it, asked once.
    let firsts: std::collections::HashMap<ObjectId, Chars, Quick> = if entries.iter().any(|(_, _, c)| matches!(c, Control::Static { .. })) {
        objects.iter().map(|&id| (id, chars_before(cards, state, log, id, Layer::Control))).collect()
    } else {
        Default::default()
    };
    // What an effect does with the controllers as they stand: each object it would apply to, who would get it, and whether
    // it waits there (`stopped`).
    let reach_all = |c: &Control, timestamp: u32, controllers: &std::collections::HashMap<ObjectId, PlayerId, Quick>| -> Vec<(ObjectId, PlayerId, bool)> {
        match *c {
            Control::Effect { affected, to } => vec![(affected, to, stopped(affected, to, timestamp))],
            Control::Static { source, st, by } => {
                let who = controllers.get(&source).copied().unwrap_or(state.obj(source).controller);
                if !state.in_game(who) {
                    return Vec::new();
                }
                let view = View { controllers: Some(controllers), ..View::new(cards, state, log, Layer::Control) }.as_text(by);
                objects
                    .iter()
                    .copied()
                    // A phased-out permanent is treated as though it doesn't exist (CR 702.26b, 702.26d): no static ability
                    // reaches it; it keeps its controller and the resolved effects on it.
                    .filter(|&id| {
                        id != source
                            && state.obj(id).zone.is(ZoneKind::Battlefield)
                            && firsts.get(&id).is_some_and(|first| (st.affects)(&view, source, id, first))
                    })
                    .map(|id| (id, who, stopped(id, who, timestamp)))
                    .collect()
            }
        }
    };
    // What it does: the objects it applies to, and who gets each.
    let reach = |k: usize, controllers: &std::collections::HashMap<ObjectId, PlayerId, Quick>| -> Vec<(ObjectId, PlayerId)> {
        reach_all(&entries[k].2, entries[k].0, controllers).into_iter().filter(|&(_, _, waits)| !waits).map(|(id, who, _)| (id, who)).collect()
    };
    // Each fresh effect that applied to an object, at its timestamp; and for each object, the earliest that waits.
    let mut fresh_applied: Vec<(ObjectId, u32)> = Vec::new();
    let mut fresh_waiting: std::collections::HashMap<ObjectId, u32, Quick> = Default::default();
    let mut remaining: Vec<usize> = (0..entries.len()).collect();
    while !remaining.is_empty() {
        let m = remaining.len();
        let now: Vec<Vec<(ObjectId, PlayerId)>> = remaining.iter().map(|&k| reach(k, &controllers)).collect();
        // direct[a][b]: applying b changes what a applies to or whom it gives control to.
        let mut direct = vec![vec![false; m]; m];
        for b in 0..m {
            if now[b].iter().all(|&(id, who)| controllers.get(&id) == Some(&who)) {
                continue;
            }
            let mut after = controllers.clone();
            for &(id, who) in &now[b] {
                after.insert(id, who);
            }
            for a in 0..m {
                if a != b && matches!(entries[remaining[a]].2, Control::Static { .. }) {
                    direct[a][b] = reach(remaining[a], &after) != now[a];
                }
            }
        }
        let mut through = direct.clone();
        for k in 0..m {
            let via = through[k].clone();
            for row in through.iter_mut() {
                if row[k] {
                    for (cell, &on) in row.iter_mut().zip(&via) {
                        *cell |= on;
                    }
                }
            }
        }
        let next = (0..m).find(|&a| (0..m).all(|b| !direct[a][b] || through[b][a])).unwrap_or(0);
        let timestamp = entries[remaining[next]].0;
        for (id, _, waits) in reach_all(&entries[remaining[next]].2, timestamp, &controllers) {
            if waits {
                let at = fresh_waiting.entry(id).or_insert(timestamp);
                *at = (*at).min(timestamp);
            } else if fresh(id, timestamp) {
                fresh_applied.push((id, timestamp));
            }
        }
        for &(id, who) in &now[next] {
            controllers.insert(id, who);
            if !affected.contains(&id) {
                affected.push(id);
            }
        }
        remaining.remove(next);
    }
    // The mark moves on to the latest fresh effect that applied, short of the earliest that waits: every one up to it has
    // applied. A fresh effect that applied after one that waits gives control to whoever it may (`waits` let it), and goes
    // on applying while it does.
    let mut applied: Vec<(ObjectId, u32)> = Vec::new();
    for (id, timestamp) in fresh_applied {
        if fresh_waiting.get(&id).is_some_and(|&waits| timestamp >= waits) {
            continue;
        }
        match applied.iter_mut().find(|(of, _)| *of == id) {
            Some((_, at)) => *at = (*at).max(timestamp),
            None => applied.push((id, timestamp)),
        }
    }
    ControlOrder {
        order: objects.iter().map(|&id| (id, controllers[&id], affected.contains(&id))).collect(),
        applied,
        waiting: !fresh_waiting.is_empty(),
    }
}

/// The layer a resolved effect of this kind is an entry of, ordered and applied one by one (`collect_entries`,
/// `apply_effect`): its layer (`effect_layer`), but for a text change, which is none. An object's text changes are applied
/// together as layer 3 begins (`starting`), in the order they apply to its text (CR 613.8, `cantrip_api::text_changes`):
/// they depend only on one another, as the text of one object they change, and on nothing else in the layer.
fn entry_layer(kind: EffectKind) -> Option<Layer> {
    match kind {
        EffectKind::ChangeText { .. } => None,
        _ => effect_layer(kind),
    }
}

/// The layer a resolved effect of this kind applies in (CR 613.1); none for an effect that is not a characteristic's.
///
/// This is also what counts as an effect that changes a characteristic for `ops::carry_effects` (CR 400.7a: such an
/// effect on a permanent spell goes on applying to the permanent it becomes; control is carried beside it). Every
/// `EffectKind` that changes a characteristic must be listed here, or a spell's would be lost as it resolves.
pub(crate) fn effect_layer(kind: EffectKind) -> Option<Layer> {
    Some(match kind {
        EffectKind::ChangeText { .. } | EffectKind::SetName(_) => Layer::Text,
        EffectKind::AddTypes(_)
        | EffectKind::AddSupertypes(_)
        | EffectKind::LoseSupertypes(_)
        | EffectKind::AddSubtype(_)
        | EffectKind::SetLandType(_)
        | EffectKind::LoseAllCreatureTypes
        | EffectKind::AddAllCreatureTypes
        | EffectKind::SetCreatureType(_)
        | EffectKind::LoseSubtypesOf(_)
        | EffectKind::SetTypes(_) => Layer::Type,
        EffectKind::SetColors(_) | EffectKind::AddColors(_) => Layer::Color,
        EffectKind::LoseAllAbilities
        | EffectKind::Protection(_)
        | EffectKind::ProtectionFromColorless
        | EffectKind::ProtectionFromTypes(_)
        | EffectKind::ProtectionFromSubtype(_)
        | EffectKind::ProtectionFromManaValueAtLeast(_)
        | EffectKind::ProtectionFromColoredSpells
        | EffectKind::HexproofFrom(_)
        | EffectKind::ProtectionFromEverything
        | EffectKind::ProtectionFromPlayer(_)
        | EffectKind::AddKeywords(_)
        | EffectKind::Suspected
        | EffectKind::LoseKeywords(_)
        | EffectKind::LoseBandsWithOthers
        | EffectKind::AddAbility(_)
        | EffectKind::Enchant(_)
        | EffectKind::LoseEnchant(_)
        | EffectKind::MustAttack
        | EffectKind::Toxic(_) => Layer::Ability,
        EffectKind::SetPt(..) | EffectKind::SetPower(_) | EffectKind::SetToughness(_) => Layer::PtSet,
        EffectKind::Pump(..) => Layer::PtModify,
        EffectKind::SwitchPt => Layer::PtSwitch,
        _ => return None,
    })
}

/// The static abilities of `layer` effects have given `holder` that affect other objects (CR 613.1f), each with its
/// timestamp (CR 613.7a: the later of the holder's and the granting effect's), that it still has once its abilities are
/// settled: a later "loses all abilities" takes them, as a static ability that removes abilities does. Each as linked abilities
/// know it (`given_ability`), with the stamp of what gave it (`GKind::Given`) and with the words of its text (`given_text`).
fn granted_to_others(cx: &Ctx, holder: ObjectId, layer: Layer) -> Vec<(u32, ObjectId, &'static StaticDef, Linked, u32, Option<WordsKey>)> {
    let (cards, state) = (cx.cards, cx.state);
    // Whether it has the ability is settled by layer 6, so only abilities of the layers after it can be told apart without
    // asking the layers of the very object being worked out (`granted_static_ability`).
    if layer < Layer::PtDefine {
        return Vec::new();
    }
    let object_timestamp = state.obj(holder).timestamp;
    let found: Vec<(u32, AbilityRef, &'static StaticDef, Giver)> = effect_grants(
        object_timestamp,
        state.effects.iter().filter(|e| e.affected == holder),
        |ability| matches!(cards.ability(ability), AbilityDef::Static(s) if !s.own && s.layer == layer),
    )
    .into_iter()
    .filter_map(|(timestamp, ability, giver)| match cards.ability(ability) {
        AbilityDef::Static(s) => Some((timestamp, ability, s, giver)),
        _ => None,
    })
    .collect();
    if found.is_empty() {
        return Vec::new();
    }
    let has = chars_in(cx, holder, Layer::PtDefine);
    found
        .into_iter()
        .filter(|(_, ability, _, _)| has.abilities.contains(&Some(*ability)))
        .map(|(t, ability, s, giver)| (t, holder, s, given_ability(cards, state, holder, ability, giver), giver.by.stamp, given_text(cards, state, holder, ability, giver)))
        .collect()
}

/// CR 702.22b: remove the parameterized abilities at this timestamp.
fn lose_bands_with_others(cards: &CardTable, chars: &mut Chars) {
    for slot in &mut chars.abilities {
        if slot.is_some_and(|a| matches!(cards.ability(a), AbilityDef::BandsWithOthers(_))) {
            *slot = None;
        }
    }
}

/// An object's text changes (CR 612.1, 613.1c), `words`: the text-changing effects on it in the order they apply to its
/// text (`cantrip_api::text_changes`, CR 613.8), the order card code reads its rules text's words in. Each subtype of its
/// type line is the word its text says now - a Changeling's creature types stay, as its ability applies after the
/// layer-3 change - and so is the word of each printed keyword ability that names a land type or a color (CR 612.2: a
/// landwalk, "forestwalk" to "islandwalk"; "protection from [color]"; "hexproof from [color]"): only the printed abilities
/// are there yet, as what layer 6 grants comes after and no text change reaches it (CR 612.3).
fn change_text(words: &Words, chars: &mut Chars) {
    let changeling = chars.keywords.has(Keyword::Changeling);
    chars.subtypes = chars
        .subtypes
        .iter()
        .fold(SubtypeSet::NONE, |set, s| set.with(if changeling && s.is_creature_type() { s } else { words.subtype(s) }));
    chars.keywords = words.keywords(chars.keywords);
    chars.hexproof_from = chars.hexproof_from.with_colors(words.colors(chars.hexproof_from.colors()));
    chars.protection = words.colors(chars.protection);
}

/// A continuous effect a resolved spell or ability created (CR 611.2), applied if it is in `layer`.
fn apply_effect(cards: &CardTable, effect: &ContinuousEffect, layer: Layer, chars: &mut Chars) {
    {
        match (layer, effect.kind) {
            // CR 612.8: an effect that sets the name is a text-changing effect; the object loses every name it had.
            (Layer::Text, EffectKind::SetName(name)) => {
                chars.name = name;
                chars.name_set = true;
            }
            // CR 205.1b: added types are added; a land that becomes a creature is still a land.
            (Layer::Type, EffectKind::AddTypes(types)) => chars.types = TypeSet(chars.types.0 | types.0),
            // CR 205.4b: a supertype gained or lost leaves the other supertypes, the card types and the subtypes as they were.
            (Layer::Type, EffectKind::AddSupertypes(s)) => {
                let had = chars.supertypes;
                chars.supertypes = Supertypes { basic: had.basic || s.basic, legendary: had.legendary || s.legendary, snow: had.snow || s.snow, world: had.world || s.world };
            }
            (Layer::Type, EffectKind::LoseSupertypes(s)) => {
                let had = chars.supertypes;
                chars.supertypes = Supertypes { basic: had.basic && !s.basic, legendary: had.legendary && !s.legendary, snow: had.snow && !s.snow, world: had.world && !s.world };
            }
            (Layer::Type, EffectKind::AddSubtype(s)) => chars.subtypes = chars.subtypes.with(s),
            // CR 305.7: the land's land types are set, and the abilities its rules text gives it are gone with them.
            (Layer::Type, EffectKind::SetLandType(s)) => chars.set_land_subtypes(SubtypeSet::NONE.with(s)),
            (Layer::Type, EffectKind::LoseAllCreatureTypes) => {
                chars.subtypes = chars.subtypes.iter().filter(|t| !t.is_creature_type()).fold(SubtypeSet::NONE, SubtypeSet::with);
            }
            // CR 205.3d: creature types belong to creatures and Kindreds, which `part_applies` and `subtypes_follow_types` see to.
            (Layer::Type, EffectKind::AddAllCreatureTypes) => chars.subtypes = chars.subtypes.union(SubtypeSet::CREATURE_TYPES),
            // CR 205.1a: a creature type that is set replaces every creature type, and no other subtype.
            // CR 205.3d: the type set is had only by a creature or a Kindred (Turn to Frog's ruling: a God that stops being a
            // creature is a blue enchantment, no Frog), which `part_applies` and `subtypes_follow_types` see to.
            (Layer::Type, EffectKind::SetCreatureType(s)) => {
                let kept = chars.subtypes.iter().filter(|t| !t.is_creature_type()).fold(SubtypeSet::NONE, SubtypeSet::with);
                chars.subtypes = kept.with(s);
            }
            // CR 205.1a, 613.1d: set types replace every card type but an instant's or sorcery's, which it keeps; the
            // subtypes of the types it took go with them unless a type it kept shares them (`subtypes_follow_types`).
            (Layer::Type, EffectKind::SetTypes(types)) => {
                let spell = TypeSet(chars.types.0 & TypeSet::of(&[CardType::Instant, CardType::Sorcery]).0);
                chars.types = TypeSet(types.0 | spell.0);
            }
            // CR 205.1a: the subtypes of one card type's set go, to be replaced.
            (Layer::Type, EffectKind::LoseSubtypesOf(t)) => {
                chars.subtypes = chars.subtypes.iter().filter(|s| !s.card_types().has(t)).fold(SubtypeSet::NONE, SubtypeSet::with);
            }
            // CR 105.3: "becomes white and blue" is what it is now, not what it is as well.
            (Layer::Color, EffectKind::SetColors(colors)) => chars.colors = colors,
            // CR 105.3: "becomes [color] in addition to its other colors": what it was stays.
            (Layer::Color, EffectKind::AddColors(colors)) => chars.colors = ColorSet(chars.colors.0 | colors.0),
            (Layer::PtSet, EffectKind::SetPt(p, t)) => {
                chars.power = Some(p);
                chars.toughness = Some(t);
            }
            // CR 613.4b: setting one of the two leaves the other as it was, to be set or not by what comes later.
            (Layer::PtSet, EffectKind::SetPower(p)) => chars.power = Some(p),
            (Layer::PtSet, EffectKind::SetToughness(t)) => chars.toughness = Some(t),
            // CR 613.1f: every kind of ability goes, at this effect's timestamp: what is granted after it is kept.
            (Layer::Ability, EffectKind::LoseAllAbilities) => chars.lose_all_abilities(),
            (Layer::Ability, EffectKind::Protection(colors)) => chars.protection = ColorSet(chars.protection.0 | colors.0),
            (Layer::Ability, EffectKind::ProtectionFromColorless) => chars.protection_colorless = true,
            (Layer::Ability, EffectKind::ProtectionFromTypes(types)) => chars.protection_types = TypeSet(chars.protection_types.0 | types.0),
            (Layer::Ability, EffectKind::ProtectionFromSubtype(t)) => chars.protection_subtypes = chars.protection_subtypes.with(t),
            (Layer::Ability, EffectKind::ProtectionFromManaValueAtLeast(least)) => chars.protect_from_mana_value_at_least(least),
            (Layer::Ability, EffectKind::ProtectionFromColoredSpells) => chars.protection_colored_spells = true,
            (Layer::Ability, EffectKind::HexproofFrom(qualities)) => chars.hexproof_from = chars.hexproof_from.and(qualities),
            (Layer::Ability, EffectKind::ProtectionFromEverything) => chars.protection_everything = true,
            (Layer::Ability, EffectKind::ProtectionFromPlayer(p)) => chars.protection_players |= 1 << p.0,
            (Layer::Ability, EffectKind::AddKeywords(k)) => chars.keywords = Keywords(chars.keywords.0 | k.0),
            // CR 701.60c: a suspected permanent has menace and "This creature can't block" for as long as it is suspected.
            (Layer::Ability, EffectKind::Suspected) => chars.keywords = chars.keywords.with(Keyword::Menace).with(Keyword::CantBlock),
            // CR 613.1f: lost at this effect's timestamp, so a keyword granted after it is kept. Losing hexproof loses every
            // "hexproof from [quality]" too (CR 702.11e).
            (Layer::Ability, EffectKind::LoseKeywords(k)) => {
                chars.keywords = Keywords(chars.keywords.0 & !k.for_effect().0);
                if k.has(Keyword::Hexproof) {
                    chars.hexproof_from = HexproofFrom::NONE;
                }
                // CR 702.22b applies even if the creature has no ordinary
                // banding instance: losing banding loses every special kind.
                if k.has(Keyword::Banding) {
                    lose_bands_with_others(cards, chars);
                }
            }
            (Layer::Ability, EffectKind::LoseBandsWithOthers) => {
                lose_bands_with_others(cards, chars);
            }
            (Layer::Ability, EffectKind::AddAbility(ability)) => {
                if let Some(slot) = chars.abilities.iter().position(|a| a.is_none()) {
                    chars.abilities[slot] = Some(ability);
                }
            }
            // An enchant ability an effect gives (CR 702.5a, 613.1f): one of its abilities, which a later "loses all
            // abilities" takes.
            (Layer::Ability, EffectKind::Enchant(card)) => {
                if let Some(slot) = chars.abilities.iter().position(|a| a.is_none()) {
                    chars.abilities[slot] = Some(AbilityRef::enchant_given(card));
                }
            }
            // An enchant ability lost (CR 613.1f), every instance of it (CR 113.10b); the abilities after it close up, in
            // order, as those "loses all abilities except mana abilities" keeps do.
            (Layer::Ability, EffectKind::LoseEnchant(card)) => {
                let lost = AbilityRef::enchant(card);
                let mut kept = [None; cantrip_state::MAX_ABILITIES];
                for (slot, ability) in chars.abilities.iter().flatten().filter(|a| **a != lost).enumerate() {
                    kept[slot] = Some(*ability);
                }
                chars.abilities = kept;
            }
            // A gained "this creature attacks each combat if able" (Carnage, Crimson Chaos). Goad and "attacks that player this
            // combat if able" are effects, not abilities: they are read from the effects as attackers are declared.
            (Layer::Ability, EffectKind::MustAttack) => chars.must_attack += 1,
            // A gained toxic N (CR 702.164a): another instance, its N added to the total toxic value (CR 702.164b).
            (Layer::Ability, EffectKind::Toxic(n)) => chars.toxic += n,
            // CR 613.4d: power and toughness switch, whatever set and modified them first.
            (Layer::PtSwitch, EffectKind::SwitchPt) => std::mem::swap(&mut chars.power, &mut chars.toughness),
            (Layer::PtModify, EffectKind::Pump(p, t)) => {
                chars.power = chars.power.map(|v| v + p);
                chars.toughness = chars.toughness.map(|v| v + t);
            }
            _ => {}
        }
    }
}

/// Every P/T counter, in layer 7c (CR 122.1a, 613.4c): the signed deltas summed, so unlike counters offset one another.
/// Keyword counters belong to layer 6.
fn counters(obj: &Obj, chars: &mut Chars) {
    if !chars.is(CardType::Creature) {
        return;
    }
    // Only the kinds on it are read (`Obj::counter_kinds`), against the kinds that change power and toughness.
    let (mut power, mut toughness) = (0i32, 0i32);
    for (kind, n) in obj.counter_kinds() {
        if let Some(&(_, dp, dt)) = CounterKind::POWER_TOUGHNESS.iter().find(|(k, _, _)| *k == kind) {
            power += n * i32::from(dp);
            toughness += n * i32::from(dt);
        }
    }
    chars.power = chars.power.map(|v| v + power);
    chars.toughness = chars.toughness.map(|v| v + toughness);
}

/// Hone counters (CR 122.1j): "A hone counter on an Equipment gives +1/+0 to any creature that Equipment is attached to",
/// in layer 7c with the other counters (CR 613.4c). The effect is the counter's, not an ability's, so an Equipment that has
/// lost its abilities still gives it, and one that mentions no hone counter does too (the rulings). Each permanent with hone
/// counters attached to `id` gives one +1/+0 per counter while it is an Equipment; a creature gets nothing from a power it
/// lacks.
fn hone(cx: &Ctx, id: ObjectId, honed: &[ObjectId], chars: &mut Chars) {
    let state = cx.state;
    for &equipment in honed {
        let e = state.obj(equipment);
        // Its types are settled by layer 4, before any power is: what it is attached to cannot change them.
        if e.attached_to == Some(id) && chars_in(cx, equipment, Layer::Color).has_subtype(Subtype::Equipment) {
            let bonus = e.counters(CounterKind::Hone);
            chars.power = chars.power.map(|v| v + bonus);
        }
    }
}

/// A Siege's defeat ability (CR 310.12b): the rules give it to every Siege, after the abilities it prints.
fn intrinsic_siege(cards: &CardTable, chars: &mut Chars) {
    if chars.has_subtype(Subtype::Siege)
        && let Some(slot) = chars.abilities.iter().position(|a| a.is_none())
    {
        chars.abilities[slot] = Some(AbilityRef { card: cards.intrinsic, index: cantrip_api::intrinsic::SIEGE_DEFEAT });
    }
}

/// One mana ability per basic land type the land has (CR 305.6): after its printed mana abilities, its printed types
/// in printed order, then any an effect gave it, in WUBRG order (the C# engine's order).
fn intrinsic_mana(cards: &CardTable, def: &CardDef, chars: &mut Chars) {
    let basic = |m: Mana| match m {
        Mana::W => Subtype::Plains,
        Mana::U => Subtype::Island,
        Mana::B => Subtype::Swamp,
        Mana::R => Subtype::Mountain,
        _ => Subtype::Forest,
    };
    let mut order = [None; 5];
    let mut k = 0;
    for &m in def.basic_land_types {
        if chars.has_subtype(basic(m)) && !order.contains(&Some(m)) {
            order[k] = Some(m);
            k += 1;
        }
    }
    for m in [Mana::W, Mana::U, Mana::B, Mana::R, Mana::G] {
        if chars.has_subtype(basic(m)) && !order.contains(&Some(m)) {
            order[k] = Some(m);
            k += 1;
        }
    }
    if k == 0 {
        return;
    }
    if chars.abilities[0].is_none() {
        for (i, m) in order.into_iter().flatten().enumerate() {
            chars.abilities[i] = Some(AbilityRef { card: cards.intrinsic, index: m as u8 });
        }
        return;
    }
    // After the printed mana abilities, which come first (CR 605; the C# engine numbers them first).
    let at = chars
        .abilities
        .iter()
        .position(|a| !matches!(a, Some(r) if matches!(cards.ability(*r), AbilityDef::Activated(d) if d.is_mana_ability())))
        .unwrap_or(MAX_ABILITIES);
    let mut out = [None; MAX_ABILITIES];
    let mut n = 0;
    for a in chars.abilities[..at].iter().flatten() {
        out[n] = Some(*a);
        n += 1;
    }
    for m in order.into_iter().flatten() {
        if n < MAX_ABILITIES {
            out[n] = Some(AbilityRef { card: cards.intrinsic, index: m as u8 });
            n += 1;
        }
    }
    for a in chars.abilities[at..].iter().flatten() {
        if n < MAX_ABILITIES {
            out[n] = Some(*a);
            n += 1;
        }
    }
    chars.abilities = out;
}

/// Whether the object is still the object it was: it has not changed zones (CR 400.7) or ceased to exist.
pub fn live(state: &GameState, id: ObjectId) -> bool {
    let obj = state.obj(id);
    obj.became.is_none() && !obj.zone.is(ZoneKind::Gone)
}

/// The rules' half of target legality (CR 115.4, 702.11, 702.16): the target still exists where it was, and nothing
/// about it forbids `asker` - the spell, or the ability of its source (`Asker::spell`) - from targeting it.
pub fn can_target(cards: &CardTable, state: &GameState, log: &[Record], asker: &Asker, target: Target) -> bool {
    match target {
        Target::None => false,
        // An ability on the stack can be targeted while it is there (CR 115.1, 115.5).
        Target::Ability(serial) => state.stack.iter().any(|i| i.serial == serial && i.kind != StackKind::Spell),
        // A player with hexproof (CR 702.11c) can't be targeted by their opponents' spells and abilities.
        // A player with protection from everything (CR 702.16j) can't be targeted by anything, their own included; one with
        // protection from a player (CR 702.16k), by nothing that player controls; one with protection from [quality] (CR
        // 702.16b), by no [quality] spell nor ability of a [quality] source, their own included.
        // A player with shroud (CR 702.18a) can't be targeted by anything, their own included.
        // A player with hexproof from [quality] (CR 702.11d) can't be targeted by their opponents' [quality] spells, nor by
        // abilities their opponents control from [quality] sources.
        Target::Player(p) => {
            if state.player(p).lost {
                return false;
            }
            let opponent = p != asker.controller;
            let mut hexproof_from = HexproofFrom::NONE;
            for e in state.effects.iter().filter(|e| e.controller == p) {
                match e.kind {
                    EffectKind::PlayerProtectionFromEverything => return false,
                    EffectKind::PlayerHexproof if opponent => return false,
                    EffectKind::PlayerHexproofFrom(qualities) if opponent => hexproof_from = hexproof_from.and(qualities),
                    _ => {}
                }
            }
            // A spell not yet cast is judged as the spell it would be on the stack (`Object` below, `targeting_readers`): here,
            // on everything that does not read its characteristics.
            let source = state.obj(asker.source);
            let cast = !asker.is_spell() || source.zone.is(ZoneKind::Battlefield) || source.zone.is(ZoneKind::Stack);
            if player_statics_forbid_targeting(cards, state, log, p, asker, cast) {
                return false;
            }
            if hexproof_from == HexproofFrom::NONE || !cast {
                return true;
            }
            // The spell, or the ability's source as it is now or as it last was (CR 608.2b).
            let source_chars = source_chars(cards, state, log, asker.source);
            !hexproof_from.covers(source_chars.colors, source_chars.types)
        }
        Target::Object(id) => {
            if !live(state, id) {
                return false;
            }
            let obj = state.obj(id);
            let on_battlefield = obj.zone.is(ZoneKind::Battlefield);
            // The permanents whose static abilities say what can't target what (CR 601.2c, 604.1): most boards have none.
            let forbidders: Vec<ObjectId> = static_sources(cards, state).targeting.clone();
            if !on_battlefield && forbidders.is_empty() {
                return true;
            }
            let opponent = obj.controller != asker.controller;
            let target_chars = on_battlefield.then(|| chars(cards, state, log, id));
            if let Some(target_chars) = &target_chars {
                // Shroud: no player may target it (CR 702.18a); hexproof: no opponent (CR 702.11b).
                if target_chars.has(Keyword::Shroud) {
                    return false;
                }
                if target_chars.has(Keyword::Hexproof) && opponent && !targeting_rule(cards, state, log, TargetingRuleKind::IgnoreHexproof, id) {
                    return false;
                }
            }
            // A spell not yet cast - a card in a hand, a graveyard, exile or a library - is put on the stack before its targets
            // are chosen (CR 601.2a-c), and has there the characteristics of the face it is cast as and the effects that apply
            // to it there (CR 709.3, 716.3, 712.6), which the card where it is need not have. What reads them is judged with it
            // there (`ops::as_cast`); here it is judged on everything else.
            let source = state.obj(asker.source);
            if asker.is_spell() && !source.zone.is(ZoneKind::Battlefield) && !source.zone.is(ZoneKind::Stack) {
                return true;
            }
            let source_chars = source_chars(cards, state, log, asker.source);
            if let Some(target_chars) = &target_chars {
                // Hexproof from [quality] (CR 702.11d): no [quality] spell an opponent controls, nor an ability an opponent
                // controls from a [quality] source, the source as it is now (a spell, or an ability's source on the
                // battlefield or as it last was). A hexproof ability, so what ignores hexproof ignores it (CR 702.11e).
                if opponent
                    && target_chars.hexproof_from.covers(source_chars.colors, source_chars.types)
                    && !targeting_rule(cards, state, log, TargetingRuleKind::IgnoreHexproof, id)
                {
                    return false;
                }
                if target_chars.protected_from_by(&source_chars, || mana_value_of(&|card| cards.get(card), state, asker.source, &source_chars), asker.controller) {
                    return false;
                }
            }
            !targeting_forbidden(cards, state, log, &forbidders, id, asker, &source_chars)
        }
    }
}

/// What now could refuse a target for what the spell or ability targeting it is (`can_target`): `None` where nothing could;
/// otherwise the permanents with a hexproof from a quality (CR 702.11d) or a protection (CR 702.16) and the players with a
/// hexproof from a quality (`EffectKind::PlayerHexproofFrom`) or a protection from one (`CardDef::player_protection`),
/// which only they could be refused for, or every object
/// (`Readers::Any`) where a permanent's static ability says what can't target what (`TargetingRuleKind::Forbid`). Where
/// nothing could, a spell not yet cast is judged on all there is by `can_target` where its card is, and need not be judged on
/// the stack (`actions::priority_options`).
pub fn targeting_readers(cards: &CardTable, state: &GameState, log: &[Record]) -> Option<Readers> {
    if !static_sources(cards, state).targeting.is_empty() {
        return Some(Readers::Any);
    }
    // One look for a permanent that gives players anything, before asking of each player what they have.
    let gives_players = state.battlefield().iter().any(|&id| gives_players_abilities(cards, state, id));
    let some: Vec<Target> = state
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| {
            let c = chars(cards, state, log, id);
            c.hexproof_from != HexproofFrom::NONE || c.has_protection()
        })
        .map(Target::Object)
        .chain(state.effects.iter().filter(|e| matches!(e.kind, EffectKind::PlayerHexproofFrom(_))).map(|e| Target::Player(e.controller)))
        .chain(
            state
                .seats()
                .filter(|&p| gives_players && !state.player(p).lost && player_static_protection(cards, state, log, p).is_some_and(|given| given.protection_reads_source()))
                .map(Target::Player),
        )
        .collect();
    (!some.is_empty()).then_some(Readers::Some(some))
}

/// The targets whose legality reads the spell or ability targeting them (`targeting_readers`).
pub enum Readers {
    Any,
    Some(Vec<Target>),
}

impl Readers {
    /// Whether `target` is one of them.
    pub fn read_by(&self, target: Target) -> bool {
        match self {
            Readers::Any => true,
            Readers::Some(some) => some.contains(&target),
        }
    }
}

/// Whether a static ability of one of `forbidders` (`StaticSources::targeting`) with its abilities says `subject` can't be
/// the target of `asker` (`TargetingRuleKind::Forbid`, CR 601.2c, 602.2b, 603.3d, 608.2b): "Thrun can't be the target of
/// nongreen spells your opponents control or abilities from nongreen sources your opponents control". No hexproof
/// ability, so nothing that ignores hexproof lifts it (CR 702.11e); `source` is the spell, or the ability's source as it
/// is now or as it last was (CR 608.2b).
fn targeting_forbidden(cards: &CardTable, state: &GameState, log: &[Record], forbidders: &[ObjectId], subject: ObjectId, asker: &Asker, source: &Chars) -> bool {
    if forbidders.is_empty() {
        return false;
    }
    let view = View::new(cards, state, log, Layer::Ability);
    forbidders.iter().any(|&from| {
        cards.texts(state, state.obj(from)).flat_map(|c| cards.get(c).targeting_rules).any(|r| match r.kind {
            TargetingRuleKind::Forbid(forbids) => (r.applies)(&view, from, subject) && forbids(&view, from, asker, source),
            _ => false,
        })
        // A permanent that has lost all its abilities has no static abilities (CR 613.1f).
        && !lost_all_abilities(cards, state, log, from)
    })
}

/// Whether a static ability of the permanent `source` applies to any of `others` (CR 604.1, 613): what taking `source` away
/// could change about them. Judged on each as it is now; a permanent that has lost all its abilities has none.
pub fn statics_reach(cards: &CardTable, state: &GameState, log: &[Record], source: ObjectId, others: &[ObjectId]) -> bool {
    statics_apply(cards, state, log, source, others, false)
}

/// Whether a static ability of the permanent `id` applies to itself (CR 604.3: a characteristic-defining ability, or one "as
/// long as" the board is some way): what changing the board could change about it.
pub fn statics_reach_itself(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId) -> bool {
    statics_apply(cards, state, log, id, &[id], true)
}

fn statics_apply(cards: &CardTable, state: &GameState, log: &[Record], source: ObjectId, others: &[ObjectId], itself: bool) -> bool {
    let obj = state.obj(source);
    if !obj.zone.is(ZoneKind::Battlefield) || (!itself && others.iter().all(|&o| o == source)) {
        return false;
    }
    let mut defs = cards.texts(state, obj).flat_map(|c| cards.get(c).statics).filter(|d| d.from == ZoneKind::Battlefield).peekable();
    if defs.peek().is_none() || lost_all_abilities(cards, state, log, source) {
        return false;
    }
    defs.any(|def| {
        // A characteristic-defining ability applies to its own object, which is all it applies to (CR 604.3).
        if itself && def.own {
            return true;
        }
        let view = View::new(cards, state, log, def.layer);
        others.iter().any(|&other| (itself || other != source) && (def.affects)(&view, source, other, &chars(cards, state, log, other)))
    })
}

/// Whether a static ability of a permanent on the battlefield says `host` can't be enchanted by the Aura `aura` (CR 303.4),
/// as it would become attached (`attaching`: entering, CR 303.4f, 303.4i, an Aura spell resolving included; moving, CR
/// 303.4j) or as it is attached (CR 303.4c, 704.5m): "Enchanted land can't be enchanted by other Auras"
/// (`TargetingRuleKind::NoOtherAuras`) names `host` and its source is not `aura`, either way; "can't be enchanted. This
/// effect doesn't remove Auras already attached" (`TargetingRuleKind::NoNewAuras`) names `host`, only as it would become
/// attached. Not what an Aura spell may target: that is its enchant ability's alone (CR 303.4a, 115.1b, 702.5a), so the Aura
/// spell may target the permanent, and is put into its owner's graveyard as it resolves (CR 303.4i). Nothing when no
/// permanent has a targeting rule.
pub fn enchanting_forbidden(cards: &CardTable, state: &GameState, log: &[Record], host: ObjectId, aura: ObjectId, attaching: bool) -> bool {
    let sources: Vec<ObjectId> = {
        let found = static_sources(cards, state);
        if found.targeting.is_empty() {
            return false;
        }
        found.targeting.clone()
    };
    let view = View::new(cards, state, log, Layer::Ability);
    sources.into_iter().any(|source| {
        cards.texts(state, state.obj(source)).flat_map(|c| cards.get(c).targeting_rules).any(|r| {
            let forbids = match r.kind {
                TargetingRuleKind::NoOtherAuras => source != aura,
                TargetingRuleKind::NoNewAuras => attaching,
                TargetingRuleKind::IgnoreHexproof | TargetingRuleKind::SuppressWard | TargetingRuleKind::Forbid(_) => false,
            };
            forbids && (r.applies)(&view, source, host)
        })
            // A permanent that has lost all its abilities has no static abilities (CR 613.1f).
            && !lost_all_abilities(cards, state, log, source)
    })
}

/// Whether `id` has lost all its abilities (CR 613.1f): to a resolved effect, or to a static ability (`StaticDef::loses_all`)
/// where the layers' order applied it (`Chars::lost_all`). `Query::lost_all_abilities` is this.
///
/// A land another's effect sets the subtype of has lost every ability its rules text gives it (CR 305.7, `Chars::text_lost`):
/// every rule read off its card is gone as it is for a loss of all abilities, though abilities other effects grant it stay.
pub fn lost_all_abilities(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId) -> bool {
    if state.lost_all_abilities_to_an_effect(id) {
        return true;
    }
    // Most positions have neither kind of ability in play, nor a resolved effect setting this land's type: one look at the
    // sources and the effects says so.
    let land_type_set = !state.effects.is_empty() && state.effects.iter().any(|e| e.affected == id && matches!(e.kind, EffectKind::SetLandType(_)));
    if !land_type_set && !abilities_may_be_lost(cards, state) {
        return false;
    }
    let c = chars(cards, state, log, id);
    c.lost_all || c.text_lost
}

/// Whether a static ability that functions outside the battlefield exists now (`StaticDef::everywhere`, CR 611.3a: Painter's
/// Servant, Arcane Adaptation): the only thing that gives a card outside the battlefield or a spell an effect, beside its own
/// static abilities - a resolved effect and an ability granted to a permanent apply to neither until the spell exists
/// (`applies`). Where none does, a card judged as the face it would be cast as where it is (`chars_as_face`) has what that
/// spell would have on the stack.
pub fn statics_everywhere(cards: &CardTable, state: &GameState) -> bool {
    state.statics_seen
        && static_sources(cards, state).list.iter().any(|&(source, _, _)| statics_of(cards, state, source).any(|st| st.everywhere))
}

/// Whether any static ability could apply to an object on the battlefield: a permanent, emblem or card whose card has static
/// abilities, or a hone counter, is where its abilities function. The guard of `ops::judged_entering`: without one, a
/// permanent about to enter is on the battlefield what its card or copy effect makes it.
pub fn static_sources_present(cards: &CardTable, state: &GameState) -> bool {
    state.statics_seen && {
        let found = static_sources(cards, state);
        !found.list.is_empty() || !found.honed.is_empty() || !found.granted.is_empty() || found.retained_layers != 0
    }
}

/// Whether a permanent could lose abilities to a static ability once on the battlefield (CR 613.1f, 305.7): a "loses all
/// abilities" static ability of a permanent that has not lost its own abilities to an effect, or one that sets land subtypes,
/// is on the battlefield. The guard of every question about what a permanent about to enter would have there (CR 614.12,
/// `ops::as_it_would_exist`): no resolved effect can name an object that is not there yet.
pub fn abilities_may_be_lost(cards: &CardTable, state: &GameState) -> bool {
    state.statics_seen && {
        let found = static_sources(cards, state);
        !found.strippers.is_empty() || !found.setters.is_empty() || found.retained_loses_all
    }
}

/// Whether a static ability `def` prints can decide an object's card types, its subtypes or whether it has its abilities (CR
/// 613.1d, 613.1f, 305.7).
pub(crate) fn changes_kind(def: &CardDef) -> bool {
    def.statics.iter().any(|s| matches!(s.layer, Layer::Text | Layer::Type) || s.loses_all || s.sets_land_subtypes)
}

/// Whether a targeting rule of `kind` (CR 609.4, 702.11, 702.21) applies to `subject`: some permanent on the battlefield has a static
/// ability that names it. Found from the board, so asked only when it would change the answer (a hexproof target, a ward trigger).
pub fn targeting_rule(cards: &CardTable, state: &GameState, log: &[Record], kind: TargetingRuleKind, subject: ObjectId) -> bool {
    let sources: Vec<ObjectId> = static_sources(cards, state).targeting.clone();
    let view = View::new(cards, state, log, Layer::Ability);
    sources.into_iter().any(|source| {
        // A permanent that has lost all its abilities has no static abilities (CR 613.1f).
        cards.texts(state, state.obj(source)).flat_map(|c| cards.get(c).targeting_rules).any(|r| std::mem::discriminant(&r.kind) == std::mem::discriminant(&kind) && (r.applies)(&view, source, subject))
            && !lost_all_abilities(cards, state, log, source)
    })
}

/// Whether a static ability of a permanent on the battlefield with its abilities gives `player` the keyword ability `keyword`
/// (`CardDef::player_keywords`: True Believer's "You have shroud", CR 702.18a). A board with no such permanent costs a
/// table lookup per permanent.
pub fn player_has(cards: &CardTable, state: &GameState, log: &[Record], player: PlayerId, keyword: Keyword) -> bool {
    let view = View::new(cards, state, log, Layer::Ability);
    state.battlefield().iter().any(|&source| {
        // A permanent that has lost all its abilities has no static abilities (CR 613.1f).
        cards.texts(state, state.obj(source)).any(|card| {
            cards.player_keywords[card.0 as usize] && cards.get(card).player_keywords.iter().any(|r| r.keyword == keyword && (r.applies)(&view, source, player))
        }) && !lost_all_abilities(cards, state, log, source)
    })
}

/// Whether a static ability of a permanent on the battlefield with its abilities keeps `asker` from targeting `player`, in
/// one look at the battlefield: shroud (CR 702.18a), hexproof against an opponent (CR 702.11c), or protection from the spell
/// or the ability's source (CR 702.16b, `gives_player_protection_from`). `cast` is false for a spell not yet cast, whose
/// characteristics are not those of the card where it is: a protection that reads them says nothing of it here.
fn player_statics_forbid_targeting(cards: &CardTable, state: &GameState, log: &[Record], player: PlayerId, asker: &Asker, cast: bool) -> bool {
    let view = View::new(cards, state, log, Layer::Ability);
    let opponent = player != asker.controller;
    let read = std::cell::OnceCell::new();
    let source_read = || cast.then(|| *read.get_or_init(|| source_and_mana_value(cards, state, asker.source, source_chars(cards, state, log, asker.source))));
    state.battlefield().iter().any(|&source| {
        gives_players_abilities(cards, state, source)
            && (cards.texts(state, state.obj(source)).any(|card| {
                cards
                    .get(card)
                    .player_keywords
                    .iter()
                    .any(|r| (r.keyword == Keyword::Shroud || (opponent && r.keyword == Keyword::Hexproof)) && (r.applies)(&view, source, player))
            }) || gives_player_protection_from(&view, source, player, asker.controller, &source_read))
            && !lost_all_abilities(cards, state, log, source)
    })
}

/// Whether the permanent `source` has a static ability that gives players a keyword ability or protection
/// (`CardDef::player_keywords`, `CardDef::player_protection`): a table lookup, which nearly every permanent answers no.
fn gives_players_abilities(cards: &CardTable, state: &GameState, source: ObjectId) -> bool {
    cards.texts(state, state.obj(source)).any(|card| cards.player_keywords[card.0 as usize])
}

/// A source's characteristics with its mana value, what a protection from a quality reads of it (CR 702.16a).
fn source_and_mana_value(cards: &CardTable, state: &GameState, source: ObjectId, chars: Chars) -> (Chars, u32) {
    (chars, mana_value_of(&|card| cards.get(card), state, source, &chars))
}

/// Adds to `given` the protection the static abilities of the permanent `source` give `player` (`CardDef::player_protection`),
/// each asked as an ability of the text it is printed on (CR 607.5, 702.140e), so what it calls "the chosen card type" is the
/// one that text chose. Whether it has lost its abilities (CR 613.1f) is the caller's to ask.
fn add_player_protection(view: &View, source: ObjectId, player: PlayerId, given: &mut Option<Chars>) {
    for (card, link) in view.cards.texts_linked(view.state, source) {
        let view = view.as_text(link.map(|l| (l, card)));
        for rule in view.cards.get(card).player_protection {
            if (rule.applies)(&view, source, player) {
                (rule.apply)(&view, source, given.get_or_insert(Chars::PLAYER));
            }
        }
    }
}

/// Whether a static ability of the permanent `source` gives `player` protection from an object `controller` controls (CR
/// 702.16a, 702.16k) whose characteristics and mana value `read` gives, asked only where the protection reads them - or
/// doesn't give, where they can't be known yet.
fn gives_player_protection_from(view: &View, source: ObjectId, player: PlayerId, controller: PlayerId, read: &dyn Fn() -> Option<(Chars, u32)>) -> bool {
    let mut given = None;
    add_player_protection(view, source, player, &mut given);
    given.is_some_and(|given| {
        given.protected_from_all_of(controller)
            || (given.protection_reads_source() && read().is_some_and(|(chars, mana_value)| given.protected_from_by(&chars, || mana_value, controller)))
    })
}

/// All the protection static abilities of permanents on the battlefield with their abilities give `player` now
/// (`CardDef::player_protection`), as the protection of `Chars::PLAYER`; several from one quality are as one (CR 702.16m).
/// None where none gives them any.
pub fn player_static_protection(cards: &CardTable, state: &GameState, log: &[Record], player: PlayerId) -> Option<Chars> {
    let view = View::new(cards, state, log, Layer::Ability);
    let mut given = None;
    for &source in state.battlefield() {
        // A permanent that has lost all its abilities has no static abilities (CR 613.1f).
        if gives_players_abilities(cards, state, source) && !lost_all_abilities(cards, state, log, source) {
            add_player_protection(&view, source, player, &mut given);
        }
    }
    given
}

/// What gives `player` protection from an object (CR 702.16), if anything: a resolved effect giving them protection from
/// everything (CR 702.16j: Teferi's Protection, The One Ring), or a static ability giving them protection from what the
/// object is (CR 702.16a) or from who controls it (CR 702.16k: Absolute Virtue). The one question damage (CR 702.16e) and
/// enchanting (CR 702.16c) ask, and targeting asks in its look at the battlefield (`player_statics_forbid_targeting`). The
/// answer is the object whose protection it is, for ordering it with replacement effects (CR 616.1) and recording a
/// prevention.
///
/// `controller` controls the Aura or damage source - its owner, when no one controls it (CR 702.16k "owned by that player but
/// not controlled by another player", 108.4a): a card off the battlefield and the stack is its owner's
/// (`Object::controller`). `read` gives the object's characteristics, as a source of what it does, and its mana value: asked
/// only where a protection reads them.
pub fn player_protection(cards: &CardTable, state: &GameState, log: &[Record], player: PlayerId, controller: PlayerId, read: impl Fn() -> (Chars, u32)) -> Option<ObjectId> {
    if let Some(e) = state.effects.iter().find(|e| e.kind == EffectKind::PlayerProtectionFromEverything && e.controller == player) {
        return Some(e.source);
    }
    let view = View::new(cards, state, log, Layer::Ability);
    let read = || Some(read());
    state
        .battlefield()
        .iter()
        .copied()
        // A permanent that has lost all its abilities has no static abilities (CR 613.1f).
        .find(|&source| {
            gives_players_abilities(cards, state, source)
                && gives_player_protection_from(&view, source, player, controller, &read)
                && !lost_all_abilities(cards, state, log, source)
        })
}

/// Summoning sickness (CR 302.6): a creature that has not been under its controller's control continuously since
/// their most recent turn began, and has no haste.
pub fn summoning_sick(cards: &CardTable, state: &GameState, log: &[Record], id: ObjectId) -> bool {
    let obj = state.obj(id);
    // Under its controller's control since their turn began is read before the characteristics, which are worked out.
    obj.controlled_since >= state.player(obj.controller).turn_began && {
        let c = chars(cards, state, log, id);
        c.is(CardType::Creature) && !c.has(Keyword::Haste)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noop(_: &dyn LayerQuery, _: ObjectId, _: &mut Chars) {}

    static HOLDER: CardDef = CardDef {
        name: "Holder",
        delayed: &[granted_static(Layer::PtSet, noop, "This creature's base power is 3.")],
        ..CardDef::BLANK
    };

    fn effect(timestamp: u32, kind: EffectKind) -> ContinuousEffect {
        ContinuousEffect {
            source: ObjectId(1),
            controller: PlayerId(0),
            timestamp,
            affected: ObjectId(1),
            kind,
            duration: Duration::EndOfTurn,
            words: Words::NONE,
        }
    }

    fn stamps(granted: Vec<(u32, &'static StaticDef, AbilityRef, Giver)>) -> Vec<u32> {
        granted.into_iter().map(|(t, ..)| t).collect()
    }

    /// CR 613.1f, 613.7: "loses all abilities" takes the abilities the object has when it applies, so a grant with a LATER
    /// timestamp is kept, one with an EARLIER timestamp is lost, and an object stripped first and given the ability by a
    /// later effect has it (at the later effect's timestamp, CR 613.7a). No card can express the stripped-first case
    /// with Ms. Marvel: without her abilities she has no Embiggen Fist to make the grant.
    #[test]
    fn a_loses_all_abilities_applies_only_to_grants_before_it() {
        let cards = CardTable::new([&HOLDER]);
        let card = cards.find("Holder").unwrap();
        let ability = AbilityRef::delayed(card, 0);
        let mut abilities = [None; MAX_ABILITIES];
        abilities[0] = Some(ability);
        let chars = Chars {
            card,
            name: "Holder",
            types: TypeSet::NONE,
            supertypes: Supertypes::default(),
            subtypes: SubtypeSet::NONE,
            colors: ColorSet::NONE,
            power: Some(1),
            toughness: Some(4),
            base_power: Some(1),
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
            abilities,
            no_cost: false,
            name_set: false,
            lost_all: false,
            text_lost: false,
        };
        let grant = |t| effect(t, EffectKind::AddAbility(ability));
        let strip = |t| effect(t, EffectKind::LoseAllAbilities);

        assert!(granted_statics(&cards, 1, &[grant(5), strip(7)], &chars).is_empty());
        assert_eq!(stamps(granted_statics(&cards, 1, &[strip(5), grant(7)], &chars)), [7]);
        assert_eq!(stamps(granted_statics(&cards, 1, &[grant(3), strip(5), grant(7)], &chars)), [7]);
        assert_eq!(stamps(granted_statics(&cards, 9, &[grant(7)], &chars)), [9]);
    }

    // --- The dependency system (CR 613.8), with static abilities and effects of layer 4 made for the purpose.

    fn creature(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
        c.is(CardType::Creature)
    }
    fn land(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
        c.is(CardType::Land)
    }
    fn add_artifact(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.types = c.types.with(CardType::Artifact);
    }
    fn add_creature(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.types = c.types.with(CardType::Creature);
    }
    fn add_enchantment(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.types = c.types.with(CardType::Enchantment);
    }

    fn other_creature(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, c: &Chars) -> bool {
        id != source && c.is(CardType::Creature)
    }
    fn other_land(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, c: &Chars) -> bool {
        id != source && c.is(CardType::Land)
    }
    fn other_nonartifact(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, c: &Chars) -> bool {
        id != source && !c.is(CardType::Artifact)
    }
    fn other_nonenchantment(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, c: &Chars) -> bool {
        id != source && !c.is(CardType::Enchantment)
    }

    /// "Creatures are artifacts" (Ygra's shape).
    static CREATURES_ARE_ARTIFACTS: CardDef =
        CardDef { name: "Creatures Are Artifacts", statics: &[static_ability(Layer::Type, other_creature, add_artifact, "")], ..CardDef::BLANK };
    /// "Lands are creatures" (Life and Limb's shape).
    static LANDS_ARE_CREATURES: CardDef =
        CardDef { name: "Lands Are Creatures", statics: &[static_ability(Layer::Type, other_land, add_creature, "")], ..CardDef::BLANK };
    static NONARTIFACTS_ARE_ENCHANTMENTS: CardDef = CardDef {
        name: "Nonartifacts Are Enchantments",
        statics: &[static_ability(Layer::Type, other_nonartifact, add_enchantment, "")],
        ..CardDef::BLANK
    };
    static NONENCHANTMENTS_ARE_ARTIFACTS: CardDef = CardDef {
        name: "Nonenchantments Are Artifacts",
        statics: &[static_ability(Layer::Type, other_nonenchantment, add_artifact, "")],
        ..CardDef::BLANK
    };
    static THING: CardDef = CardDef { name: "Thing", ..CardDef::BLANK };
    static CREATURE_THING: CardDef = CardDef { name: "Creature Thing", types: TypeSet::of(&[CardType::Creature]), ..CardDef::BLANK };
    static LAND_THING: CardDef = CardDef { name: "Land Thing", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

    /// The types of the first `things` named, put onto the battlefield after the static abilities' sources in `sources` (in
    /// that timestamp order), once each resolved effect of `effects` (later than all of them) applies to the first.
    fn types_after(sources: &[&str], things: &[&str], effects: &[EffectKind]) -> TypeSet {
        let cards = CardTable::new([
            &CREATURES_ARE_ARTIFACTS,
            &LANDS_ARE_CREATURES,
            &NONARTIFACTS_ARE_ENCHANTMENTS,
            &NONENCHANTMENTS_ARE_ARTIFACTS,
            &THING,
            &CREATURE_THING,
            &LAND_THING,
        ]);
        let names: Vec<&str> = things.iter().chain(sources).copied().collect();
        let (mut state, ids) = battlefield(&cards, &names);
        // The sources after the things: renumber the timestamps so that the sources are the earlier.
        for (k, &id) in ids.iter().enumerate() {
            let timestamp = if k < things.len() { (sources.len() + k + 1) as u32 } else { (k - things.len() + 1) as u32 };
            state.update_obj(id, |o| o.timestamp = timestamp);
        }
        for (k, &kind) in effects.iter().enumerate() {
            state.effect_push(ContinuousEffect { affected: ids[0], timestamp: 100 + k as u32, ..effect(0, kind) });
        }
        chars(&cards, &state, &[], ids[0]).types
    }

    fn types(of: &[CardType]) -> TypeSet {
        TypeSet::of(of)
    }

    /// CR 613.8a: "creatures are artifacts" depends on a later effect that makes the object a creature, and waits for it.
    #[test]
    fn a_static_ability_waits_for_the_later_effect_that_changes_what_it_applies_to() {
        let made = types_after(&["Creatures Are Artifacts"], &["Thing"], &[EffectKind::AddTypes(types(&[CardType::Creature]))]);
        assert_eq!(made, types(&[CardType::Creature, CardType::Artifact]));
    }

    /// CR 613.7, 613.9: an effect that changes nothing about what the other applies to leaves them in timestamp order, and
    /// the later type-setting effect replaces what the earlier one added (Oko's Elk on a creature).
    #[test]
    fn independent_effects_keep_their_timestamp_order() {
        let made = types_after(&["Creatures Are Artifacts"], &["Creature Thing"], &[EffectKind::SetTypes(types(&[CardType::Creature]))]);
        assert_eq!(made, types(&[CardType::Creature]));
    }

    /// CR 613.8b: two effects that each change what the other applies to form a loop, and apply in timestamp order: the
    /// earlier applies, and then the later no longer applies to the object.
    #[test]
    fn a_dependency_loop_applies_in_timestamp_order() {
        let (one, other) = ("Nonartifacts Are Enchantments", "Nonenchantments Are Artifacts");
        assert_eq!(types_after(&[one, other], &["Thing"], &[]), types(&[CardType::Enchantment]));
        assert_eq!(types_after(&[other, one], &["Thing"], &[]), types(&[CardType::Artifact]));
    }

    /// CR 613.8a, 613.8c: whether one effect depends on another is judged on the game as it stands at each step. "Creatures
    /// are artifacts" depends on "lands are creatures" while there is a land for it to make a creature; with none, applying
    /// it changes nothing about what "creatures are artifacts" applies to, so the earlier applies first - before the later
    /// effect that makes the object a land, which "lands are creatures" waits for.
    #[test]
    fn a_chain_of_dependencies_is_judged_on_the_game_at_each_step() {
        let sources = ["Creatures Are Artifacts", "Lands Are Creatures"];
        let land = [EffectKind::AddTypes(types(&[CardType::Land]))];
        assert_eq!(types_after(&sources, &["Thing"], &land), types(&[CardType::Land, CardType::Creature]));
        // A land on the battlefield already: "creatures are artifacts" waits for "lands are creatures", which waits for the
        // effect, and every one applies to the object.
        assert_eq!(types_after(&sources, &["Thing", "Land Thing"], &land), types(&[CardType::Land, CardType::Creature, CardType::Artifact]));
    }

    /// CR 613.8b (`docs/rules-exceptions.md`, RX-3): an effect in a loop that also depends on one outside it waits for that
    /// one; the loop's other member, which depends only on it, goes first though it is the later.
    #[test]
    fn a_loop_member_still_waits_for_what_it_depends_on_outside_the_loop() {
        // "Nonartifacts are enchantments" and "nonenchantments are artifacts" depend on each other; the first also depends on
        // the latest, an effect that makes the object an artifact. So "nonenchantments are artifacts" applies first, and
        // then the first no longer applies.
        let sources = ["Nonartifacts Are Enchantments", "Nonenchantments Are Artifacts"];
        assert_eq!(types_after(&sources, &["Thing"], &[EffectKind::AddTypes(types(&[CardType::Artifact]))]), types(&[CardType::Artifact]));
    }

    // --- Effects in parts (CR 613.6), with static abilities made for the purpose on permanents of a real state.

    fn other_non_aura_enchantment(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, c: &Chars) -> bool {
        id != source && c.is(CardType::Enchantment) && !c.has_subtype(Subtype::Aura)
    }
    fn noncreature_artifact(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
        c.is(CardType::Artifact) && !c.is(CardType::Creature)
    }
    fn creature_too(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.types = c.types.with(CardType::Creature);
    }
    fn base<const P: i32, const T: i32>(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.power = Some(P);
        c.toughness = Some(T);
    }

    /// Opalescence's shape, its base power and toughness fixed at 4/4 (its mana value): layer 4, then 7b.
    static ANIMATOR: CardDef = CardDef {
        name: "Animator",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[
            static_ability(Layer::Type, other_non_aura_enchantment, creature_too, ""),
            static_ability(Layer::PtSet, other_non_aura_enchantment, base::<4, 4>, "").continues(),
        ],
        ..CardDef::BLANK
    };
    /// Humility's shape: layer 6, then 7b.
    static HUMBLER: CardDef = CardDef {
        name: "Humbler",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[loses_all_abilities(creature, ""), static_ability(Layer::PtSet, creature, base::<1, 1>, "").continues()],
        ..CardDef::BLANK
    };
    /// "All noncreature artifacts are 2/2 artifact creatures" (CR 613.6's third example, as a static ability).
    static MARCH: CardDef = CardDef {
        name: "March",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[
            static_ability(Layer::Type, noncreature_artifact, creature_too, ""),
            static_ability(Layer::PtSet, noncreature_artifact, base::<2, 2>, "").continues(),
        ],
        ..CardDef::BLANK
    };
    static RELIC: CardDef = CardDef { name: "Relic", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

    /// Puts each named card onto the battlefield in turn, with timestamps in that order (CR 613.7d).
    fn battlefield(cards: &CardTable, names: &[&str]) -> (GameState, Vec<ObjectId>) {
        let mut state = GameState::new(2, 0);
        let ids = names
            .iter()
            .enumerate()
            .map(|(k, name)| {
                let mut obj = Obj::new(cards.find(name).unwrap(), PlayerId(0), Zone::BATTLEFIELD);
                obj.timestamp = k as u32 + 1;
                let id = state.push_obj(obj);
                state.zone_push(Zone::BATTLEFIELD, id);
                id
            })
            .collect();
        state.see_statics();
        (state, ids)
    }

    fn pt(cards: &CardTable, state: &GameState, id: ObjectId) -> (Option<i32>, Option<i32>) {
        let c = chars(cards, state, &[], id);
        (c.power, c.toughness)
    }

    /// A Vehicle's shape: an artifact that prints a 3/2 box.
    static CART: CardDef = CardDef {
        name: "Cart",
        types: TypeSet::of(&[CardType::Artifact]),
        subtypes: SubtypeSet::of(&[Subtype::Vehicle]),
        power: Some(3),
        toughness: Some(2),
        ..CardDef::BLANK
    };

    /// CR 208.3: a noncreature permanent has no power or toughness, though its card prints them; a noncreature card off the
    /// battlefield has the ones it prints. CR 208.3a: an effect that modifies a noncreature permanent's power and toughness
    /// does nothing until it is a creature, and then applies: +1/+1 on the Cart is nothing, and once it is a creature too, 4/3.
    #[test]
    fn a_noncreature_permanent_has_no_power_or_toughness_until_it_is_a_creature() {
        let cards = CardTable::new([&CART]);
        let (mut state, ids) = battlefield(&cards, &["Cart"]);
        let cart = ids[0];
        assert_eq!(pt(&cards, &state, cart), (None, None));
        let in_hand = state.push_obj(Obj::new(cards.find("Cart").unwrap(), PlayerId(0), Zone::hand(PlayerId(0))));
        state.zone_push(Zone::hand(PlayerId(0)), in_hand);
        assert_eq!(pt(&cards, &state, in_hand), (Some(3), Some(2)));
        let on_cart = |timestamp, kind| ContinuousEffect { source: cart, controller: PlayerId(0), timestamp, affected: cart, kind, duration: Duration::EndOfTurn, words: Words::NONE };
        state.effect_push(on_cart(2, EffectKind::Pump(1, 1)));
        assert_eq!(pt(&cards, &state, cart), (None, None));
        state.effect_push(on_cart(3, EffectKind::AddTypes(TypeSet::of(&[CardType::Creature]))));
        assert_eq!(pt(&cards, &state, cart), (Some(4), Some(3)));
    }

    /// CR 613.6, its third example: the part of an effect in layer 7b applies to the permanents its layer-4 part applied to,
    /// "even though those permanents aren't noncreature artifacts by then".
    #[test]
    fn a_later_part_applies_to_the_objects_its_first_part_applied_to() {
        let cards = CardTable::new([&MARCH, &RELIC]);
        let (state, ids) = battlefield(&cards, &["March", "Relic"]);
        let relic = chars(&cards, &state, &[], ids[1]);
        assert!(relic.is(CardType::Creature) && relic.is(CardType::Artifact));
        assert_eq!((relic.power, relic.toughness), (Some(2), Some(2)));
    }

    static LINGERING: CardDef = CardDef {
        name: "Lingering Animator",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[
            static_ability(Layer::Type, noncreature_artifact, creature_too, "").lingers_until_end_of_turn(),
            loses_all_abilities(noncreature_artifact, "").continues(),
            static_ability(Layer::PtSet, noncreature_artifact, base::<2, 2>, "").continues(),
        ],
        ..CardDef::BLANK
    };

    // CR 611.3a: Song's explicitly extended effect keeps its dynamic subject set, including
    // objects arriving after departure and when no artifact existed as it departed.
    #[test]
    fn retained_statics_reach_later_objects_and_undo_with_the_departure() {
        let cards = CardTable::new([&LINGERING, &RELIC]);
        let (mut state, ids) = battlefield(&cards, &["Lingering Animator"]);
        let source = ids[0];
        let retained = departing_statics(&cards, &state, &[], &[source]);
        assert_eq!(retained.len(), 3);
        assert!(retained.iter().all(|e| e.timestamp == 1 && e.kind.outlives_affected()));
        let mark = state.mark();
        state.zone_remove(Zone::BATTLEFIELD, source);
        state.update_obj(source, |o| o.zone = Zone::GONE);
        for effect in retained { state.effect_push(effect); }
        let id = state.push_obj(Obj::new(cards.find("Relic").unwrap(), PlayerId(0), Zone::BATTLEFIELD));
        state.zone_push(Zone::BATTLEFIELD, id);
        assert_eq!(pt(&cards, &state, id), (Some(2), Some(2)));
        assert!(lost_all_abilities(&cards, &state, &[], id));
        state.effects_retain(|e| e.duration != Duration::EndOfTurn);
        assert_eq!(pt(&cards, &state, id), (None, None));
        state.revert(mark);
        assert_eq!(state.battlefield(), [source]);
        assert!(state.effects.is_empty());
        assert_eq!(departing_statics(&cards, &state, &[], &[source]).len(), 3);
    }

    // CR 613.6: losing the ability in layer 6 does not undo the effect that started in layer 4.
    #[test]
    fn retained_statics_begin_before_ability_loss_and_preserve_the_old_timestamp() {
        let cards = CardTable::new([&LINGERING, &RELIC]);
        let (mut state, ids) = battlefield(&cards, &["Lingering Animator", "Relic"]);
        let (source, relic) = (ids[0], ids[1]);
        state.effect_push(ContinuousEffect { source, affected: source, ..effect(10, EffectKind::LoseAllAbilities) });
        let retained = departing_statics(&cards, &state, &[], &[source]);
        assert_eq!(retained.len(), 3);
        state.zone_remove(Zone::BATTLEFIELD, source);
        state.update_obj(source, |o| o.zone = Zone::GONE);
        for effect in retained { state.effect_push(effect); }
        state.effect_push(ContinuousEffect { source, affected: relic, ..effect(5, EffectKind::SetPt(3, 4)) });
        assert_eq!(pt(&cards, &state, relic), (Some(3), Some(4)));
    }

    // CR 305.7, 613.8: text removed before the first part can start produces no surviving effect.
    #[test]
    fn retained_statics_do_not_resurrect_text_removed_in_the_first_layer() {
        let cards = CardTable::new([&LINGERING, &RELIC]);
        let (mut state, ids) = battlefield(&cards, &["Lingering Animator", "Relic"]);
        let source = ids[0];
        state.effect_push(ContinuousEffect { source, affected: source, ..effect(0, EffectKind::AddTypes(types(&[CardType::Land]))) });
        state.effect_push(ContinuousEffect { source, affected: source, ..effect(0, EffectKind::SetLandType(Subtype::Swamp)) });
        assert!(chars(&cards, &state, &[], source).text_lost);
        assert!(departing_statics(&cards, &state, &[], &[source]).is_empty());
    }

    // CR 707.2, 613.7: a copied static ability keeps the actual definition and the copy's timestamp.
    #[test]
    fn retained_statics_capture_copied_definitions_and_distinct_sources() {
        let cards = CardTable::new([&LINGERING, &RELIC]);
        let (mut state, ids) = battlefield(&cards, &["Lingering Animator", "Relic"]);
        let copied = ids[1];
        state.update_obj(copied, |o| o.copy = Some(Copiable::of(cards.find("Lingering Animator").unwrap())));
        let retained = departing_statics(&cards, &state, &[], &ids);
        assert_eq!(retained.len(), 6);
        assert_eq!(retained.iter().filter(|e| e.source == copied && e.timestamp == 2).count(), 3);
        assert!(retained.iter().all(|e| matches!(e.kind, EffectKind::RetainedStatic(binding)
            if binding.definition.card == cards.find("Lingering Animator").unwrap())));
    }

    // Phasing is not leaving the battlefield (CR 702.26d). No new lifetime starts for it.
    #[test]
    fn retained_statics_do_not_capture_a_phased_out_source() {
        let cards = CardTable::new([&LINGERING, &RELIC]);
        let (mut state, ids) = battlefield(&cards, &["Lingering Animator"]);
        state.zone_remove(Zone::BATTLEFIELD, ids[0]);
        state.update_obj(ids[0], |o| o.zone = Zone::PHASED_OUT);
        state.zone_push(Zone::PHASED_OUT, ids[0]);
        assert!(departing_statics(&cards, &state, &[], &ids).is_empty());
    }

    /// CR 613.6, 613.1f, 613.7 (the rulings of Opalescence and Humility): an Opalescence that loses its abilities to
    /// Humility in layer 6 has already begun to apply in layer 4, so its layer-7b part goes on applying, to what its
    /// layer-4 part applied to; Humility's own 7b part goes on applying though Humility took its own abilities. Timestamp
    /// order decides in 7b: with Opalescence, Humility, Opalescence, the second Opalescence is 1/1 and the other two 4/4;
    /// Humility first, everything is 4/4; Humility last, everything is 1/1.
    #[test]
    fn an_effect_that_began_before_its_source_lost_its_abilities_goes_on_applying() {
        let cards = CardTable::new([&ANIMATOR, &HUMBLER]);
        let sizes = |names: &[&str]| {
            let (state, ids) = battlefield(&cards, names);
            ids.iter().map(|&id| pt(&cards, &state, id).0).collect::<Vec<_>>()
        };
        assert_eq!(sizes(&["Animator", "Humbler", "Animator"]), [Some(4), Some(4), Some(1)]);
        assert_eq!(sizes(&["Humbler", "Animator", "Animator"]), [Some(4), Some(4), Some(4)]);
        assert_eq!(sizes(&["Animator", "Animator", "Humbler"]), [Some(1), Some(1), Some(1)]);
        // One Opalescence: it animates Humility alone, which is 1/1 if Humility is the later, 4/4 if the earlier.
        assert_eq!(sizes(&["Animator", "Humbler"]), [None, Some(1)]);
        assert_eq!(sizes(&["Humbler", "Animator"]), [Some(4), None]);
    }

    fn forest_or_saproling(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
        c.has_subtype(Subtype::Forest) || c.has_subtype(Subtype::Saproling)
    }
    fn saproling_forest(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.types = c.types.with(CardType::Creature).with(CardType::Land);
        c.subtypes = c.subtypes.with(Subtype::Saproling).with(Subtype::Forest);
    }
    fn no_forest(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.subtypes = c.subtypes.without(Subtype::Forest);
    }

    /// Life and Limb's shape: "Forests and Saprolings are Saproling creatures and Forest lands".
    static LIMB: CardDef = CardDef {
        name: "Limb",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[static_ability(Layer::Type, forest_or_saproling, saproling_forest, "")],
        ..CardDef::BLANK
    };
    /// "Lands are no Forests", what Blood Moon does to a nonbasic Forest's Forest type.
    static UNFOREST: CardDef = CardDef {
        name: "Unforest",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[static_ability(Layer::Type, land, no_forest, "")],
        ..CardDef::BLANK
    };
    static WOODS: CardDef =
        CardDef { name: "Woods", types: TypeSet::of(&[CardType::Land]), subtypes: SubtypeSet::of(&[Subtype::Forest]), ..CardDef::BLANK };

    fn draw_nothing(_: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> {
        Ok(())
    }

    /// Blood Sun's shape: "all lands lose all abilities except mana abilities".
    static SUN: CardDef = CardDef {
        name: "Sun",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[loses_all_abilities_except_mana_abilities(land, "")],
        ..CardDef::BLANK
    };
    /// A Swamp with a mana ability, an ability that costs mana and adds none, and a keyword.
    static VAULT: CardDef = CardDef {
        name: "Vault",
        types: TypeSet::of(&[CardType::Land]),
        subtypes: SubtypeSet::of(&[Subtype::Swamp]),
        keywords: Keywords::of(&[Keyword::Indestructible]),
        abilities: &[mana_ability(TAP, add(Mana::C), ""), ability(cost("{1}"), draw_nothing, "")],
        ..CardDef::BLANK
    };

    /// CR 613.1f, 605.1a, 305.6: a land that loses all abilities except mana abilities keeps its printed mana ability and
    /// its basic land type's, and loses the ability that costs mana and its keyword; the rules read off its card are gone
    /// (`lost_all_abilities`). A land card elsewhere is not affected.
    #[test]
    fn a_land_losing_all_but_its_mana_abilities_keeps_them_alone() {
        let cards = CardTable::new([&SUN, &VAULT]);
        let (state, ids) = battlefield(&cards, &["Sun", "Vault"]);
        let vault = chars(&cards, &state, &[], ids[1]);
        let kept: Vec<AbilityRef> = vault.abilities().collect();
        let card = cards.find("Vault").unwrap();
        assert_eq!(kept, [AbilityRef { card, index: 0 }, AbilityRef { card: cards.intrinsic, index: Mana::B as u8 }]);
        assert!(!vault.has(Keyword::Indestructible));
        assert!(lost_all_abilities(&cards, &state, &[], ids[1]));
    }

    /// CR 613.8a(b): an earlier effect depends on a later one that would change what it applies to, judged on the object as
    /// the earlier one found it - its own application must not hide the change. Limb, the older, would make Woods a Saproling,
    /// which would keep Limb applying once Unforest takes the Forest type; but applying Unforest changes what Limb applies to,
    /// so Unforest applies first and Limb then does not apply: Woods is a land and no creature, whichever is older.
    #[test]
    fn an_effect_whose_own_application_hides_the_dependency_still_waits() {
        let cards = CardTable::new([&LIMB, &UNFOREST, &WOODS]);
        for names in [["Limb", "Unforest", "Woods"], ["Unforest", "Limb", "Woods"]] {
            let (state, ids) = battlefield(&cards, &names);
            let woods = chars(&cards, &state, &[], ids[2]);
            assert!(!woods.is(CardType::Creature) && !woods.has_subtype(Subtype::Saproling), "{names:?}");
        }
    }

    // --- One effect of several parts in a layer (CR 613.6, 613.8b): `Parts`, `apply_parts`, `parts_apply_differently`.

    fn add_merfolk(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.subtypes = c.subtypes.with(Subtype::Merfolk);
    }

    /// Arcane Adaptation's shape, naming Merfolk: "creatures are Merfolk in addition to their other types".
    static ADAPTER: CardDef = CardDef {
        name: "Adapter",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[static_ability(Layer::Type, creature, add_merfolk, "")],
        ..CardDef::BLANK
    };

    /// `object`'s characteristics once one resolved effect of `parts` (one timestamp, one source, made in that order) applies
    /// to it, on a battlefield of `names` (in that timestamp order) at a timestamp after theirs, with `later` resolved effects
    /// made after it, each an effect of its own.
    fn after_one_effect(cards: &CardTable, names: &[&str], object: usize, parts: &[EffectKind], later: &[EffectKind]) -> Chars {
        let (mut state, ids) = battlefield(cards, names);
        let one = |timestamp, kind| ContinuousEffect { affected: ids[object], timestamp, ..effect(0, kind) };
        for &kind in parts {
            state.effect_push(one(100, kind));
        }
        for (k, &kind) in later.iter().enumerate() {
            state.effect_push(one(200 + k as u32, kind));
        }
        chars(cards, &state, &[], ids[object])
    }

    /// Every order of `kinds`.
    fn orders(kinds: &[EffectKind]) -> Vec<Vec<EffectKind>> {
        if kinds.len() <= 1 {
            return vec![kinds.to_vec()];
        }
        let mut all = Vec::new();
        for (k, &first) in kinds.iter().enumerate() {
            let rest: Vec<EffectKind> = kinds.iter().enumerate().filter(|&(j, _)| j != k).map(|(_, &kind)| kind).collect();
            for mut tail in orders(&rest) {
                tail.insert(0, first);
                all.push(tail);
            }
        }
        all
    }

    /// CR 613.6, 613.8a-b: Oko, Thief of Crowns' "becomes a green Elk creature" on a noncreature artifact is one effect,
    /// which an earlier "creatures are Merfolk" depends on and waits for, whole: the Relic is a creature and an Elk Merfolk,
    /// no longer an artifact. Its parts are simultaneous, so the order its code made them in changes nothing - neither in
    /// the parts that set the card type, take the creature types and add Elk, nor in the parts that set the card type and
    /// set the creature type (Elk only on a creature: judged on the type the effect itself makes).
    #[test]
    fn the_parts_of_one_effect_apply_alike_in_every_order_they_were_made() {
        let cards = CardTable::new([&ADAPTER, &RELIC]);
        let elk = Subtype::Elk;
        let made = [
            vec![EffectKind::SetTypes(types(&[CardType::Creature])), EffectKind::LoseAllCreatureTypes, EffectKind::AddSubtype(elk)],
            vec![EffectKind::SetCreatureType(elk), EffectKind::SetTypes(types(&[CardType::Creature]))],
        ];
        for kinds in made {
            for order in orders(&kinds) {
                let relic = after_one_effect(&cards, &["Adapter", "Relic"], 1, &order, &[]);
                assert_eq!(relic.types, types(&[CardType::Creature]), "{order:?}");
                assert_eq!(relic.subtypes, SubtypeSet::of(&[Subtype::Elk, Subtype::Merfolk]), "{order:?}");
            }
        }
    }

    /// CR 613.8a-b: one effect whose part "its creature type becomes Elk" does something only to a creature depends on a
    /// later effect that makes the object one, though another part, made first, does not: it waits for it, and the Relic is a
    /// legendary Elk.
    #[test]
    fn one_effect_waits_for_a_later_effect_that_changes_what_one_of_its_parts_applies_to() {
        let cards = CardTable::new([&RELIC]);
        let legendary = Supertypes { basic: false, legendary: true, snow: false, world: false };
        for parts in orders(&[EffectKind::AddSupertypes(legendary), EffectKind::SetCreatureType(Subtype::Elk)]) {
            let relic = after_one_effect(&cards, &["Relic"], 0, &parts, &[EffectKind::AddTypes(types(&[CardType::Creature]))]);
            assert!(relic.supertypes.legendary, "{parts:?}");
            assert_eq!(relic.subtypes, SubtypeSet::of(&[Subtype::Elk]), "{parts:?}");
        }
    }

    /// CR 613.8b: one effect of several parts in a dependency loop applies in timestamp order with the other member. On a
    /// Forest land, "it loses its land types and its creature type becomes Elk" and Limb ("Forests and Saprolings are
    /// Saproling creatures and Forest lands") depend on each other: Limb makes it a creature, which the Elk part applies to,
    /// and the effect takes the Forest type Limb applies to. Limb, the earlier, applies first, and the land is an Elk
    /// creature; made before Limb, the effect applies first, and Limb then does not apply to a land that is no Forest.
    #[test]
    fn one_effect_in_a_dependency_loop_applies_in_timestamp_order() {
        let cards = CardTable::new([&LIMB, &WOODS]);
        let parts = [EffectKind::LoseSubtypesOf(CardType::Land), EffectKind::SetCreatureType(Subtype::Elk)];
        let woods = after_one_effect(&cards, &["Limb", "Woods"], 1, &parts, &[]);
        assert_eq!(woods.types, types(&[CardType::Creature, CardType::Land]));
        assert_eq!(woods.subtypes, SubtypeSet::of(&[Subtype::Elk]));
        // The effect earlier than Limb: its timestamp before Limb's.
        let (mut state, ids) = battlefield(&cards, &["Woods", "Limb"]);
        state.update_obj(ids[1], |o| o.timestamp = 300);
        for kind in parts {
            state.effect_push(ContinuousEffect { affected: ids[0], timestamp: 100, ..effect(0, kind) });
        }
        let woods = chars(&cards, &state, &[], ids[0]);
        assert_eq!(woods.types, types(&[CardType::Land]));
        assert_eq!(woods.subtypes, SubtypeSet::NONE);
    }

    // --- An object's subtypes follow its card types (CR 205.3d, 205.1a: `subtypes_follow_types`).

    fn any_other(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, _: &Chars) -> bool {
        id != source
    }
    fn add_wizard(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.subtypes = c.subtypes.with(Subtype::Wizard);
    }
    fn not_a_creature(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.types = TypeSet(c.types.0 & !TypeSet::of(&[CardType::Creature]).0);
    }
    /// "Other permanents are Wizards in addition to their other types", what it reaches judged on no card type.
    static WIZARDS: CardDef = CardDef {
        name: "Wizards",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[static_ability(Layer::Type, any_other, add_wizard, "")],
        ..CardDef::BLANK
    };
    /// "Other permanents aren't creatures": it takes the card type alone, and leaves the subtypes to the rules.
    static UNMAKER: CardDef = CardDef {
        name: "Unmaker",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[static_ability(Layer::Type, any_other, not_a_creature, "")],
        ..CardDef::BLANK
    };
    static ELF: CardDef =
        CardDef { name: "Elf", types: TypeSet::of(&[CardType::Creature]), subtypes: SubtypeSet::of(&[Subtype::Elf]), ..CardDef::BLANK };
    static KINDRED_ELF: CardDef = CardDef {
        name: "Kindred Elf",
        types: TypeSet::of(&[CardType::Kindred, CardType::Creature]),
        subtypes: SubtypeSet::of(&[Subtype::Elf]),
        ..CardDef::BLANK
    };

    /// `object`'s characteristics on a battlefield of `names` (in that timestamp order), once each resolved effect of
    /// `effects`, an effect of its own and later than them all, applies to it in turn.
    fn after_effects(cards: &CardTable, names: &[&str], object: usize, effects: &[EffectKind]) -> Chars {
        let (mut state, ids) = battlefield(cards, names);
        for (k, &kind) in effects.iter().enumerate() {
            state.effect_push(ContinuousEffect { affected: ids[object], timestamp: 100 + k as u32, ..effect(0, kind) });
        }
        chars(cards, &state, &[], ids[object])
    }

    /// CR 205.3d, 613.8a: "becomes a Spider Hero in addition to its other types" gives a noncreature artifact nothing; it
    /// waits for a later effect that makes it a creature (a Vehicle crewed again) and gives it then; a later effect that
    /// sets its card types to artifact takes them (CR 205.1a). An artifact type is gained by an artifact.
    #[test]
    fn a_subtype_is_gained_only_by_an_object_of_a_card_type_it_belongs_to() {
        let cards = CardTable::new([&RELIC]);
        let creature = EffectKind::AddTypes(types(&[CardType::Creature]));
        let (spider, hero) = (EffectKind::AddSubtype(Subtype::Spider), EffectKind::AddSubtype(Subtype::Hero));
        assert_eq!(after_effects(&cards, &["Relic"], 0, &[spider, hero]).subtypes, SubtypeSet::NONE);
        let crewed = after_effects(&cards, &["Relic"], 0, &[spider, hero, creature]);
        assert_eq!(crewed.subtypes, SubtypeSet::of(&[Subtype::Spider, Subtype::Hero]));
        let set = after_effects(&cards, &["Relic"], 0, &[creature, spider, EffectKind::SetTypes(types(&[CardType::Artifact]))]);
        assert_eq!((set.types, set.subtypes), (types(&[CardType::Artifact]), SubtypeSet::NONE));
        let equipment = after_effects(&cards, &["Relic"], 0, &[EffectKind::AddSubtype(Subtype::Equipment)]);
        assert_eq!(equipment.subtypes, SubtypeSet::of(&[Subtype::Equipment]));
    }

    /// CR 205.1a: a creature that stops being one loses its creature types, unless a card type it still has shares them
    /// (a Kindred keeps them). A later effect that makes it a creature again gives back no creature type the earlier one
    /// took (Rex Nebula's ruling: "becoming crewed will not cause it to regain those subtypes").
    #[test]
    fn a_card_type_lost_takes_its_subtypes_unless_another_type_has_them() {
        let cards = CardTable::new([&UNMAKER, &ELF, &KINDRED_ELF]);
        let elf = after_effects(&cards, &["Elf", "Unmaker"], 0, &[]);
        assert_eq!((elf.types, elf.subtypes), (TypeSet::NONE, SubtypeSet::NONE));
        let kindred = after_effects(&cards, &["Kindred Elf", "Unmaker"], 0, &[]);
        assert_eq!((kindred.types, kindred.subtypes), (types(&[CardType::Kindred]), SubtypeSet::of(&[Subtype::Elf])));
        let again = after_effects(&cards, &["Elf", "Unmaker"], 0, &[EffectKind::AddTypes(types(&[CardType::Creature]))]);
        assert_eq!((again.types, again.subtypes), (types(&[CardType::Creature]), SubtypeSet::NONE));
    }

    /// "This artifact is a Wizard": a characteristic-defining ability that gives a subtype of no card type it has.
    static WIZARD_RELIC: CardDef = CardDef {
        name: "Wizard Relic",
        types: TypeSet::of(&[CardType::Artifact]),
        statics: &[characteristic_defining(Layer::Type, add_wizard, "")],
        ..CardDef::BLANK
    };

    /// CR 205.3d, 613.8a: a static ability that makes other permanents Wizards, whatever their card types, gives a
    /// noncreature artifact nothing, and depends on a later effect that makes it a creature - applying that effect changes
    /// what the ability does to it - so it waits for it, and the artifact creature is a Wizard. A characteristic-defining
    /// ability (CR 604.3, 613.3) gives a noncreature artifact no Wizard either.
    #[test]
    fn a_static_ability_that_adds_a_subtype_waits_for_the_effect_that_gives_its_card_type() {
        let cards = CardTable::new([&WIZARDS, &RELIC, &WIZARD_RELIC]);
        assert_eq!(after_effects(&cards, &["Relic", "Wizards"], 0, &[]).subtypes, SubtypeSet::NONE);
        let crewed = after_effects(&cards, &["Relic", "Wizards"], 0, &[EffectKind::AddTypes(types(&[CardType::Creature]))]);
        assert_eq!(crewed.subtypes, SubtypeSet::of(&[Subtype::Wizard]));
        assert_eq!(after_effects(&cards, &["Wizard Relic"], 0, &[]).subtypes, SubtypeSet::NONE);
    }

    /// CR 613.7, 613.8a, 205.1a: an effect that takes a card type does not depend on a later effect that gives the object
    /// that type and a subtype of it - it takes the type whatever came before it, and that there is then more to take is it
    /// overwriting the later effect, not depending on it - so they apply in timestamp order, and the later one stands. "Other
    /// permanents aren't creatures", then "becomes a Robot creature in addition to its other types" (Donatello's), make an
    /// artifact a Robot artifact creature; "becomes a Treasure artifact and loses all other card types" (Kitesail
    /// Larcenist's) on an Elf, then the Robot creature, an artifact creature, Robot Treasure, with no Elf (CR 205.1a: the
    /// later effect that gives the creature type back gives back no creature type the earlier took).
    #[test]
    fn an_effect_that_takes_a_card_type_and_a_later_one_that_gives_it_with_a_subtype_apply_in_timestamp_order() {
        let cards = CardTable::new([&UNMAKER, &RELIC, &ELF]);
        let robot = [EffectKind::AddTypes(types(&[CardType::Creature])), EffectKind::AddSubtype(Subtype::Robot)];
        let relic = after_one_effect(&cards, &["Relic", "Unmaker"], 0, &robot, &[]);
        assert_eq!((relic.types, relic.subtypes), (types(&[CardType::Artifact, CardType::Creature]), SubtypeSet::of(&[Subtype::Robot])));
        let (mut state, ids) = battlefield(&cards, &["Elf"]);
        let treasure =
            [EffectKind::SetTypes(types(&[CardType::Artifact])), EffectKind::LoseSubtypesOf(CardType::Artifact), EffectKind::AddSubtype(Subtype::Treasure)];
        for (timestamp, parts) in [(100, &treasure[..]), (200, &robot[..])] {
            for &kind in parts {
                state.effect_push(ContinuousEffect { affected: ids[0], timestamp, ..effect(0, kind) });
            }
        }
        let elf = chars(&cards, &state, &[], ids[0]);
        assert_eq!(elf.types, types(&[CardType::Artifact, CardType::Creature]));
        assert_eq!(elf.subtypes, SubtypeSet::of(&[Subtype::Robot, Subtype::Treasure]));
    }

    // --- The contract of `apply` (what it does is judged on the object as it stands), and its check.

    fn creature_chars(power: i32, flying: bool) -> Chars {
        let cards = CardTable::new([&SPROUT]);
        let mut c = *printed(&cards, cards.find("Sprout").unwrap(), false);
        c.power = Some(power);
        c.toughness = Some(power);
        if flying {
            c.keywords = c.keywords.with(Keyword::Flying);
        }
        c
    }

    /// The check of `apply`'s contract (`takes_from_its_object`): "has flying" on a creature with flying and on one without
    /// (CR 613.9's pair) and "+1/+1" on two powers keep it; "+X/+0 where X is its power" read from the object it was given
    /// breaks it.
    #[test]
    fn an_effect_that_takes_a_value_from_its_object_is_found() {
        let flying = |mut c: Chars| {
            c.keywords = c.keywords.with(Keyword::Flying);
            c
        };
        let (x, y) = (creature_chars(2, true), creature_chars(2, false));
        assert_eq!(takes_from_its_object(&x, &flying(x), &y, &flying(y), true), None, "has flying");
        let pump = |mut c: Chars| {
            c.power = c.power.map(|p| p + 1);
            c
        };
        let (x, y) = (creature_chars(2, false), creature_chars(5, false));
        assert_eq!(takes_from_its_object(&x, &pump(x), &y, &pump(y), true), None, "+1/+1");
        let its_power = |mut c: Chars| {
            c.power = c.power.map(|p| p + p);
            c
        };
        assert_eq!(takes_from_its_object(&x, &its_power(x), &y, &its_power(y), true), Some("power"), "+X/+0, X its power");
        // On a 0-power object it does nothing, which does not excuse the value it takes from its object.
        let (x, y) = (creature_chars(0, false), creature_chars(2, false));
        assert_eq!(takes_from_its_object(&x, &its_power(x), &y, &its_power(y), true), Some("power"), "+X/+0 on a 0-power object");
    }

    // --- A face-down card judged as the card it is (CR 406.3a-b): what is worked out then is kept apart.

    fn any(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, _: &Chars) -> bool {
        true
    }
    fn blue(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.colors = ColorSet::of(Color::Blue);
    }

    /// Painter's Servant's shape: "All cards that aren't on the battlefield, spells, and permanents are blue", everywhere.
    static PAINTER: CardDef = CardDef {
        name: "Painter",
        types: TypeSet::of(&[CardType::Artifact]),
        statics: &[static_ability(Layer::Color, any, blue, "").everywhere()],
        ..CardDef::BLANK
    };
    static SPROUT: CardDef =
        CardDef { name: "Sprout", types: TypeSet::of(&[CardType::Creature]), colors: Some(ColorSet::of(Color::Green)), ..CardDef::BLANK };

    static STOMPING: CardDef =
        CardDef { name: "Stomping", types: TypeSet::of(&[CardType::Instant]), colors: Some(ColorSet::of(Color::Red)), ..CardDef::BLANK };
    static STOMPER: CardDef = CardDef {
        name: "Stomper",
        types: TypeSet::of(&[CardType::Creature]),
        colors: Some(ColorSet::of(Color::Red)),
        adventure: Some(&STOMPING),
        ..CardDef::BLANK
    };

    /// CR 716.3, 601.2a: a card judged as the Adventure it would be cast as is that instant alone, with what applies to it
    /// where it is through the layers - the Painter makes it blue - and the card itself is unchanged after.
    #[test]
    fn a_card_judged_as_its_adventure_has_the_face_and_what_applies_to_it() {
        let cards = CardTable::new([&PAINTER, &STOMPER, &STOMPING]);
        let (mut state, _) = battlefield(&cards, &["Painter"]);
        let card = state.push_obj(Obj::new(cards.find("Stomper").unwrap(), PlayerId(0), Zone::hand(PlayerId(0))));
        state.zone_push(Zone::hand(PlayerId(0)), card);
        let face = chars_as_face(&cards, &state, &[], card, cards.id_of(&STOMPING));
        assert!(face.is(CardType::Instant) && !face.is(CardType::Creature) && face.spell);
        assert_eq!(face.colors, ColorSet::of(Color::Blue));
        let whole = chars(&cards, &state, &[], card);
        assert!(whole.is(CardType::Creature) && !whole.spell);
    }

    /// CR 406.3a: a card exiled face down has no characteristics; judged as the card it is (`judged_face_up`), it is the
    /// card with what applies to it (blue, under the Painter). Asked again once the judgment is over, it has none: what was
    /// worked out while it was judged is not what the position's pass keeps.
    #[test]
    fn a_face_down_card_judged_as_the_card_it_is_poisons_nothing() {
        let cards = CardTable::new([&PAINTER, &SPROUT]);
        let (mut state, ids) = battlefield(&cards, &["Painter"]);
        let mut obj = Obj::new(cards.find("Sprout").unwrap(), PlayerId(0), Zone::exile(PlayerId(0)));
        obj.face_down = true;
        obj.timestamp = 9;
        let card = state.push_obj(obj);
        state.zone_push(Zone::exile(PlayerId(0)), card);
        let _ = ids;
        assert_eq!(chars(&cards, &state, &[], card).colors, ColorSet::NONE, "no characteristics");
        {
            let _judged = judged_face_up(&state, card);
            let judged = chars(&cards, &state, &[], card);
            assert_eq!(judged.colors, ColorSet::of(Color::Blue), "the card, made blue");
            assert!(judged.is(CardType::Creature));
        }
        assert_eq!(chars(&cards, &state, &[], card).colors, ColorSet::NONE, "no characteristics again");
        assert!(!chars(&cards, &state, &[], card).is(CardType::Creature));
    }

    // --- Control-changing static abilities (CR 613.1b, layer 2).

    fn attached(view: &dyn LayerQuery, source: ObjectId, id: ObjectId, _: &Chars) -> bool {
        view.state().obj(source).attached_to == Some(id)
    }

    /// "You control enchanted creature" (Mind Control's shape).
    static CONTROLLER: CardDef = CardDef {
        name: "Controller",
        types: TypeSet::of(&[CardType::Enchantment]),
        statics: &[control_changing(attached, "You control enchanted creature.")],
        ..CardDef::BLANK
    };
    static BEAR: CardDef = CardDef { name: "Bear", types: TypeSet::of(&[CardType::Creature]), ..CardDef::BLANK };

    /// CR 613.1b, 613.7e: each control-changing ability that applies to the permanent gives its source's controller control,
    /// at its source's timestamp; one attached elsewhere gives nothing, and none applies to its own source.
    #[test]
    fn a_control_changing_static_ability_gives_its_controller_what_it_affects() {
        let cards = CardTable::new([&CONTROLLER, &BEAR]);
        let (mut state, ids) = battlefield(&cards, &["Bear", "Bear", "Controller", "Controller"]);
        state.update_obj(ids[2], |o| {
            o.attached_to = Some(ids[0]);
            o.controller = PlayerId(1);
        });
        state.update_obj(ids[3], |o| o.attached_to = Some(ids[0]));
        state.see_statics();
        let order = control_order(&cards, &state, &[]);
        let of = |id| order.iter().find(|&&(o, _, _)| o == id).map(|&(_, p, by)| (p, by));
        // Both apply to the first Bear; the later, of the second Controller, decides.
        assert_eq!(of(ids[0]), Some((PlayerId(0), true)));
        assert_eq!(of(ids[1]), Some((PlayerId(0), false)));
        assert_eq!(of(ids[2]), Some((PlayerId(1), false)));
    }

    /// CR 613.1: layer 2 applies before layer 6 could take the ability away, so a source that has lost all its abilities to
    /// an effect still gives control.
    #[test]
    fn a_control_changing_ability_applies_though_its_source_lost_its_abilities() {
        let cards = CardTable::new([&CONTROLLER, &BEAR]);
        let (mut state, ids) = battlefield(&cards, &["Bear", "Controller"]);
        state.update_obj(ids[1], |o| {
            o.attached_to = Some(ids[0]);
            o.controller = PlayerId(1);
        });
        state.effect_push(ContinuousEffect { affected: ids[1], ..effect(9, EffectKind::LoseAllAbilities) });
        state.see_statics();
        let order = control_order(&cards, &state, &[]);
        assert!(order.contains(&(ids[0], PlayerId(1), true)));
    }

    /// CR 612.2: the land type of a printed landwalk and the color of a printed protection are words of the text, which a
    /// text-changing effect changes in layer 3: "swampwalk" becomes "islandwalk", "protection from black" "protection from red".
    #[test]
    fn a_text_change_changes_a_printed_landwalk_and_protection() {
        let cards = CardTable::new([&HOLDER]);
        let mut chars = *printed(&cards, cards.find("Holder").unwrap(), false);
        chars.keywords = Keywords::of(&[Keyword::Swampwalk, Keyword::Flying]);
        chars.protection = ColorSet::of(Color::Black);
        change_text(&Words::NONE.changed(Word::Subtype(Subtype::Swamp), Word::Subtype(Subtype::Island)), &mut chars);
        assert_eq!(chars.keywords, Keywords::of(&[Keyword::Islandwalk, Keyword::Flying]));
        change_text(&Words::NONE.changed(Word::Color(Color::Black), Word::Color(Color::Red)), &mut chars);
        assert_eq!(chars.protection, ColorSet::of(Color::Red));
        // A creature type is no land type: no landwalk names it.
        change_text(&Words::NONE.changed(Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Goblin)), &mut chars);
        assert_eq!(chars.keywords, Keywords::of(&[Keyword::Islandwalk, Keyword::Flying]));
    }

    // --- Copy exceptions that state types (CR 707.9b, 707.9d, 205.1a).

    /// A legendary green artifact creature - Equipment Shapeshifter with changeling and flying, 2/3: everything "except it's a
    /// 5/5 black Demon" replaces, and what it keeps.
    static IDOL: CardDef = CardDef {
        name: "Idol",
        colors: Some(ColorSet::of(Color::Green)),
        types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
        supertypes: Supertypes { basic: false, legendary: true, snow: false, world: false },
        subtypes: SubtypeSet::of(&[Subtype::Equipment, Subtype::Shapeshifter]),
        keywords: Keywords::of(&[Keyword::Changeling, Keyword::Flying]),
        power: Some(2),
        toughness: Some(3),
        ..CardDef::BLANK
    };
    /// An instant with a spell type, for the type CR 205.1a keeps.
    static TRICK: CardDef = CardDef {
        name: "Trick",
        types: TypeSet::of(&[CardType::Instant]),
        subtypes: SubtypeSet::of(&[Subtype::Arcane]),
        ..CardDef::BLANK
    };

    fn ardyn(card: CardId) -> Copiable {
        Copiable::of(card)
            .typed(TypeSet::of(&[CardType::Creature]), SubtypeSet::of(&[Subtype::Demon]))
            .colored(ColorSet::of(Color::Black))
            .sized(5, 5)
    }

    /// CR 707.9b, 205.1a, 707.9d (Ardyn, the Usurper's ruling: "a Demon creature instead of its other types and ... black
    /// instead of its other colors. Its base power and toughness are 5/5"): a copy "except it's a 5/5 black Demon" is a
    /// Demon creature alone - no artifact, no Equipment, no Shapeshifter, and no creature type from Changeling, which defines
    /// the subtypes the exception states and so is not copied - black, 5/5, still legendary (a supertype) and still flying.
    /// A copy of that copy has the same values (CR 707.9b), and an exception applied on top of them adds to them.
    #[test]
    fn a_copy_except_its_a_demon_is_a_demon_creature_instead_of_its_other_types() {
        let cards = CardTable::new([&IDOL, &TRICK]);
        let idol = cards.find("Idol").unwrap();
        let (mut state, ids) = battlefield(&cards, &["Idol", "Idol", "Idol", "Idol"]);
        // The card itself, for contrast: its own types, and every creature type.
        let own = chars(&cards, &state, &[], ids[0]);
        assert!(own.is(CardType::Artifact) && own.has_subtype(Subtype::Equipment) && own.has_subtype(Subtype::Demon));
        state.update_obj(ids[1], |o| o.copy = Some(ardyn(idol)));
        // A copy of the copy (Clone): its copiable values are the copy's, exception included.
        let values = state.obj(ids[1]).copy.unwrap();
        state.update_obj(ids[2], |o| o.copy = Some(values));
        // A copy of the copy with an exception of its own on top (Phantasmal Image's Illusion).
        state.update_obj(ids[3], |o| o.copy = Some(values.with_subtype(Subtype::Illusion).with_type(CardType::Artifact)));
        for id in [ids[1], ids[2]] {
            let c = chars(&cards, &state, &[], id);
            assert_eq!(c.types, TypeSet::of(&[CardType::Creature]));
            assert_eq!(c.subtypes, SubtypeSet::of(&[Subtype::Demon]));
            assert_eq!(c.colors, ColorSet::of(Color::Black));
            assert_eq!((c.power, c.toughness), (Some(5), Some(5)));
            assert!(c.supertypes.legendary && c.has(Keyword::Flying) && !c.has(Keyword::Changeling));
            assert_eq!(c.name, "Idol");
        }
        let image = chars(&cards, &state, &[], ids[3]);
        assert_eq!(image.types, TypeSet::of(&[CardType::Artifact, CardType::Creature]));
        assert_eq!(image.subtypes, SubtypeSet::of(&[Subtype::Demon, Subtype::Illusion]));
        // Stated types applied over an earlier exception's replace them (The Scarab God copying the token's card), and an
        // exception that gives changeling gives every creature type again.
        let zombie_values = values.with_type(CardType::Artifact).typed(TypeSet::of(&[CardType::Creature]), SubtypeSet::of(&[Subtype::Zombie]));
        state.update_obj(ids[3], |o| o.copy = Some(zombie_values));
        let zombie = chars(&cards, &state, &[], ids[3]);
        assert_eq!(zombie.types, TypeSet::of(&[CardType::Creature]));
        assert_eq!(zombie.subtypes, SubtypeSet::of(&[Subtype::Zombie]));
        state.update_obj(ids[3], |o| o.copy = Some(zombie_values.with_keyword(Keyword::Changeling)));
        let changeling = chars(&cards, &state, &[], ids[3]);
        assert!(changeling.has_subtype(Subtype::Demon) && changeling.has(Keyword::Changeling) && !changeling.has_subtype(Subtype::Equipment));
        assert!(values.has_exceptions() && Copiable::of(idol).typed(TypeSet::NONE, SubtypeSet::NONE).has_exceptions());
    }

    /// "Except it's a 4/4 black Zombie" over `values`: a creature type, and no card type.
    fn zombie(values: Copiable) -> Copiable {
        values.creature_typed(SubtypeSet::of(&[Subtype::Zombie])).colored(ColorSet::of(Color::Black)).sized(4, 4)
    }

    /// CR 205.1a, 707.9b, 707.9d (Lazotep Quarry's ruling: "The token is a Zombie instead of its other creature types, and it's
    /// black instead of its other colors"): a copy "except it's a 4/4 black Zombie" loses its creature types alone. It is an
    /// artifact creature still and its Equipment type is no creature type; Changeling, which defines the creature types, is not
    /// copied. A copy of that copy has the same values, and an exception applied on top of them adds to them.
    #[test]
    fn a_copy_except_its_a_zombie_is_a_zombie_instead_of_its_other_creature_types_alone() {
        let cards = CardTable::new([&IDOL]);
        let (mut state, ids) = battlefield(&cards, &["Idol", "Idol", "Idol"]);
        state.update_obj(ids[0], |o| o.copy = Some(zombie(Copiable::of(cards.id_of(&IDOL)))));
        let values = state.obj(ids[0]).copy.unwrap();
        state.update_obj(ids[1], |o| o.copy = Some(values));
        for id in [ids[0], ids[1]] {
            let c = chars(&cards, &state, &[], id);
            assert_eq!(c.types, TypeSet::of(&[CardType::Artifact, CardType::Creature]));
            assert_eq!(c.subtypes, SubtypeSet::of(&[Subtype::Equipment, Subtype::Zombie]));
            assert_eq!(c.colors, ColorSet::of(Color::Black));
            assert_eq!((c.power, c.toughness), (Some(4), Some(4)));
            assert!(c.supertypes.legendary && c.has(Keyword::Flying) && !c.has(Keyword::Changeling));
        }
        // "In addition" exceptions after it add to it, and Changeling an exception gives again counts.
        state.update_obj(ids[2], |o| o.copy = Some(values.with_subtype(Subtype::Illusion).with_type(CardType::Enchantment)));
        let image = chars(&cards, &state, &[], ids[2]);
        assert_eq!(image.types, TypeSet::of(&[CardType::Artifact, CardType::Creature, CardType::Enchantment]));
        assert_eq!(image.subtypes, SubtypeSet::of(&[Subtype::Equipment, Subtype::Illusion, Subtype::Zombie]));
        state.update_obj(ids[2], |o| o.copy = Some(values.with_keyword(Keyword::Changeling)));
        assert!(chars(&cards, &state, &[], ids[2]).has_subtype(Subtype::Elf));
    }

    /// CR 205.1a, 707.9b: over the exceptions of an earlier copy, "except it's a 4/4 black Zombie" replaces the creature types they
    /// added and keeps the card types and the subtypes of other sets; over one that states card types, it keeps those stated, and
    /// one that states card types after it replaces the whole.
    #[test]
    fn a_copy_except_its_a_zombie_over_earlier_exceptions_replaces_their_creature_types_alone() {
        let cards = CardTable::new([&IDOL]);
        let idol = cards.id_of(&IDOL);
        let (mut state, ids) = battlefield(&cards, &["Idol"]);
        let mut types = |values: Copiable| {
            state.update_obj(ids[0], |o| o.copy = Some(values));
            let c = chars(&cards, &state, &[], ids[0]);
            (c.types, c.subtypes)
        };
        let added = Copiable::of(idol).with_type(CardType::Enchantment).with_subtype(Subtype::Rogue).with_subtype(Subtype::Aura);
        assert_eq!(
            types(zombie(added)),
            (
                TypeSet::of(&[CardType::Artifact, CardType::Creature, CardType::Enchantment]),
                SubtypeSet::of(&[Subtype::Aura, Subtype::Equipment, Subtype::Zombie]),
            )
        );
        assert_eq!(types(zombie(ardyn(idol))), (TypeSet::of(&[CardType::Creature]), SubtypeSet::of(&[Subtype::Zombie])));
        let demon = zombie(added).typed(TypeSet::of(&[CardType::Creature]), SubtypeSet::of(&[Subtype::Demon]));
        assert_eq!(types(demon), (TypeSet::of(&[CardType::Creature]), SubtypeSet::of(&[Subtype::Demon])));
        assert!(Copiable::of(idol).creature_typed(SubtypeSet::NONE).has_exceptions());
    }

    /// CR 612.4, 707.2: a token made by an ability whose text was changed has the land type the changed text names, and a copy of it
    /// "except it's a 4/4 black Zombie" keeps that one, not the one its definition prints.
    #[test]
    fn a_copy_except_its_a_zombie_keeps_the_land_type_of_a_changed_text() {
        static GROVE: CardDef = CardDef {
            name: "Grove",
            types: TypeSet::of(&[CardType::Creature, CardType::Land]),
            subtypes: SubtypeSet::of(&[Subtype::Dryad, Subtype::Forest]),
            power: Some(1),
            toughness: Some(1),
            ..CardDef::BLANK
        };
        let cards = CardTable::new([&GROVE]);
        let (mut state, ids) = battlefield(&cards, &["Grove"]);
        let words = Words::NONE.changed(Word::Subtype(Subtype::Forest), Word::Subtype(Subtype::Island));
        state.update_obj(ids[0], |o| o.copy = Some(zombie(Copiable { words, ..Copiable::of(cards.id_of(&GROVE)) })));
        let c = chars(&cards, &state, &[], ids[0]);
        assert_eq!(c.types, TypeSet::of(&[CardType::Creature, CardType::Land]));
        assert_eq!(c.subtypes, SubtypeSet::of(&[Subtype::Island, Subtype::Zombie]));
    }

    fn all_colors(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
        c.colors = ColorSet(0x1f);
    }

    /// Sphinx of the Guildpact's color CDA, for the normal color exclusion of CR 707.9d.
    static COLOR_CDA: CardDef = CardDef {
        name: "Color CDA Copy Fixture",
        types: TypeSet::of(&[CardType::Creature]),
        power: Some(5),
        toughness: Some(5),
        statics: &[characteristic_defining(Layer::Color, all_colors, "This creature is all colors.")],
        ..CardDef::BLANK
    };

    /// The Scarab God copying Sphinx of the Guildpact excludes the color CDA; copying a merged creature with changeling
    /// excludes the lower component's CDA too. Clone copies those exclusions rather than resurrecting either ability.
    #[test]
    fn stated_copy_characteristics_exclude_primary_and_merged_cdas() {
        let cards = CardTable::new([&IDOL, &COLOR_CDA]);
        let (mut state, ids) = battlefield(&cards, &["Color CDA Copy Fixture", "Idol", "Idol"]);
        assert_eq!(chars(&cards, &state, &[], ids[0]).colors, ColorSet(0x1f));
        let sphinx = cards.id_of(&COLOR_CDA);
        state.update_obj(ids[0], |o| o.copy = Some(Copiable::of(sphinx).colored(ColorSet::of(Color::Black))));
        assert_eq!(chars(&cards, &state, &[], ids[0]).colors, ColorSet::of(Color::Black));
        let idol = cards.id_of(&IDOL);
        let merged = state.merged_sources_push(&[Copiable::of(idol)]);
        let values = ardyn(sphinx);
        let values = Copiable { merged, ..Copiable::of(sphinx) }.typed(values.extra_types, values.extra_subtypes).colored(ColorSet::of(Color::Black)).sized(5, 5);
        state.update_obj(ids[1], |o| o.copy = Some(values));
        state.update_obj(ids[2], |o| o.copy = Some(values));
        for id in [ids[1], ids[2]] {
            let c = chars(&cards, &state, &[], id);
            assert_eq!(c.colors, ColorSet::of(Color::Black));
            assert_eq!(c.subtypes, SubtypeSet::of(&[Subtype::Demon]));
            assert!(!c.has(Keyword::Changeling) && c.has(Keyword::Flying));
        }
    }

    /// CR 604.3a, 707.9a, 707.9d: a fresh color CDA or changeling acquired by a copy effect is not excluded by an
    /// inherited stated color or type. Copying those values keeps both; replacing those characteristics excludes them.
    #[test]
    fn later_copy_acquisitions_override_stated_colors_and_types() {
        let cards = CardTable::new([&IDOL, &COLOR_CDA]);
        let (mut state, ids) = battlefield(&cards, &["Idol", "Idol", "Idol"]);
        let values = ardyn(cards.id_of(&IDOL)).with_text(cards.id_of(&COLOR_CDA)).with_keyword(Keyword::Changeling);
        state.update_obj(ids[0], |o| o.copy = Some(values));
        let copied = state.obj(ids[0]).copy.unwrap();
        state.update_obj(ids[1], |o| o.copy = Some(copied));
        for id in [ids[0], ids[1]] {
            let c = chars(&cards, &state, &[], id);
            assert_eq!(c.colors, ColorSet(0x1f));
            assert_eq!(c.types, TypeSet::of(&[CardType::Creature]));
            assert!(c.has(Keyword::Flying) && c.has(Keyword::Changeling));
            assert!(c.has_subtype(Subtype::Elf) && c.has_subtype(Subtype::Demon));
            assert!(!c.has_subtype(Subtype::Equipment));
        }
        let replaced = values.typed(TypeSet::of(&[CardType::Creature]), SubtypeSet::of(&[Subtype::Zombie])).colored(ColorSet::of(Color::Black));
        state.update_obj(ids[2], |o| o.copy = Some(replaced));
        let c = chars(&cards, &state, &[], ids[2]);
        assert_eq!(c.colors, ColorSet::of(Color::Black));
        assert_eq!(c.subtypes, SubtypeSet::of(&[Subtype::Zombie]));
        assert!(c.has(Keyword::Flying) && !c.has(Keyword::Changeling));
        // An in-addition exception keeps the original changeling instead of excluding it.
        state.update_obj(ids[2], |o| o.copy = Some(Copiable::of(cards.id_of(&IDOL)).with_subtype(Subtype::Rogue)));
        assert!(chars(&cards, &state, &[], ids[2]).has(Keyword::Changeling));
    }

    /// CR 205.1a: "an object with either the instant or sorcery card type retains that type", and its spell type with it.
    #[test]
    fn a_copy_that_states_types_keeps_an_instants_type() {
        let cards = CardTable::new([&IDOL, &TRICK]);
        let (mut state, ids) = battlefield(&cards, &["Trick"]);
        let trick = cards.find("Trick").unwrap();
        state.update_obj(ids[0], |o| o.copy = Some(ardyn(trick)));
        let c = chars(&cards, &state, &[], ids[0]);
        assert_eq!(c.types, TypeSet::of(&[CardType::Creature, CardType::Instant]));
        assert_eq!(c.subtypes, SubtypeSet::of(&[Subtype::Arcane, Subtype::Demon]));
    }
}

#[cfg(test)]
mod player_keyword_tests {
    use super::*;

    fn controller_is(q: &dyn LayerQuery, source: ObjectId, player: PlayerId) -> bool {
        q.state().obj(source).controller == player
    }

    static VEIL: CardDef = CardDef {
        name: "Player Shroud Test Veil",
        player_keywords: &[PlayerKeywordRule { keyword: Keyword::Shroud, applies: controller_is }],
        ..CardDef::BLANK
    };
    static WARD: CardDef = CardDef {
        name: "Player Hexproof Test Ward",
        player_keywords: &[PlayerKeywordRule { keyword: Keyword::Hexproof, applies: controller_is }],
        ..CardDef::BLANK
    };
    static SPARK: CardDef = CardDef { name: "Player Keyword Test Spark", ..CardDef::BLANK };

    fn put(cards: &CardTable, state: &mut GameState, name: &str, controller: u8, zone: Zone) -> ObjectId {
        let id = state.push_obj(Obj::new(cards.find(name).unwrap(), PlayerId(controller), zone));
        state.zone_push(zone, id);
        id
    }

    /// CR 702.18a: a player with shroud can't be the target of any spell or ability, their own included; CR 702.11c: a
    /// player with hexproof can't be the target of their opponents' only. Both last only while the permanent whose static
    /// ability gives them is on the battlefield (CR 611.3a), and the other player is untouched.
    #[test]
    fn a_static_ability_gives_its_controller_shroud_or_hexproof_while_it_is_on_the_battlefield() {
        let cards = CardTable::new([&VEIL, &WARD, &SPARK]);
        let mut state = GameState::new(2, 0);
        let veil = put(&cards, &mut state, "Player Shroud Test Veil", 0, Zone::BATTLEFIELD);
        let ward = put(&cards, &mut state, "Player Hexproof Test Ward", 1, Zone::BATTLEFIELD);
        // Each Spark's first ability, asking from its owner's hand.
        let spark = |state: &mut GameState, player| {
            let source = put(&cards, state, "Player Keyword Test Spark", player, Zone::hand(PlayerId(player)));
            let ability = AbilityRef { card: state.obj(source).card, index: 0 };
            Asker::ability(source, PlayerId(player), AbilityInstance::new(ability, Acquired::OWN), None)
        };
        let mine = spark(&mut state, 0);
        let theirs = spark(&mut state, 1);
        state.see_statics();
        assert!(player_has(&cards, &state, &[], PlayerId(0), Keyword::Shroud));
        assert!(!player_has(&cards, &state, &[], PlayerId(1), Keyword::Shroud));
        assert!(!player_has(&cards, &state, &[], PlayerId(0), Keyword::Hexproof));
        // Shroud: nobody targets player 0, player 0 included.
        assert!(!can_target(&cards, &state, &[], &mine, Target::Player(PlayerId(0))));
        assert!(!can_target(&cards, &state, &[], &theirs, Target::Player(PlayerId(0))));
        // Hexproof: player 1 targets themselves, player 0 can't target them.
        assert!(can_target(&cards, &state, &[], &theirs, Target::Player(PlayerId(1))));
        assert!(!can_target(&cards, &state, &[], &mine, Target::Player(PlayerId(1))));
        // Gone from the battlefield, the abilities are gone.
        state.zone_remove(Zone::BATTLEFIELD, veil);
        state.zone_remove(Zone::BATTLEFIELD, ward);
        assert!(can_target(&cards, &state, &[], &theirs, Target::Player(PlayerId(0))));
        assert!(can_target(&cards, &state, &[], &mine, Target::Player(PlayerId(1))));
    }
}

#[cfg(test)]
mod pass_read_tests {
    use super::*;

    /// A pass whose work asked the past, used again for the same history, asks it again as far as the rules that find a
    /// loop of passes are concerned (`loops`): what it holds depends on the history, though nothing reads it this time. A
    /// pass that never asked the past is used again without a read.
    #[test]
    fn a_kept_pass_that_asked_the_past_notes_a_read_when_used_again() {
        let cards = CardTable::new([]);
        let state = GameState::new(2, 0);
        let first = pass(&cards, &state, &[]);
        cantrip_api::history::take_reads();
        let again = pass(&cards, &state, &[]);
        assert!(std::rc::Rc::ptr_eq(&first, &again));
        assert_eq!(cantrip_api::history::take_reads(), 0, "it never asked the past");
        first.log.set(Some(0));
        let again = pass(&cards, &state, &[]);
        assert!(std::rc::Rc::ptr_eq(&first, &again));
        assert_eq!(cantrip_api::history::take_reads(), 1, "what it holds was worked out asking the past");
    }
}
