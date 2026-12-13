use cantrip_api::*;
use cantrip_mechanics::statics::{grant_delayed_ability, other_creatures_you_control};
use cantrip_mechanics::triggers::YOUR_UPKEEP;
use cantrip_mechanics::library;
use cantrip_oracle as oracle;

/// "{T}: Add one mana of any color." Esika's own mana ability, and the one it gives the other legendary creatures (CR 113.7):
/// each creature is the source of its own, so its {T} waits out its summoning sickness (CR 302.6).
const ANY_COLOR: AbilityDef = mana_ability(TAP, add_any_color(1), "{T}: Add one mana of any color.");

/// "Other legendary creatures you control" (CR 613.1f, layer 6): `other_creatures_you_control` that are legendary, as the
/// earlier layers made them.
fn other_legendary_creatures_you_control(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, so_far: &Chars) -> bool {
    so_far.supertypes.legendary && other_creatures_you_control(q, source, affected, so_far)
}

/// "... have vigilance and "{T}: Add one mana of any color."" (CR 702.20, 611.3a, layer 6): the keyword and the mana ability
/// this card lists as its delayed ability, one sentence and so one continuous effect, applied at any moment to whatever
/// the text then describes.
fn have_vigilance_and_any_color(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    chars.keywords = chars.keywords.with(Keyword::Vigilance);
    grant_delayed_ability(view, source, chars);
}

fn is_creature_or_planeswalker(q: &dyn Query, card: ObjectId) -> bool {
    let c = q.chars(card);
    c.is(CardType::Creature) || c.is(CardType::Planeswalker)
}

/// "Reveal cards from the top of your library until you reveal a creature or planeswalker card. Put that card onto the
/// battlefield and the rest on the bottom of your library in a random order" (CR 701.20, 401.4). A card in the library has only
/// its front face's characteristics (CR 712.6a), and a double-faced card enters front face up (CR 712.11). A library holding
/// no such card is revealed whole and put back in a random order (the ruling).
fn reveal_until_creature_or_planeswalker(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let (found, rest) = library::reveal_until(g, you, &is_creature_or_planeswalker);
    if let Some(card) = found {
        g.put_onto_battlefield(card, you, false)?;
    }
    library::rest_to_bottom_in_random_order(g, you, &rest);
    Ok(())
}

pub static BACK: CardDef = CardDef {
    abilities: &[triggered(
        YOUR_UPKEEP,
        reveal_until_creature_or_planeswalker,
        "At the beginning of your upkeep, reveal cards from the top of your library until you reveal a creature or planeswalker card. Put that card onto the battlefield and the rest on the bottom of your library in a random order.",
    )],
    ..oracle::THE_PRISMATIC_BRIDGE
};

pub static CARD: CardDef = CardDef {
    abilities: &[ANY_COLOR],
    delayed: &[ANY_COLOR],
    statics: &[static_ability(
        Layer::Ability,
        other_legendary_creatures_you_control,
        have_vigilance_and_any_color,
        "Other legendary creatures you control have vigilance and \"{T}: Add one mana of any color.\"",
    )],
    back: Some(&BACK),
    ..oracle::ESIKA_GOD_OF_THE_TREE
};
