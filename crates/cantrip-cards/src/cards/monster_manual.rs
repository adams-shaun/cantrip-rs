use cantrip_api::*;
use cantrip_mechanics::hand;
use cantrip_mechanics::select::{creature_cards, exactly};
use cantrip_mechanics::choose;
use cantrip_oracle as oracle;

/// The Adventure (CR 716), Zoological Study: "Mill five cards, then return a creature card milled this way to your hand."
/// (CR 701.17, 608.2c): the creature card is found where the mill moved the cards (a graveyard, or exile by a replacement
/// effect) and is not optional - one is chosen whenever a creature card was milled, and nobody is asked when none was.
fn zoological_study(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let milled = g.mill(you, 5);
    if !milled.iter().any(|&card| g.chars(card).is(CardType::Creature)) {
        return Ok(());
    }
    let chosen = choose::select(g, you, item.object, Purpose::PutIntoHand, milled, creature_cards(exactly(1)))?;
    g.return_to_hand(&chosen);
    Ok(())
}

pub static ZOOLOGICAL_STUDY: CardDef = CardDef { spell: spell(&[], zoological_study), ..oracle::ZOOLOGICAL_STUDY };

/// "{1}{G}, {T}: You may put a creature card from your hand onto the battlefield." The card is chosen as the ability resolves
/// (CR 608.2d); the hand is asked about whether or not it holds a creature card (CR 400.2).
fn put_creature(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    hand::may_put_onto_battlefield(g, item.controller, item.object, |c| c.is(CardType::Creature))?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    adventure: Some(&ZOOLOGICAL_STUDY),
    abilities: &[ability(cost("{1}{G}").and(TAP), put_creature, "{1}{G}, {T}: You may put a creature card from your hand onto the battlefield.")],
    ..oracle::MONSTER_MANUAL
};

pub static EXTRA: &[&CardDef] = &[&ZOOLOGICAL_STUDY];
