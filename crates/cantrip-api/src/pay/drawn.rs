//! The parts that draw on what a player has that is no object (`Does::draws`): life (CR 119.4) and energy (CR 107.14). They take
//! nothing; their number is how much. Whether the payer has that much, together with the other parts of the payment that draw on the
//! same (CR 118.3), and whether a ban forbids paying it (Platinum Emperion's "your life total can't change", Yasharn's "can't pay life"), is the
//! core's to judge from what they draw on (`cantrip_rules`' `pay::bans`), for every reader alike.

use super::{Does, Draws, PayRule};

/// "Pay N life" (CR 119.4), and "Pay X life" with the X announced as its number (CR 107.3a, `PayPart::x`): `life`, `pay_x_life`.
/// Paid where the payer has at least that much life (0 always, CR 119.4b), and as a life payment, which effects that replace paying
/// life see (Ashiok, Wicked Manipulator).
pub static LIFE: PayRule = PayRule {
    does: Does::drawing(Draws::Life),
    pay: |g, p, chosen| {
        g.pay_life(p.payer(), p.n);
        Ok(Some(chosen.to_vec()))
    },
    words: |_, p| format!("Pay {} life", p.n),
    told: Some((crate::CostPaymentKind::Life, crate::Purpose::Choose)),
    ..PayRule::NOTHING
};

/// "Pay {E}{E}" (CR 107.14): energy counters the payer has, removed (CR 122.1).
pub static ENERGY: PayRule = PayRule {
    does: Does::drawing(Draws::Energy),
    pay: |g, p, chosen| {
        g.pay_energy(p.payer(), p.n);
        Ok(Some(chosen.to_vec()))
    },
    words: |_, p| format!("Pay {} energy", p.n),
    told: Some((crate::CostPaymentKind::Energy, crate::Purpose::Choose)),
    ..PayRule::NOTHING
};
