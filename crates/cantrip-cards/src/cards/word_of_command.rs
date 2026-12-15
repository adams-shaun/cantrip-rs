use cantrip_api::*;
use cantrip_mechanics::play_during_resolution::{self, Play};
use cantrip_mechanics::{choose, select, targets};
use cantrip_oracle as oracle;

/// "Look at target opponent's hand and choose a card from it. You control that player until Word of Command finishes
/// resolving. The player plays that card if able. While doing so, the player can activate mana abilities only if they're
/// from lands that player controls and only if mana they produce is spent to activate other mana abilities of lands the
/// player controls and/or to play that card. If the chosen card is cast as a spell, you control the player while that spell
/// is resolving." (CR 724.2, 724.5, 724.7, 608.2g, 305.1)
fn effect(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = targets::player(g, item, 0) else { return Ok(()) };
    let hand = g.state().zone(Zone::hand(player)).to_vec();
    g.look_at(item.controller, &hand);
    let chosen = choose::select(g, item.controller, item.object, Purpose::Play, hand, select::CARD)?;
    g.control_until_resolved(item, player);
    let Some(&card) = chosen.first() else { return Ok(()) };
    // To play it is to play it as a land - only in that player's turn, with a land play left (CR 305.2-3; the rulings) - or to
    // cast it (CR 701.18b), by a way of casting it its player is able to (CR 608.2g; "if there is a non-mana way to cast a
    // spell, ... you may require that way to be used"): one some choices of theirs would complete (`able`).
    // "While doing so ...": only lands' mana abilities, each only if some of its mana is spent on the card; the rest is left
    // as ordinary mana, and mana already floating may pay (owner ruling 2026-11-27, `CastTerms::land_mana_only`).
    let terms = CastTerms { caster: Some(player), if_able: true, land_mana_only: true, ..CastTerms::default() };
    let mut plays = play_during_resolution::ways(g, card, player, terms);
    plays.retain(|&(_, play)| match play {
        Play::Land(_) => true,
        Play::Cast(way) => able::castable(g, card, CastTerms { way: Some(way), ..terms }),
    });
    // The player's choice, and so the controller's (CR 724.5): which face, where the card can be played more than one way.
    let Some(play) = play_during_resolution::choose(g, player, card, &plays)? else { return Ok(()) };
    match play {
        Play::Land(way) => {
            g.play_land_during_resolution_by(card, player, way)?;
        }
        Play::Cast(way) => {
            // Able, it is cast: a choice of the controller's that can't complete it is reversed and made again (`if_able`).
            if g.cast_during_resolution_as(card, CastTerms { way: Some(way), ..terms })?
                && let Some(spell) = g.state().stack.last().map(|i| i.object)
            {
                g.control_while_spell_resolves(item, player, spell);
            }
        }
    }
    Ok(())
}

/// Whether the player is able to cast the card (docs/rules-exceptions.md, RX-13): a search of every choice the cast asks -
/// its modes, X, targets and costs, and each mana ability activated while it is paid for, in every order, so that one that
/// frees or makes what another needs comes first (Phyrexian Tower sacrificing Collector Ouphe, which kept Seat of the Synod
/// from making the {U}) - made on a hidden copy of the game (`Game::cast_trial`), the copy's cast given each way of answering
/// in turn until one completes it. Within its cap it is exact; past it, the card is taken as not able to be cast.
mod able {
    use cantrip_api::*;
    use std::collections::HashSet;
    use std::hash::{DefaultHasher, Hash, Hasher};

    /// The most work the search does: each try counts one, and one for each answer it replays. Past it, not able (RX-13).
    const MOST_WORK: usize = 1 << 14;

    /// A way of answering to follow: the answers in order, and how many of them came before the cast's payment began.
    struct Way {
        answers: Vec<Answer>,
        began: Option<usize>,
    }

    /// Whether some way of answering the questions casting `card` by `terms` asks completes the cast (CR 601.2, 608.2g).
    pub(super) fn castable(g: &mut dyn Game, card: ObjectId, terms: CastTerms) -> bool {
        let mut trial = g.cast_trial(card, terms);
        // Depth first, each question's answers in the order the trial lists them.
        let mut waiting = vec![Way { answers: Vec::new(), began: None }];
        // The payments met: the answers before the payment began, and the position it waits in. One met again goes on as it
        // did the first time (`Tried::Asks`), so it is not followed again: the orders of activating the same mana abilities.
        let mut met: HashSet<(u64, u64)> = HashSet::new();
        let mut work = 0usize;
        while let Some(way) = waiting.pop() {
            work += 1 + way.answers.len();
            if work > MOST_WORK {
                return false;
            }
            match trial.try_answers(&way.answers, MOST_WORK - work + 1) {
                Tried::Cast => return true,
                Tried::Failed | Tried::Unjudged => {}
                Tried::Asks { request, answers: tries, position, .. } => {
                    let paying = matches!(request.kind, RequestKind::PayCosts { announcing: false, .. });
                    let began = way.began.or(paying.then_some(way.answers.len()));
                    if let Some(began) = began {
                        let mut before = DefaultHasher::new();
                        way.answers[..began].hash(&mut before);
                        if !met.insert((before.finish(), position)) {
                            continue;
                        }
                    }
                    // Tried first is the first listed: pushed last.
                    for answer in tries.into_iter().rev().filter(|a| worth_trying(&request.kind, a)) {
                        let mut answers = way.answers.clone();
                        answers.push(answer);
                        waiting.push(Way { answers, began });
                    }
                }
            }
        }
        false
    }

    /// Whether an answer could be the one that completes the cast where others don't do the same: giving the cast up never
    /// does, and an X is tried by the number announced, which raising it, lowering it and confirming it only reach again.
    fn worth_trying(kind: &RequestKind, answer: &Answer) -> bool {
        let announcing = matches!(kind, RequestKind::PayCosts { announcing: true, .. });
        match answer {
            Answer::Cancel => false,
            Answer::Act(a) => match a.kind {
                ActionKind::CancelCasting => false,
                ActionKind::IncreaseX | ActionKind::DecreaseX | ActionKind::ConfirmCasting => !announcing,
                _ => true,
            },
            _ => true,
        }
    }
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[targets::OPPONENT], effect),
    ..oracle::WORD_OF_COMMAND
};
