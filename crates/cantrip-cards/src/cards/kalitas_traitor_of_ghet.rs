use cantrip_api::*;
use cantrip_mechanics::{effects, replacements, tokens};
use cantrip_oracle as oracle;

/// "... and create a 2/2 black Zombie creature token" (CR 111.1), for each creature that would have died at that time: "you'll
/// get that many Zombies" (the ruling).
fn create_a_zombie_for_each(_: &mut dyn Game, asker: &Asker, exiled: &[Replaced]) -> Vec<Together> {
    vec![Together::CreateTokens { token: &tokens::ZOMBIE, player: asker.controller, count: exiled.len() as u32 }]
}

/// "{2}{B}, Sacrifice another Vampire or Zombie: Put two +1/+1 counters on Kalitas." (CR 608.2).
fn put_two_1_1_counters(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    !(asker.source == id)
        && (q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Vampire))
            || q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Zombie)))
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(
            cost("{2}{B}").and(sacrifice(1, put_two_1_1_counters)),
            effects::two_plus_one_counters_on_this,
            "{2}{B}, Sacrifice another Vampire or Zombie: Put two +1/+1 counters on Kalitas.",
        ),
    ],
    replacements: &[
        replacement(
            ReplacementKind::ZoneChange,
            replacements::opponents_nontoken_creature_would_die,
            replacements::exile_instead_apply,
            "If a nontoken creature an opponent controls would die, instead exile that card and create a 2/2 black Zombie creature token.",
        )
        .then(create_a_zombie_for_each),
    ],
    ..oracle::KALITAS_TRAITOR_OF_GHET
};

pub static EXTRA: &[&CardDef] = &[&tokens::ZOMBIE];
