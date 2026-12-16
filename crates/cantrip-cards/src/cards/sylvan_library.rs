use cantrip_api::select::{part, Choice, SelectFn, Verdict};
use cantrip_api::*;
use cantrip_mechanics::effects::may_draw;
use cantrip_mechanics::{choose, library, select};
use cantrip_mechanics::triggers::YOUR_DRAW_STEP;
use cantrip_oracle as oracle;

static DRAW_TWO: Question = Question::new(
    "Draw",
    "draw two additional cards?",
    "If you do, you choose two cards in your hand drawn this turn, and for each pay 4 life or put it on top of your library.",
    "Draw two",
    "Don't draw",
);

static KEEP: Question = Question::new("PayLife", "pay {cost} to keep {subject}?", "If you don't, it goes on top of your library.", "Pay {cost}", "Put it back")
    .amount(4)
    .no_default();

/// "Cards in your hand drawn this turn": each card the turn's history has the player draw that is still in their hand as the
/// card it was drawn as (CR 400.7: one put back and drawn again is drawn again, once), in the order drawn.
fn in_hand_drawn_this_turn(q: &dyn Query, player: PlayerId) -> Vec<ObjectId> {
    q.history()
        .select(EventQuery::kind(EventMask::DREW).player(player).this_turn())
        .filter_map(|r| if let Event::Drew { card, .. } = r.event { Some(card) } else { None })
        .filter(|&card| is_live(q, card) && q.obj(card).zone == Zone::hand(player))
        .collect()
}

/// "Two cards in your hand drawn this turn", chosen from the chooser's hand.
fn drawn_this_turn(q: &dyn Query, choice: &Choice, _: u32) -> Verdict {
    let drawn = in_hand_drawn_this_turn(q, choice.chooser);
    Verdict::each(choice, |card| drawn.contains(&card))
}

const TWO_DRAWN_THIS_TURN: select::Selection =
    select::Selection::of(select::exactly(2), &[part(&(drawn_this_turn as SelectFn), 0, "drawn this turn")]);

/// "At the beginning of your draw step, you may draw two additional cards. If you do, choose two cards in your hand drawn
/// this turn. For each of those cards, pay 4 life or put the card on top of your library."
/// - The choice to draw two is not offered when the player can't draw two (CR 121.2b, 121.3).
/// - "If you do" is the choice: replaced draws leave fewer cards drawn, and with one the player must choose that one, with
///   none the rest does nothing (its ruling).
/// - Nothing can happen between the draws and the choice (its ruling): the cards are chosen as the ability resolves, two
///   if there are two or more (any drawn earlier this turn among them), and nobody is asked to choose when there is no
///   choice to make.
/// - "For each of those cards, pay 4 life or put the card on top of your library" is one instruction: the player chooses
///   for each card in turn (CR 101.4c) - 4 life paid keeps it, and only a player with 4 life to pay is asked (CR 119.4) -
///   and the cards not paid for go on top together, in one move, in the order their owner chooses, which is not revealed
///   (CR 401.4; Aetherspouts' ruling for its "for each ..., puts it on ... the top or bottom of their library").
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    if !may_draw(g, you, item.object, 2, &DRAW_TWO)? {
        return Ok(());
    }
    let drawn = in_hand_drawn_this_turn(g, you);
    let chosen = if drawn.len() <= 2 {
        drawn
    } else {
        let hand = g.state().zone(Zone::hand(you)).to_vec();
        choose::select(g, you, item.object, Purpose::PayLifeOrPutOnTop(4), hand, TWO_DRAWN_THIS_TURN)?
    };
    let mut back = Vec::new();
    for card in chosen {
        if !g.may_pay(g.item_asker(item, you), card, life(4), &KEEP)? {
            back.push(card);
        }
    }
    let back = library::ask_library_order(g, you, item.object, &back, DestinationKind::LibraryTop)?;
    g.put_into_library(&back, LibraryPlace::Top);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(YOUR_DRAW_STEP, effect, "At the beginning of your draw step, you may draw two additional cards. If you do, choose two cards in your hand drawn this turn. For each of those cards, pay 4 life or put the card on top of your library.")],
    ..oracle::SYLVAN_LIBRARY
};
