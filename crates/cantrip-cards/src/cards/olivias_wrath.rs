use cantrip_api::*;
use cantrip_mechanics::{effects, permanents_with_subtype_you_control};
use cantrip_oracle as oracle;

/// "Each non-Vampire creature gets -X/-X until end of turn, where X is the number of Vampires you control" (CR 608.2h, 611.2c):
/// X is counted once, as the spell resolves, among the permanents its controller controls that are Vampires (CR 109.2), noncreature
/// ones such as Firdoch Core included (a Kindred permanent has creature types, CR 308.2), and it stays that amount from then on.
/// The creatures that get it are those on the battlefield then that are not Vampires, whoever controls them, in one instruction.
/// "Vampire" is a word of the spell's text, read through its words, so a text change (CR 612) changes both the count and the
/// creatures spared.
fn resolve(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let vampire = g.words(item.object).subtype(Subtype::Vampire);
    let x = permanents_with_subtype_you_control(g, item.controller, vampire) as i32;
    effects::pump_creatures_where(g, item.object, |q, id| !q.chars(id).has_subtype(vampire), -x, -x);
    Ok(())
}

pub static CARD: CardDef = CardDef { spell: spell(&[], resolve), ..oracle::OLIVIAS_WRATH };
