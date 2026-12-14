use cantrip_api::*;
use cantrip_mechanics::history;
use cantrip_oracle as oracle;

/// "Once each turn, you may pay {0} rather than pay the mana cost for a colorless spell you cast from your hand": an alternative
/// cost (CR 118.9) for a spell with no color as it would be cast (CR 601.3e, 719.3a: a prototyped one has its prototype's),
/// through the layers (devoid, Painter's Servant). The once is this permanent's own, whoever controls it: another Monolith, or
/// this one come back as a new object (CR 400.7), has its own (the ruling of Assemble the Players, worded the same). A cast it
/// paid for uses it up, countered or not; a cast for any other cost does not.
fn once_each_turn_colorless_spell_from_hand(q: &dyn Query, asker: &Asker, spell: ObjectId, player: PlayerId) -> bool {
    player == asker.controller
        && q.obj(spell).zone == Zone::hand(player)
        && q.chars(spell).colors.is_empty()
        && !history::permission_used_this_turn(q, asker.source)
}

pub static CARD: CardDef = CardDef {
    spell_alternatives: &[SpellAlternative {
        text: "Once each turn, you may pay {0} rather than pay the mana cost for a colorless spell you cast from your hand.",
        applies: once_each_turn_colorless_spell_from_hand,
        cost: InsteadOfManaCost::Mana(ManaCost::ZERO),
        flash: false,
        kind: WayKind::Other,
    }],
    ..oracle::DARKSTEEL_MONOLITH
};
