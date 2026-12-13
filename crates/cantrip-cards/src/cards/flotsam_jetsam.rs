use cantrip_api::*;
use cantrip_mechanics::{choose, effects, tokens};
use cantrip_oracle as oracle;

/// Flotsam: "Mill three cards. Investigate."
fn flotsam(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::you_mill::<3>(g, item)?;
    tokens::investigate(g, item.controller)
}

/// Jetsam: "Each opponent mills three cards, then you may cast a spell from each opponent's graveyard without paying its mana
/// cost. If a spell cast this way would be put into a graveyard, exile it instead." One spell at most from each opponent's
/// graveyard, in the order their controller likes (CR 608.2g): the graveyards not cast from yet are offered together, as they are
/// then - paying for one spell may put a card into another's - until a no or nothing castable is left. A cast given up is none.
fn jetsam(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::each_opponent_mills::<3>(g, item)?;
    let mut opponents: Vec<PlayerId> = g.state().opponents(item.controller).collect();
    while !opponents.is_empty() {
        let cards: Vec<ObjectId> = opponents.iter().flat_map(|&p| g.state().zone(Zone::graveyard(p)).to_vec()).collect();
        choose::cast_up_to_among(
            g,
            item.controller,
            item.object,
            Purpose::CastFree,
            &cards,
            1,
            CastTerms { instead: Some(ManaCost::ZERO), exile_instead: ExileInstead::Spell, ..CastTerms::default() },
            |_, _, _| true,
        )?;
        // The one of them that was cast, wherever the spell is now.
        let cast = cards.into_iter().find(|&card| g.obj(card).became.is_some_and(|spell| g.history().cast_of(spell).is_some()));
        let Some(card) = cast else { return Ok(()) };
        opponents.retain(|&p| p != g.obj(card).owner);
    }
    Ok(())
}

pub static FLOTSAM: CardDef = CardDef { spell: spell(&[], flotsam), ..oracle::FLOTSAM };

pub static JETSAM: CardDef = CardDef { spell: spell(&[], jetsam), ..oracle::JETSAM };

pub static CARD: CardDef = CardDef { split: Some((&FLOTSAM, &JETSAM)), ..oracle::FLOTSAM_JETSAM };

pub static EXTRA: &[&CardDef] = &[&FLOTSAM, &JETSAM, &tokens::CLUE];
