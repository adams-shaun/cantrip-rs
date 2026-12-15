//! "Each player" and "each opponent" steps (CR 101.4): the players are listed in turn order as the step begins, and each is
//! reached in turn. A player who has left the game by the time the step reaches them - a concession while an earlier player
//! was choosing, or as they were about to be asked - is no longer one of "each player" (CR 800.4a): they choose nothing and
//! no one chooses for them. (CR 800.4g, another player making the choice, is for a choice an object asks of a particular
//! player, such as "target opponent chooses".)

use cantrip_api::*;
use crate::targets::filters::nonland;

/// Whether an "each player" step that has come to `player` goes on with them: true while they are still in the game.
pub fn reached(g: &mut dyn Game, player: PlayerId) -> bool {
    g.still_in_game(player)
}

/// "Each [of `players`] chooses ..., then [what they chose is done together]" (CR 101.4): `step` for each player in the order
/// given (turn order from the active player, `apnap()`, or from the player the effect names) who is still in the game as it
/// reaches them (`reached`), each one's choices told to every player as they make them, so that each player after knows
/// them as they choose (CR 101.4b; a card in a hidden zone only as a card, CR 101.4a; `Game::choosing_in_turn`). The caller
/// does what was chosen once this returns. A question among the turns whose answer would say what a hidden card is goes
/// through `unannounced`; a choice the card makes in secret ("each player secretly chooses") is a loop of its own, never
/// this. Innocent Blood, Pox, Show and Tell and every "each player" mechanic print it.
pub fn each_in_turn(
    g: &mut dyn Game,
    players: &[PlayerId],
    mut step: impl FnMut(&mut dyn Game, PlayerId) -> Result<(), Suspend>,
) -> Result<(), Suspend> {
    g.choosing_in_turn(true, &mut |g| {
        for &player in players {
            if reached(g, player) {
                step(g, player)?;
            }
        }
        Ok(())
    })
}

/// A question asked inside `each_in_turn` that is not told to the other players: one whose meaning rests on a hidden card
/// (`discard_two_unless_discarding`'s "discard one card of the quality", offered with none in hand too so that being asked
/// says nothing, CR 400.2): telling which was answered would say what the hand holds. What it leads to - the cards then
/// chosen, face down (CR 101.4a) - is told as usual.
pub fn unannounced<T>(g: &mut dyn Game, ask: impl FnOnce(&mut dyn Game) -> Result<T, Suspend>) -> Result<T, Suspend> {
    let (mut ask, mut answer) = (Some(ask), None);
    g.choosing_in_turn(false, &mut |g| {
        if let Some(ask) = ask.take() {
            answer = Some(ask(g)?);
        }
        Ok(())
    })?;
    answer.ok_or(Suspend)
}

/// The choices "[a player] loses N life unless they sacrifice a nonland permanent of their choice or discard a card" asks, in the
/// order of the card's `labels`: "Sacrifice a nonland permanent", "Discard a card", and giving neither ("Lose N life").
const SACRIFICE: u8 = 0;
const DISCARD: u8 = 1;
const NEITHER: u8 = 2;

/// "Each opponent loses `life` life unless that player sacrifices a nonland permanent of their choice or discards a card" (or
/// "unless they discard a card or sacrifice a creature"), done `times` over (Rottenmouth Viper's "for each blight counter on
/// it"; Perforating Artist's and Polygraph Orb's once). `sacrifice` is the permanents the sacrifice may be of
/// (`targets::filters::nonland`, `targets::filters::creature`). `card` is the card whose `labels` are the sacrifice, "Discard a
/// card" and "Lose N life", in that order.
///
/// Each opponent in turn order (CR 101.4) makes all of their choices - one for each time: to sacrifice a permanent,
/// to discard a card, or to lose the life, a permanent or card already chosen not chosen again, and losing the life the one
/// choice left to a player with neither - and then all the actions happen together (the Viper's rulings, CR 101.4): every
/// sacrifice, every discard and every loss of life at once, a player losing life "the appropriate number of times" - one
/// loss for each time it was chosen, each its own occurrence (`Game::together`).
pub fn each_opponent_loses_life_unless_sacrifices_or_discards(g: &mut dyn Game, item: &StackItem, card: &'static CardDef, sacrifice: ObjectFilter, times: u32, life: i32) -> Result<(), Suspend> {
    let card = g.card_id(card);
    let mut chosen = Vec::new();
    let opponents: Vec<PlayerId> = g.state().apnap().filter(|&p| g.state().opponents(item.controller).any(|o| o == p)).collect();
    each_in_turn(g, &opponents, |g, opponent| {
        for i in 0..times {
            // A concession as one of their choices was asked leaves the rest unasked (CR 800.4a).
            if i > 0 && !reached(g, opponent) {
                break;
            }
            if !sacrifices_or_discards(g, item, card, opponent, sacrifice, &mut chosen)? {
                chosen.push(Together::Life { player: opponent, amount: -life });
            }
        }
        Ok(())
    })?;
    g.together(&chosen);
    Ok(())
}

