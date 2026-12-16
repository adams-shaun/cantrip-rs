use cantrip_api::*;
use cantrip_oracle as oracle;

/// "This creature can't be blocked except by Walls and/or creatures with flying." (CR 604.1).
fn creature_cant_be_blocked_except_rule(
    q: &dyn Query,
    source: ObjectId,
    blocker: ObjectId,
    attacker: ObjectId,
) -> bool {
    !(attacker == source
        && !((q.chars(blocker).has_subtype(q.words(source).subtype(Subtype::Wall))
            || (q.chars(blocker).is(CardType::Creature)
                && q.chars(blocker).keywords.has(Keyword::Flying)))))
}

pub static CARD: CardDef = CardDef {
    block_rules: &[creature_cant_be_blocked_except_rule],
    ..oracle::ELVEN_RIDERS
};
