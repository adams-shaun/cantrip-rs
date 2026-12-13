use cantrip_api::*;
use cantrip_mechanics::{play_during_resolution, targets};
use cantrip_oracle as oracle;

/// "Choose target nonland permanent card in your graveyard. If you haven't cast a spell this turn, you may cast that card. If
/// you do, you can't cast additional spells this turn."
///
/// Whether you have cast a spell this turn is asked of the event history as the ability resolves: any spell you cast this
/// turn, from anywhere, countered or not, Conduit of Worlds itself on the turn it was cast included; an opponent's spell is not
/// yours (the rulings). The card is cast then or not at all, its costs paid and the timing of its type ignored (CR 608.2g,
/// the rulings); it is cast, never played, so a modal double-faced card's land face is not offered (CR 712.9). A cast given
/// up is reversed (CR 734.1). Once it is cast, "you can't cast additional spells this turn" is a rule about you (CR 611.2c),
/// from every zone, and wins over any effect that would let you (CR 101.2, the rulings); it ends at cleanup (CR 514.2).
fn cast_from_graveyard(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(card) = targets::object(g, item, 0) else { return Ok(()) };
    let you = item.controller;
    if g.history().casts_by(you).next().is_some() {
        return Ok(());
    }
    if !play_during_resolution::may_play(g, you, card, CastTerms::default(), false, Purpose::Cast)? {
        return Ok(());
    }
    g.end_sentence();
    g.add_player_effect(you, item.object, EffectKind::CantCastSpellsFrom(you, CastZones::ALL), Duration::EndOfTurn);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    // "You may play lands from your graveyard" (CR 305.1): each still uses a land play (CR 305.2), at the usual times (the rulings).
    play_rules: &[PlayRule::LandsFromGraveyard],
    abilities: &[ability(
        TAP,
        cast_from_graveyard,
        "{T}: Choose target nonland permanent card in your graveyard. If you haven't cast a spell this turn, you may cast that card. If you do, you can't cast additional spells this turn. Activate only as a sorcery.",
    )
    .targets(&[targets::NONLAND_PERMANENT_CARD_IN_YOUR_GRAVEYARD])
    .sorcery_speed()],
    ..oracle::CONDUIT_OF_WORLDS
};
