use cantrip_api::*;
use cantrip_mechanics::{each_opponent_sacrifices, effects};
use cantrip_oracle as oracle;

/// "A nontoken black creature" (CR 111.1, 105.2) as the permanent the alternative cost sacrifices: a creature that is a
/// card, black as the layers made it, the color word read through this spell's own text (CR 612).
fn nontoken_black_creature(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    let chars = q.chars(id);
    !q.obj(id).token && chars.is(CardType::Creature) && chars.colors.has(q.words(asker.source).color(Color::Black))
}

/// "Each opponent sacrifices a creature or planeswalker with the greatest mana value among creatures and planeswalkers they
/// control." `each_opponent_sacrifices` does the turn order, each opponent's choice among what `kind` allows (here: one of the
/// permanents tied for the greatest mana value in the group its controller has, judged before anything is sacrificed) and the
/// one sacrifice of all the choices at once (CR 101.4, 701.21a, 101.2).
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    each_opponent_sacrifices(g, item.controller, item.object, 1, |q, id| {
        effects::greatest_mana_value_creature_or_planeswalker(q, q.controller(id)).contains(&id)
    })
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[], effect),
    ways: &[way(Cost::sacrifice(1, nontoken_black_creature), ZoneKind::Hand, "Sacrifice a nontoken black creature")],
    ..oracle::FLARE_OF_MALICE
};
