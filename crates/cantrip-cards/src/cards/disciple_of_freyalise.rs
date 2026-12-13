use cantrip_api::*;
use cantrip_mechanics::{effects, history, mana, select, triggers};
use cantrip_oracle as oracle;

/// "When this creature enters, you may sacrifice another creature. If you do, you gain X life and draw X cards, where X is that
/// creature's power." (CR 701.21a, 608.2h): the sacrifice is a choice made as the ability resolves, so declining is the empty
/// answer; X is the creature's power as it last existed on the battlefield (the ruling), none for a negative one. "If you do" is
/// a creature actually sacrificed.
fn may_sacrifice_another_creature_to_gain_life_and_draw(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let rule = select::another_creature_permanents(select::up_to(1));
    let Some(&card) = effects::may_sacrifice(g, you, item.object, rule)?.objects().first() else { return Ok(()) };
    let x = history::power_of_sacrificed_permanent(g, card).max(0);
    g.gain_life(you, x);
    g.draw(you, x as u32);
    Ok(())
}

/// Garden of Freyalise, the back face, played as a land (CR 712.9): "As this land enters, you may pay 3 life. If you don't, it
/// enters tapped. {T}: Add {G}."
pub static BACK: CardDef = CardDef {
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")],
    enters: Some(mana::enters_tapped_unless_pay_three_life),
    ..oracle::GARDEN_OF_FREYALISE
};

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::THIS_ENTERS,
        may_sacrifice_another_creature_to_gain_life_and_draw,
        "When this creature enters, you may sacrifice another creature. If you do, you gain X life and draw X cards, where X is that creature's power.",
    )],
    back: Some(&BACK),
    ..oracle::DISCIPLE_OF_FREYALISE
};
