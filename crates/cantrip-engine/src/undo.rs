//! Taking back a mana ability: a courtesy of the table, not a rule, so it is offered only while nothing hidden has been
//! shown and nothing has followed from it. While the last answer a player gave activated a mana ability (CR 605.1a),
//! and it and everything since only tapped, sacrificed from the battlefield, removed counters, added mana or cost life
//! - a land, Black Lotus, Lotus Petal, Pentad Prism, a Treasure - the player may take it back, and the game goes back to
//! before it through the game-log tree (`Game::goto`). Never taken back: an ability whose cost discards (Lion's Eye
//! Diamond shows the hand), and one that triggered anything (Chromatic Star draws). A mana ability that asks which mana it
//! adds as it resolves (Reflecting Pool) is followed through that question and taken back as any other, its answer with
//! it (`Undo::track`). Any other answer, casting a spell included, clears what can be taken back.
//!
//! The host and the scenario runner share it: what one offers, the other can script (`Bot1.Undo`).

use cantrip_api::*;
use cantrip_rules::Game;
use cantrip_rules::tree::NodeId;

/// The mana abilities that can still be taken back, latest last, each with what its keeper holds beside it (the host's
/// told events and handles; nothing for the scenario runner).
pub struct Undo<T> {
    entries: Vec<Entry<T>>,
    pending: Option<(Before, T, Option<usize>, usize)>,
}

struct Entry<T> {
    player: PlayerId,
    source: ObjectId,
    node: NodeId,
    kept: T,
}

/// An answer about to be given, as taking it back needs it remembered.
pub struct Before {
    player: PlayerId,
    source: Option<ObjectId>,
    node: NodeId,
    log_from: usize,
    triggers: usize,
    stack: usize,
    priority_depth: Option<usize>,
    cancels: bool,
}

impl Before {
    /// Whether the answer activates a mana ability that could be taken back, for a keeper to know whether to save
    /// what it would need.
    pub fn is_mana(&self) -> bool {
        self.source.is_some()
    }
}

impl<T> Default for Undo<T> {
    fn default() -> Self {
        Undo { entries: Vec::new(), pending: None }
    }
}

impl<T> Undo<T> {
    /// Notes `answer`, about to be given by `player`.
    pub fn before(game: &Game, player: PlayerId, answer: &Answer) -> Before {
        Before {
            player,
            source: mana_activation(game, player, answer),
            node: game.checkpoint(),
            log_from: game.log.len(),
            triggers: game.state.triggers.len(),
            stack: game.state.stack.len(),
            priority_depth: matches!(game.pending().map(|r| &r.kind), Some(RequestKind::Priority { .. })).then_some(game.state.agenda.len()),
            cancels: matches!(answer, Answer::Act(action) if action.kind == ActionKind::CancelCasting),
        }
    }

    /// Whether the answer `before` noted, now given, may be taken back. If not, nothing before it may be either.
    pub fn may_take_back(&mut self, game: &Game, before: &Before) -> bool {
        let asks_again = game.pending().is_some_and(|next| {
            next.player == before.player && matches!(next.kind, RequestKind::Priority { .. } | RequestKind::PayCosts { .. })
        });
        // A trigger is something the ability did (Chromatic Star's draw), waiting or on the stack, even before anyone
        // has seen what it does.
        let undoable = before.source.is_some()
            && asks_again
            && only_mana(&game.log[before.log_from.min(game.log.len())..])
            && game.state.triggers.len() <= before.triggers
            && game.state.stack.len() <= before.stack;
        if !undoable {
            self.entries.clear();
        }
        undoable
    }

