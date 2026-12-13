use cantrip_api::*;
use cantrip_mechanics::firebending;
use cantrip_oracle as oracle;

/// Whether `card` is one of the cards "in your graveyard" "during your turn" whose caster is Iroh's controller.
fn yours_on_your_turn(q: &dyn Query, asker: &Asker, card: ObjectId, caster: PlayerId) -> bool {
    let you = asker.controller;
    caster == you && q.state().turn.active == you && q.obj(card).owner == you
}

/// "During your turn, each non-Lesson instant and sorcery card in your graveyard has flashback. The flashback cost is
/// equal to that card's mana cost" (CR 702.34a, 113.6, 604). A card with no mana cost has a flashback cost that can't be
/// paid (CR 118.6), so it is not cast this way. The card is judged as the spell it would be cast as (`q` reads it as that
/// face, a split card's half or an Adventure): only those characteristics are evaluated to see whether it may be cast, the
/// continuous effects that would apply to them included (CR 601.3e, 716.3a, 709.3a; Lier, Disciple of the Drowned's ruling:
/// Stomp is flashed back, Bonecrusher Giant is not). The cost is that face's.
fn flashback_for_its_mana_cost(q: &dyn Query, asker: &Asker, card: ObjectId, caster: PlayerId) -> Option<Cost> {
    let c = q.chars(card);
    let def = q.card(c.card);
    (yours_on_your_turn(q, asker, card, caster) && (c.is(CardType::Instant) || c.is(CardType::Sorcery)) && !c.has_subtype(Subtype::Lesson) && def.has_cost)
        .then(|| Cost::mana(def.cost))
}

/// "During your turn, each Lesson card in your graveyard has flashback {1}" (CR 702.34a), judged as the spell it would be
/// cast as (CR 601.3e).
fn flashback_for_one(q: &dyn Query, asker: &Asker, card: ObjectId, caster: PlayerId) -> Option<Cost> {
    (yours_on_your_turn(q, asker, card, caster) && q.chars(card).has_subtype(Subtype::Lesson)).then(|| Cost::mana(ManaCost { generic: 1, ..ManaCost::ZERO }))
}

pub static CARD: CardDef = CardDef {
    abilities: &[firebending::trigger::<2>("Firebending 2")],
    granted_ways: &[
        GrantedWay { text: "Flashback equal to its mana cost", cost: flashback_for_its_mana_cost, flashback: true, ..GrantedWay::CAST },
        GrantedWay { text: "Flashback {1}", cost: flashback_for_one, flashback: true, ..GrantedWay::CAST },
    ],
    ..oracle::IROH_GRAND_LOTUS
};
