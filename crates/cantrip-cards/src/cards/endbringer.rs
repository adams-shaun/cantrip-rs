use cantrip_api::*;
use cantrip_mechanics::targets::filters;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(TAP, effects::damage_first_target::<1>, "{T}: This creature deals 1 damage to any target.").targets(&[targets::ANY]),
        ability(
            cost("{C}").and(TAP),
            effects::first_target_cant_attack_or_block_this_turn,
            "{C}, {T}: Target creature can't attack or block this turn.",
        )
        .targets(&[targets::CREATURE]),
        ability(cost("{C}{C}").and(TAP), |g, item| effects::draw(g, item, 1), "{C}{C}, {T}: Draw a card."),
    ],
    // "Untap this creature during each other player's untap step" (CR 502.3, 611.3a): the rule is true of this creature only;
    // "other" is every player but its controller, whoever owns it.
    untap_in_others_untap_steps: &[filters::this_permanent],
    ..oracle::ENDBRINGER
};
