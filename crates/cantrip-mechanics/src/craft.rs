//! Craft with [materials] [cost] (CR 702.167a): "[Cost], Exile this permanent, Exile [materials] from among permanents
//! you control and/or cards in your graveyard: Return this card to the battlefield transformed under its owner's
//! control. Activate only as a sorcery." Dire Flail, Oteclan Landmark, Tithing Blade and the rest of The Lost Caverns
//! of Ixalan's double-faced artifacts print it.
//!
//! A card with craft lists `ability(cost, materials, text)` among its `abilities`, its materials one of the constants
//! here or `materials(..)` for its own. The exile of the materials is a part of the cost the core pays as any other
//! (`EXACTLY`, `OR_MORE`, or a card's own that names them one by one, `one_by_one`): chosen as the cost is paid (CR 601.2h by
//! way of 602.2b) and exiled together with the source, the cost's "exile this permanent" with them (`PayPart::crafts`), so a
//! craft ability on the stack has nothing left to exile, and a source gone in response is impossible - it went as the cost
//! was paid.

use cantrip_api::pay::{Act, Does, PayPart, PayParts, PayRule, Payment, Slot, Take, Zones};
use cantrip_api::*;

/// What a craft ability exiles besides its source (CR 702.167a): `count` objects, or `count` or more, from among the
/// permanents the payer controls and the cards in their graveyard, the source apart, each passing `filter`. The filter
/// reads where the object is: a material named by a type alone ("artifact") is a permanent of that type or a card of
/// that type in the graveyard (CR 702.167b), one named as a card ("red instant and/or sorcery cards") is a graveyard
/// card only.
#[derive(Clone, Copy)]
pub struct Materials {
    pub count: u8,
    pub filter: ObjectFilter,
    /// What one material is, as the question says it ("artifact", "creature", "Cave").
    pub quality: &'static str,
    /// The rule of the part that takes them: `EXACTLY`, `OR_MORE`, or a card's own that names them one by one (`one_by_one`).
    pub rule: &'static PayRule,
}

/// One of materials named one by one ("a Dinosaur, a Merfolk, a Pirate, and a Vampire"): what it must be, and what the
/// question calls it.
#[derive(Clone, Copy)]
pub struct MaterialPart {
    pub filter: ObjectFilter,
    pub quality: &'static str,
}

/// Whether `id` is still the object it was, anywhere but gone (CR 400.7).
fn live(q: &dyn Query, id: ObjectId) -> bool {
    let o = q.obj(id);
    o.became.is_none() && !o.zone.is(ZoneKind::Gone)
}

/// What craft may exile as its materials (CR 702.167a): the permanents the payer controls, then the cards in their graveyard
/// (a token put there is no card, and ceases to exist there, CR 111.7, 704.5d), that pass the materials' filter; the source
/// apart, exiled as itself and not as a material, and what another part took (CR 118.3).
fn candidates(q: &dyn Query, p: &Payment) -> Vec<ObjectId> {
    let source = p.asker.source;
    let mut from = p.permanents(q);
    from.extend(p.graveyard(q).into_iter().filter(|&id| !q.obj(id).token));
    from.retain(|&id| id != source && p.passes(q, id));
    from
}

/// Exiles the source and the materials chosen, from the battlefield and the graveyard, all at once (CR 601.2h): the source
/// first, so the history holds it and then the materials. What the materials are now; `None` where the source is no longer
/// there to go with them (one a mana ability moved while paying can't be exiled, CR 601.2h), which takes the activation back.
fn exile_with_source(g: &mut dyn Game, p: &Payment, chosen: &[ObjectId]) -> Result<Option<Vec<ObjectId>>, Suspend> {
    let source = p.asker.source;
    if !live(g, source) {
        return Ok(None);
    }
    let all: Vec<ObjectId> = std::iter::once(source).chain(chosen.iter().copied()).collect();
    let mut now = g.exile_all(&all);
    let source_now = g.found_all_after_move(source);
    now.retain(|id| !source_now.contains(id));
    Ok(Some(now))
}

/// The part of craft's cost that exiles the materials, and the source with them (CR 702.167a): `count` of them, never fewer,
/// always asked, even where the choice is forced. A card's own materials named one by one take its `takes` (`one_by_one`).
const RULE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD.and(Zones::GRAVEYARD), Zones::EXILE),
    takes: |q, p| Take { from: candidates(q, p), rule: p.exactly(p.n).called(p.called()), slots: Vec::new() },
    able: |q, p| live(q, p.asker.source),
    pay: exile_with_source,
    words: |q, p| format!("Exile {} and craft materials", q.chars(p.asker.source).name),
    told: Some((CostPaymentKind::Exile, Purpose::Craft)),
    ..PayRule::NOTHING
};

