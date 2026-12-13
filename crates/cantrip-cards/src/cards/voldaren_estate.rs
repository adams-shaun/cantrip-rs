use cantrip_api::*;
use cantrip_mechanics::{cost_reduction, lands, tokens};
use cantrip_oracle as oracle;

pub static CARD: CardDef = CardDef {
    abilities: &[
        mana_ability(TAP, add(Mana::C), "{T}: Add {C}."),
        mana_ability(
            TAP.and(life(1)),
            add_any_color(1).only_for(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Vampire))),
            "{T}, Pay 1 life: Add one mana of any color. Spend this mana only to cast a Vampire spell.",
        ),
        ability(
            cost("{5}").and(TAP),
            |g, item| tokens::create_blood(g, item.controller),
            "{5}, {T}: Create a Blood token. This ability costs {1} less to activate for each Vampire you control.",
        )
        .cost_change(cost_reduction::ability_cheaper_per_subtype_you_control::<{ lands::sub(Subtype::Vampire) }>),
    ],
    ..oracle::VOLDAREN_ESTATE
};

pub static EXTRA: &[&CardDef] = &[&tokens::BLOOD];
