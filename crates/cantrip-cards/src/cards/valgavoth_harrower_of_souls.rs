use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

/// "Whenever an opponent loses life for the first time during each of their turns" (CR 119.3, 603.2): an opponent lost life,
/// it is that opponent's turn, and none was lost by them before this event this turn - the history is as it was just before the
/// event, and several losses at one time are one first time. A loss earlier in the turn counts though Valgavoth wasn't there yet
/// (its ruling).
fn opponent_loses_life_first_time_on_their_turn(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    let fired = triggers::opponent_loses_life(q, me, event)?;
    match fired.subject {
        Target::Player(p) if q.state().turn.active == p && q.history().life_lost(p) == 0 => Fired::PLAIN,
        _ => None,
    }
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggers::ward_life::<2>("Ward\u{2014}Pay 2 life. (Whenever this creature becomes the target of a spell or ability an opponent controls, counter it unless that player pays 2 life.)"),
        triggered(
            when_asked(EventMask::LIFE_CHANGE, opponent_loses_life_first_time_on_their_turn).for_the_first_time(),
            effects::plus_one_counter_on_this_and_draw_a_card,
            "Whenever an opponent loses life for the first time during each of their turns, put a +1/+1 counter on Valgavoth and draw a card.",
        ),
    ],
    ..oracle::VALGAVOTH_HARROWER_OF_SOULS
};
