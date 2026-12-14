use cantrip_api::*;
use cantrip_mechanics::triggers::{ward, NONCREATURE_SPELL_YOU_CAST_ABOUT_IT};
use cantrip_mechanics::{amass, statics, tokens};
use cantrip_oracle as oracle;

/// "Whenever you cast a noncreature spell, amass Orcs X, where X is that spell's mana value." (CR 701.47a): the spell's mana
/// value as the ability resolves, or as it last was on the stack if it has left (CR 608.2h), an {X} in its cost counting as the
/// X announced (CR 202.3e). The spell was cast, so a copy of it is not one that triggers this.
fn amass_orcs_x(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Object(spell) = item.subject else { return Ok(()) };
    let amount = g.mana_value(spell) as i32;
    amass::amass(g, item.controller, item.object, &tokens::ORC_ARMY, Subtype::Orc, amount)
}

/// "Goblins and Orcs you control" (CR 109.2, 205.3m, 613.1f): every permanent its controller controls that the earlier layers
/// made a Goblin or an Orc, a creature or not (a Kindred permanent has creature types too), the words read through this card's
/// text (CR 612.2). Saruman himself when he is one.
fn goblins_and_orcs_you_control(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, so_far: &Chars) -> bool {
    let words = q.words(source);
    (so_far.has_subtype(words.subtype(Subtype::Goblin)) || so_far.has_subtype(words.subtype(Subtype::Orc)))
        && q.state().obj(affected).controller == q.state().obj(source).controller
}

/// "Goblins and Orcs you control have ward {2}." One static ability: a creature that is both gets one ward {2} (the ruling).
pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        NONCREATURE_SPELL_YOU_CAST_ABOUT_IT,
        amass_orcs_x,
        "Whenever you cast a noncreature spell, amass Orcs X, where X is that spell's mana value.",
    )],
    delayed: &[ward::<2>("Ward {2} (Whenever this permanent becomes the target of a spell or ability an opponent controls, counter it unless that player pays {2}.)")],
    statics: &[static_ability(Layer::Ability, goblins_and_orcs_you_control, statics::grant_delayed_ability, "Goblins and Orcs you control have ward {2}.")],
    ..oracle::SARUMAN_THE_WHITE_HAND
};

pub static EXTRA: &[&CardDef] = &[&tokens::ORC_ARMY];
