use cantrip_api::*;
use cantrip_mechanics::{attach::equip, copy, triggers};
use cantrip_oracle as oracle;

/// "Create a token that's a copy of equipped creature, except the token isn't legendary. That token gains haste." (CR 707.2,
/// 707.9b, 111.1, 611.2a, 608.2c): the copiable values of the creature the Helm is attached to as the ability resolves - the one it
/// last equipped if the Helm has left (CR 608.2h, 113.7a: `attached_to` read raw), as it last existed if that creature has left
/// too - with the one stated exception. `copy::create_token_copy_with_haste` makes the token and gives every token made haste as one
/// instruction, a layer 6 effect and not a copiable value, so a copy of the token has none.
fn copy_equipped_creature(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(creature) = g.obj(item.object).attached_to else { return Ok(()) };
    let values = g.copiable_values(creature).nonlegendary();
    copy::create_token_copy_with_haste(g, item, values, Duration::Indefinite)?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            triggers::BEGINNING_OF_YOUR_COMBAT,
            copy_equipped_creature,
            "At the beginning of combat on your turn, create a token that's a copy of equipped creature, except the token isn't legendary. That token gains haste.",
        ),
        equip(mana("{5}"), "Equip {5}"),
    ],
    ..oracle::HELM_OF_THE_HOST
};
