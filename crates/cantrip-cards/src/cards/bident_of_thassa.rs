use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

/// "Creatures your opponents control": the creatures the ability's controller does not control, read as attackers are
/// declared (CR 611.2c), so a creature that changes hands or arrives later this turn is judged as it then is.
fn creatures_your_opponents_control(q: &dyn Query, asker: &Asker, _: Target, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature) && q.controller(id) != asker.controller
}

/// "{1}{U}, {T}: Creatures your opponents control attack this turn if able." (CR 508.1d, 611.2c).
fn must_attack(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_lasting_rule(item, 0, Target::None, Duration::EndOfTurn);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        // "Whenever a creature you control deals combat damage to a player" (CR 510.2, 603.2): one trigger for each creature.
        triggered(
            when_asked(EventMask::DAMAGE, triggers::creature_you_control_deals_combat_damage_to_player),
            effects::may_draw_a_card,
            "Whenever a creature you control deals combat damage to a player, you may draw a card.",
        ),
        ability(
            cost("{1}{U}").and(TAP),
            must_attack,
            "{1}{U}, {T}: Creatures your opponents control attack this turn if able.",
        ),
    ],
    lasting_rules: &[LastingRule {
        text: "Creatures your opponents control attack this turn if able.",
        rule: LastingRuleKind::MustAttack,
        applies: creatures_your_opponents_control,
    }],
    ..oracle::BIDENT_OF_THASSA
};
