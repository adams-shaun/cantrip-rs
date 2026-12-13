use cantrip_api::*;
use cantrip_mechanics::{overload, targets};
use cantrip_oracle as oracle;

/// "Target creature you control gains protection from each color until end of turn." Overloaded (CR 702.96a-b) it has no
/// target and every creature its caster controls as it resolves gains it, together (CR 611.2c, one instruction): the
/// creatures are fixed as it resolves, a creature that enters later gains nothing. "Protection from each color" is
/// protection from white, blue, black, red and green (CR 702.16h); colorless is not a color (CR 105.2c).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let creatures = overload::affected(g, item, |chars, controller| chars.is(CardType::Creature) && controller == item.controller);
    let each_color = Color::ALL.into_iter().fold(ColorSet::NONE, ColorSet::with);
    instruction(g, |g| {
        for id in creatures {
            g.add_effect(item.object, id, EffectKind::Protection(each_color), Duration::EndOfTurn);
        }
    });
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::CREATURE_YOU_CONTROL], effect),
    overload: Some(mana("{4}{C}")),
    ..oracle::ELDRITCH_IMMUNITY
};
