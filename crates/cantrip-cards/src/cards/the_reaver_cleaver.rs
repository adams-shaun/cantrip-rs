use cantrip_api::*;
use cantrip_mechanics::attach::{attached_object, equip};
use cantrip_mechanics::statics::{grant_delayed_ability, have_trample, plus_pt};
use cantrip_mechanics::tokens;
use cantrip_mechanics::triggers::DEALS_COMBAT_DAMAGE_TO_PLAYER_OR_PLANESWALKER;
use cantrip_oracle as oracle;

const GRANTED: &str = "Whenever this creature deals combat damage to a player or planeswalker, create that many Treasure tokens.";

/// "Create that many Treasure tokens" (CR 111.10a, 510.2): as many as the damage that creature dealt to that player or
/// planeswalker, the amount the trigger matched (`.damage_amount()`: what was really dealt, after prevention or doubling),
/// all in one event. "You" is the creature's controller (CR 113.8, 603.3a).
fn create_that_many_treasures(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    tokens::create_by_rule(g, item.controller, &tokens::TREASURE, item.matched_damage_amount(), false)?;
    Ok(())
}

/// "Equipped creature ... has trample and [the ability]" (CR 613.1f, 113.6): both are abilities, one effect in one layer.
fn have_trample_and_the_treasure_ability(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    have_trample(view, source, chars);
    grant_delayed_ability(view, source, chars);
}

pub static CARD: CardDef = CardDef {
    abilities: &[equip(mana("{3}"), "Equip {3}")],
    // The equipped creature's own ability: its controller makes the Treasures.
    delayed: &[triggered(DEALS_COMBAT_DAMAGE_TO_PLAYER_OR_PLANESWALKER, create_that_many_treasures, GRANTED).damage_amount()],
    statics: &[
        static_ability(
            Layer::Ability,
            attached_object,
            have_trample_and_the_treasure_ability,
            "Equipped creature gets +1/+1 and has trample and \"Whenever this creature deals combat damage to a player or planeswalker, create that many Treasure tokens.\"",
        ),
        static_ability(
            Layer::PtModify,
            attached_object,
            plus_pt::<1, 1>,
            "Equipped creature gets +1/+1 and has trample and \"Whenever this creature deals combat damage to a player or planeswalker, create that many Treasure tokens.\"",
        )
        .continues(),
    ],
    ..oracle::THE_REAVER_CLEAVER
};

pub static EXTRA: &[&CardDef] = &[&tokens::TREASURE];
