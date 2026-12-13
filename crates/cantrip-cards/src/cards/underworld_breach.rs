use cantrip_api::*;
use cantrip_mechanics::escape;
use cantrip_oracle as oracle;

/// "Each nonland card in your graveyard has escape. The escape cost is equal to the card's mana cost plus exile three
/// other cards from your graveyard" (CR 702.138a, 113.6, 604): for the cards in its controller's graveyard that have a
/// mana cost, cast by that controller. "Nonland card" is judged as the spell it would be cast as (`q` reads it as that
/// face): only those characteristics are evaluated to see whether it may be cast, the continuous effects that would apply
/// to them included (CR 601.3e, 716.3a, 709.3a), so the Adventure of a land card, Lindblum, Industrial Regency's instant
/// Mage Siege, escapes (as Lier, Disciple of the Drowned's ruling flashes back Stomp). The cost is that face's.
fn escape_cost(q: &dyn Query, asker: &Asker, card: ObjectId, caster: PlayerId) -> Option<Cost> {
    if caster != asker.controller || q.obj(card).owner != asker.controller {
        return None;
    }
    let c = q.chars(card);
    let def = q.card(c.card);
    if c.is(CardType::Land) || !def.has_cost {
        return None;
    }
    Some(escape::cost(def.cost, 3))
}

pub static CARD: CardDef = CardDef {
    granted_ways: &[escape::granted(escape_cost)],
    abilities: &[triggered(cantrip_mechanics::triggers::EACH_END_STEP, cantrip_mechanics::effects::sacrifice_self, "At the beginning of the end step, sacrifice this enchantment.")],
    ..oracle::UNDERWORLD_BREACH
};