    /// Follows a mana activation across the questions it asks before it is over: its cost's, and those its effect asks as it
    /// resolves (CR 605.3a) - Reflecting Pool's and Jeweled Amulet's type, Relic of Sauron's colors, Mana Flare's type for the
    /// land it was tapped with. Only public payment and mana questions are followed (`own_question`); any other question
    /// conservatively ends the courtesy undo history. Once the activation is over it is judged as one asked nothing
    /// (`may_take_back`), from the answer that began it, and taking it back goes to before that answer: the tap, the mana
    /// and the answers all go, and tapping again asks again.
    pub fn track(&mut self, game: &Game, before: Before, kept: Option<T>) -> bool {
        if let Some((start, saved, depth, previously_activated)) = self.pending.take() {
            if under_way(game, &start, depth) {
                if own_question(game, &start, depth) {
                    let count = activation_count(game, &start);
                    self.pending = Some((start, saved, depth, count));
                    return true;
                }
                self.entries.clear();
                return false;
            }
            // Each answer redoes the activation from its start (`Game::answer`), so the records made before the last
            // question are made again: one past them is the activation's own, its costs paid after that question; as many
            // as there were, where it had been activated and its effect was asking (its record is made before its effect,
            // CR 605.3a). Fewer, it was given up and reverted.
            let completed = !before.cancels && activation_count(game, &start) >= previously_activated.max(1);
            if completed && self.may_take_back(game, &start) { self.push(start, saved); return true; }
            self.entries.clear();
            return false;
        }
        if let Some(saved) = kept {
            let depth = before.priority_depth;
            if under_way(game, &before, depth) {
                if own_question(game, &before, depth) {
                    let count = activation_count(game, &before);
                    self.pending = Some((before, saved, depth, count));
                    return true;
                }
                self.entries.clear();
                return false;
            }
            if self.may_take_back(game, &before) { self.push(before, saved); return true; }
            return false;
        }
        if self.may_take_back(game, &before) { /* No retained snapshot means no undo entry. */ }
        false
    }

    /// Records the answer `before` noted as one that may be taken back, with what the keeper holds beside it. Call
    /// only when [`Undo::may_take_back`] said so.
    pub fn push(&mut self, before: Before, kept: T) {
        let source = before.source.expect("a mana ability");
        self.entries.push(Entry { player: before.player, source, node: before.node, kept });
    }

    /// Whether this player has an activation being followed through its payment questions.
    pub fn pending_for(&self, player: PlayerId) -> bool {
        self.pending.as_ref().is_some_and(|(before, _, _, _)| before.player == player)
    }

    /// The permanent whose mana ability `player` may take back now, if any.
    pub fn offered(&self, player: PlayerId) -> Option<ObjectId> {
        if self.pending.is_some() { None } else { self.entries.last().filter(|e| e.player == player).map(|e| e.source) }
    }

    /// What the keeper holds beside the latest entry.
    pub fn last_kept(&mut self) -> Option<&mut T> {
        if let Some((_, kept, _, _)) = &mut self.pending { Some(kept) } else { self.entries.last_mut().map(|e| &mut e.kept) }
    }

    /// Takes back the latest mana ability `player` activated: the game goes back to the node before it, and what the
    /// keeper held beside it is returned. None if `player` has nothing to take back.
    pub fn take_back(&mut self, game: &mut Game, player: PlayerId) -> Option<T> {
        self.offered(player)?;
        let entry = self.entries.pop()?;
        game.goto(entry.node);
        Some(entry.kept)
    }

    /// Nothing may be taken back any more: a concession, or the game set aside.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.pending = None;
    }
}

/// Whether the activation `start` noted is not over yet, the game asking something of it. One begun at priority has its
/// own frame (`depth`), there until it is over. One begun while a payment asks has none: the payment's frame goes on after
/// it, so it is under way while the question is one only an activating mana ability asks - which mana it adds - and over
/// once the payment asks again.
fn under_way(game: &Game, start: &Before, depth: Option<usize>) -> bool {
    match depth {
        Some(depth) => game.state.agenda.get(depth).is_some_and(|f| {
            matches!(f.kind, cantrip_state::FrameKind::Act { player } if player == start.player)
        }),
        None => game.pending().is_some_and(|r| r.player == start.player && mana_question(&r.kind, start)),
    }
}

