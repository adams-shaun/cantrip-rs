use cantrip_api::*;
use cantrip_mechanics::{copy, delayed, lands, scry, targets, triggers};
use cantrip_oracle as oracle;

/// "Each opponent loses X life and you scry X, where X is the number of Zombies you control" (CR 119.3, 701.22a, 608.2h): X is
/// counted once, as the ability resolves (the ruling), in the layers, the Zombie type read through this card's text (CR 612).
/// With no Zombie X is 0: no life lost and no scry (CR 701.22b).
fn opponents_lose_x_and_you_scry_x(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let zombie = lands::word(g, item.object, lands::sub(Subtype::Zombie));
    let x = cantrip_mechanics::permanents_with_subtype_you_control(g, item.controller, zombie);
    g.each_opponent_loses_life(item.controller, x as i32);
    scry(g, item.controller, item.object, x)
}

/// "Exile target creature card from a graveyard. Create a token that's a copy of it, except it's a 4/4 black Zombie." (CR 701.13,
/// 707.2, 707.9b, 205.1a): a Zombie instead of the card's creature types, its card types kept (an artifact creature's token is one
/// too), black instead of its colors, 4/4.
fn exile_and_copy_as_a_zombie(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    copy::exile_first_target_creature_card_and_create_token_copy_except_its_a(g, item, Subtype::Zombie, ColorSet::of(Color::Black), 4, 4)
}

/// "Return it to its owner's hand" at the beginning of the next end step (CR 603.7, 603.7c, 400.3): the card this creature became in
/// the graveyard, if it is still that card. One that left the graveyard first is a new object and stays where it went (CR 400.7,
/// the ruling), and `return_to_hand` leaves it alone.
fn return_carried_to_hand(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let carried = g.event_objects(item).to_vec();
    g.return_to_hand(&carried);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            triggers::YOUR_UPKEEP,
            opponents_lose_x_and_you_scry_x,
            "At the beginning of your upkeep, each opponent loses X life and you scry X, where X is the number of Zombies you control.",
        ),
        ability(
            cost("{2}{U}{B}"),
            exile_and_copy_as_a_zombie,
            "{2}{U}{B}: Exile target creature card from a graveyard. Create a token that's a copy of it, except it's a 4/4 black Zombie.",
        )
        .targets(&[targets::CREATURE_CARD_IN_A_GRAVEYARD]),
        triggered(
            triggers::THIS_DIES,
            delayed::at_next_end_step_about_what_it_became::<0>,
            "When The Scarab God dies, return it to its owner's hand at the beginning of the next end step.",
        ),
    ],
    delayed: &[delayed_trigger(return_carried_to_hand, "Return it to its owner's hand.")],
    ..oracle::THE_SCARAB_GOD
};
