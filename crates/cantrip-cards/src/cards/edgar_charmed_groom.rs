use cantrip_api::*;
use cantrip_mechanics::statics::{other_of_subtype_you_control, plus_pt};
use cantrip_mechanics::triggers::{THIS_DIES, YOUR_UPKEEP};
use cantrip_mechanics::{effects, lands, tokens};
use cantrip_oracle as oracle;

/// "Create a 1/1 white and black Vampire creature token with lifelink and put a bloodline counter on Edgar Markov's Coffin. Then if
/// there are three or more bloodline counters on it, remove those counters and transform it" (CR 111, 122.1, 701.27g): the token,
/// then the counter, one sentence; the counters are counted as that sentence leaves them, whatever put them there, and the
/// transform does nothing if the Coffin has transformed since the ability was put on the stack. The ability has no instruction
/// after the transform that depends on it, so whether there were three is not read.
fn make_a_vampire_and_count(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    tokens::create(g, item.controller, &tokens::VAMPIRE_WHITE_BLACK_LIFELINK, 1)?;
    effects::counter_then_transform_at_three::<{ CounterKind::Bloodline as usize }>(g, item)?;
    Ok(())
}

pub static BACK: CardDef = CardDef {
    abilities: &[triggered(
        YOUR_UPKEEP,
        make_a_vampire_and_count,
        "At the beginning of your upkeep, create a 1/1 white and black Vampire creature token with lifelink and put a bloodline counter on Edgar Markov's Coffin. Then if there are three or more bloodline counters on it, remove those counters and transform it.",
    )],
    ..oracle::EDGAR_MARKOVS_COFFIN
};

/// "Other Vampires you control get +1/+1" (CR 613.4c, 205.3m), the type read through the words of the card's text (CR 612.2).
pub static CARD: CardDef = CardDef {
    statics: &[static_ability(
        Layer::PtModify,
        other_of_subtype_you_control::<{ lands::sub(Subtype::Vampire) }>,
        plus_pt::<1, 1>,
        "Other Vampires you control get +1/+1.",
    )],
    abilities: &[triggered(THIS_DIES, effects::return_it_transformed, "When Edgar dies, return it to the battlefield transformed under its owner's control.")],
    back: Some(&BACK),
    ..oracle::EDGAR_CHARMED_GROOM
};

pub static EXTRA: &[&CardDef] = &[&tokens::VAMPIRE_WHITE_BLACK_LIFELINK];
