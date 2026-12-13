use cantrip_api::*;
use cantrip_mechanics::triggers::CAST_THIS_SPELL;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

/// "Target Angel or Human creature card from your graveyard" (CR 115.1, 205.3m): a creature card in your graveyard that is
/// an Angel or a Human, the types read through the words of this card's text (CR 612.2).
fn angel_or_human_creature_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    targets::card_in_your_graveyard(q, asker, t, &[CardType::Creature])
        && targets::subtype_card_in_your_graveyard(q, asker, t, &[Subtype::Angel, Subtype::Human])
}

/// "When you cast this spell, you may return target Angel or Human creature card from your graveyard to the battlefield"
/// (CR 603.2, 601.2i): the trigger exists apart from the spell on the stack. Melds with Gisela, the Broken Blade into
/// Brisela, Voice of Nightmares (CR 713.1a): the content's `meld`, which Gisela's ability carries out.
pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        CAST_THIS_SPELL,
        effects::may_return_first_target_to_battlefield,
        "When you cast this spell, you may return target Angel or Human creature card from your graveyard to the battlefield.",
    )
    .targets(&[target(angel_or_human_creature_card_in_your_graveyard)])],
    meld: Some(Meld { with: "Gisela, the Broken Blade", into: &super::gisela_the_broken_blade::BRISELA }),
    ..oracle::BRUNA_THE_FADING_LIGHT
};
