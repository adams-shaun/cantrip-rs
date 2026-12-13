use cantrip_api::*;
use cantrip_mechanics::triggers::noncreature_spell_you_cast;
use cantrip_oracle as oracle;

/// "Proliferate." (CR 701.34a): the ability's controller chooses any number of permanents and players with a counter, and
/// each chosen gets one more counter of each kind it already has. The trigger resolves above the spell that caused it
/// (CR 603.3), so it resolves even if that spell is countered.
fn proliferate(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.proliferate(item.controller, item.object)
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        when_asked(EventMask::SPELL_CAST, noncreature_spell_you_cast),
        proliferate,
        "Whenever you cast a noncreature spell, proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)",
    )],
    ..oracle::FLUX_CHANNELER
};
