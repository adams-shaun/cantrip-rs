use cantrip_api::*;
use cantrip_mechanics::library::reveal_top_to_hand;
use cantrip_mechanics::ninjutsu::commander_ninjutsu;
use cantrip_mechanics::triggers::subtype_you_control_deal_combat_damage_to_player;
use cantrip_mechanics::lands;
use cantrip_oracle as oracle;

/// "Reveal the top card of your library and put that card into your hand. Each opponent loses life equal to that card's
/// mana value." (CR 701.20, 119.3): the value is the card's as it was revealed (CR 608.2h), 0 for a land and for X in a
/// library (CR 107.3g); nothing happens from an empty library.
fn reveal_and_drain(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(value) = reveal_top_to_hand(g, item.controller) {
        g.each_opponent_loses_life(item.controller, value as i32);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        commander_ninjutsu(
            mana("{U}{B}"),
            "Commander ninjutsu {U}{B} ({U}{B}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand or the command zone tapped and attacking.)",
        ),
        // One trigger for each Ninja that deals combat damage to a player, itself included (CR 510.2, 603.2), read through
        // the words of this card's text (CR 612).
        triggered(
            when_asked(EventMask::DAMAGE, subtype_you_control_deal_combat_damage_to_player::<{ lands::sub(Subtype::Ninja) }>),
            reveal_and_drain,
            "Whenever a Ninja you control deals combat damage to a player, reveal the top card of your library and put that card into your hand. Each opponent loses life equal to that card's mana value.",
        ),
    ],
    ..oracle::YURIKO_THE_TIGERS_SHADOW
};
