use cantrip_api::*;
use cantrip_mechanics::ninjutsu;
use cantrip_mechanics::triggers::subtype_you_control_deal_combat_damage_to_player;
use cantrip_mechanics::{effects, lands};
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    abilities: &[
        ninjutsu::ninjutsu(mana("{U}{B}"), "Ninjutsu {U}{B} ({U}{B}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand tapped and attacking.)"),
        // One trigger for each Ninja that deals combat damage to a player, itself included (CR 510.2, 603.2), read through
        // the words of this card's text (CR 612). Damage that destroys this triggers it too: it is still on the battlefield right
        // after the damage, until state-based actions are checked (CR 603.10, 704.3).
        // The draw is mandatory (CR 121.1).
        triggered(
            when_asked(EventMask::DAMAGE, subtype_you_control_deal_combat_damage_to_player::<{ lands::sub(Subtype::Ninja) }>),
            |g, item| effects::draw(g, item, 1),
            "Whenever a Ninja you control deals combat damage to a player, draw a card.",
        ),
    ],
    ..oracle::INGENIOUS_INFILTRATOR
};
