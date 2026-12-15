use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

/// "At the beginning of your upkeep, sacrifice this enchantment unless you pay 2 life." (CR 608.2c, 701.21a, 118.1, 119.4).
fn sacrifice_unless_pay_2_life(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::sacrifice_this_unless_pay(g, item, Cost::pay_life(2))
}

/// "Destroy all untapped creatures that didn't attack this turn, except for creatures that couldn't attack." Untapped is read as
/// the ability resolves (CR 608.2h); a creature that attacked did attack even if untapped since; "couldn't attack" is the
/// history's record of the declaration of attackers (CR 508.1). Every player's creatures, destroyed together (CR 701.8a).
fn destroy_untapped_that_could_have_attacked(g: &mut dyn Game, _item: &StackItem) -> Result<(), Suspend> {
    let history = g.history();
    let doomed: Vec<ObjectId> = g
        .state()
        .battlefield()
        .iter()
        .copied()
        .filter(|&c| {
            g.chars(c).is(CardType::Creature)
                && !g.state().obj(c).tapped
                && !history.attacked_this_turn(c)
                && history.could_attack_this_turn(c)
        })
        .collect();
    g.destroy_all(&doomed);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            triggers::YOUR_UPKEEP,
            sacrifice_unless_pay_2_life,
            "At the beginning of your upkeep, sacrifice this enchantment unless you pay 2 life.",
        ),
        triggered(
            triggers::EACH_END_STEP,
            destroy_untapped_that_could_have_attacked,
            "At the beginning of the end step, destroy all untapped creatures that didn't attack this turn, except for creatures that couldn't attack.",
        ),
    ],
    ..oracle::SEASON_OF_THE_WITCH
};
