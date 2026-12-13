use cantrip_api::*;
use cantrip_mechanics::{effects, ninjutsu::ninjutsu, targets, triggers};
use cantrip_oracle as oracle;

/// "Target creature that player controls" (CR 115.1, 603.3d): a creature controlled by the player the combat damage was dealt
/// to, the trigger's subject (`targets::controlled_by_that_player`). With none, the trigger is removed from the stack.
fn creature_that_player_controls(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if targets::controlled_by_that_player(q, id) && q.chars(id).is(CardType::Creature))
}

/// Ninjutsu {U} (CR 702.49), and "Whenever this creature deals combat damage to a player, you may return target creature that
/// player controls to its owner's hand." (CR 603.2, 510.2, 603.3d, 608.2b, 400.3): the target is chosen as the ability goes on
/// the stack, the "may" is asked as it resolves.
pub static CARD: CardDef = CardDef {
    abilities: &[
        ninjutsu(
            mana("{U}"),
            "Ninjutsu {U} ({U}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand tapped and attacking.)",
        ),
        triggered(
            triggers::DEALS_COMBAT_DAMAGE_TO_PLAYER_EVENT,
            effects::may_return_first_target_to_hand,
            "Whenever this creature deals combat damage to a player, you may return target creature that player controls to its owner's hand.",
        )
        .targets(&[target(creature_that_player_controls)]),
    ],
    ..oracle::MISTBLADE_SHINOBI
};
