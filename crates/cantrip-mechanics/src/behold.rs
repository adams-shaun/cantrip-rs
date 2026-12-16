//! Behold (CR 701.4a): "choose a [quality] permanent you control or reveal a [quality] card from your hand", used here as
//! an additional cost ("as an additional cost to cast this spell, you may behold a Dragon"). Dispelling Exhale is in the
//! engine; Piercing Exhale and Osseous Exhale print it as an optional cost, and Caustic Exhale, Kinsbaile Aspirant and
//! Silvergill Mentor print it as a choice with another cost. "Behold a Kithkin and exile it" (Champion of the Clachan, and
//! a Merfolk for Champions of the Shoal) is `cost_and_exile`.
//!
//! "As this land enters, you may behold a [quality]" (Theorist's Sanctum) is `as_enters`: the same choice made as a
//! replacement effect applies (CR 614.12a), not as a cost. "You may behold a [quality]" in an effect (Sarkhan, Dragon
//! Ascendant) is `on_resolution`.
//!
//! As a cost, behold is a part the core pays as any other (`pay::chosen::BEHOLD`, chosen as the cost is paid, CR 601.2h);
//! nothing moves, except that `cost_and_exile` (`pay::chosen::BEHOLD_AND_EXILE`) exiles the one beheld as it is paid. A card
//! with the optional kind gives `optional(filter)` as its `optional_cost`, and "if a Dragon was beheld" is `beheld` of the resolving spell: the cost is its only way to behold, so it was paid or not (CR 601.2b).

use cantrip_api::*;

/// The additional cost "behold a [quality]" as a part of a cost, the quality named as the prompt says it ("Dragon").
pub const fn cost(filter: ObjectFilter, quality: &'static str) -> Cost {
    cost_of(1, filter, quality)
}

/// "Behold `count` [quality]s" as a part of a cost (CR 701.4a): each a different permanent you control or card in your hand.
/// Kindle the Inner Flame's flashback cost beholds three Elementals.
pub const fn cost_of(count: u8, filter: ObjectFilter, quality: &'static str) -> Cost {
    part(&pay::chosen::BEHOLD, count, filter, quality)
}

/// The behold `rule` of `count` [quality]s, as the cost it is.
const fn part(rule: &'static pay::PayRule, count: u8, filter: ObjectFilter, quality: &'static str) -> Cost {
    let part = pay::PayPart { filter: Some(filter), called: quality, ..pay::PayPart::new(rule, count as u32) };
    Cost { parts: pay::PayParts::of(part), ..Cost::NONE }
}

/// "As an additional cost to cast this spell, you may behold a [quality]."
pub const fn optional(filter: ObjectFilter, quality: &'static str) -> OptionalCost {
    OptionalCost::new(cost(filter, quality))
}

/// "As an additional cost to cast this spell, you may choose a creature type and behold `count` creatures of that type"
/// (CR 601.2b-c, 701.4a): the type is chosen as the cost is announced, from the types enough creatures a player controls or
/// holds share, and kept on the spell (`StackItem::announced_type`). Only creatures are beheld, not the kindred permanents
/// and cards a behold otherwise allows (ruling). Celestial Reunion prints it (`pay::chosen::BEHOLD_OF_A_TYPE`).
pub const fn optional_of_chosen_type(count: u8) -> OptionalCost {
    OptionalCost::new(part(&pay::chosen::BEHOLD_OF_A_TYPE, count, creature, "creature"))
}

/// A creature, a permanent or a card in a hand: the quality "of a chosen type" is added by the cost
/// (`pay::chosen::BEHOLD_OF_A_TYPE`).
pub fn creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}

/// "If a [quality] was beheld": the spell's optional additional cost was paid. A copy of the spell has it paid when the
/// original did (CR 707.10).
pub fn beheld(item: &StackItem) -> bool {
    item.paid > 0
}

/// A Dragon, read through the words of the card whose text says it (CR 612): a permanent or a card in a hand.
pub fn dragon(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Dragon))
}

/// A Merfolk, read through the words of the card whose text says it (CR 612): a permanent or a card in a hand. Silvergill Mentor and
/// Champions of the Shoal behold one.
pub fn merfolk(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Merfolk))
}

/// An Elemental, read through the words of the card whose text says it (CR 612): a permanent or a card in a hand. Champion of
/// the Path, Soulbright Seeker and Kindle the Inner Flame behold one.
pub fn elemental(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Elemental))
}

