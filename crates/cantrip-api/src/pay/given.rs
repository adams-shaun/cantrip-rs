//! The parts that take what they are given, never chosen (`What`): the permanent that gave the ability whose cost it is (CR
//! 201.5a). Each says what it does and to which, and the core pays it as any part: what the rules forbid it to take, as a
//! sacrifice a ban reaches, is the core's to judge (`Does`), and nothing is asked for it.

use super::{Act, Does, PayRule, Payment, Take, What, Zones};
use crate::{is_live, Query};
use cantrip_state::{ObjectId, ZoneKind};

/// The permanent that gave the ability, while it is still the permanent it was on the battlefield (CR 400.7).
fn giver_there(q: &dyn Query, p: &Payment) -> Option<ObjectId> {
    p.giver().filter(|&g| is_live(q, g) && q.obj(g).zone.is(ZoneKind::Battlefield))
}

/// The words of a part that does `verb` to the giver ("Sacrifice Deconstruction Hammer").
fn giver_words(q: &dyn Query, p: &Payment, verb: &str) -> String {
    match p.giver() {
        Some(g) => format!("{verb} {}", q.chars(g).name),
        None => verb.to_owned(),
    }
}

/// "Sacrifice [the card that gives this ability]" (CR 201.5a, 701.21a): Deconstruction Hammer's "{3}, {T}, Sacrifice
/// Deconstruction Hammer", which the Hammer gives the equipped creature. Only the payer's to sacrifice, and none a ban
/// forbids (the core's, from `does`).
pub static SACRIFICE_GIVER: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD).to(What::Giver),
    takes: |q, p| Take::given(giver_there(q, p)),
    pay: |g, p, given| Ok((g.sacrifice(p.payer(), given).permanents().len() == given.len()).then(|| given.to_vec())),
    words: |q, p| giver_words(q, p, "Sacrifice"),
    ..PayRule::NOTHING
};

/// "Exile [the card that gives this ability]" (CR 201.5a, 406.2): The Dominion Bracelet's "{15}, Exile The Dominion Bracelet",
/// which the Bracelet gives the equipped creature. Whoever controls it: only a sacrifice is limited to the payer's permanents.
pub static EXILE_GIVER: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::EXILE).to(What::Giver),
    takes: |q, p| Take::given(giver_there(q, p)),
    pay: |g, _, given| {
        let exiled = g.exile_all(given);
        Ok((exiled.len() == given.len()).then(|| given.to_vec()))
    },
    words: |q, p| giver_words(q, p, "Exile"),
    ..PayRule::NOTHING
};

/// "Tap [the card that gives this ability]" (CR 201.5a, 118.3, 701.26a): Fishing Pole's "{1}, {T}, Tap Fishing Pole", which
/// the Pole gives the equipped creature. Untapped, whoever controls it, and with no summoning-sickness limit, which only the
/// {T} symbol has (CR 302.6).
pub static TAP_GIVER: PayRule = PayRule {
    does: Does::new(Act::Tap, Zones::BATTLEFIELD, Zones::NONE).to(What::Giver),
    takes: |q, p| Take::given(giver_there(q, p).filter(|&g| !q.obj(g).tapped)),
    pay: |g, p, given| Ok(p.tap(g, given)),
    words: |q, p| giver_words(q, p, "Tap"),
    ..PayRule::NOTHING
};
