use cantrip_api::*;
use cantrip_mechanics::{attach, targets};
use cantrip_oracle as oracle;

/// "Enchanted creature can attack as though it had haste. {0}: Untap enchanted creature. Activate only during your turn and only once each turn." (CR 604.1).
fn untap_enchanted_creature_activate_only_rule(
    q: &dyn Query,
    asker: &Asker,
    attacker: ObjectId,
    _: Target,
) -> bool {
    attach::attached_to_it(q, asker, attacker)
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(
                cost("{0}"),
                attach::untap_enchanted,
                "{0}: Untap enchanted creature. Activate only during your turn and only once each turn.",
            )
            .once_each_turn()
            .timing(Timing::OwnTurn),
    ],
    enchant: Some(targets::CREATURE),
    attacks_as_though_haste: &[untap_enchanted_creature_activate_only_rule],
    ..oracle::INSTILL_ENERGY
};
