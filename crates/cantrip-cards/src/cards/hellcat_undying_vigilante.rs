use cantrip_api::*;
use cantrip_mechanics::effects;
use cantrip_mechanics::triggers::THIS_DIES;
use cantrip_oracle as oracle;

/// "When Hellcat dies, return her to the battlefield under her owner's control with a +1/+1 counter on her. She loses all
/// abilities and gains haste." The card it became in the graveyard, if it is still there (CR 400.7), enters with the counter
/// (CR 122.6). The effect is on the new object, with no duration, so it lasts as long as she stays on the battlefield
/// (CR 611.2a); one effect (CR 613.6): in layer 6 she loses all abilities, her own haste and this trigger among them, and
/// then gains haste, its later part (CR 613.1f), so she does not return a second time. Each card of a merged permanent returns together, each
/// with its counter and each changed so (CR 731.3c).
fn return_changed(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    // "She" is the permanent returned: a card kept from entering (Grafdigger's Cage, CR 101.2) or sent elsewhere (Containment
    // Priest, CR 614.1c) gets neither change where it is.
    let returned = effects::return_what_it_became(g, item.object, false, &[(CounterKind::PlusOne, 1)])?;
    if returned.is_empty() {
        return Ok(());
    }
    g.end_sentence();
    // "She loses all abilities and gains haste": one instruction, and so one effect (CR 613.6).
    instruction(g, |g| {
        for &hellcat in &returned {
            g.add_effect(item.object, hellcat, EffectKind::LoseAllAbilities, Duration::Indefinite);
            g.add_effect(item.object, hellcat, EffectKind::AddKeywords(Keywords::of(&[Keyword::Haste])), Duration::Indefinite);
        }
    });
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        THIS_DIES,
        return_changed,
        "When Hellcat dies, return her to the battlefield under her owner's control with a +1/+1 counter on her. She loses all abilities and gains haste.",
    )],
    ..oracle::HELLCAT_UNDYING_VIGILANTE
};