/// A Goblin, read through the words of the card whose text says it (CR 612): a permanent or a card in a hand. Mudbutton
/// Cursetosser and Champion of the Weird behold one.
pub fn goblin(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Goblin))
}

/// A Kithkin, read through the words of the card whose text says it (CR 612): a permanent or a card in a hand. Kinsbaile
/// Aspirant and Champion of the Clachan behold one.
pub fn kithkin(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Kithkin))
}

/// An Elf, read through the words of the card whose text says it (CR 612): a permanent or a card in a hand. Elven Passage and
/// Lys Alana Dignitary behold one.
pub fn elf(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Elf))
}

/// A Jace, a permanent or a card in a hand: a planeswalker type is not a word a text-changing effect changes (CR 612.1,
/// 205.3j). Theorist's Sanctum and Countersculpt behold one.
pub fn jace(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).has_subtype(Subtype::Jace)
}

/// A [quality] permanent `player` controls or card in their hand that passes `filter` (except `except`) is chosen, if they
/// have one and want to (CR 701.4a); a card from the hand is revealed to every player. Whether they beheld. The question
/// shows the permanents that qualify and the whole hand, and is asked whenever the hand has a card, even with nothing to
/// behold: asking only when the hand holds a card that qualifies would tell the other seats it does (CR 400.2). With no
/// such permanent and an empty hand, nobody is asked.
fn behold_one(g: &mut dyn Game, asker: Asker, player: PlayerId, except: Option<ObjectId>, filter: ObjectFilter, quality: &'static str) -> Result<bool, Suspend> {
    let source = asker.source;
    let mut shown = g.permanents_of(player);
    shown.retain(|&id| Some(id) != except && filter(&*g, &asker, id));
    shown.extend(g.state().zone(Zone::hand(player)).iter().copied().filter(|&id| Some(id) != except));
    let eligible: Vec<ObjectId> = shown.iter().copied().filter(|&id| filter(&*g, &asker, id)).collect();
    let chosen = crate::choose::cards_from_kind(g, player, source, Purpose::Behold, quality, shown, eligible, 1, true)?;
    let Some(&card) = chosen.first() else { return Ok(false) };
    if g.obj(card).zone.is(ZoneKind::Hand) {
        g.reveal(player, &[card]);
    }
    Ok(true)
}

/// "As this permanent enters, you may behold a [quality]" (CR 701.4a, 614.12a): the entering permanent's controller may
/// choose a permanent they control or reveal a card in their hand that passes `filter`, the entering card apart. Whether
/// they beheld. Asked as `behold_one` says: nobody with nothing to behold and an empty hand. Theorist's Sanctum prints it with
/// a Jace.
pub fn as_enters(g: &mut dyn Game, entering: &Entering, filter: ObjectFilter, quality: &'static str) -> Result<bool, Suspend> {
    // Asked as the card's "as this enters" replacement effect (CR 614.12), a static ability of its text.
    let card = g.card_table().current(g.obj(entering.object));
    let asker = Asker::rule(g.card_table(), g.state(), entering.object, entering.controller, None, card, RuleList::Enters, 0);
    behold_one(g, asker, entering.controller, Some(entering.object), filter, quality)
}

/// "You may behold a [quality]" as a spell or ability resolves (CR 701.4a, 608.2d): its controller may choose a permanent they
/// control or reveal a card in their hand that passes `filter`, read as the source's text says it. Whether they beheld; "if
/// you do" follows it. Asked as `behold_one` says: nobody with nothing to behold and an empty hand. Sarkhan, Dragon Ascendant
/// prints it with a Dragon.
pub fn on_resolution(g: &mut dyn Game, item: &StackItem, filter: ObjectFilter, quality: &'static str) -> Result<bool, Suspend> {
    let asker = g.item_asker(item, item.controller);
    behold_one(g, asker, item.controller, None, filter, quality)
}

/// "Behold a [quality] and exile it" (Champion of the Clachan, Champions of the Shoal) as an additional cost to cast a
/// permanent spell: the choice is `cost`'s, and the permanent or card chosen is then exiled as the cost is paid (CR 601.2h),
/// linked to the permanent the spell becomes (CR 607.2q). The creature's own ability returns it (`g.exiled_with`).
pub const fn cost_and_exile(filter: ObjectFilter, quality: &'static str) -> Cost {
    part(&pay::chosen::BEHOLD_AND_EXILE, 1, filter, quality)
}
