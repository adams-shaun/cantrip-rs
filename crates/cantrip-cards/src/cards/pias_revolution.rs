use cantrip_api::*;
use cantrip_mechanics::effects;
use cantrip_mechanics::targets;
use cantrip_oracle as oracle;

const ASK: Question = Question::new("TakeDamageInsteadOfReturn", "have it deal 3 damage to you?", "If you don't, the artifact card returns to its owner's hand", "Take 3 damage", "Let it return").amount(3).no_default();

/// "Whenever a nontoken artifact is put into your graveyard from the battlefield": "your graveyard" is the owner's
/// (CR 400.3), judged on the board as the artifact last existed (CR 603.10a). It is one artifact permanent when it was a merged
/// permanent (its own move is the one that triggers it; its other components arrive from nowhere, CR 731.3), and the ability is
/// about the permanent, from which "that card" finds every card it became (CR 731.3c).
fn artifact_to_your_graveyard(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { old, from, to, .. }
            if from.is(ZoneKind::Battlefield)
                && *to == Zone::graveyard(q.controller(source))
                && !q.obj(*old).token
                && q.chars(*old).is(CardType::Artifact) =>
        {
            Fired::about(Target::Object(*old))
        }
        _ => None,
    }
}

/// The targeted opponent chooses whether this enchantment deals 3 damage to them (CR 608.2d); if not, that card
/// returns to its owner's hand, provided it is still in the graveyard. The choice is theirs either way.
fn return_unless_damaged(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Player(opponent) = item.target(0) else { return Ok(()) };
    if effects::ask_may(g, opponent, item.object, Purpose::Ask(&ASK))? {
        g.damage(item.object, Target::Player(opponent), 3);
        return Ok(());
    }
    if let Target::Object(artifact) = item.subject {
        let cards: Vec<ObjectId> = g.found_all_after_move(artifact).into_iter().filter(|&c| g.obj(c).zone == Zone::graveyard(item.controller)).collect();
        g.return_to_hand(&cards);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(when(EventMask::ZONE_CHANGE, artifact_to_your_graveyard), return_unless_damaged, "Whenever a nontoken artifact is put into your graveyard from the battlefield, return that card to your hand unless target opponent has this enchantment deal 3 damage to them.")
        .targets(&[targets::OPPONENT])],
    ..oracle::PIAS_REVOLUTION
};
