use cantrip_api::*;
use cantrip_mechanics::statics::{have_flying, have_indestructible, plus_pt, your_creatures};
use cantrip_mechanics::{effects, sacrifice_chosen, triggers};
use cantrip_oracle as oracle;

/// "At the beginning of your upkeep, sacrifice a creature. If you can't, sacrifice this artifact." (CR 101.3, 701.21a): the
/// artifact is sacrificed only when no creature was (a creature you control that can't be sacrificed counts as none, CR 101.2).
fn sacrifice_a_creature_or_this(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let sacrificed = sacrifice_chosen(g, item.controller, item.object, 1, |c| c.is(CardType::Creature))?;
    if sacrificed.is_empty() {
        effects::sacrifice_self(g, item)?;
    }
    Ok(())
}

/// "... have flying and indestructible" (CR 702.9, 702.12, layer 6): one effect, so one static ability.
fn have_flying_and_indestructible(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    have_flying(q, source, chars);
    have_indestructible(q, source, chars);
}

pub static CARD: CardDef = CardDef {
    statics: &[
        static_ability(Layer::Ability, your_creatures, have_flying_and_indestructible, "Creatures you control get +1/+1 and have flying and indestructible."),
        static_ability(Layer::PtModify, your_creatures, plus_pt::<1, 1>, "Creatures you control get +1/+1 and have flying and indestructible.").continues(),
    ],
    abilities: &[triggered(
        triggers::YOUR_UPKEEP,
        sacrifice_a_creature_or_this,
        "At the beginning of your upkeep, sacrifice a creature. If you can't, sacrifice this artifact.",
    )],
    ..oracle::ELDRAZI_MONUMENT
};
