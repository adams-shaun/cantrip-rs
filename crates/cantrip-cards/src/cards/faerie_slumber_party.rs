use cantrip_api::*;
use cantrip_mechanics::{effects::moved_this_way, tokens};
use cantrip_oracle as oracle;

/// "Return all creatures to their owners' hands. For each opponent who controlled a creature returned this way, you create two
/// 1/1 blue Faerie creature tokens with flying and 'This token can block only creatures with flying.'" Controllers are read before
/// the creatures leave (CR 400.7); "returned this way" names no zone, so a creature exiled instead or a commander put into the
/// command zone counts (the Flood of Tears ruling, 2019-07-12; `moved_this_way`), and an opponent counts once however many of their
/// creatures were returned. The tokens are created together (CR 101.4) as one instruction after the return (CR 608.2c).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let creatures: Vec<(ObjectId, PlayerId)> =
        g.state().battlefield().into_iter().copied().filter(|&id| g.chars(id).is(CardType::Creature)).map(|id| (id, g.controller(id))).collect();
    let ids: Vec<ObjectId> = creatures.iter().map(|&(id, _)| id).collect();
    let returned = moved_this_way(g, &ids, |g| {
        g.return_to_hand(&ids);
    });
    g.end_sentence();
    let opponents: Vec<PlayerId> = g.state().opponents(item.controller).collect();
    let affected = opponents.into_iter().filter(|&p| creatures.iter().any(|&(id, c)| c == p && returned.contains(&id))).count() as u32;
    tokens::create(g, item.controller, &tokens::FAERIE_THAT_BLOCKS_ONLY_FLIERS, 2 * affected)?;
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[], effect), ..oracle::FAERIE_SLUMBER_PARTY };

pub static EXTRA: &[&CardDef] = &[&tokens::FAERIE_THAT_BLOCKS_ONLY_FLIERS];
