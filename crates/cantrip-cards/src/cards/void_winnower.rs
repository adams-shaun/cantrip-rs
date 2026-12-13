use cantrip_api::*;
use cantrip_oracle as oracle;

/// "Your opponents can't cast spells with even mana values. (Zero is even.)" (CR 101.2, 601.3, 202.3): a player other than the
/// permanent's controller may not cast a spell whose mana value is even, judged on the spell as it would be cast (a spell with
/// {X} may be begun if some X it could be announced with gives it an odd mana value, CR 601.3a) and again once its proposal is
/// complete (CR 601.6), its {X} as announced (CR 202.3e). A face-down spell's is 0 (CR 202.3a, 708.4).
fn opponents_cant_cast_even_mana_values(q: &dyn Query, asker: &Asker, caster: PlayerId, spell: ObjectId) -> bool {
    caster == asker.controller || q.mana_value(spell) % 2 == 1
}

/// "Your opponents can't block with creatures with even mana values." (CR 509.1b, 202.3): a creature controlled by an opponent
/// of this permanent's controller may block only if its mana value, as blockers are declared, is odd. The mana value of a
/// creature on the battlefield counts {X} as 0 (CR 202.3e) and a face-down one's is 0 (CR 202.3a, 708.2a).
fn opponents_cant_block_with_even_mana_values(q: &dyn Query, source: ObjectId, blocker: ObjectId, _attacker: ObjectId) -> bool {
    q.controller(blocker) == q.controller(source) || q.mana_value(blocker) % 2 == 1
}

pub static CARD: CardDef = CardDef {
    spell_rules: &[opponents_cant_cast_even_mana_values],
    block_rules: &[opponents_cant_block_with_even_mana_values],
    ..oracle::VOID_WINNOWER
};