/// Materials of one kind, exactly so many: "craft with artifact", "craft with two creatures".
pub static EXACTLY: PayRule = RULE;

/// Materials of one kind, so many or more (CR 702.167a): "craft with one or more creatures", "four or more red instant and/or
/// sorcery cards". At least the part's number, each counting one.
pub static OR_MORE: PayRule = PayRule {
    takes: |q, p| {
        let take = Take::adding_up(candidates(q, p), "materials", p.n, |_| 1);
        Take { rule: take.rule.called(p.called()), ..take }
    },
    ..RULE
};

/// The rule of materials a card names one by one, its `takes` the card's: `each` of what it names.
pub const fn one_by_one(takes: fn(&dyn Query, &Payment) -> Take) -> PayRule {
    PayRule { takes, ..RULE }
}

/// What materials named one by one take (`one_by_one`): each of `parts` a separate object (the Throne of the Grim Captain
/// ruling: one changeling is not enough, CR 118.3), chosen in turn, each among the candidates that pass its own filter.
pub fn each(q: &dyn Query, p: &Payment, parts: &[MaterialPart]) -> Take {
    let from = candidates(q, p);
    let slots = parts.iter().map(|part| Slot { from: from.iter().copied().filter(|&c| (part.filter)(q, &p.asker, c)).collect(), called: part.quality }).collect();
    Take { from, rule: p.exactly(parts.len() as u32).called(p.called()), slots }
}

/// "Return this card to the battlefield transformed under its owner's control" (CR 702.167a, 712.11a): the card the
/// cost exiled, found where the cost put it (CR 400.7) - each card a merged permanent became, the same done to each (CR
/// 731.3c). Nothing if it has left exile since, or was a token, which ceased to exist there (CR 111.7, 704.5d); a card that
/// is not a double-faced card stays in exile (CR 712.11a), as one that was only a copy of a craft card does (the craft
/// rulings, 2023-11-10). Before it moves, the cards exiled as the materials are linked to it in exile, so the permanent it
/// becomes has them from the moment it enters (CR 702.167c, `exiled_cards_used_to_craft`).
fn return_transformed(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let cards: Vec<ObjectId> = g.found_all_after_move(item.object).into_iter().filter(|&c| g.obj(c).zone.is(ZoneKind::Exile) && !g.obj(c).token).collect();
    if cards.is_empty() {
        return Ok(());
    }
    let materials = exiled_materials(g, item);
    // Only a double-faced card returns (CR 712.11a): the materials are linked to those, not to a card that stays in exile.
    let returning: Vec<ObjectId> = cards.into_iter().filter(|&c| g.card(g.obj(c).card).back.is_some()).collect();
    for card in returning {
        // Linked to the craft card by its own text (CR 702.167c): the face it returns as is that card (CR 607.1b).
        let by = Linked { object: card, text: g.linked_card(g.obj(card).card), acquired: Acquired::OWN };
        g.link_exiled(&materials, by);
        let owner = g.obj(card).owner;
        g.put_onto_battlefield_transformed(card, owner, false)?;
    }
    Ok(())
}

/// Materials paid for this activation (or the original of a copy), still in exile: what the craft part of its own cost took
/// (`PayPart::crafts`), by its place. Receipts identify the exact part even when another payment moves objects after craft
/// was paid (CR 601.2h, 707.10).
fn exiled_materials(g: &dyn Game, item: &StackItem) -> Vec<ObjectId> {
    let Some(place) = g.activated_ability(item.ability).and_then(|d| d.cost.parts.iter().position(|p| p.crafts())) else { return Vec::new() };
    g.history().ability_cost_objects(item.serial, 0, CostPart::Part(place))
        .flat_map(|object| g.found_all_after_move(object))
        .filter(|&id| g.obj(id).zone.is(ZoneKind::Exile) && !g.obj(id).token)
        .collect()
}

/// "Exile this permanent, Exile [materials] from among permanents you control and/or cards in your graveyard" (CR
/// 702.167a): craft's cost but its mana.
pub const fn cost(materials: &'static Materials) -> Cost {
    let part = PayPart { filter: Some(materials.filter), called: materials.quality, ..PayPart::new(materials.rule, materials.count as u32) };
    EXILE_THIS.and(Cost { parts: PayParts::of(part), ..Cost::NONE })
}

/// Craft with `materials` `mana` (CR 702.167a): the mana, the exile of this permanent and of the materials, at sorcery
/// speed. `text` is the printed line, "Craft with artifact {3}{R}{R}".
pub const fn ability(mana: ManaCost, materials: &'static Materials, text: &'static str) -> AbilityDef {
    cantrip_api::ability(Cost::mana(mana).and(cost(materials)), return_transformed, text).sorcery_speed()
}

