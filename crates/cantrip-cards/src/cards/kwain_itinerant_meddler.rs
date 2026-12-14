use cantrip_api::*;
use cantrip_mechanics::{effects, players};
use cantrip_oracle as oracle;

const MAY_DRAW: Question = Question::new("DrawCard", "draw a card?", "If you draw a card this way, you gain 1 life", "Draw a card", "Don't draw");

/// "Each player may draw a card, then each player who drew a card this way gains 1 life." (CR 101.4, 121.1, 121.2c, 119.3, 608.2c):
/// each player still in the game is asked in turn order from the active player - who is not always Kwain's controller, since the
/// ability can be activated on any player's turn - each told what those before chose (CR 101.4b), a player who can't draw a card
/// not asked (CR 121.2b, 121.3), and then those who said yes draw, the active player's draw first (CR 121.2c). "Then" ends the
/// instruction: who drew is asked of every player after all the draws, of what was drawn and not of who said yes: a player whose
/// library was empty or whose draw was replaced by something else drew no card and gains nothing; one who drew because of a
/// replacement effect, two cards for one (Thought Reflection) or another player's card (Notion Thief, even after declining), drew
/// this way and gains 1 (Cut a Deal's rulings on the same words; CR 614.6). The life is gained by all of them together, each gain
/// its own occurrence (`Game::together`; CR 603.2c). A player who drew from an empty library loses at the next state-based check
/// (CR 704.5b), after the life.
fn each_player_may_draw_then_those_who_drew_gain_life(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let everyone: Vec<PlayerId> = g.state().apnap().collect();
    let mut accepted: Vec<PlayerId> = Vec::new();
    players::each_in_turn(g, &everyone, |g, player| {
        if !g.cant_draw(player, 1) && effects::ask_may(g, player, item.object, Purpose::Ask(&MAY_DRAW))? {
            accepted.push(player);
        }
        Ok(())
    })?;
    let before = g.history().head() as usize;
    for player in accepted {
        g.draw(player, 1);
    }
    g.end_sentence();
    let gains: Vec<(PlayerId, i32)> = everyone
        .into_iter()
        .filter(|&player| g.history().all()[before..].iter().any(|r| matches!(r.event, Event::Drew { player: p, .. } if p == player)))
        .map(|player| (player, 1))
        .collect();
    g.together(Together { life: &gains, ..Together::default() });
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[ability(
        cost("{T}"),
        each_player_may_draw_then_those_who_drew_gain_life,
        "{T}: Each player may draw a card, then each player who drew a card this way gains 1 life.",
    )],
    ..oracle::KWAIN_ITINERANT_MEDDLER
};
