use cantrip_api::*;
use cantrip_mechanics::vivid;
use cantrip_oracle as oracle;

/// "You may spend mana as though it were mana of any color." (CR 609.4b): its controller, for every payment - a spell, an
/// ability, any other mana cost - and colorless mana too. It changes no cost and no restriction on the mana, and not what mana
/// was spent (the Mycosynth Lattice rulings, which the same words carry).
fn controller_pays_any_color(_: &dyn Query, asker: &Asker, spending: &SpendingAsked) -> AnyMana {
    if spending.player == asker.controller {
        AnyMana::Color
    } else {
        AnyMana::No
    }
}

/// "{5}, {T}: Draw a card for each color among permanents you control." (CR 105.2): each color once however many permanents
/// have it, colorless none, counted as the ability resolves, so at most five cards.
fn draw_for_colors(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let colors = vivid::count(g, item.controller);
    g.draw(item.controller, colors as u32);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        mana_ability(TAP, add_n(Mana::C, 5), "{T}: Add {C}{C}{C}{C}{C}."),
        ability(cost("{5}").and(TAP), draw_for_colors, "{5}, {T}: Draw a card for each color among permanents you control."),
    ],
    spend_any_mana: &[controller_pays_any_color],
    ..oracle::CHROMATIC_ORRERY
};
