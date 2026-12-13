use cantrip_api::*;
use cantrip_oracle as oracle;

/// "You may cast artifact spells as though they had flash" (CR 601.3b, 702.8a): its controller's, from whatever zone
/// something lets them cast the card from, the spell judged as the face that would be cast (CR 601.3e). A land is never cast
/// (CR 305.1), so an artifact land is not affected (the ruling). Flash is a core keyword.
fn artifact_you_cast(q: &dyn Query, asker: &Asker, spell: ObjectId, caster: PlayerId) -> bool {
    caster == asker.controller && q.chars(spell).is(CardType::Artifact)
}

pub static CARD: CardDef = CardDef { flash_rules: &[artifact_you_cast], ..oracle::SHIMMER_MYR };
