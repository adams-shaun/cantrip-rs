use cantrip_api::*;
use cantrip_mechanics::effects::creatures_on_the_battlefield;
use cantrip_oracle as oracle;

/// "Destroy all nontoken creatures." (CR 701.8a, 608.2c, 101.4): every creature on the battlefield as the spell resolves,
/// whoever controls it, that is a card rather than a token (CR 111.1), destroyed at once; regeneration and indestructible
/// are the verb's business.
fn destroy_all_nontoken_creatures(g: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> {
    let doomed: Vec<ObjectId> = creatures_on_the_battlefield(g).into_iter().filter(|&id| !g.obj(id).token).collect();
    g.destroy_all(&doomed);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[], destroy_all_nontoken_creatures),
    ..oracle::HOUR_OF_RECKONING
};
