use cantrip_api::*;
use cantrip_mechanics::targets;
use cantrip_oracle as oracle;

/// "Artifacts, creatures, and/or lands you control": a permanent of any of the three types on the battlefield under the spell's
/// controller (CR 115.1, 109.4).
fn artifact_creature_or_land_you_control(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    (targets::ARTIFACT_CREATURE_OR_LAND.filter)(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Exile two target artifacts, creatures, and/or lands you control, then return those cards to the battlefield under your
/// control." Both are exiled before either returns (CR 608.2c) and return together, each as a new object (CR 400.7) under the
/// spell's controller, not its owner (CR 110.2a); a token exiled this way ceases to exist and does not return (CR 111.8).
/// Targets no longer legal as it resolves are left alone (CR 608.2b).
fn ghostly_flicker(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let returning: Vec<(ObjectId, PlayerId)> = g.exile_all(&targets::legal_objects(g, item)).into_iter().map(|card| (card, item.controller)).collect();
    g.put_all_onto_battlefield(&returning).map(|_| ())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[target(artifact_creature_or_land_you_control).between(2, 2)], ghostly_flicker),
    ..oracle::GHOSTLY_FLICKER
};
