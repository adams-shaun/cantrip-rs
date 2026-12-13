use cantrip_api::*;
use cantrip_mechanics::{effects, lands, permanents_with_subtype_you_control, statics, tokens};
use cantrip_oracle as oracle;

/// "Activate only if you control five or more Vampires" (CR 602.5, checked as the ability is activated and not again as it
/// resolves): the permanents of the activator's control that are Vampires (CR 109.2), noncreature ones such as Firdoch Core
/// included, this creature among them, the type read through the words of this card's text (CR 612.2).
fn you_control_five_or_more_vampires(q: &dyn Query, asker: &Asker) -> bool {
    let vampire = q.words(asker.source).subtype(Subtype::Vampire);
    permanents_with_subtype_you_control(q, asker.controller, vampire) >= 5
}

/// Lord of Lineage, the back face (CR 712.6d): "Other Vampire creatures you control get +2/+2" (CR 613.4c, layer 7c) and the same
/// token ability as the front. It has no ability to transform back.
pub static BACK: CardDef = CardDef {
    statics: &[static_ability(
        Layer::PtModify,
        statics::other_creatures_of_subtype_you_control::<{ lands::sub(Subtype::Vampire) }>,
        statics::plus_pt::<2, 2>,
        "Other Vampire creatures you control get +2/+2.",
    )],
    abilities: &[ability(TAP, tokens::create_a_vampire_2_2_with_flying, "{T}: Create a 2/2 black Vampire creature token with flying.")],
    ..oracle::LORD_OF_LINEAGE
};

pub static CARD: CardDef = CardDef {
    abilities: &[
        ability(TAP, tokens::create_a_vampire_2_2_with_flying, "{T}: Create a 2/2 black Vampire creature token with flying."),
        ability(
            cost("{B}"),
            effects::transform_self,
            "{B}: Transform this creature. Activate only if you control five or more Vampires.",
        )
        .condition(you_control_five_or_more_vampires),
    ],
    back: Some(&BACK),
    ..oracle::BLOODLINE_KEEPER
};

/// The Vampire token both faces make.
pub static EXTRA: &[&CardDef] = &[&tokens::VAMPIRE_FLYING_2_2];
