use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

/// "Target nonlegendary creature card from your graveyard" (CR 115.1, 205.4a, 109.5): a creature card in the spell controller's
/// own graveyard without the legendary supertype, read on the card there as it is cast and again as the spell resolves (CR 608.2b):
/// once another player controls the spell, "your" is theirs, and the card it was cast on is no longer a legal target.
fn nonlegendary_creature_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    targets::card_in_your_graveyard(q, asker, t, &[CardType::Creature]) && matches!(t, Target::Object(id) if !q.chars(id).supertypes.legendary)
}

/// "Return target nonlegendary creature card from your graveyard to the battlefield with a -1/-1 counter on it.": the card enters under
/// the spell controller's control (CR 110.2a) with the counter already on it, never put there afterwards (CR 122.6, 122.6a), so what
/// judges it as it enters sees the counter (a creature of power 3 enters with power 2), and one left with 0 toughness did enter and
/// then dies (CR 704.5f). A creature with the keyword persist that comes back this way has a -1/-1 counter on it, so if it dies with
/// the counter its persist does not trigger (CR 702.79a).
pub static CARD: CardDef = CardDef {
    spell: spell(
        &[target(nonlegendary_creature_card_in_your_graveyard)],
        effects::return_first_target_to_battlefield_with_counters::<{ CounterKind::MinusOne as usize }, 1>,
    ),
    ..oracle::PERSIST
};
