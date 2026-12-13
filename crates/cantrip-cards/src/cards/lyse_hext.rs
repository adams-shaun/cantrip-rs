use cantrip_api::*;
use cantrip_mechanics::{cost_reduction::noncreature_spells_you_cast, statics::have_double_strike, triggers};
use cantrip_oracle as oracle;

/// "Noncreature spells you cast cost {1} less to cast" (CR 601.2f, 118.7a).
fn noncreature_spells_cost_less(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    noncreature_spells_you_cast(q, source, player, costed, 1)
}

/// "As long as you've cast two or more noncreature spells this turn, [this creature] has double strike" (CR 611.3a, 601.2i) as a
/// static ability's `StaticDef::affects`: only the source itself. The history holds every spell cast this turn, countered ones and
/// ones cast before this creature entered too (the ruling), judged on the spell's characteristics as it was cast.
fn itself_while_you_cast_two_noncreature_spells(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    source == affected && q.history().casts_by(q.state().obj(source).controller).filter(|c| !c.is(CardType::Creature)).nth(1).is_some()
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggers::PROWESS],
    cost_changes: &[noncreature_spells_cost_less],
    statics: &[static_ability(
        Layer::Ability,
        itself_while_you_cast_two_noncreature_spells,
        have_double_strike,
        "As long as you've cast two or more noncreature spells this turn, Lyse Hext has double strike.",
    )],
    ..oracle::LYSE_HEXT
};
