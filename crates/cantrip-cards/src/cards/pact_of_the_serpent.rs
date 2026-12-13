use cantrip_api::*;
use cantrip_mechanics::{chosen_type, targets};
use cantrip_oracle as oracle;

/// "Choose a creature type. Target player draws X cards and loses X life, where X is the number of creatures they
/// control of the chosen type." The caster chooses the type as the spell resolves (CR 608.2d), after the target was
/// chosen as it was cast; X is the target player's creatures of that type, counted once, after the choice (CR 608.2h,
/// the card's ruling), so only creatures count - a noncreature permanent with the type does not. Draws, then loses life
/// (CR 121.2, 119.3), the same X whatever became of the draws.
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = targets::player(g, item, 0) else { return Ok(()) };
    let chosen = chosen_type::creature_type_now(g, item.controller, item.object)?;
    let x = g
        .permanents_of(player)
        .into_iter()
        .filter(|&id| {
            let c = g.chars(id);
            c.is(CardType::Creature) && c.has_subtype(chosen)
        })
        .count() as u32;
    g.draw(player, x);
    g.lose_life(player, x as i32);
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[targets::PLAYER], effect), ..oracle::PACT_OF_THE_SERPENT };
