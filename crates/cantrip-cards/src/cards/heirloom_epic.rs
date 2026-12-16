use cantrip_api::*;
use cantrip_api::pay::{Act, Does, ForMana, PayRule, Zones};
use cantrip_oracle as oracle;

fn creature(chars: &Chars) -> bool {
    chars.is(CardType::Creature)
}

/// "For each mana in this ability's activation cost, you may tap an untapped creature you control rather than pay that mana"
/// (CR 118.3, 601.2h): each untapped creature tapped pays one of the activation cost's mana, as many as the cost has once the
/// changes to it apply (the 2024-07-26 rulings), and it is not a {T} cost, so one that came under its controller's control
/// this turn may be tapped. The creatures are chosen as the cost is paid, after the mana abilities' window: one tapped or
/// sacrificed for mana is no longer there to tap. The cost is all generic mana, which each pays {1} of.
static TAP_CREATURES: PayRule = PayRule {
    does: Does::new(Act::Tap, Zones::BATTLEFIELD, Zones::NONE),
    takes: |q, p| pay::for_mana::untapped(q, p, creature),
    words: |_, _| "Tap an untapped creature you control rather than pay a mana".into(),
    for_mana: Some(ForMana { may_take: creature, colors: false, own: false, offered: PAY_WATERBEND }),
    ..PayRule::NOTHING
};

/// "{4}, {T}: Draw a card. For each mana in this ability's activation cost, you may tap an untapped creature you control rather
/// than pay that mana. Activate only as a sorcery."
pub static CARD: CardDef = CardDef {
    abilities: &[ability(cost("{4}, {T}"), |g, item| cantrip_mechanics::effects::draw(g, item, 1), "{4}, {T}: Draw a card. For each mana in this ability's activation cost, you may tap an untapped creature you control rather than pay that mana. Activate only as a sorcery.")
        .sorcery_speed()
        .paid_for_mana_by(&TAP_CREATURES)],
    ..oracle::HEIRLOOM_EPIC
};
