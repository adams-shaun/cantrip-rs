use cantrip_api::*;
use cantrip_mechanics::{cards_in_hand, prepare, triggers};
use cantrip_oracle as oracle;

/// The intervening "if an opponent has more cards in hand than you" (CR 603.4), checked as the ability triggers and as it
/// resolves.
fn an_opponent_has_more_cards_in_hand(q: &dyn Query, me: &Asker) -> bool {
    let mine = cards_in_hand(q, me.controller);
    q.state().opponents(me.controller).any(|opponent| cards_in_hand(q, opponent) > mine)
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::EACH_END_STEP,
        prepare::become_prepared,
        "At the beginning of each end step, if an opponent has more cards in hand than you, this creature becomes prepared. (While it's prepared, you may cast a copy of its spell. Doing so unprepares it.)",
    )
    .condition(an_opponent_has_more_cards_in_hand)],
    // The prepare spell is the card Secret Rendezvous (CR 723.2); the copy cast from exile has its characteristics alone.
    prepare: Some(&crate::secret_rendezvous::CARD),
    ..oracle::JOINED_RESEARCHERS
};
