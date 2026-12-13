use cantrip_api::*;
use cantrip_mechanics::{history, triggers};
use cantrip_oracle as oracle;

/// "This creature deals N damage to that creature." (CR 120.3, 509.3b): the creature on the other side of the block the trigger
/// is about; if it has left the battlefield as the ability resolves, it is a new object and `damage` deals nothing (CR 400.7).
fn damage_that_creature(g: &mut dyn Game, item: &StackItem, amount: u32) -> Result<(), Suspend> {
    g.damage(item.object, item.subject, amount);
    Ok(())
}

fn one_damage(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    damage_that_creature(g, item, 1)
}

fn two_damage(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    damage_that_creature(g, item, 2)
}

/// "If no spells were cast last turn" (CR 603.4): asked as the ability triggers and again as it resolves.
fn no_spells_last_turn(q: &dyn Query, _: &Asker) -> bool {
    history::casts_last_turn(q).next().is_none()
}

/// "If a player cast two or more spells last turn" (CR 603.4): one player cast at least two; two players casting one each do
/// not count (the rulings).
fn a_player_cast_two_last_turn(q: &dyn Query, _: &Asker) -> bool {
    q.state().seats().any(|p| history::casts_last_turn(q).filter(|c| c.player == p).nth(1).is_some())
}

/// "Transform this creature." (CR 701.27): nothing if it has transformed since the ability was put on the stack (CR 701.27g).
fn transform(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.transform_by(item.object, item)
}

pub static BACK: CardDef = CardDef {
    abilities: &[
        triggered(
            when_asked(EventMask::BLOCKS, triggers::blocks_or_becomes_blocked),
            two_damage,
            "Whenever this creature blocks or becomes blocked by a creature, this creature deals 2 damage to that creature.",
        ),
        triggered(triggers::EACH_UPKEEP, transform, "At the beginning of each upkeep, if a player cast two or more spells last turn, transform this creature.")
            .condition(a_player_cast_two_last_turn),
    ],
    ..oracle::FLAMEHEART_WEREWOLF
};

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            when_asked(EventMask::BLOCKS, triggers::blocks_or_becomes_blocked),
            one_damage,
            "Whenever this creature blocks or becomes blocked by a creature, this creature deals 1 damage to that creature.",
        ),
        triggered(triggers::EACH_UPKEEP, transform, "At the beginning of each upkeep, if no spells were cast last turn, transform this creature.")
            .condition(no_spells_last_turn),
    ],
    back: Some(&BACK),
    ..oracle::KESSIG_FORGEMASTER
};
