use cantrip_api::*;
use cantrip_mechanics::{effects, hand, select, targets};
use cantrip_oracle as oracle;

/// "−X: Exile each permanent with mana value X or less that's one or more colors." X is announced as the ability is
/// activated, up to Ugin's loyalty (CR 606.6, 107.3a). Every permanent on the battlefield, whoever controls it, whose mana
/// value (CR 202.3; an {X} in a cost counts as 0, and a token that is not a copy has 0) is at most X and that has a color
/// (CR 105.2) is exiled at once (CR 701.13a, 608.2c); Ugin stays only while he is colorless.
fn exile_colored(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let x = u32::from(item.x);
    let doomed: Vec<ObjectId> = g
        .state()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| g.mana_value(id) <= x && !g.chars(id).colors.is_empty())
        .collect();
    g.exile_all(&doomed);
    Ok(())
}

/// "−10: You gain 7 life, draw seven cards, then put up to seven permanent cards from your hand onto the battlefield." The
/// steps are in that order (CR 608.2c), so the cards drawn are in the hand to be chosen from (CR 608.2d); the permanent cards
/// are chosen together from the controller's hand and put onto the battlefield at once, face up (CR 608.2).
fn ultimate(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 7);
    g.end_sentence();
    g.draw(item.controller, 7);
    g.end_sentence();
    hand::may_put_up_to_onto_battlefield(g, item.controller, item.object, select::cards(select::up_to(7)).with(select::PERMANENT_CARD).called("permanent"))?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(loyalty(2), effects::damage_first_target::<3>, "+2: Ugin deals 3 damage to any target.").targets(&[targets::ANY]),
        ability(loyalty_minus_x(), exile_colored, "\u{2212}X: Exile each permanent with mana value X or less that's one or more colors."),
        ability(loyalty(-10), ultimate, "\u{2212}10: You gain 7 life, draw seven cards, then put up to seven permanent cards from your hand onto the battlefield."),
    ],
    ..oracle::UGIN_THE_SPIRIT_DRAGON
};
