use cantrip_api::*;
use cantrip_mechanics::tokens;
use cantrip_mechanics::triggers;
use cantrip_mechanics::effects;
use cantrip_oracle as oracle;

/// "At the beginning of each upkeep, create a 1/1 black and green Pest creature token with 'When this token dies, you gain
/// 1 life.'" (CR 503.1a, 111.1): for every player's upkeep, the token's creator being the ability's controller.
fn create_a_pest(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    tokens::create(g, item.controller, &tokens::PEST, 1)?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            triggers::EACH_UPKEEP,
            create_a_pest,
            "At the beginning of each upkeep, create a 1/1 black and green Pest creature token with \"When this token dies, you gain 1 life.\"",
        ),
        ability(life(10), effects::untap_all_lands_you_control, "Pay 10 life: Untap all lands you control. Activate only once each turn.").once_each_turn(),
    ],
    ..oracle::BELEDROS_WITHERBLOOM
};

pub static EXTRA: &[&CardDef] = &[&tokens::PEST];
