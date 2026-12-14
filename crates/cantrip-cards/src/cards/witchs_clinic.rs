use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

/// "Target commander" (CR 115.1c, 903.3): the text names no other zone, so only a permanent is a legal target (CR 115.2) - never
/// a commander spell on the stack, nor the card in the command zone or a graveyard - whoever controls it and of any card type. The
/// designation belongs to the card (`Obj::commander`): one face down or copying something else has it, as does the melded or merged
/// permanent it is part of (CR 903.3b, 903.3c); a permanent that copies a commander does not. Judged again on resolving (CR 608.2b).
fn commander_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if targets::permanent(q, id) && q.obj(id).commander)
}

/// "Target commander gains lifelink until end of turn." (CR 611.2a, 702.15)
fn gain_lifelink(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(commander) = targets::object(g, item, 0) else { return Ok(()) };
    effects::gain_lifelink_until_end_of_turn(g, item.object, commander);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        mana_ability(TAP, add(Mana::C), "{T}: Add {C}."),
        ability(cost("{2}").and(TAP), gain_lifelink, "{2}, {T}: Target commander gains lifelink until end of turn.").targets(&[target(commander_filter)]),
    ],
    ..oracle::WITCHS_CLINIC
};
