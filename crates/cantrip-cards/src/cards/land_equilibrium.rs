use cantrip_api::*;
use cantrip_mechanics::{chosen_to_sacrifice, lands_you_control, players};
use cantrip_oracle as oracle;

/// "If an opponent who controls at least as many lands as you do would put a land onto the battlefield" (CR 614.1a): the
/// player putting it there (CR 110.2a), whoever it enters under (the rulings: under another's control, as Yavimaya Dryad
/// puts it, all the same), and however it gets there - played or put by a spell or ability (the rulings). The object is
/// judged as it would exist on the battlefield (CR 614.12), and the lands counted as they are before it arrives. A move has
/// a player putting it only while it is going to the battlefield (`ZoneChange::put_by`).
fn opponent_with_as_many_lands_would_put_a_land(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    let Proposal::ZoneChange(z) = proposal else { return false };
    let Some(player) = z.put_by else { return false };
    q.state().opponents(asker.controller).any(|o| o == player)
        && q.chars(z.object).is(CardType::Land)
        && lands_you_control(q, player) >= lands_you_control(q, asker.controller)
}

/// "... that player instead puts that land onto the battlefield": the land goes onto the battlefield as the event and the
/// other effects have it (CR 614.6, 616.1: its own "enters tapped" too, the rulings).
fn puts_that_land_onto_the_battlefield(_: &dyn Query, _: &Asker, _: &mut Proposal) {}

/// "... then sacrifices a land of their choice": once the land is on the battlefield (CR 614.6), the player who put it there
/// sacrifices a land they control (CR 701.21a), the one that just entered among those they may choose, before anyone could
/// tap it for mana (the rulings) or anything triggered goes on the stack. Of lands put there together, each is one to
/// sacrifice a land for, all of them at once.
fn then_sacrifices_a_land(g: &mut dyn Game, asker: &Asker, put: &[Replaced]) -> Vec<Together> {
    let _ = sacrifice_a_land_for_each(g, asker.source, put);
    Vec::new()
}

/// Each player who put lands there chooses, in turn order (CR 101.4), and then they are sacrificed together.
fn sacrifice_a_land_for_each(g: &mut dyn Game, source: ObjectId, put: &[Replaced]) -> Result<(), Suspend> {
    let players: Vec<PlayerId> = g.state().apnap().collect();
    let mut chosen: Vec<(PlayerId, ObjectId)> = Vec::new();
    players::each_in_turn(g, &players, |g, player| {
        let count = put.iter().filter(|r| matches!(r.after, Proposal::ZoneChange(z) if z.put_by == Some(player))).count();
        if count > 0 {
            let lands = g.permanents_of(player).into_iter().filter(|&id| g.chars(id).is(CardType::Land)).collect();
            chosen.extend(chosen_to_sacrifice(g, player, source, count as u32, lands)?.into_iter().map(|land| (player, land)));
        }
        Ok(())
    })?;
    g.sacrifice_each(&chosen);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    replacements: &[replacement(
        ReplacementKind::ZoneChange,
        opponent_with_as_many_lands_would_put_a_land,
        puts_that_land_onto_the_battlefield,
        "puts it onto the battlefield, then sacrifices a land",
    )
    .then(then_sacrifices_a_land)],
    ..oracle::LAND_EQUILIBRIUM
};
