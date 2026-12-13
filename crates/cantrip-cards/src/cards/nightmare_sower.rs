use cantrip_api::*;
use cantrip_mechanics::{effects, targets, triggers};
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::SPELL_YOU_CAST_DURING_AN_OPPONENTS_TURN,
        effects::minus_one_counters_on_target::<1>,
        "Whenever you cast a spell during an opponent's turn, put a -1/-1 counter on up to one target creature.",
    )
    .targets(&[targets::CREATURE.optional()])],
    ..oracle::NIGHTMARE_SOWER
};
