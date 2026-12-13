use cantrip_api::*;
use cantrip_mechanics::{behold, effects, lands, targets, tokens, triggers};
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    abilities: &[
        // "Pashalik Mons deals 1 damage to any target." (CR 120.3, 113.7a): Pashalik Mons is the source even after it has left the
        // battlefield, dealing the damage as it last existed there.
        // "Whenever Pashalik Mons or another Goblin you control dies" (CR 700.4, 603.10a): looked back on, so Pashalik Mons
        // dying together with other Goblins triggers once for each of them and once for itself.
        triggered(
            when_asked(EventMask::ZONE_CHANGE, triggers::this_or_another_of_subtype_you_control_dies::<{ lands::sub(Subtype::Goblin) }>),
            effects::damage_first_target::<1>,
            "Whenever Pashalik Mons or another Goblin you control dies, Pashalik Mons deals 1 damage to any target.",
        )
        .targets(&[targets::ANY]),
        // "Create two 1/1 red Goblin creature tokens." (CR 701.7a): both at once.
        ability(
            cost("{3}{R}").and(sacrifice(1, behold::goblin)),
            tokens::create_goblins::<2>,
            "{3}{R}, Sacrifice a Goblin: Create two 1/1 red Goblin creature tokens.",
        ),
    ],
    ..oracle::PASHALIK_MONS
};

pub static EXTRA: &[&CardDef] = &[&tokens::GOBLIN];
