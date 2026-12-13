use cantrip_api::*;
use cantrip_mechanics::library::{ask_may_search, Find, search_to_battlefield};
use cantrip_mechanics::targets;
use cantrip_oracle as oracle;

const ASK: Question = Question::new("SearchLibrary", "search your library for that many basic land cards?", "One for each creature exiled. They enter tapped, then you shuffle", "Search", "Don't search");

/// "Exile all attacking creatures target player controls. That player may search their library for that many basic land
/// cards, put those cards onto the battlefield tapped, then shuffle." The spell targets only the player (CR 115.1), so
/// hexproof creatures are exiled too. The creatures go in one move (CR 608.2f); "that many" is the number of attacking
/// creatures exiled by the spell, those a replacement sent elsewhere included (CR 608.2c), a merged creature once however
/// many cards it became (CR 731.2, 731.3c). A spell whose only target is illegal is not resolved at all (CR 608.2b). The
/// "may" is asked of that player; declining skips search and shuffle.
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.target(0).player() else { return Ok(()) };
    let attackers: Vec<ObjectId> = g
        .state()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| g.controller(id) == player && g.is_attacking(id) && g.chars(id).is(CardType::Creature))
        .collect();
    let exiled = g.exile_all(&attackers);
    let count = g.permanents_left(&exiled).len() as u32;
    // With "that many" zero the player is still asked, and a search for zero cards is still a search and a shuffle.
    if !ask_may_search(g, player, item.object, &ASK)? {
        return Ok(());
    }
    search_to_battlefield(g, player, item.object, Find::ONE.up_to(count), true, |q, c| {
        let chars = q.chars(c);
        chars.is(CardType::Land) && chars.supertypes.basic
    })?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::PLAYER], effect),
    ..oracle::SETTLE_THE_WRECKAGE
};
