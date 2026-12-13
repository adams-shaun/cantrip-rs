use cantrip_api::select::{Choice, SelectFn, Verdict};
use cantrip_api::*;
use cantrip_mechanics::{choose, effects, library, players, select, triggers};
use cantrip_oracle as oracle;

/// "A nontoken creature" (CR 111.1, 205.2a): a creature as its layers make it, that is a card and not a token.
fn nontoken_creature(q: &dyn Query, choice: &Choice, _: u32) -> Verdict {
    Verdict::each(choice, |id| q.chars(id).is(CardType::Creature) && !q.obj(id).token)
}

/// What an opponent may sacrifice: up to one, so choosing none is declining (CR 608.2d).
const NONTOKEN_CREATURE: select::Selection =
    select::Selection::of(select::up_to(1), &[select::part(&(nontoken_creature as SelectFn), 0, "")]).called("nontoken creature");

/// "Each opponent may sacrifice a nontoken creature of their choice. Each opponent who doesn't loses 2 life for each instant and
/// sorcery card in your graveyard."
///
/// Each opponent in turn order chooses whether to sacrifice and which, and then every chosen creature is sacrificed at once (CR
/// 101.4, 701.21a, and the ruling); an opponent with no nontoken creature is asked nothing and doesn't. Then every opponent who
/// didn't sacrifice one loses the life together (CR 119.3), counted from the controller's graveyard as it is then (CR 608.2c).
/// An opponent who has left the game is not one of "each opponent" (CR 800.4a).
fn sacrifice_or_lose_life(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let opponents: Vec<PlayerId> = g.state().apnap().filter(|&p| g.state().opponents(you).any(|o| o == p)).collect();
    let mut chosen: Vec<(PlayerId, ObjectId)> = Vec::new();
    players::each_in_turn(g, &opponents, |g, opponent| {
        let permanents = g.permanents_of(opponent);
        chosen.extend(choose::select(g, opponent, item.object, Purpose::Sacrifice, permanents, NONTOKEN_CREATURE)?.into_iter().map(|id| (opponent, id)));
        Ok(())
    })?;
    let left = g.sacrifice_each(&chosen);
    let cards = g.graveyard_of(you).iter().filter(|&&c| library::instant_or_sorcery_card(g, c)).count() as i32;
    let didnt: Vec<(PlayerId, i32)> = opponents
        .into_iter()
        .filter(|&p| g.state().in_game(p) && !chosen.iter().any(|&(who, id)| who == p && left.permanents().contains(&id)))
        .map(|p| (p, 2 * cards))
        .collect();
    g.lose_life_together(&didnt);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(triggers::INSTANT_OR_SORCERY_YOU_CAST, |g, item| effects::surveil(g, item, 1), "Whenever you cast an instant or sorcery spell, surveil 1."),
        triggered(
            triggers::YOUR_END_STEP,
            sacrifice_or_lose_life,
            "At the beginning of your end step, each opponent may sacrifice a nontoken creature of their choice. Each opponent who doesn't loses 2 life for each instant and sorcery card in your graveyard.",
        ),
    ],
    ..oracle::FANDANIEL_TELOPHOROI_ASCIAN
};
