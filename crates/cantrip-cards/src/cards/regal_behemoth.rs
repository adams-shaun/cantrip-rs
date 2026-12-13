use cantrip_api::*;
use cantrip_mechanics::triggers::THIS_ENTERS;
use cantrip_mechanics::{effects, mana};
use cantrip_oracle as oracle;

/// "While you're the monarch" (CR 726.1): a condition of the trigger event, not an intervening "if" (CR 603.4): asked as the
/// land is tapped and never again, the mana ability resolving at once (CR 605.4a).
fn you_are_the_monarch(q: &dyn Query, asker: &Asker) -> bool {
    q.state().player(asker.controller).monarch
}

/// "When this creature enters, you become the monarch." (CR 726.1)
/// "Whenever you tap a land for mana while you're the monarch, add an additional one mana of any color." A triggered mana
/// ability (CR 605.1b, 605.4a): it resolves at once, with no stack, the color chosen by its controller (CR 106.1a).
pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(THIS_ENTERS, effects::become_monarch, "When this creature enters, you become the monarch."),
        triggered(
            when(EventMask::TAPPED, mana::you_tap_a_land_for_mana),
            effects::add_one_mana_of_any_color,
            "Whenever you tap a land for mana while you're the monarch, add an additional one mana of any color.",
        )
        .only_if(you_are_the_monarch)
        .mana_ability(TriggeredMana::OneOfAnyColor),
    ],
    ..oracle::REGAL_BEHEMOTH
};
