use cantrip_api::*;
use cantrip_mechanics::{cast_from_outside_your_hand, effects, triggers};
use cantrip_oracle as oracle;

/// "Whenever this creature becomes untapped" (CR 701.26b, 603.2c): the Untapped event of this permanent itself.
fn this_becomes_untapped(_: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::Untapped { permanent } if *permanent == source => Fired::PLAIN,
        _ => None,
    }
}

/// "Whenever an opponent casts a spell from anywhere other than their hand" (CR 601.2, 603.2, 109.5, 400.3): an opponent's
/// cast (`triggers::an_opponent_casts_a_spell`) of a spell not cast from that caster's own hand, which includes a spell cast
/// from another player's hand and one cast from a library, graveyard, exile or the command zone.
fn an_opponent_casts_a_spell_from_outside_their_hand(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { spell, player, .. } if cast_from_outside_your_hand(q, *spell, *player) => triggers::an_opponent_casts_a_spell(q, me, event),
        _ => None,
    }
}

/// "Whenever this creature becomes untapped, you may pay {2}. If you do, draw a card." (CR 118.12, 608.2d, 121.1). "Whenever an
/// opponent casts a spell from anywhere other than their hand, draw a card." "Discard a card: This creature can't be blocked this
/// turn." (CR 509.1b, 514.2): read only as blockers are declared, so it does not unblock one already blocked (CR 509.1h).
pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            when(EventMask::UNTAPPED, this_becomes_untapped),
            |g, item| effects::may_pay_to_draw(g, item, cost("{2}")),
            "Whenever this creature becomes untapped, you may pay {2}. If you do, draw a card.",
        ),
        triggered(
            when_asked(EventMask::SPELL_CAST, an_opponent_casts_a_spell_from_outside_their_hand),
            |g, item| effects::draw(g, item, 1),
            "Whenever an opponent casts a spell from anywhere other than their hand, draw a card.",
        ),
        ability(discard_cards(1), effects::this_cant_be_blocked_this_turn, "Discard a card: This creature can't be blocked this turn."),
    ],
    ..oracle::GHOSTLY_PILFERER
};
