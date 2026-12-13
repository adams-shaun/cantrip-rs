use cantrip_api::*;
use cantrip_mechanics::choose;
use cantrip_oracle as oracle;

/// Search your library and graveyard for five cards and exile the rest. Put the chosen cards on top of your library
/// in any order. You lose half your life, rounded up (CR 701.23, 401.4, 119.3).
///
/// One ordered choice over the library (bottom first, as the search lists it) and the graveyard together, not
/// revealed: exactly five, or all of them when there are fewer (CR 701.23d). The last picked ends on top, as with
/// Brainstorm. Everything else in both zones is exiled at once, the chosen graveyard cards move to the library, and
/// the five end on top in order; nothing is shuffled. That is one instruction, so a library played with its top card revealed
/// shows only the card that ends on top (CR 401.6). A commander chosen from the graveyard that its owner puts into the command
/// zone instead (CR 903.9b) is no card of the pile, and the others keep their order. A life total of zero or less has no half to lose (CR 107.1b).
///
/// A library search the spell can't cause (`Game::may_search`, CR 101.2: an opponent's Ashiok, Dream Render) is not made:
/// the five are chosen from the graveyard alone, and "the rest" is still every other card of both zones, as it is when a
/// search may see only part of the library (Aven Mindcensor).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let who = item.controller;
    let mut all: Vec<ObjectId> = g.state().zone(Zone::library(who)).to_vec();
    all.reverse();
    let searches = g.may_search(who, who);
    let unsearched = if searches { 0 } else { all.len() };
    all.extend_from_slice(g.state().zone(Zone::graveyard(who)));
    // The library is searched whatever is in it or chosen.
    if searches {
        g.searched(who, who);
    }
    if !all.is_empty() {
        let chosen = choose::cards(g, who, item.object, Purpose::PutOnTop, all[unsearched..].to_vec(), 5, false)?;
        let rest: Vec<ObjectId> = all.iter().copied().filter(|c| !chosen.contains(c)).collect();
        g.exile_all(&rest);

        let order: Vec<ObjectId> = chosen.iter().rev().copied().collect();
        let from_graveyard: Vec<ObjectId> = order.iter().copied().filter(|&c| g.obj(c).zone == Zone::graveyard(who)).collect();
        g.settle_once(&mut |g| {
            let arrived = g.put_into_library(&from_graveyard, LibraryPlace::Top);
            let pile: Vec<ObjectId> = order
                .iter()
                .filter_map(|&c| if from_graveyard.contains(&c) { g.obj(c).became.filter(|new| arrived.contains(new)) } else { Some(c) })
                .collect();
            g.arrange_library(who, &pile, &[]);
        });
    }
    let life = g.state().player(who).life;
    if life > 0 {
        g.lose_life(who,((life + 1) / 2) as i32);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[], effect), ..oracle::DOOMSDAY };
