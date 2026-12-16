use cantrip_api::*;
use cantrip_mechanics::{copy, hand};
use cantrip_oracle as oracle;

const PAY: Question = Question::new("Pay", "pay {cost} to create a tapped token that's a copy of {subject}, except it's a 4/4 black Zombie?", "", "Pay {cost}", "Don't pay");

/// "Whenever you discard a creature card" (CR 701.9a, 603.2, 701.9c): each card of a discard is its own event, and the card is a
/// creature card as it is where it went (a madness card in exile, a card in the graveyard); one a replacement put into a hidden
/// zone unrevealed has no characteristics, so no type (`hand::discarded_card`). The trigger is about that card (`subject`).
fn you_discard_a_creature_card(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match (event, hand::discarded_card(q, event)) {
        (Event::Discarded { player, card, .. }, Some((_, Some(chars)))) if *player == me.controller && chars.is(CardType::Creature) => {
            Fired::about(Target::Object(*card))
        }
        _ => None,
    }
}

/// "You may pay {2}{U}. If you do, create a tapped token that's a copy of that card, except it's a 4/4 black Zombie." (CR 118.12,
/// 608.2d, 707.2, 707.9b, 205.1a, 608.2h, 110.5b): paid as the ability resolves, whether or not the card is still where the discard
/// left it - the copy is of the card as it last existed there (CR 608.2h), a Zombie instead of its creature types and black
/// instead of its colors, the rest of it kept (`copy::copy_except_its_a`), and enters tapped.
fn pay_for_a_zombie_copy(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Object(card) = item.subject else { return Ok(()) };
    if !g.may_pay(g.item_asker(item, item.controller), card, cost("{2}{U}"), &PAY)? {
        return Ok(());
    }
    let values = copy::copy_except_its_a(g, item.object, card, Subtype::Zombie, ColorSet::of(Color::Black), 4, 4);
    g.create_token_copies_tapped(values, item.controller, 1, true)?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when_asked(EventMask::DISCARDED, you_discard_a_creature_card),
        pay_for_a_zombie_copy,
        "Whenever you discard a creature card, you may pay {2}{U}. If you do, create a tapped token that's a copy of that card, except it's a 4/4 black Zombie.",
    )],
    ..oracle::HASHATON_SCARABS_FIST
};
