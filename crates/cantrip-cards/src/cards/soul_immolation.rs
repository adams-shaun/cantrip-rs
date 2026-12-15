use cantrip_api::*;
use cantrip_mechanics::blight;
use cantrip_mechanics::effects::damage_each_opponent_and_each_creature_they_control;
use cantrip_oracle as oracle;

/// "X can't be greater than the greatest toughness among creatures you control" (CR 107.3a, 601.2b): read as X is announced, 0
/// with no creature. One that can't have -1/-1 counters put on it still counts; the blight then needs another (CR 701.68b).
fn greatest_toughness_you_control(q: &dyn Query, asker: &Asker, _: &[Target]) -> u32 {
    q.permanents_of(asker.controller)
        .into_iter()
        .filter(|&id| q.chars(id).is(CardType::Creature))
        .filter_map(|id| q.chars(id).toughness)
        .map(|t| t.max(0) as u32)
        .max()
        .unwrap_or(0)
}

/// "Soul Immolation deals X damage to each opponent and each creature they control" (CR 120.3, 107.3i): X the spell's, announced
/// with the additional cost, dealt to all of them together (CR 120.2).
fn damage_each_opponent_and_their_creatures(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    damage_each_opponent_and_each_creature_they_control(g, item, u32::from(item.x));
    Ok(())
}

pub static CARD: CardDef = CardDef {
    // "As an additional cost to cast this spell, blight X": X is announced though the mana cost has no {X} (CR 601.2b).
    additional_cost: Some(blight::cost_x()),
    x_rule: Some(XRule::AtMost(greatest_toughness_you_control)),
    spell: spell(&[], damage_each_opponent_and_their_creatures),
    ..oracle::SOUL_IMMOLATION
};
