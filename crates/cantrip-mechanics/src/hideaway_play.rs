//! Playing the card a hideaway permanent exiled (CR 702.75a, 608.2g).

use crate::play_during_resolution;
use cantrip_api::*;

/// "You may play the exiled card without paying its mana cost" as the ability `item` resolves (CR 118.9, 305.1, 608.2g): the
/// cards found by the exile link off the ability's source as it was, by its text (CR 607.2a). Where hideaway triggered more
/// than once (Panharmonicon, Yarok), every card its instances exiled is "the exiled card" (CR 607.3; Panharmonicon's
/// rulings), and the controller may play each of them, none, some or all, in the order they choose (the rulings' Elite
/// Arcanist example): they pick which card comes next among those still exiled and are asked about it, until none is left.
/// A land is played then or not at all; a spell is cast with its timing
/// waived. To play a modal double-faced card is to cast its front or play its land back face, the player's choice (CR 712.8b,
/// 712.9; `play_during_resolution::ways`). The controller is asked first. The card is exiled face down, hidden from the other
/// players (CR 406.3), so they are asked whatever it is - a land with no land play left, a spell with no legal target - and a
/// yes to one that can't be played plays nothing (CR 400.2; `choose::hidden_from_others`). Windbrisk Heights, Shelldock Isle,
/// Mosswort Bridge, Collector's Cage and Clive's Hideaway print it.
pub fn play_exiled_card(g: &mut dyn Game, item: &StackItem, you: PlayerId) -> Result<(), Suspend> {
    let link = g.linked(item);
    let mut offered: Vec<ObjectId> = Vec::new();
    loop {
        let left: Vec<ObjectId> = g.exiled_with(link).into_iter().filter(|card| !offered.contains(card)).collect();
        let card = match left.len() {
            0 => return Ok(()),
            1 => left[0],
            // Every one is offered, whatever it is: the other players can't see them (CR 406.3).
            _ => match crate::choose::select(g, you, item.object, Purpose::Play, left, crate::select::cards(crate::select::exactly(1)))?.first() {
                Some(&card) => card,
                None => return Ok(()),
            },
        };
        offered.push(card);
        play_one(g, card, you)?;
    }
}

/// "You may play [`card`] without paying its mana cost", one of the cards `play_exiled_card` offers.
fn play_one(g: &mut dyn Game, card: ObjectId, you: PlayerId) -> Result<(), Suspend> {
    if g.land_ways_during_resolution_by(card, you).is_empty() {
        crate::effects::may_cast_without_paying(g, you, card)?;
        return Ok(());
    }
    let terms = CastTerms { instead: Some(ManaCost::ZERO), caster: Some(you), ..CastTerms::default() };
    // A cast that can't be made or that the player gives up leaves them choosing again among the ways not yet tried, the
    // land face among them (CR 734.1; `play_during_resolution::may_play`).
    play_during_resolution::may_play(g, you, card, terms, true, Purpose::Ask(&PLAY_EXILED_LAND))?;
    Ok(())
}

/// What playing an exiled land asks: a land played this way is the turn's land play (the hideaway rulings).
const PLAY_EXILED_LAND: Question = Question::new(
    "PlayLandDuringResolution",
    "Play {source}?",
    "As a land, it uses your land play this turn. If you don't, it stays in exile",
    "Play it",
    "Don't play",
);