/// "Each opponent may sacrifice a permanent (`sacrifice`) of their choice or discard a card" as a sentence of its own, the next one
/// doing something to "each opponent who didn't" (Osseous Sticktwister's "Then this creature deals damage equal to its power to each
/// opponent who didn't sacrifice a permanent or discard a card this way"; Zoyowa Lava-Tongue's "Zoyowa deals 3 damage to each opponent
/// who didn't"). Each opponent in turn order (CR 101.4) chooses to sacrifice a permanent `sacrifice` allows, to discard a card, or
/// neither, asked only when they have one to give, and then every sacrifice and every discard happens together (the rulings,
/// `Game::together`). Returns the opponents who gave neither, in turn order, for the caller's next sentence, which follows this one
/// (CR 608.2c). `card` is the card whose `labels` are the sacrifice, "Discard a card" and giving neither, in that order.
pub fn each_opponent_may_sacrifice_or_discard(g: &mut dyn Game, item: &StackItem, card: &'static CardDef, sacrifice: ObjectFilter) -> Result<Vec<PlayerId>, Suspend> {
    let card = g.card_id(card);
    let mut chosen = Vec::new();
    let mut neither = Vec::new();
    let opponents: Vec<PlayerId> = g.state().apnap().filter(|&p| g.state().opponents(item.controller).any(|o| o == p)).collect();
    each_in_turn(g, &opponents, |g, opponent| {
        if !sacrifices_or_discards(g, item, card, opponent, sacrifice, &mut chosen)? {
            neither.push(opponent);
        }
        Ok(())
    })?;
    g.together(&chosen);
    Ok(neither)
}

/// "Target opponent [or player] loses `LIFE` life unless they sacrifice a nonland permanent of their choice or discard a card" as an
/// ability's whole effect (CR 608.2d, 119.3, 701.9, 701.21a), its target slot saying which players it may name: the target player
/// chooses once as it resolves to sacrifice a nonland permanent, to discard a card, or to lose the life, and always may lose the
/// life, even holding cards and permanents (the rulings); with neither to give they lose it. The choice is done as one action
/// (`Game::together`). With the target gone the ability does nothing (CR 608.2b). The ability's card's `labels` are "Sacrifice a
/// nonland permanent", "Discard a card" and "Lose N life", in that order. Thornplate Intimidator and Starseer Mentor print it.
pub fn target_player_loses_life_unless_sacrifices_or_discards<const LIFE: i32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.target(0).player() else { return Ok(()) };
    let mut chosen = Vec::new();
    if !sacrifices_or_discards(g, item, item.ability.card, player, nonland, &mut chosen)? {
        chosen.push(Together::Life { player, amount: -LIFE });
    }
    g.together(&chosen);
    Ok(())
}

/// One choice of `player` to sacrifice a permanent (`sacrifice`) of their choice, to discard a card, or neither, asked with `card`'s
/// labels, a permanent or card already in `chosen` not offered again, and neither the one choice left (asked nothing) to a player with
/// nothing to give. The permanent or card chosen goes into `chosen`; false when they gave neither.
fn sacrifices_or_discards(g: &mut dyn Game, item: &StackItem, card: CardId, player: PlayerId, sacrifice: ObjectFilter, chosen: &mut Vec<Together>) -> Result<bool, Suspend> {
    let asker = g.item_asker(item, player);
    let permanents: Vec<ObjectId> = g
        .permanents_of(player)
        .into_iter()
        .filter(|&id| sacrifice(g, &asker, id) && !chosen.iter().any(|part| matches!(*part, Together::Sacrifice { permanent, .. } if permanent == id)) && g.can_sacrifice(player, id))
        .collect();
    let hand = g.state().zone(Zone::hand(player)).to_vec();
    let cards: Vec<ObjectId> = hand.iter().copied().filter(|&c| !chosen.iter().any(|part| matches!(*part, Together::Discard { card } if card == c))).collect();
    let mut options = Vec::new();
    if !permanents.is_empty() {
        options.push(SACRIFICE);
    }
    if !cards.is_empty() {
        options.push(DISCARD);
    }
    options.push(NEITHER);
    let choice = if options.len() == 1 {
        NEITHER
    } else {
        let labels = options.iter().map(|&i| Label::Card(card, i)).collect();
        options[crate::choose::one_of(g, player, item.object, labels)? as usize]
    };
    match choice {
        SACRIFICE => chosen.extend(crate::choose::cards(g, player, item.object, Purpose::Sacrifice, permanents, 1, false)?.into_iter().map(|permanent| Together::Sacrifice { player, permanent })),
        DISCARD => chosen.extend(crate::choose::cards_from(g, player, item.object, Purpose::Discard, hand, cards, 1, false)?.into_iter().map(|card| Together::Discard { card })),
        _ => return Ok(false),
    }
    Ok(true)
}
