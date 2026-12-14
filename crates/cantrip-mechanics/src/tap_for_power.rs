//! "Tap any number of untapped creatures you control with total power N or more" as a part of a cost (`cantrip_api::pay`): crew
//! (CR 702.122a), saddle (702.171a) and teamwork (702.194a), which differ in which creatures count for more and in what is said
//! of the creatures tapped. Summoning sickness has no say: it is not the creatures' own {T} (CR 302.6).

use cantrip_api::pay::{Act, Does, PayRule, Payment, Take, Zones};
use cantrip_api::*;

/// The creatures `p` may tap - the payer's other untapped ones - each worth what it counts as for this cost (CR 702.122b): its
/// power, 2 more for one with `greater` ("as though its power were 2 greater"), or what a static ability makes of it.
fn creatures(q: &dyn Query, p: &Payment, greater: Option<Keyword>) -> Take {
    let source = p.asker.source;
    let mut from = p.permanents(q);
    from.retain(|&id| id != source && !q.obj(id).tapped && q.chars(id).is(CardType::Creature));
    Take::adding_up(from, "power", p.n, |id| q.tapped_power(id, source, if greater.is_some_and(|k| q.chars(id).has(k)) { 2 } else { 0 }))
}

const TAPS: PayRule = PayRule {
    does: Does::new(Act::Tap, Zones::BATTLEFIELD, Zones::NONE),
    pay: |g, p, chosen| Ok(p.tap(g, chosen)),
    words: |_, p| format!("Tap creatures with total power {} or greater", p.n),
    ..PayRule::NOTHING
};

/// Crew N's cost (CR 702.122a).
pub static CREW: PayRule = PayRule {
    takes: |q, p| creatures(q, p, Some(Keyword::CrewsAsThoughPowerTwoGreater)),
    reports: |p, tapped| tapped.iter().map(|&creature| Event::Crewed { creature, vehicle: p.asker.source }).collect(),
    ..TAPS
};

/// Saddle N's cost (CR 702.171a).
pub static SADDLE: PayRule = PayRule {
    takes: |q, p| creatures(q, p, Some(Keyword::SaddlesAsThoughPowerTwoGreater)),
    reports: |p, tapped| tapped.iter().map(|&creature| Event::Saddled { creature, mount: p.asker.source }).collect(),
    ..TAPS
};

/// Teamwork N's additional cost (CR 702.194a).
pub static TEAMWORK: PayRule = PayRule {
    takes: |q, p| creatures(q, p, None),
    reports: |p, tapped| tapped.iter().map(|&creature| Event::TappedForTeamwork { creature, spell: p.asker.source }).collect(),
    ..TAPS
};
