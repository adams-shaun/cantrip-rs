use cantrip_api::*;
use cantrip_mechanics::{combat, effects};
use cantrip_oracle as oracle;

/// "Whenever an opponent attacks with creatures" (CR 508.1, 603.2): one trigger for the declaration of an opponent's attackers,
/// whatever they attack.
fn opponent_attacks_with_creatures(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::AttackersDeclared { player, .. } if q.state().opponents(me.controller).any(|o| o == *player) => Fired::PLAIN,
        _ => None,
    }
}

/// "Whenever an opponent casts their second spell each turn" (CR 601.2i, 603.2): an opponent's, counted from the turn's start
/// (`Event::SpellCast::nth`), so spells cast before this creature arrived count too.
fn opponent_casts_their_second_spell(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { player, nth: 2, .. } if q.state().opponents(q.controller(source)).any(|o| o == *player) => Fired::PLAIN,
        _ => None,
    }
}

/// "Draw a card."
fn draw_a_card(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::draw(g, item, 1)
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            when_asked(EventMask::ATTACKERS_DECLARED, opponent_attacks_with_creatures),
            draw_a_card,
            "Whenever an opponent attacks with creatures, if two or more of those creatures are attacking you and/or planeswalkers you control, draw a card.",
        )
        .condition(combat::two_or_more_attacking_you_or_your_planeswalkers),
        triggered(when(EventMask::SPELL_CAST, opponent_casts_their_second_spell), draw_a_card, "Whenever an opponent casts their second spell each turn, draw a card."),
    ],
    ..oracle::MANGARA_THE_DIPLOMAT
};
