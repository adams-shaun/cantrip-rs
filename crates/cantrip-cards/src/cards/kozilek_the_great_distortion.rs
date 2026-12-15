use cantrip_api::*;
use cantrip_mechanics::{cards_in_hand, effects, mana_value_x, targets, triggers};
use cantrip_oracle as oracle;

/// The intervening "if you have fewer than seven cards in hand" (CR 603.4): asked as the spell is cast, Kozilek on the stack
/// and no longer in the hand (the ruling), and again as the ability resolves.
fn fewer_than_seven(q: &dyn Query, asker: &Asker) -> bool {
    cards_in_hand(q, asker.controller) < 7
}

/// "Draw cards equal to the difference": seven less the cards in hand as the ability resolves (CR 608.2h).
fn draw_the_difference(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let held = cards_in_hand(g, item.controller) as u32;
    effects::draw(g, item, 7_u32.saturating_sub(held))
}

/// "A card": any card of the hand; its mana value is the cost's measure (CR 202.3).
fn a_card(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
    true
}

/// "Target spell with mana value X" (CR 115.1, 202.3): X announced first (CR 601.2b by way of 602.2b) and read by the target
/// chosen after it (`targets_after_x`, CR 601.2c), this activation's own (CR 107.3k), and judged again on resolution (CR
/// 608.2b). A spell's {X} counts as the value chosen for it as it was cast (CR 202.3e), and an alternative cost changes
/// nothing of its mana value (the rulings).
fn spell_with_mana_value_x(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    (targets::SPELL.filter)(q, asker, t) && t.object().is_some_and(|id| targets::mana_value_is_x(q, id))
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            triggers::CAST_THIS_SPELL,
            draw_the_difference,
            "When you cast this spell, if you have fewer than seven cards in hand, draw cards equal to the difference.",
        )
        .condition(fewer_than_seven),
        ability(
            measured(&mana_value_x::DISCARD, a_card),
            effects::counter_first_target,
            "Discard a card with mana value X: Counter target spell with mana value X.",
        )
        .targets(&[target(spell_with_mana_value_x)])
        .targets_after_x(),
    ],
    ..oracle::KOZILEK_THE_GREAT_DISTORTION
};
