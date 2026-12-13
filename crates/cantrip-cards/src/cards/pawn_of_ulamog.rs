use cantrip_api::*;
use cantrip_mechanics::effects::ask_may;
use cantrip_mechanics::{tokens, triggers};
use cantrip_oracle as oracle;

const ASK: Question = Question::new(
    "CreateToken",
    "create a 0/1 colorless Eldrazi Spawn token?",
    "A 0/1 colorless Eldrazi Spawn creature token with \"Sacrifice this token: Add {C}.\"",
    "Create an Eldrazi Spawn",
    "Don't",
);

/// "you may create a 0/1 colorless Eldrazi Spawn creature token." (CR 603.5, 608.2d, 701.7a): its controller chooses as the
/// ability resolves, and the token is theirs. The token's own sacrifice ability is its shared definition's.
fn may_create_an_eldrazi_spawn(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if ask_may(g, item.controller, item.object, Purpose::Ask(&ASK))? {
        tokens::create_an_eldrazi_spawn(g, item)?;
    }
    Ok(())
}

/// "Whenever this creature or another nontoken creature you control dies" (CR 700.4, 603.10a): one trigger for each
/// such creature dying at once, Pawn itself included whatever it is.
pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::THIS_OR_ANOTHER_NONTOKEN_CREATURE_YOU_CONTROL_DIES,
        may_create_an_eldrazi_spawn,
        "Whenever this creature or another nontoken creature you control dies, you may create a 0/1 colorless Eldrazi Spawn creature token. It has \"Sacrifice this token: Add {C}.\"",
    )],
    ..oracle::PAWN_OF_ULAMOG
};

pub static EXTRA: &[&CardDef] = &[&tokens::ELDRAZI_SPAWN];
