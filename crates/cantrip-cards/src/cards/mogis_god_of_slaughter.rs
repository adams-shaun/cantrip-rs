use cantrip_api::*;
use cantrip_mechanics::{devotion, effects, select, triggers};
use cantrip_oracle as oracle;

/// "Mogis deals 2 damage to that player unless they sacrifice a creature of their choice" (CR 118.12, 701.21a, 608.2c-d): the
/// opponent whose upkeep it is (the trigger's subject, fixed as it triggered) may sacrifice one creature, or none; one who
/// can't, or won't, is dealt 2 damage by Mogis - as it last existed if it has left (CR 608.2h), so the source is `item.object`.
fn damage_unless_sacrifices_a_creature(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.subject.player() else { return Ok(()) };
    let sacrificed = effects::may_sacrifice(g, player, item.object, select::creature_permanents(select::up_to(1)))?;
    if sacrificed.is_empty() {
        g.damage(item.object, Target::Player(player), 2);
    }
    Ok(())
}

/// Indestructible is the content's keyword. The God's abilities work on the battlefield whether or not it is a creature (its
/// rulings). Devotion to black and red counts a symbol of either color once, a hybrid of both once (the ruling of 2020-01-24).
pub static CARD: CardDef = CardDef {
    statics: &[devotion::not_a_creature_below::<{ (1 << Color::Black as u8) | (1 << Color::Red as u8) }, 7>(
        "As long as your devotion to black and red is less than seven, Mogis isn't a creature.",
    )],
    abilities: &[triggered(
        triggers::EACH_OPPONENTS_UPKEEP,
        damage_unless_sacrifices_a_creature,
        "At the beginning of each opponent's upkeep, Mogis deals 2 damage to that player unless they sacrifice a creature of their choice.",
    )],
    ..oracle::MOGIS_GOD_OF_SLAUGHTER
};
