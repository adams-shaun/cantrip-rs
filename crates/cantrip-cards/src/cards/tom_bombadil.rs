use cantrip_api::*;
use cantrip_mechanics::library;
use cantrip_mechanics::triggers::FINAL_CHAPTER_ABILITY_OF_YOUR_SAGA_RESOLVES;
use cantrip_oracle as oracle;

/// "As long as there are four or more lore counters among Sagas you control" (CR 604.2, 611.3a, 715.3): the lore counters on the
/// Sagas the source's controller controls on the battlefield, each judged as the layers before this one leave it, added together
/// (four on one Saga, or two on each of two). Asked again whenever characteristics are computed.
fn four_lore_counters_among_your_sagas(q: &dyn LayerQuery, source: ObjectId) -> bool {
    let state = q.state();
    let you = state.obj(source).controller;
    let lore: i32 = state
        .battlefield()
        .iter()
        .filter(|&&id| state.obj(id).controller == you && q.chars(id).has_subtype(Subtype::Saga))
        .map(|&id| state.obj(id).counters(CounterKind::Lore))
        .sum();
    lore >= 4
}

/// "Tom Bombadil has hexproof and indestructible" (CR 604.1) as a static ability's `affects`: only the source, and only while
/// the lore counters among its controller's Sagas are four or more.
fn itself_with_four_lore_counters_among_your_sagas(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    source == affected && four_lore_counters_among_your_sagas(q, source)
}

/// "... has hexproof and indestructible" (CR 702.11, 702.12, layer 6): both in the one effect.
fn have_hexproof_and_indestructible(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.keywords = chars.keywords.with(Keyword::Hexproof).with(Keyword::Indestructible);
}

fn is_saga(q: &dyn Query, card: ObjectId) -> bool {
    q.chars(card).has_subtype(Subtype::Saga)
}

/// "Reveal cards from the top of your library until you reveal a Saga card. Put that card onto the battlefield and the rest on the
/// bottom of your library in a random order" (CR 701.20, 401.4). A card in the library has only its front face's characteristics
/// (CR 712.6a). A library holding no Saga card is revealed whole and put back in a random order.
fn reveal_until_saga(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let (found, rest) = library::reveal_until(g, you, &is_saga);
    if let Some(card) = found {
        g.put_onto_battlefield(card, you, false)?;
    }
    library::rest_to_bottom_in_random_order(g, you, &rest);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        FINAL_CHAPTER_ABILITY_OF_YOUR_SAGA_RESOLVES,
        reveal_until_saga,
        "Whenever the final chapter ability of a Saga you control resolves, reveal cards from the top of your library until you reveal a Saga card. Put that card onto the battlefield and the rest on the bottom of your library in a random order. This ability triggers only once each turn.",
    )
    .triggers_each_turn(1)],
    statics: &[static_ability(
        Layer::Ability,
        itself_with_four_lore_counters_among_your_sagas,
        have_hexproof_and_indestructible,
        "As long as there are four or more lore counters among Sagas you control, Tom Bombadil has hexproof and indestructible.",
    )],
    ..oracle::TOM_BOMBADIL
};
