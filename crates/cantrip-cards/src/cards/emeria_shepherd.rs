use cantrip_api::*;
use cantrip_mechanics::triggers::LANDFALL_ABOUT_THAT_LAND;
use cantrip_mechanics::{choose, targets};
use cantrip_oracle as oracle;

const HAND: u8 = 0;
const BATTLEFIELD: u8 = 1;
const NEITHER: u8 = 2;

/// "You may return target nonland permanent card from your graveyard to your hand. If that land is a Plains, you may return that
/// nonland permanent card to the battlefield instead." (CR 608.2b, 608.2h, 612): asked as the ability resolves, and only if the
/// target is still legal. The controller chooses the hand, the battlefield (offered only if the land was a Plains) or neither;
/// whether it was a Plains is read from the land's last known characteristics if it has left (CR 608.2h), in this ability's
/// words (a text change may change "Plains"). A returned Aura chooses what it enchants as it enters (CR 303.4f), by the engine.
fn landfall(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(card) = targets::object(g, item, 0) else { return Ok(()) };
    let plains = g.words(item.object).subtype(Subtype::Plains);
    let on_plains = matches!(item.subject, Target::Object(land) if g.chars(land).has_subtype(plains));
    let mut options = vec![HAND];
    if on_plains {
        options.push(BATTLEFIELD);
    }
    options.push(NEITHER);
    let this = g.card_id(&CARD);
    let labels = options.iter().map(|&i| Label::Card(this, i)).collect();
    match options[choose::one_of(g, item.controller, item.object, labels)? as usize] {
        HAND => {
            g.return_to_hand(&[card]);
        }
        BATTLEFIELD => {
            g.put_onto_battlefield(card, item.controller, false)?;
        }
        _ => {}
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        LANDFALL_ABOUT_THAT_LAND,
        landfall,
        "Landfall \u{2014} Whenever a land you control enters, you may return target nonland permanent card from your graveyard to your hand. If that land is a Plains, you may return that nonland permanent card to the battlefield instead.",
    )
    .targets(&[targets::NONLAND_PERMANENT_CARD_IN_YOUR_GRAVEYARD])],
    labels: &["Return it to your hand", "Return it to the battlefield instead", "Don't return it"],
    ..oracle::EMERIA_SHEPHERD
};
