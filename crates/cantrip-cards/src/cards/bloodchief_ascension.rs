use cantrip_api::*;
use cantrip_mechanics::effects::ask_may;
use cantrip_mechanics::triggers::EACH_END_STEP;
use cantrip_oracle as oracle;

/// The intervening "if an opponent lost 2 or more life this turn" (CR 603.4, 119.3): one opponent's total loss of the whole
/// turn, whether or not this enchantment was there for it and whatever they gained since; two opponents losing 1 each are not
/// enough. Checked as the end step begins and again as the ability resolves.
fn an_opponent_lost_two_or_more_life(q: &dyn Query, asker: &Asker) -> bool {
    q.state().opponents_ever(asker.controller).any(|opponent| q.history().life_lost(opponent) >= 2)
}

const PUT_COUNTER: Question = Question::new("QuestCounter", "put a quest counter on it?", "", "Put a counter", "Don't");

/// "You may put a quest counter on this enchantment" (CR 122.1): asked as the trigger resolves; an enchantment that has left
/// the battlefield gets nothing, the core does not put a counter on it.
fn quest_counter(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if ask_may(g, item.controller, item.object, Purpose::Ask(&PUT_COUNTER))? {
        g.add_counters(item.object, CounterKind::Quest, 1);
    }
    Ok(())
}

/// "Whenever a card is put into an opponent's graveyard from anywhere" (CR 603.2): any zone change into the graveyard of an
/// opponent of this enchantment's controller; the owner is "that player". "From anywhere" is no leaves-the-battlefield trigger
/// (CR 603.6c, 603.10a), so a card that goes with this enchantment is not looked back at. Each card of a group put there at
/// once is its own event and trigger (CR 603.2c). A token is no card (CR 111.7).
fn card_put_into_an_opponents_graveyard(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { new, to, .. }
            if to.kind() == ZoneKind::Graveyard && !q.obj(*new).token && q.state().opponents(me.controller).any(|p| p == to.player) =>
        {
            Fired::about(Target::Player(to.player))
        }
        _ => None,
    }
}

/// The intervening "if this enchantment has three or more quest counters on it" (CR 603.4), checked as the card is put into the
/// graveyard and again as the ability resolves.
fn three_quest_counters(q: &dyn Query, asker: &Asker) -> bool {
    q.state().obj(asker.source).counters(CounterKind::Quest) >= 3
}

const LOSE_LIFE: Question = Question::new("DrainTwo", "have that player lose 2 life?", "", "Drain 2", "Don't");

/// "You may have that player lose 2 life. If you do, you gain 2 life" (CR 119.3, 118.12): "if you do" asks whether the choice
/// was made, not how much was actually lost. A player who has left the game is not made to lose life.
fn drain(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.subject.player() else { return Ok(()) };
    if ask_may(g, item.controller, item.object, Purpose::Ask(&LOSE_LIFE))? {
        g.lose_life(player, 2);
        g.end_sentence();
        g.gain_life(item.controller, 2);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            EACH_END_STEP,
            quest_counter,
            "At the beginning of each end step, if an opponent lost 2 or more life this turn, you may put a quest counter on this enchantment.",
        )
        .condition(an_opponent_lost_two_or_more_life),
        triggered(
            when_asked(EventMask::ZONE_CHANGE, card_put_into_an_opponents_graveyard),
            drain,
            "Whenever a card is put into an opponent's graveyard from anywhere, if this enchantment has three or more quest counters on it, you may have that player lose 2 life. If you do, you gain 2 life.",
        )
        .condition(three_quest_counters),
    ],
    ..oracle::BLOODCHIEF_ASCENSION
};