/// Whether what the game asks now is a public question of the activation `start` noted, asked of its player: its cost's
/// payment (one begun at priority; one begun within a payment pays its own cost inside it, after which the payment's own
/// questions are the payment's), or which mana it adds.
fn own_question(game: &Game, start: &Before, depth: Option<usize>) -> bool {
    game.pending().is_some_and(|r| {
        r.player == start.player
            && (mana_question(&r.kind, start)
                || depth.is_some() && matches!(r.kind, RequestKind::PayCosts { .. } | RequestKind::ChooseCostPayment { .. }))
    })
}

/// Whether `kind` asks which mana a mana ability adds as it resolves (CR 605.3a, 106.1b): colors (Relic of Sauron's
/// combination), a type among mana types (Reflecting Pool, Jeweled Amulet, Mana Flare, a replacement
/// effect's "mana of any type"), or a choice the activated source's own ability offers (Adarkar Unicorn's bundles). Nothing
/// hidden is in any of them; following one only waits for the activation to be over, and what it did is then judged as
/// any other's (`may_take_back`): a reveal, a draw, a shuffle or a trigger still keeps it (Phyrexian Altar sacrificing
/// Blightsteel Colossus, Wizard's Rockets).
fn mana_question(kind: &RequestKind, start: &Before) -> bool {
    match kind {
        RequestKind::ChooseColors { .. } => true,
        RequestKind::ChooseModes { source, modes, .. } => Some(*source) == start.source || modes.iter().all(|m| matches!(m, Label::ManaType(_))),
        _ => false,
    }
}

/// Replayed activation records for this source since the answer that began the activation: each answer redoes the run
/// from its start, so what was recorded before the question is recorded again.
fn activation_count(game: &Game, before: &Before) -> usize {
    game.log[before.log_from.min(game.log.len())..].iter().filter(|r| matches!(r.event,
        Event::AbilityActivated { source, player, .. } if Some(source) == before.source && player == before.player)).count()
}

/// The source of a mana ability or mana special action `answer` takes, if it could be taken back. Discard costs show
/// hidden information and cannot be taken back.
fn mana_activation(game: &Game, player: PlayerId, answer: &Answer) -> Option<ObjectId> {
    let Answer::Act(action) = answer else { return None };
    let source = action.source.filter(|_| action.kind == ActionKind::ActivateAbility)?;
    if cantrip_rules::mana_special_action(&game.state, player, action.index).is_some_and(|grant| grant.source == source) {
        return Some(source);
    }
    match game.chars(source).abilities().nth(action.index as usize).map(|a| game.cards.ability(a)) {
        Some(AbilityDef::Activated(d)) if d.is_mana_ability() && !d.cost.parts.discards_hand() && !d.cost.discards_self() && d.cost.parts.discards() == 0 => {
            Some(source)
        }
        _ => None,
    }
}

/// Whether these entries are only what a mana ability does: taps, sacrifices from the battlefield, counters removed (Pentad
/// Prism's charge counter), mana made and spent, and life paid or lost for it.
fn only_mana(records: &[Record]) -> bool {
    records.iter().all(|r| match r.event {
        Event::ZoneChange { from, reason, .. } => reason == ZoneReason::Sacrifice && from.kind() == ZoneKind::Battlefield,
        Event::Tapped { .. }
        | Event::CountersRemoved { .. }
        | Event::TappedForMana { .. }
        | Event::ManaSpent { .. }
        | Event::SpentOnX { .. }
        | Event::LifeChange { .. }
        // Damage a mana ability deals to its controller given as poison counters instead (Phyrexian Unlife at 0 or less
        // life, CR 120.3b), as life lost the same way is.
        | Event::PlayerCountersPut { .. }
        | Event::AbilityActivated { .. }
        | Event::Resolved { .. }
        | Event::Damage { target: Target::Player(_), .. } => true,
        _ => false,
    })
}
