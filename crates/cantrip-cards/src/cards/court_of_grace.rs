use cantrip_api::*;
use cantrip_mechanics::{effects, tokens, triggers::{THIS_ENTERS, YOUR_UPKEEP}};
use cantrip_oracle as oracle;

/// "Create a 1/1 white Spirit creature token with flying. If you're the monarch, create a 4/4 white Angel creature token
/// with flying instead." (CR 726.1): "if you're the monarch" is not an intervening "if" (CR 603.4), so it is asked
/// as the ability resolves, and exactly one of the two tokens is made.
fn create_a_spirit_or_when_monarch_an_angel(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if g.state().player(item.controller).monarch {
        tokens::create(g, item.controller, &tokens::WHITE_FLYING_ANGEL, 1)?;
    } else {
        tokens::create(g, item.controller, &tokens::WHITE_FLYING_SPIRIT, 1)?;
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(THIS_ENTERS, effects::become_monarch, "When this enchantment enters, you become the monarch."),
        triggered(
            YOUR_UPKEEP,
            create_a_spirit_or_when_monarch_an_angel,
            "At the beginning of your upkeep, create a 1/1 white Spirit creature token with flying. If you're the monarch, create a 4/4 white Angel creature token with flying instead.",
        ),
    ],
    ..oracle::COURT_OF_GRACE
};

pub static EXTRA: &[&CardDef] = &[&tokens::WHITE_FLYING_SPIRIT, &tokens::WHITE_FLYING_ANGEL];
