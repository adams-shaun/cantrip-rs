use cantrip_api::*;
use cantrip_mechanics::triggers;
use cantrip_oracle as oracle;

/// "Creature spells you cast with power 4 or greater cost {2} less to cast." (CR 601.2f, 118.7a): asked of the spell's own
/// characteristics as it is cast - the power it has as a spell on the stack (a `*` set by a characteristic-defining ability,
/// CR 604.3, a face-down 2/2, CR 708.4), never counters or effects it will have once on the battlefield (the ruling of
/// 2018-07-13) - for its controller's spells only, and the generic part of the total cost only.
fn big_creature_spells_cost_2_less(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    let Costed::Spell(spell) = costed else { return CostDelta::NONE };
    if player != q.controller(source) {
        return CostDelta::NONE;
    }
    let chars = q.chars(spell);
    if chars.is(CardType::Creature) && chars.power.is_some_and(|p| p >= 4) { CostDelta::less(2) } else { CostDelta::NONE }
}

/// "Whenever Goreclaw attacks, each creature you control with power 4 or greater gets +1/+1 and gains trample until end of
/// turn." (CR 611.2c, 608.2h): the creatures, Goreclaw included, whose power is 4 or greater as the ability resolves (the
/// rulings of 2018-07-13), collected once for both halves, which are one instruction (CR 613.6); no creature that comes under
/// your control later, and none whose power falls later, changes.
fn big_creatures_get_pump_and_trample(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let creatures: Vec<ObjectId> = g
        .permanents_of(item.controller)
        .into_iter()
        .filter(|&id| {
            let c = g.chars(id);
            c.is(CardType::Creature) && c.power.is_some_and(|p| p >= 4)
        })
        .collect();
    instruction(g, |g| {
        for &id in &creatures {
            g.add_effect(item.object, id, EffectKind::AddKeywords(Keywords::of(&[Keyword::Trample])), Duration::EndOfTurn);
        }
        for &id in &creatures {
            cantrip_mechanics::pump(g, item.object, id, 1, 1);
        }
    });
    Ok(())
}

pub static CARD: CardDef = CardDef {
    cost_changes: &[big_creature_spells_cost_2_less],
    abilities: &[triggered(
        triggers::THIS_ATTACKS,
        big_creatures_get_pump_and_trample,
        "Whenever Goreclaw attacks, each creature you control with power 4 or greater gets +1/+1 and gains trample until end of turn.",
    )],
    ..oracle::GORECLAW_TERROR_OF_QAL_SISMA
};
