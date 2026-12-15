//! The parts of an activated ability's cost whose X is a mana value of what they take (CR 107.3a, 202.3): "Sacrifice a creature
//! you control with mana value X" (Sidisi, Regent of the Mire), "Discard a card with mana value X" (Kozilek, the Great
//! Distortion), "Exile one or more other artifacts you control with total mana value X" (Fabrication Foundry). A card gives one
//! with `measured(&mana_value_x::SACRIFICE, filter)`, the filter saying what else the objects must be ("a creature", "other").
//!
//! X is announced with the rest of the activation (CR 107.3a, 601.2b by way of 602.2b), up to the most what there is could pay it
//! (`PayRule::most`: the greatest mana value there is, or the total of them all); what pays it is chosen as the cost is paid,
//! after the mana abilities (CR 601.2g-h), each object's mana value read then and where it is (an {X} in a mana cost off the stack
//! is 0, CR 107.3g, 202.3e). An X that what is there then can't pay is an announcement taken back (CR 734.1). X may be 0: a
//! permanent or a card of mana value 0 pays it, but one is still taken (CR 118.3).

use cantrip_api::pay::{chosen, Act, Does, PayRule, Payment, Take, Zones};
use cantrip_api::*;

use crate::select::{mana_value_exactly, total_mana_value_at_most};

/// The greatest mana value among `eligible`, or `None` with none to take: "a [permanent or card] with mana value X" can't be paid
/// with nothing, whatever X is.
fn greatest(q: &dyn Query, _: &Payment, eligible: &[ObjectId]) -> Option<u32> {
    eligible.iter().map(|&id| q.mana_value(id)).max()
}

/// "Sacrifice a [permanent] you control with mana value X" (CR 701.21a): one of the payer's that passes the filter, of mana value
/// X as it is sacrificed. None a ban forbids, nor one a resolving spell can't cause them to sacrifice (the core's, from `does`).
pub static SACRIFICE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD),
    takes: |q, p| Take { from: chosen::permanents(q, p), rule: p.exactly(1).with(mana_value_exactly(p.n)), slots: Vec::new() },
    pay: |g, p, chosen| Ok(g.pay_with_permanents(p.payer(), PermanentAction::Sacrifice, chosen, None).then(|| chosen.to_vec())),
    words: |_, p| format!("Sacrifice a permanent with mana value {}", p.n),
    governs: "the mana value of the permanent you sacrifice",
    most: Some(greatest),
    ..PayRule::NOTHING
};

/// "Discard a card with mana value X" (CR 701.9): one card of the payer's hand, the source apart, that passes the filter and has
/// mana value X; the whole hand is shown. The instruction names a characteristic of the card, its mana value, so it is never
/// put into the graveyard unrevealed (CR 701.9c). Shown only as the action is committed (RX-9: the core's, from `does`). None a
/// resolving spell can't cause the payer to discard.
pub static DISCARD: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::GRAVEYARD),
    takes: |q, p| {
        let from = p.hand(q);
        let eligible: Vec<ObjectId> = from.iter().copied().filter(|&c| p.passes(q, c)).collect();
        let mut rule = p.exactly(1).with(mana_value_exactly(p.n));
        rule.among = (eligible != from).then_some(eligible);
        Take { from, rule, slots: Vec::new() }
    },
    pay: |g, _, chosen| {
        g.discard_paying(chosen, chosen);
        Ok(Some(chosen.to_vec()))
    },
    words: |_, p| format!("Discard a card with mana value {}", p.n),
    governs: "the mana value of the card you discard",
    most: Some(greatest),
    ..PayRule::NOTHING
};

/// Whether some of `values` add up to `x` exactly, one of them at least: "one or more ... with total mana value X". Each value
/// is a mana value, none less than 0 (CR 202.3).
fn adds_up_to(values: &[u32], x: u32) -> bool {
    if x == 0 {
        return values.contains(&0);
    }
    // More than all of them together is never made: nothing past that is looked at.
    if values.iter().map(|&v| u64::from(v)).sum::<u64>() < u64::from(x) {
        return false;
    }
    let mut makes = vec![false; x as usize + 1];
    makes[0] = true;
    for &v in values.iter().filter(|&&v| v > 0 && v <= x) {
        for total in (v as usize..=x as usize).rev() {
            makes[total] |= makes[total - v as usize];
        }
    }
    makes[x as usize]
}

/// "Exile one or more [permanents] you control with total mana value X" (CR 118.3): of the payer's that pass the filter, any that
/// add up to X exactly, one at least. The question lets no permanent be added past X (`total_mana_value_at_most`); a choice
/// that comes to less, or to nothing, doesn't pay it, and the action is taken back (CR 734.1). An ability's are exiled with its
/// source (CR 607.2a, `Payment::exile_link`).
pub static EXILE_TOTAL: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::EXILE),
    takes: |q, p| Take { from: chosen::permanents(q, p), rule: Selection::new(Count::AnyNumber).with(total_mana_value_at_most(p.n)), slots: Vec::new() },
    able: |q, p| adds_up_to(&chosen::permanents(q, p).into_iter().map(|id| q.mana_value(id)).collect::<Vec<_>>(), p.n),
    pay: |g, p, chosen| {
        let total: u64 = chosen.iter().map(|&id| u64::from(g.mana_value(id))).sum();
        if chosen.is_empty() || total != u64::from(p.n) {
            return Ok(None);
        }
        let by = p.exile_link(g);
        Ok(g.pay_with_permanents(p.payer(), PermanentAction::Exile, chosen, by).then(|| chosen.to_vec()))
    },
    words: |_, p| format!("Exile permanents with total mana value {}", p.n),
    governs: "the total mana value of the permanents you exile",
    most: Some(|q, _, eligible| (!eligible.is_empty()).then(|| eligible.iter().map(|&id| q.mana_value(id)).sum())),
    ..PayRule::NOTHING
};

#[cfg(test)]
mod tests {
    use super::adds_up_to;

    /// A total of X is some of the values exactly, one at least; X = 0 is one of value 0; past all of them together nothing is
    /// made, and nothing that large is worked out.
    #[test]
    fn a_total_of_x_is_made_of_some_of_the_values_exactly() {
        assert!(adds_up_to(&[1, 2, 3], 3) && adds_up_to(&[1, 2, 3], 6) && adds_up_to(&[1, 2, 3], 4));
        assert!(!adds_up_to(&[2, 4], 3) && !adds_up_to(&[1, 2, 3], 7));
        assert!(adds_up_to(&[0, 2], 0) && !adds_up_to(&[1, 2], 0) && !adds_up_to(&[], 0));
        assert!(!adds_up_to(&[1, 2, 3], i32::MAX as u32), "an X past every total is refused without a table that large");
    }
}
