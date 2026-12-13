use cantrip_api::*;
use cantrip_mechanics::{effects, history};
use cantrip_oracle as oracle;

/// "Creatures you control gain indestructible until end of turn." (CR 702.12b, 611.2c): the creatures its controller has as it
/// resolves. "Addendum - If you cast this spell during your main phase, put a +1/+1 counter on each of those creatures and they
/// gain vigilance until end of turn." (CR 608.2c, 122.1): "those creatures" are the first sentence's, collected once, so one
/// that the counter takes out of your control still gains vigilance. The addendum is judged as the spell resolves, by the
/// cast record's fact (CR 601.2i), for the player who cast it alone: not for a copy (rulings 2024-01-12), nor for the new
/// controller of a spell taken over on the stack (CR 109.5).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let creatures: Vec<ObjectId> = g.permanents_of(item.controller).into_iter().filter(|&id| g.chars(id).is(CardType::Creature)).collect();
    instruction(g, |g| {
        for &id in &creatures {
            g.add_effect(item.object, id, EffectKind::AddKeywords(Keywords::of(&[Keyword::Indestructible])), Duration::EndOfTurn);
        }
    });
    g.end_sentence();
    if history::you_cast_it_and_the_fact_held(g, item.object, item.controller) {
        effects::counters_on_each(g, &creatures, CounterKind::PlusOne, 1);
        instruction(g, |g| {
            for &id in &creatures {
                g.add_effect(item.object, id, EffectKind::AddKeywords(Keywords::of(&[Keyword::Vigilance])), Duration::EndOfTurn);
            }
        });
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[], effect),
    cast_fact: Some(history::cast_during_your_main_phase),
    ..oracle::UNBREAKABLE_FORMATION
};
