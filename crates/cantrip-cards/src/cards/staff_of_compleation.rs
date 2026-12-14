use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

/// "Target permanent you own" (CR 108.3): the owner, not the controller, so a permanent of yours another player controls
/// is a legal target and one you control and another player owns is not. A token's owner is the player who
/// created it (CR 111.2).
fn permanent_you_own(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if targets::permanent(q, id) && q.state().obj(id).owner == asker.controller)
}

/// "{T}, Pay 3 life: Proliferate." (CR 701.34a.)
fn proliferate(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.proliferate(item.controller, item.object)
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        // "Destroy target permanent you own": it can be regenerated (CR 701.8c).
        ability(TAP.and(life(1)), effects::destroy_first_target, "{T}, Pay 1 life: Destroy target permanent you own.").targets(&[target(permanent_you_own)]),
        // A mana ability (CR 605.1a): no target, and it adds mana.
        mana_ability(TAP.and(life(2)), add_any_color(1), "{T}, Pay 2 life: Add one mana of any color."),
        ability(TAP.and(life(3)), proliferate, "{T}, Pay 3 life: Proliferate."),
        ability(TAP.and(life(4)), |g, item| effects::draw(g, item, 1), "{T}, Pay 4 life: Draw a card."),
        ability(cost("{5}"), effects::untap_self, "{5}: Untap this artifact."),
    ],
    ..oracle::STAFF_OF_COMPLEATION
};
