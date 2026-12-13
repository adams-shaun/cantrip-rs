use cantrip_api::*;
use cantrip_mechanics::triggers::{self, subtype_you_control_deal_combat_damage_to_player};
use cantrip_mechanics::{goad, lands, targets, tokens};
use cantrip_oracle as oracle;

/// "Create a 1/1 black Faerie Rogue creature token with flying." (CR 111.1, 701.7a)
fn create_a_faerie_rogue(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    tokens::create(g, item.controller, &tokens::FAERIE_ROGUE, 1)?;
    Ok(())
}

/// "Goad target creature that player controls." (CR 701.15a, 603.3d): the player the Faeries dealt damage to is the trigger's
/// subject; with no creature of theirs to target the trigger is removed from the stack.
fn goad_the_target(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(creature) = targets::object(g, item, 0) else { return Ok(()) };
    goad::goad(g, item, creature);
    Ok(())
}

/// "Target creature that player controls", the player the damage was dealt to being the event's subject.
fn creature_that_player_controls(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if targets::controlled_by_that_player(q, id) && q.chars(id).is(CardType::Creature))
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            triggers::FIRST_SPELL_YOU_CAST_DURING_AN_OPPONENTS_TURN,
            create_a_faerie_rogue,
            "Whenever you cast your first spell during each opponent's turn, create a 1/1 black Faerie Rogue creature token with flying.",
        ),
        triggered(
            when_asked(EventMask::DAMAGE, subtype_you_control_deal_combat_damage_to_player::<{ lands::sub(Subtype::Faerie) }>),
            goad_the_target,
            "Whenever one or more Faeries you control deal combat damage to a player, goad target creature that player controls.",
        )
        .sums_per_subject()
        .targets(&[target(creature_that_player_controls)]),
    ],
    ..oracle::ALELA_CUNNING_CONQUEROR
};

pub static EXTRA: &[&CardDef] = &[&tokens::FAERIE_ROGUE];
