//! With `CANTRIP_VERIFY`, what `cantrip_state::seen` says a question read is held to what the question answers: asked again
//! where every part it read is as it was, it must answer the same. A name placed too narrowly on `Seen`, or work of the layers
//! that reads more than it notes, is found by the first pair of positions that differ in what was left out.

use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use cantrip_api::*;
use cantrip_state::seen;

use crate::layers::{self, verifying};

/// The question, as one number: what it was asked of and everything it was given that is no part of the position.
type Question = u64;

thread_local! {
    /// The last answer to each question, with what it read and what that was then (`Note::print`).
    static ANSWERS: RefCell<HashMap<Question, (Note, u64, Box<dyn std::any::Any>)>> = RefCell::default();
}

/// What the note of `state` says it is now, but for the answers that are never the same twice (`Note::print`).
fn print(cards: &CardTable, state: &GameState, note: &Note) -> Option<u64> {
    note.print(state, |h| layers::hash_rules(cards, state, h))
}

/// Holds `answer`, the answer to `question` on `state` that read `note`, to the last one (above).
pub(crate) fn hold<T: PartialEq + std::fmt::Debug + 'static>(
    cards: &CardTable,
    state: &GameState,
    question: impl Hash,
    note: &Note,
    answer: T,
    what: impl FnOnce() -> String,
) {
    let mut h = DefaultHasher::new();
    (std::ptr::from_ref(cards), std::any::type_name::<T>(), state.players.len()).hash(&mut h);
    (state.judged_face_up.get(), state.judged_as.get(), state.judged_entering.get(), state.commander).hash(&mut h);
    question.hash(&mut h);
    let question = h.finish();
    seen::unnoted(|| {
        ANSWERS.with(|answers| {
            let mut answers = answers.borrow_mut();
            if let Some((read, was, before)) = answers.get(&question)
                && let Some(before) = before.downcast_ref::<T>()
                && print(cards, state, read) == Some(*was)
            {
                assert!(*before == answer, "{} answered {before:?} and now {answer:?}, and nothing it was noted to read has changed: {read:?}", what());
            }
            match print(cards, state, note) {
                Some(now) => answers.insert(question, (note.clone(), now, Box::new(answer))),
                None => answers.remove(&question),
            };
        });
    });
}

/// Whether `condition` holds for `asker` (`Condition`): every one an offer asks is asked through here, so that with
/// `CANTRIP_VERIFY` one in `STRIDE` is held to what it was noted to read.
#[inline]
pub(crate) fn holds(q: &dyn Query, condition: Condition, asker: &Asker) -> bool {
    if verifying() { held(q, condition, asker) } else { seen::counted("conditions", || condition(q, asker)) }
}

fn held(q: &dyn Query, condition: Condition, asker: &Asker) -> bool {
    const STRIDE: u32 = 4;
    thread_local! {
        static COUNT: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }
    if !COUNT.with(|c| c.replace(c.get().wrapping_add(1))).is_multiple_of(STRIDE) {
        return condition(q, asker);
    }
    let (holds, note) = seen::noting(|| condition(q, asker));
    hold(q.card_table(), q.position(), (condition as usize, format!("{asker:?}")), &note, holds, || format!("a condition of {asker:?}"));
    holds
}
