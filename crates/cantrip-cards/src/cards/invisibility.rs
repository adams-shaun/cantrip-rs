use cantrip_api::*;
use cantrip_mechanics::targets;
use cantrip_oracle as oracle;

/// "Enchanted creature can't be blocked except by Walls." (CR 604.1).
fn enchanted_creature_cant_be_blocked_rule(
    q: &dyn Query,
    source: ObjectId,
    blocker: ObjectId,
    attacker: ObjectId,
) -> bool {
    !(q.state().obj(source).attached_to == Some(attacker)
        && !(q.chars(blocker).has_subtype(q.words(source).subtype(Subtype::Wall))))
}

pub static CARD: CardDef = CardDef {
    block_rules: &[enchanted_creature_cant_be_blocked_rule],
    enchant: Some(targets::CREATURE),
    ..oracle::INVISIBILITY
};
