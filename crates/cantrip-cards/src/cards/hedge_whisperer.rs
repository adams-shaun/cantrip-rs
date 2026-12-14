use cantrip_api::*;
use cantrip_mechanics::{animate, collect_evidence, targets, Animation};
use cantrip_oracle as oracle;

/// "Target land you control becomes a 5/5 green Plant Boar creature with haste for as long as this creature remains tapped. It's
/// still a land." (CR 611.2b, 205.1b): the land keeps its types and subtypes and gains Creature, Plant and Boar, its colors
/// become green, and it is a 5/5 with haste for as long as this creature is on the battlefield and tapped, from the final
/// {T} cost: a Whisperer that left (or untapped) before this resolves leaves the land as it was. "Green", "Plant" and "Boar"
/// are words of the ability's text (CR 612.1, 612.2), read as they were when it was activated.
fn animate_land(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(land) = targets::object(g, item, 0) else { return Ok(()) };
    let words = g.words(item.object);
    animate(
        g,
        item.object,
        land,
        &Animation {
            power: 5,
            toughness: 5,
            colors: Some(words.colors(ColorSet::of(Color::Green))),
            types: TypeSet::NONE,
            subtypes: &[words.subtype(Subtype::Plant), words.subtype(Subtype::Boar)],
            all_creature_types: false,
            replaces_creature_types: false,
            keywords: Keywords::of(&[Keyword::Haste]),
            ability: None,
        },
        Duration::WhileSourceTapped,
    );
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[ability(
        cost("{3}{G}, {T}").and(collect_evidence::cost(4)),
        animate_land,
        "{3}{G}, {T}, Collect evidence 4: Target land you control becomes a 5/5 green Plant Boar creature with haste for as long as this creature remains tapped. It's still a land. Activate only as a sorcery.",
    )
    .targets(&[targets::LAND_YOU_CONTROL])
    .sorcery_speed()],
    may_not_untap: true,
    ..oracle::HEDGE_WHISPERER
};
