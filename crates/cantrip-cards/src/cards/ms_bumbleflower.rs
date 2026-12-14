use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;
use cantrip_mechanics::triggers::YOU_CAST_A_SPELL;

/// "Target opponent draws a card. Put a +1/+1 counter on target creature. It gains flying until end of turn. If this is the
/// second time this ability has resolved this turn, you draw two cards." Four sentences (CR 608.2c), each done for the targets
/// still legal (CR 608.2b). The resolution count is per source ability and turn: one earlier resolution this turn makes this the
/// second (it is asked of the event history, never kept by the card).
fn draw_counter_and_fly(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(opponent) = targets::player(g, item, 0) {
        g.draw(opponent, 1);
    }
    g.end_sentence();
    if let Some(creature) = targets::object(g, item, 1) {
        g.add_counters(creature, CounterKind::PlusOne, 1);
        g.end_sentence();
        g.add_effect(item.object, creature, EffectKind::AddKeywords(Keywords::of(&[Keyword::Flying])), Duration::EndOfTurn);
    }
    g.end_sentence();
    if g.history().resolutions(item) == 1 {
        effects::draw(g, item, 2)?;
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        YOU_CAST_A_SPELL,
        draw_counter_and_fly,
        "Whenever you cast a spell, target opponent draws a card. Put a +1/+1 counter on target creature. It gains flying until end of turn. If this is the second time this ability has resolved this turn, you draw two cards.",
    )
    .targets(&[targets::OPPONENT, targets::CREATURE])],
    ..oracle::MS_BUMBLEFLOWER
};
