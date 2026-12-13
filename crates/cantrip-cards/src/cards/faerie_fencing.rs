use cantrip_api::*;
use cantrip_mechanics::{history, lands, pump, targets};
use cantrip_oracle as oracle;

/// "Target creature gets -X/-X until end of turn. That creature gets an additional -3/-3 until end of turn if you
/// controlled a Faerie as you cast this spell." Whether you did is what the board was as the spell became cast (CR
/// 601.2i), kept in its cast record: a Faerie lost since still counts, one gained since does not (the ruling), and a copy,
/// which was not cast (CR 707.10), never has it, nor does the new controller of one taken over on the stack (CR 109.5).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(creature) = targets::object(g, item, 0) else { return Ok(()) };
    let x = item.x as i32;
    pump(g, item.object, creature, -x, -x);
    // A sentence ends (CR 608.2c): the state triggers judge what it did before the next (`Game::end_sentence`).
    g.end_sentence();
    if history::you_cast_it_and_the_fact_held(g, item.object, item.controller) {
        pump(g, item.object, creature, -3, -3);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::CREATURE], effect),
    cast_fact: Some(history::controlled_a_as_cast::<{ lands::sub(Subtype::Faerie) }>),
    ..oracle::FAERIE_FENCING
};