/// Materials of a kind of one's own: `count` of them, or `count` or more, each passing `filter` (CR 702.167a-b).
pub const fn materials(count: u8, or_more: bool, filter: ObjectFilter, quality: &'static str) -> Materials {
    Materials { count, filter, quality, rule: if or_more { &OR_MORE } else { &EXACTLY } }
}

/// Materials named one by one, "a Dinosaur, a Merfolk, a Pirate, and a Vampire" (Throne of the Grim Captain): `count` of
/// them, taken by `rule`, the card's own (`one_by_one`). `any` is what any of them takes, the filter the candidates are drawn
/// with; `quality` says them all.
pub const fn materials_each(rule: &'static PayRule, count: u8, any: ObjectFilter, quality: &'static str) -> Materials {
    Materials { count, filter: any, quality, rule }
}

/// A material named "artifact": a permanent of that type or a card of that type in the graveyard (CR 702.167b). The
/// candidates the core offers are only ever those, so the filter tests the type and nothing else; `materials(..)` takes it
/// for a count of a card's own ("six artifacts", Tetzin, Gnome Champion).
pub fn artifact(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Artifact)
}

/// A material named "creature", as `artifact` is.
pub fn creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}

/// "Craft with artifact": another artifact you control or an artifact card from your graveyard (CR 702.167b). Dire Flail,
/// Oteclan Landmark, Idol of the Deep King, Inverted Iceberg, Lodestone Needle, Spring-Loaded Sawblades and more.
pub const ARTIFACT: Materials = materials(1, false, artifact, "artifact");

/// "Craft with creature": a creature you control or a creature card from your graveyard (CR 702.167b). Tithing Blade,
/// Jade Seedstones.
pub const CREATURE: Materials = materials(1, false, creature, "creature");

/// "Craft with two creatures": two from among creatures you control and creature cards in your graveyard. Visage of
/// Dread.
pub const TWO_CREATURES: Materials = materials(2, false, creature, "creature");

/// "Craft with one or more creatures": Paleontologist's Pick-Axe, Altar of the Wretched.
pub const ONE_OR_MORE_CREATURES: Materials = materials(1, true, creature, "creature");

/// The exiled cards used to craft `permanent` (CR 702.167c): the cards exiled to pay the activation cost of the craft
/// ability that put it onto the battlefield, as long as they remain in exile (the craft rulings, 2023-11-10), whoever
/// controls it now. A token exiled that way is no card and ceased to exist, so it is none of them; a permanent that got
/// onto the battlefield any other way, or left and came back, has none (CR 400.7). Asked of a permanent that has left (its
/// enters trigger resolving after it is gone), they are the ones it had as it last existed (CR 608.2h). In exile order.
/// Jade Seedstones's Jadeheart Attendant and Saheeli's Lattice's Mastercraft Raptor read them.
pub fn exiled_cards_used_to_craft(q: &dyn Query, permanent: ObjectId) -> Vec<ObjectId> {
    used_to_craft(q.state(), permanent)
}

/// The total power of the exiled cards used to craft `permanent` (CR 702.167c), each as it is in exile with its own
/// characteristic-defining ability applied (the Mastercraft Raptor and Wretched Bonemass rulings), 0 for a card with none.
fn total_crafted_power(q: &dyn LayerQuery, permanent: ObjectId) -> i32 {
    used_to_craft(q.state(), permanent).into_iter().map(|c| q.chars_with_defined_pt(c).power.unwrap_or(0)).sum()
}

/// "[This]'s power is equal to the total power of the exiled cards used to craft it" (CR 604.3), a
/// characteristic-defining ability's apply. Mastercraft Raptor prints it.
pub fn power_of_total_crafted_power(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    chars.power = Some(total_crafted_power(q, source));
}

/// "[This]'s power and toughness are each equal to the total power of the exiled cards used to craft it" (CR 604.3), a
/// characteristic-defining ability's apply. Wretched Bonemass prints it.
pub fn power_and_toughness_of_total_crafted_power(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let total = total_crafted_power(q, source);
    chars.power = Some(total);
    chars.toughness = Some(total);
}

/// `exiled_cards_used_to_craft` from the state alone, for a characteristic-defining ability (CR 604.3), which reads the game
/// through the layers: the materials are linked to the craft card as it waited in exile (`Game::link_exiled`), and that card
/// became `permanent` as it returned.
pub fn used_to_craft(s: &GameState, permanent: ObjectId) -> Vec<ObjectId> {
    s.seats()
        .flat_map(|p| s.zone(Zone::exile(p)).iter().copied())
        .filter(|&id| {
            let o = s.obj(id);
            o.became.is_none() && !o.token && o.exiled.is_some_and(|link| s.obj(link.by).became == Some(permanent))
        })
        .collect()
}
