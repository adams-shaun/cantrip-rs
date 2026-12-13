use cantrip_api::*;
use cantrip_mechanics::targets;
use cantrip_oracle as oracle;

/// "If an opponent cast three or more spells this turn, you may pay {0} rather than pay this spell's mana cost" (CR 118.9, 601.2b,
/// 601.2i): a single opponent cast three or more spells this turn, whichever zone they were cast from and whether or not they have
/// resolved; copies are not cast (CR 707.10). Judged as the alternative cost is chosen.
fn an_opponent_cast_three_or_more_spells(q: &dyn Query, asker: &Asker) -> bool {
    q.state().opponents_ever(asker.controller).any(|opponent| q.history().casts_by(opponent).count() >= 3)
}

/// "Exile any number of target spells" (CR 115.1, 608.2b, 701.13): one instruction, so every target still a legal spell leaves the
/// stack at the same time (CR 608.2c, 101.4), each for its owner's exile; exiling is not countering, so a spell that can't be
/// countered is exiled too.
fn exile_the_spells(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let spells = targets::legal_objects(g, item);
    g.exile_all(&spells);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::SPELL.between(0, TargetSpec::ANY_NUMBER)], exile_the_spells),
    ways: &[way(cost("{0}"), ZoneKind::Hand, "Pay {0}").condition(an_opponent_cast_three_or_more_spells)],
    ..oracle::MINDBREAK_TRAP
};
