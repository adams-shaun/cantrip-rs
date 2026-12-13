use cantrip_api::*;
use cantrip_mechanics::statics;
use cantrip_oracle as oracle;

/// "Each instant and sorcery card in your graveyard has flashback. The flashback cost is equal to that card's mana cost."
/// (CR 702.34a). The card is judged as the spell it would be cast as (`q` reads it as that face): only those characteristics
/// are evaluated to see whether it may be cast, the continuous effects that would apply to them included (CR 601.3e, 716.3a,
/// 709.3a), so Bonecrusher Giant's Adventure Stomp is flashed back and the Giant itself is not (Lier's ruling); the cost is
/// that face's.
fn flashback_for_its_mana_cost(q: &dyn Query, asker: &Asker, card: ObjectId, player: PlayerId) -> Option<Cost> {
    let c = q.chars(card);
    let def = q.card(c.card);
    (player == asker.controller && (c.is(CardType::Instant) || c.is(CardType::Sorcery)) && def.has_cost).then(|| Cost::mana(def.cost))
}

pub static CARD: CardDef = CardDef {
    statics: &[static_ability(Layer::Ability, statics::spells, statics::cant_be_countered, "Spells can't be countered.").everywhere()],
    granted_ways: &[GrantedWay { text: "Flashback", flashback: true, cost: flashback_for_its_mana_cost, ..GrantedWay::CAST }],
    ..oracle::LIER_DISCIPLE_OF_THE_DROWNED
};
