use cantrip_api::*;
use cantrip_mechanics::triggers::CAST_THIS_SPELL;
use cantrip_mechanics::{choose, select, targets, top_of_library};
use cantrip_oracle as oracle;

/// "When you cast this spell, target opponent exiles the top four cards of their library, then you may put any number of
/// land cards that player owns from exile onto the battlefield under your control." The four leave together (CR 701.13a); a
/// shorter library exiles what it has (CR 609.3). Then every face-up land card the opponent owns in exile is a candidate,
/// however it was exiled; a face-down card has no characteristics and is not one (the ruling), and is not shown to the
/// chooser. The ones chosen enter together, untapped, under the ability's controller (CR 110.2a).
fn sow(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(opponent) = item.target(0).player() else { return Ok(()) };
    let top = top_of_library(g, opponent, 4);
    g.exile_all(&top);
    let lands: Vec<ObjectId> = g
        .state()
        .zone(Zone::exile(opponent))
        .iter()
        .copied()
        .filter(|&c| !g.obj(c).face_down_card() && g.chars(c).is(CardType::Land))
        .collect();
    let chosen = choose::select(g, item.controller, item.object, Purpose::PutOntoBattlefield, lands, select::land_cards(select::ANY_NUMBER))?;
    if !chosen.is_empty() {
        let entering: Vec<(ObjectId, PlayerId, bool)> = chosen.iter().map(|&c| (c, item.controller, false)).collect();
        g.put_all_onto_battlefield_as(&entering)?;
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        CAST_THIS_SPELL,
        sow,
        "When you cast this spell, target opponent exiles the top four cards of their library, then you may put any number of land cards that player owns from exile onto the battlefield under your control.",
    )
    .targets(&[targets::OPPONENT])],
    ..oracle::OBLIVION_SOWER
};
