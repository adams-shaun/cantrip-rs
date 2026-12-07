use cantrip_api::*;
use cantrip_mechanics::{affinity, combat};
use cantrip_oracle as oracle;

/// "Whenever an opponent attacks with creatures" (CR 508.1, 603.2): one trigger for the declaration of an opponent's attackers,
/// whatever they attack, the ability being about that opponent (`Fired::about`) - "that opponent".
fn opponent_attacks_with_creatures(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::AttackersDeclared { player, .. } if q.state().opponents(me.controller).any(|o| o == *player) => Fired::about(Target::Player(*player)),
        _ => None,
    }
}

/// "That opponent loses 3 life and you draw a card."
fn lose_three_and_draw(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Player(opponent) = item.subject {
        g.lose_life(opponent, 3);
    }
    g.draw(item.controller, 1);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    own_cost_changes: &[affinity::for_planeswalkers],
    abilities: &[triggered(
        when_asked(EventMask::ATTACKERS_DECLARED, opponent_attacks_with_creatures),
        lose_three_and_draw,
        "Whenever an opponent attacks with creatures, if two or more of those creatures are attacking you and/or planeswalkers you control, that opponent loses 3 life and you draw a card.",
    )
    .condition(combat::two_or_more_attacking_you_or_your_planeswalkers)],
    ..oracle::TOMIK_WIELDER_OF_LAW
};
