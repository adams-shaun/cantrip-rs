use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

/// "Whenever another creature dies, or a creature card is put into a graveyard from anywhere other than the battlefield, or
/// a creature card leaves your graveyard" (CR 603.2c, 700.4, 603.10a): one trigger condition of three, so a single event
/// triggers it once at most.
///
/// - Another creature dies: any player's, a token included, looked back on as it last was on the battlefield - so the
///   creatures that die together with Syr Konrad each trigger it (the 2019-10-04 ruling), and Syr Konrad's own death
///   doesn't.
/// - A creature card is put into any player's graveyard from any zone but the battlefield (a library, a hand, the stack,
///   exile): a card that is a creature card in the graveyard it reached (CR 400.7), never a token or a copy, which are no
///   cards (CR 108.2, 111.1). A move from the battlefield is only ever the first condition's.
/// - A creature card leaves its controller's graveyard, to wherever it goes (`triggers::creature_card_leaves_your_graveyard`).
fn another_creature_dies_or_a_creature_card_enters_or_leaves_a_graveyard(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    triggers::another_creature_dies(q, me.source, event)
        .or_else(|| creature_card_put_into_a_graveyard_not_from_the_battlefield(q, event))
        .or_else(|| triggers::creature_card_leaves_your_graveyard(q, me, event))
}

/// "A creature card is put into a graveyard from anywhere other than the battlefield" (CR 400.7, 108.2): the card as it is in
/// the graveyard it reached, any player's. A token or a copy of a card is no card; neither should ever get there this way (a
/// token off the battlefield can't change zones, CR 111.8, and a copy of a spell ceases to exist, CR 707.10a), and if one did
/// it would not count. Where each card was put from is `Event::moved_from`: a merged creature's other cards come from the
/// battlefield with it (CR 731.3), so a merged creature dying is the one creature that died and nothing more.
fn creature_card_put_into_a_graveyard_not_from_the_battlefield(q: &dyn Query, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { new, to, .. }
            if to.is(ZoneKind::Graveyard)
                && event.moved_from() != Some(Zone::BATTLEFIELD)
                && !q.obj(*new).token
                && !q.obj(*new).card_copy
                && q.chars(*new).is(CardType::Creature) =>
        {
            Fired::PLAIN
        }
        _ => None,
    }
}

/// "{1}{B}: Each player mills a card." (CR 701.17a, 101.4): every player in the game mills one card, all at once.
fn each_player_mills_a_card(g: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> {
    let mills: Vec<(PlayerId, u32)> = g.state().apnap().map(|p| (p, 1)).collect();
    g.mill_together(&mills);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            when_asked(EventMask::ZONE_CHANGE, another_creature_dies_or_a_creature_card_enters_or_leaves_a_graveyard),
            effects::damage_each_opponent_n::<1>,
            "Whenever another creature dies, or a creature card is put into a graveyard from anywhere other than the battlefield, or a creature card leaves your graveyard, Syr Konrad deals 1 damage to each opponent.",
        ),
        ability(cost("{1}{B}"), each_player_mills_a_card, "{1}{B}: Each player mills a card."),
    ],
    ..oracle::SYR_KONRAD_THE_GRIM
};
