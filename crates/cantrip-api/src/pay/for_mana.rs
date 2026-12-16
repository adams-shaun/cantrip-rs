//! The parts whose objects pay for mana (`PayRule::for_mana`, CR 601.2h): convoke's creatures (CR 702.51a), improvise's artifacts
//! (CR 702.126a), delve's cards (CR 702.66a) and a waterbend cost's artifacts and creatures (CR 701.67b). The core gives a spell
//! the first three from its keywords and those a permanent gives it (`CardDef::pay_with`, `grants_pay_with`), and a spell, an
//! ability or a cost paid as something resolves a waterbend cost's from the cost (`Cost::waterbend`, a part whose number is its own
//! generic mana, `Cost::bends`; `ActivatedDef::waterbend`),
//! so they are the api's rather than a mechanics module's. Several instances of one keyword are redundant (CR 702.51d, 702.66c,
//! 702.126c): a spell has each once. None is a mana ability: what each takes is chosen as the mana is paid, after the mana
//! abilities' window (CR 601.2g-h). Tapping an untapped creature for them is no {T} cost (CR 107.5, 302.6): one that came under
//! its controller's control this turn may be tapped.

use super::{Act, Does, ForMana, PayParts, PayRule, Payment, Take, Zones};
use crate::select::{Count, Selection};
use crate::{CardType, Chars, Event, PayWith, Query, PAY_CONVOKE, PAY_DELVE, PAY_IMPROVISE, PAY_WATERBEND};

/// The untapped permanents the payer controls that `for_mana` may take, but those another part took or taps: any number of
/// them, each paying one symbol (`ForMana`).
pub fn untapped(q: &dyn Query, p: &Payment, may_take: fn(&Chars) -> bool) -> Take {
    let mut from = p.permanents(q);
    from.retain(|&id| !q.obj(id).tapped && !p.tapped_by_others().contains(&id) && may_take(&q.chars(id)));
    Take { from, rule: Selection::new(Count::AnyNumber), slots: Vec::new() }
}

/// What a part that taps permanents to pay for mana does.
const TAPS: Does = Does::new(Act::Tap, Zones::BATTLEFIELD, Zones::NONE);

fn creature(chars: &Chars) -> bool {
    chars.is(CardType::Creature)
}

fn artifact(chars: &Chars) -> bool {
    chars.is(CardType::Artifact)
}

fn artifact_or_creature(chars: &Chars) -> bool {
    chars.is(CardType::Artifact) || chars.is(CardType::Creature)
}

/// Convoke (CR 702.51a): "For each colored mana in this spell's total cost, you may tap an untapped creature of that color you
/// control rather than pay that mana. For each generic mana in this spell's total cost, you may tap an untapped creature you
/// control rather than pay that mana." A creature tapped so convoked the spell (CR 702.51c), which the history keeps.
pub static CONVOKE: PayRule = PayRule {
    does: TAPS,
    takes: |q, p| untapped(q, p, creature),
    reports: |p, tapped| tapped.iter().map(|&creature| Event::Convoked { creature, spell: p.asker.source }).collect(),
    words: |_, _| "Convoke".into(),
    for_mana: Some(ForMana { may_take: creature, colors: true, own: false, offered: PAY_CONVOKE }),
    ..PayRule::NOTHING
};

/// Improvise (CR 702.126a): "For each generic mana in this spell's total cost, you may tap an untapped artifact you control rather
/// than pay that mana."
pub static IMPROVISE: PayRule = PayRule {
    does: TAPS,
    takes: |q, p| untapped(q, p, artifact),
    words: |_, _| "Improvise".into(),
    for_mana: Some(ForMana { may_take: artifact, colors: false, own: false, offered: PAY_IMPROVISE }),
    ..PayRule::NOTHING
};

/// Delve (CR 702.66a): "For each generic mana in this spell's total cost, you may exile a card from your graveyard rather than pay
/// that mana." The cards are exiled together as the payment is made (CR 601.2h, 603.2c).
pub static DELVE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE),
    takes: |q, p| Take { from: p.graveyard(q), rule: Selection::new(Count::AnyNumber), slots: Vec::new() },
    pay: |g, p, chosen| Ok(Some(p.exile(g, chosen))),
    words: |_, _| "Delve".into(),
    for_mana: Some(ForMana { may_take: |_| true, colors: false, own: false, offered: PAY_DELVE }),
    ..PayRule::NOTHING
};

/// A waterbend cost, "waterbend {N}" (CR 701.67a-b): "while paying a waterbend cost, you can tap your untapped artifacts and
/// creatures to help pay for that cost. Each artifact or creature tapped this way pays for {1}." Its number is its own {N}, X put
/// in, which the taps pay no more than, whatever else the total has (CR 701.67b). That it was paid is a waterbend (CR 701.67c),
/// which the core records for each waterbend cost paid.
pub static WATERBEND: PayRule = PayRule {
    // Two waterbend costs of one cost are one, their generic mana added (`Cost::and`), as mana is.
    does: TAPS.adding(),
    takes: |q, p| untapped(q, p, artifact_or_creature),
    words: |_, p| format!("Waterbend {{{}}}", p.n),
    for_mana: Some(ForMana { may_take: artifact_or_creature, colors: false, own: true, offered: PAY_WATERBEND }),
    ..PayRule::NOTHING
};

/// The parts that pay for a spell's mana beside its mana: delve, convoke and improvise as `with` has them (CR 601.2f-h), and a
/// waterbend cost's taps of up to `bend` of its generic mana, where it has one with some (CR 701.67b) - in that order, the order
/// the payment offers their objects in. Assist is no part: another player pays mana (CR 702.132a).
pub const fn of(with: PayWith, bend: u32) -> PayParts {
    let mut parts = PayParts::NONE;
    if with.delve {
        parts = parts.and(PayParts::one(&DELVE, 0));
    }
    if with.convoke {
        parts = parts.and(PayParts::one(&CONVOKE, 0));
    }
    if with.improvise {
        parts = parts.and(PayParts::one(&IMPROVISE, 0));
    }
    if bend > 0 {
        parts = parts.and(PayParts::one(&WATERBEND, bend));
    }
    parts
}

