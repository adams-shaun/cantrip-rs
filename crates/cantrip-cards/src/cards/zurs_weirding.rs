use cantrip_api::*;
use cantrip_mechanics::replacements::instead_of_drawing;
use cantrip_oracle as oracle;

/// "Players play with their hands revealed." Every player's hand, whoever controls this (CR 604.1, 701.20c).
fn hand_revealed_0(_: &dyn Query, _: &Asker, _: PlayerId) -> bool {
    true
}

/// "If a player would draw a card, they reveal it instead. Then any other player may pay 2 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card." (CR 614.1a).
fn if_player_would_draw_card_applies(
    _: &dyn Query,
    _: &Asker,
    proposal: &Proposal,
) -> bool {
    matches!(proposal, Proposal::Draw(_))
}

/// "If a player would draw a card, they reveal it instead. Then any other player may pay 2 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card." (CR 121.6a, 701.20a, 118.12, 101.4): the top card stays revealed
/// while the other players, in turn order, are asked; the first who pays ends it.
fn if_player_would_draw_card_then_steps(
    g: &mut dyn Game,
    asker: &Asker,
    subject: Target,
    _: [u32; 2],
) -> Result<(), Suspend> {
    let Some(player) = subject.player() else { return Ok(()) };
    // The revealed object is the top of the library, and the payment refers to that same object.
    let revealed = g.state().zone(Zone::library(player)).first().copied();
    if let Some(card) = revealed {
        g.begin_effect_reveal(player, &[card]);
    }
    let others: Vec<PlayerId> = g.state().apnap().filter(|&p| p != player).collect();
    for payer in others {
        if g.may_pay(Asker { controller: payer, ..*asker }, asker.source, life(2), &PAY_QUESTION)? {
            if let Some(card) = revealed {
                g.put_into_graveyard(&[card]);
                g.end_effect_reveal(&[card]);
            }
            return Ok(());
        }
    }
    g.draw(player, 1);
    if let Some(card) = revealed { g.end_effect_reveal(&[card]); }
    Ok(())
}

/// "If a player would draw a card, they reveal it instead. Then any other player may pay 2 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card." (CR 614.1a).
fn if_player_would_draw_card_then(
    g: &mut dyn Game,
    asker: &Asker,
    replaced: &[Replaced],
) -> Vec<Together> {
    let [Replaced { before: Proposal::Draw(d), .. }] = replaced else { return Vec::new() };
    let subject = Target::Player(d.player);
    let data = [1u32, u32::MAX];
    let _ = if_player_would_draw_card_then_steps(g, asker, subject, data);
    Vec::new()
}

static PAY_QUESTION: Question = Question::new(
    "Pay",
    "pay {cost} to put the revealed card into its owner’s graveyard?",
    "If no player pays, that player draws a card",
    "Pay {cost}",
    "Decline",
);

pub static CARD: CardDef = CardDef {
    replacements: &[
        replacement(
                ReplacementKind::Draw,
                if_player_would_draw_card_applies,
                instead_of_drawing,
                "If a player would draw a card, they reveal it instead. Then any other player may pay 2 life. If a player does, put that card into its owner's graveyard. Otherwise, that player draws a card.",
            )
            .then(if_player_would_draw_card_then),
    ],
    play_rules: &[PlayRule::HandRevealed(hand_revealed_0)],
    ..oracle::ZURS_WEIRDING
};
