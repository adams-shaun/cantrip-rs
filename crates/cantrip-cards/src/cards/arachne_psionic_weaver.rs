use cantrip_api::*;
use cantrip_mechanics::{choose, web_slinging};
use cantrip_oracle as oracle;

/// The card types Arachne offers: the card types a spell can have, but creature (CR 205.2a lists 15 types). The others
/// are never a spell's type, so choosing one would tax nothing, as Land does (ruling 2025-09-19).
const TYPES: &[&str] = &["Artifact", "Battle", "Enchantment", "Instant", "Kindred", "Land", "Planeswalker", "Sorcery"];

/// "As Arachne enters, look at an opponent's hand, then choose a card type other than creature" (CR 614.12a): the opponent
/// is chosen, their hand looked at, then the type, kept on the permanent as its chosen option.
fn enters(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let opponents: Vec<PlayerId> = g.state().opponents(entering.controller).collect();
    if let Some(opponent) = choose::player(g, entering.controller, entering.object, opponents, "LookAtHand", 0)? {
        let hand = g.state().zone(Zone::hand(opponent)).to_vec();
        g.look_at(entering.controller, &hand);
    }
    choose::option_as_enters(g, entering, &CARD, 0..TYPES.len() as u8)
}

/// "Spells of the chosen type cost {1} more to cast" (CR 601.2f), whoever casts them.
fn tax(q: &dyn Query, source: ObjectId, _player: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    // A cost change of its own text (CR 601.2f): asked as that text.
    let asker = q.rule_asker(source, q.controller(source), &CARD, RuleList::CostChanges, 0);
    let Some(chosen) = choose::chosen_card_type(q, &asker) else { return CostDelta::NONE };
    match costed {
        Costed::Spell(id) if q.chars(id).is(chosen) => CostDelta::more(1),
        _ => CostDelta::NONE,
    }
}

pub static CARD: CardDef = CardDef {
    ways: &[web_slinging::way(mana("{W}"), "Web-slinging {W}")],
    enters: Some(enters),
    labels: TYPES,
    cost_changes: &[tax],
    ..oracle::ARACHNE_PSIONIC_WEAVER
};
