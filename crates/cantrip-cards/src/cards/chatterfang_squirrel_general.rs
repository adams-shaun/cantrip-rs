use cantrip_api::*;
use cantrip_mechanics::replacements::{plus_that_many, tokens_under_your_control};
use cantrip_mechanics::{targets, tokens};
use cantrip_oracle as oracle;

/// "... those tokens plus that many 1/1 green Squirrel creature tokens are created instead" (CR 614.1a): as many Squirrels as
/// the group it applied to makes (`replacements::plus_that_many`), created as the others are (tapped, attacking), without their
/// abilities (rulings 2021-06-18). The Squirrel is what Chatterfang's text says now (CR 612.4, 612.2a).
fn plus_that_many_squirrels(q: &dyn Query, me: &Asker, t: &TokenCreation) -> Vec<Plus> {
    vec![plus_that_many(q, me, &tokens::SQUIRREL, t.count)]
}

/// "Sacrifice X Squirrels" (CR 701.21a): the creature type read through Chatterfang's words (CR 612).
fn squirrel(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Squirrel))
}

/// "Target creature gets +X/-X until end of turn" (CR 611.2a), X announced as the cost was paid (CR 107.3a, 602.2b).
fn target_gets_plus_x_minus_x(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(creature) = targets::object(g, item, 0) else { return Ok(()) };
    let x = item.x as i32;
    cantrip_mechanics::pump(g, item.object, creature, x, -x);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[ability(
        cost("{B}").and(measured(&pay::chosen::SACRIFICE, squirrel)),
        target_gets_plus_x_minus_x,
        "{B}, Sacrifice X Squirrels: Target creature gets +X/-X until end of turn.",
    )
    .targets(&[targets::CREATURE])],
    // "If one or more tokens would be created under your control": whose they would be, not who makes them (ruling 2025-01-24).
    replacements: &[plus_tokens(
        tokens_under_your_control,
        plus_that_many_squirrels,
        "creates those tokens plus that many 1/1 green Squirrel creature tokens instead",
    )],
    ..oracle::CHATTERFANG_SQUIRREL_GENERAL
};

pub static EXTRA: &[&CardDef] = &[&tokens::SQUIRREL];
