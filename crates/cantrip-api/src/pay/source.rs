//! The parts that take the object whose cost it is (`What::Source`), never chosen: "Sacrifice this permanent", "Exile this
//! card", "Return this permanent to its owner's hand", "Discard this card", "Put this card on the bottom of its owner's
//! library", "Unattach this Equipment", "{T}", "Exert this permanent", the counters put on it or removed from it, and its
//! loyalty (CR 606.4). Each says what it does and to which, and the core pays it as any part: what the rules
//! forbid it to take - a sacrifice a ban reaches, a discard a resolving spell can't cause - is the core's to judge, from
//! `does` (`cantrip_rules`' `pay::bans`), and nothing is asked for it. Cards write the constants of `cantrip_api::ability`
//! (`SACRIFICE_THIS`, `EXILE_THIS`, ...), which are these.

use super::{Act, Does, PayRule, Payment, Take, What, Zones};
use crate::card::LibraryPlace;
use crate::{is_live, Query};
use cantrip_state::{CounterKind, ObjectId, Subtype, Zone, ZoneKind};

/// The zones an ability that moves its source may be activated from, as the zone it functions in (CR 113.6): the battlefield,
/// a hand (channel, cycling) or a graveyard (scavenge, embalm).
const WHERE_IT_WORKS: Zones = Zones::BATTLEFIELD.and(Zones::HAND).and(Zones::GRAVEYARD);

/// The source, while it is still the object it was (CR 400.7).
fn source(q: &dyn Query, p: &Payment) -> Option<ObjectId> {
    Some(p.asker.source).filter(|&s| is_live(q, s))
}

/// The source, while it is the permanent it was on the battlefield.
fn permanent(q: &dyn Query, p: &Payment) -> Option<ObjectId> {
    source(q, p).filter(|&s| q.obj(s).zone.is(ZoneKind::Battlefield))
}

/// The source, while it is still the object it was and not phased out (CR 702.26b: a phased-out permanent is treated as
/// though it doesn't exist).
fn there(q: &dyn Query, p: &Payment) -> Option<ObjectId> {
    source(q, p).filter(|&s| !q.obj(s).zone.is(ZoneKind::PhasedOut))
}

/// The words of a part that does `verb` to the source ("Sacrifice Mind Stone"), `after` them.
fn words(q: &dyn Query, p: &Payment, verb: &str, after: &str) -> String {
    format!("{verb} {}{after}", q.chars(p.asker.source).name)
}

/// The creature type the source chose in secret as the text the payment is asked by (its own where none), while it is still the
/// permanent that chose it (CR 607.2d, 400.7), and only where its payer is the player who chose it.
fn secret_type(q: &dyn Query, p: &Payment) -> Option<Subtype> {
    let source = source(q, p)?;
    let (subtype, chooser) = q.state().secret_subtype(p.asker.by.unwrap_or_else(|| q.text_linked(source)))?;
    (chooser == p.payer()).then_some(subtype)
}

/// "Reveal the creature type you chose" (CR 118.3, 701.20a: A Killer Among Us): the type the source's ability chose in secret
/// (`Game::remember_secret_subtype`), shown to all with the ability (`PayRule::reveals`). Payable only by the player who chose
/// it, and only while the permanent is the one that chose it. Only an activated ability has it.
pub static REVEAL_SECRET_TYPE: PayRule = PayRule {
    does: Does::NOTHING.to(What::Source),
    able: |q, p| secret_type(q, p).is_some(),
    words: |_, _| "Reveal the creature type you chose".into(),
    told: Some((crate::CostPaymentKind::Reveal, crate::Purpose::Choose)),
    reveals: Some(secret_type),
    ..PayRule::NOTHING
};

/// "Sacrifice this permanent" (CR 701.21a): the source, while it is on the battlefield. Only its controller's to sacrifice,
/// and none a ban forbids (the core's, from `does`).
pub static SACRIFICE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD).to(What::Source),
    takes: |q, p| Take::given(permanent(q, p)),
    pay: |g, p, given| Ok((g.sacrifice(p.payer(), given).permanents().len() == given.len()).then(|| given.to_vec())),
    words: |q, p| words(q, p, "Sacrifice", ""),
    ..PayRule::NOTHING
};

/// "Exile this card" or "Exile this permanent" (CR 406.2): the source from the zone its ability functions in - the battlefield,
/// a hand, a graveyard (eternalize, scavenge) - and with it every other object it is (`Payment::source_with`, CR 731.3c), each
/// there to exile. Not exiled "with" its source (CR 607.2a): it is the source.
pub static EXILE: PayRule = PayRule {
    does: Does::new(Act::Remove, WHERE_IT_WORKS, Zones::EXILE).to(What::Source),
    takes: |q, p| {
        let with = p.source_with();
        match there(q, p) {
            Some(s) if with.iter().all(|&o| is_live(q, o) && !q.obj(o).zone.is(ZoneKind::PhasedOut)) => {
                let from: Vec<ObjectId> = std::iter::once(s).chain(with.iter().copied()).collect();
                let rule = crate::select::Selection::new(crate::select::Count::Exactly(from.len() as u32));
                Take { from, rule, slots: Vec::new() }
            }
            _ => Take::given(None),
        }
    },
    pay: |g, _, given| {
        g.exile_all(given);
        Ok(Some(given.to_vec()))
    },
    words: |q, p| words(q, p, "Exile", ""),
    ..PayRule::NOTHING
};

/// "Return this permanent to its owner's hand": the source, while it is on the battlefield, whoever controls it (only a
/// sacrifice is limited to the payer's permanents, CR 701.21a).
pub static RETURN: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::HAND).to(What::Source),
    takes: |q, p| Take::given(permanent(q, p)),
    pay: |g, _, given| {
        g.return_to_hand(given);
        Ok(Some(given.to_vec()))
    },
    words: |q, p| words(q, p, "Return", " to hand"),
    ..PayRule::NOTHING
};

/// "Discard this card" (CR 701.9a): the source, while it is in the payer's hand. Channel's, transmute's; cycling's is its
/// keyword's (`cantrip_mechanics::cycling`), which is cycling the card as well.
pub static DISCARD: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::GRAVEYARD).to(What::Source),
    takes: |q, p| Take::given(in_hand(q, p)),
    pay: |g, _, given| {
        for &card in given {
            g.discard(card);
        }
        Ok(Some(given.to_vec()))
    },
    words: |q, p| words(q, p, "Discard", ""),
    ..PayRule::NOTHING
};

/// The source, while it is in the payer's hand: what "discard this card" takes.
pub fn in_hand(q: &dyn Query, p: &Payment) -> Option<ObjectId> {
    source(q, p).filter(|&s| q.obj(s).zone == Zone::hand(p.payer()))
}

/// "Unattach this Equipment" (CR 701.3d): the source, while it is on the battlefield and attached to something still there -
/// a cost that would change nothing can't be paid.
pub static UNATTACH: PayRule = PayRule {
    does: Does::new(Act::Unattach, Zones::NONE, Zones::NONE).to(What::Source),
    takes: |q, p| {
        Take::given(permanent(q, p).filter(|&s| q.obj(s).attached_to.is_some_and(|h| is_live(q, h) && q.obj(h).zone.is(ZoneKind::Battlefield))))
    },
    pay: |g, _, given| {
        for &it in given {
            g.unattach(it);
        }
        Ok(Some(given.to_vec()))
    },
    words: |q, p| words(q, p, "Unattach", ""),
    ..PayRule::NOTHING
};

/// "Put this card into its owner's library" there, as a cost (CR 118.3, 401.4): the source, from wherever its ability
/// functions, while it is there. One that puts it in a random place is paid after every other part (CR 601.2h). The place
/// "N cards from the top" takes the part's number as N.
const fn library(last: bool) -> Does {
    Does { last, ..Does::new(Act::Remove, WHERE_IT_WORKS, Zones::LIBRARY).to(What::Source) }
}

fn put_into_library(g: &mut dyn crate::Game, given: &[ObjectId], place: LibraryPlace) -> Result<Option<Vec<ObjectId>>, crate::Suspend> {
    g.put_into_library(given, place);
    Ok(Some(given.to_vec()))
}

/// "Put this card on top of its owner's library".
pub static LIBRARY_TOP: PayRule = PayRule {
    does: library(false),
    takes: |q, p| Take::given(there(q, p)),
    pay: |g, _, given| put_into_library(g, given, LibraryPlace::Top),
    words: |q, p| words(q, p, "Put", " on top of its owner's library"),
    ..PayRule::NOTHING
};

/// "Put this card on the bottom of its owner's library" (Daniel's Temporal Agent).
pub static LIBRARY_BOTTOM: PayRule = PayRule {
    does: library(false),
    takes: |q, p| Take::given(there(q, p)),
    pay: |g, _, given| put_into_library(g, given, LibraryPlace::Bottom),
    words: |q, p| words(q, p, "Put", " on the bottom of its owner's library"),
    ..PayRule::NOTHING
};

/// "Put this card on the bottom of its owner's library in a random order".
pub static LIBRARY_BOTTOM_RANDOM: PayRule = PayRule {
    does: library(true),
    takes: |q, p| Take::given(there(q, p)),
    pay: |g, _, given| put_into_library(g, given, LibraryPlace::BottomInRandomOrder),
    words: |q, p| words(q, p, "Put", " on the bottom of its owner's library in random order"),
    ..PayRule::NOTHING
};

/// "Shuffle this card into its owner's library".
pub static LIBRARY_SHUFFLED: PayRule = PayRule {
    does: library(true),
    takes: |q, p| Take::given(there(q, p)),
    pay: |g, _, given| put_into_library(g, given, LibraryPlace::ShuffledIn),
    words: |q, p| format!("Shuffle {} into its owner's library", q.chars(p.asker.source).name),
    ..PayRule::NOTHING
};

/// "Put this card N cards below the top of its owner's library", N the part's number.
pub static LIBRARY_FROM_TOP: PayRule = PayRule {
    does: library(false),
    takes: |q, p| Take::given(there(q, p)),
    pay: |g, p, given| put_into_library(g, given, LibraryPlace::FromTop(p.n as usize)),
    words: |q, p| format!("Put {} {} cards below the top of its owner's library", q.chars(p.asker.source).name, p.n),
    ..PayRule::NOTHING
};

/// "{T}" (CR 107.5): the source, while it is an untapped permanent, tapped as one event of its own. What else limits it is the
/// core's, from `does` (`Does::taps_source`): a creature that hasn't been under its controller's control since their most
/// recent turn began can't pay it (CR 302.6), and the moment it is tapped is kept with the ability, for what asks whether it
/// untapped since. "Tap [the card that gives this ability]" is `given::TAP_GIVER`; "Tap an untapped creature you control" is
/// chosen.
pub static TAP: PayRule = PayRule {
    does: Does::new(Act::Tap, Zones::BATTLEFIELD, Zones::NONE).to(What::Source),
    takes: |q, p| Take::given(permanent(q, p).filter(|&s| !q.obj(s).tapped)),
    pay: |g, p, given| Ok(given.iter().all(|&s| g.tap_to_pay(p.payer(), s)).then(|| given.to_vec())),
    words: |q, p| words(q, p, "Tap", ""),
    ..PayRule::NOTHING
};

/// "Exert this permanent" (CR 701.43a): the source, while it is on the battlefield. It won't untap during its controller's next
/// untap step.
pub static EXERT: PayRule = PayRule {
    does: Does::new(Act::Exert, Zones::BATTLEFIELD, Zones::NONE).to(What::Source),
    takes: |q, p| Take::given(permanent(q, p)),
    pay: |g, p, given| {
        for &it in given {
            g.exert_by(p.payer(), it);
        }
        Ok(Some(given.to_vec()))
    },
    words: |q, p| words(q, p, "Exert", ""),
    ..PayRule::NOTHING
};

/// The counters of the part's kind on the source, where it is still the object it was.
fn counters_on(q: &dyn Query, p: &Payment) -> i32 {
    match (source(q, p), p.kind()) {
        (Some(s), Some(kind)) => q.obj(s).counters(kind),
        _ => 0,
    }
}

/// "N [kind] counters", as the words of a part say them.
fn counters_words(n: u32, kind: Option<CounterKind>) -> String {
    let kind = kind.map_or("", |k| k.name());
    format!("{n} {kind} counter{}", if n == 1 { "" } else { "s" })
}

/// "Remove N [kind] counters from this permanent" (CR 118.3, 122.1): the source, while it has that many. The kind is the
/// part's (`Payment::kind`).
pub static REMOVE_COUNTERS: PayRule = PayRule {
    does: Does::new(Act::RemoveCounters, Zones::NONE, Zones::NONE).to(What::Source),
    takes: |q, p| Take::given(source(q, p)),
    able: |q, p| i64::from(counters_on(q, p)) >= i64::from(p.n),
    pay: |g, p, given| {
        let kind = p.kind().expect("a removal of counters of a kind names it");
        for &it in given {
            g.remove_counters(it, kind, p.n as i32);
        }
        Ok(Some(given.to_vec()))
    },
    words: |q, p| format!("Remove {} from {}", counters_words(p.n, p.kind()), q.chars(p.asker.source).name),
    ..PayRule::NOTHING
};

/// "Remove any number of [kind] counters from this permanent" (CR 118.3, 602.2b): `REMOVE_COUNTERS` with X as its number
/// (`PayParts::one_x_of`), announced as the ability is activated up to the counters of its kind on the source (`most`), less
/// those a removal of a fixed number of them in the same cost takes first (the core's), and the ability's X, which its effect
/// reads as "that many" (CR 107.3): The Astonishing Ant-Man, the storage lands, the mana batteries. As a spell or ability
/// resolves, X is chosen as it is paid (CR 107.3f, Tetravus). X = 0 removes none, and is no step.
pub static REMOVE_X_COUNTERS: PayRule = PayRule {
    does: Does::new(Act::RemoveCounters, Zones::NONE, Zones::NONE).to(What::Source).counting(),
    governs: "the number of counters you remove",
    most: Some(|q, p, _| u32::try_from(counters_on(q, p)).ok()),
    ..REMOVE_COUNTERS
};

/// "Put N [kind] counters on this permanent" as a cost (CR 118.3, 602.2b): Mazemind Tome's page counter. Put by the payer, so the
/// replacement effects of counters being put apply (CR 614.1a), but not those of counters an effect puts. Where counters of the
/// kind can't be put on the source, it can't be paid (CR 101.2: Solemnity's ruling), which the core judges (`does`).
pub static PUT_COUNTERS: PayRule = PayRule {
    does: Does::new(Act::PutCounters, Zones::NONE, Zones::NONE).to(What::Source),
    takes: |q, p| Take::given(source(q, p)),
    pay: |g, p, given| {
        let kind = p.kind().expect("a placement of counters names their kind");
        for &it in given {
            g.put_counters_to_pay(p.payer(), it, kind, p.n);
        }
        Ok(Some(given.to_vec()))
    },
    words: |q, p| format!("Put {} on {}", counters_words(p.n, p.kind()), q.chars(p.asker.source).name),
    ..PayRule::NOTHING
};

/// "Remove a counter from this permanent", of any kind (CR 118.3, 122.1): the source, while it has one; where it has counters
/// of more than one kind, the payer names which as it is paid.
pub static REMOVE_A_COUNTER: PayRule = PayRule {
    does: Does::new(Act::RemoveCounters, Zones::NONE, Zones::NONE).to(What::Source),
    takes: |q, p| Take::given(source(q, p)),
    able: |q, p| source(q, p).is_some_and(|s| q.obj(s).counter_array().iter().any(|&n| n > 0)),
    pay: |g, p, given| {
        for &it in given {
            let Some(kind) = g.choose_counter_kind_to_pay(p.payer(), p.asker.source, it)? else { return Ok(None) };
            g.remove_counters(it, kind, 1);
        }
        Ok(Some(given.to_vec()))
    },
    words: |q, p| format!("Remove a counter from {}", q.chars(p.asker.source).name),
    ..PayRule::NOTHING
};

/// A loyalty cost of +N or 0 (CR 606.4): N loyalty counters put on the source, put by the payer as `PUT_COUNTERS` puts them.
pub static LOYALTY_UP: PayRule = PayRule {
    does: Does::new(Act::PutCounters, Zones::NONE, Zones::NONE).to(What::Source).of_loyalty(),
    words: |_, p| format!("Pay loyalty +{}", p.n),
    ..PUT_COUNTERS
};

/// A loyalty cost of −N or −X (CR 606.4, 107.3): N loyalty counters removed from the source, which can't be paid with fewer
/// on it (CR 118.3).
pub static LOYALTY_DOWN: PayRule = PayRule {
    does: Does::new(Act::RemoveCounters, Zones::NONE, Zones::NONE).to(What::Source).of_loyalty(),
    words: |_, p| format!("Pay loyalty -{}", p.n),
    ..REMOVE_COUNTERS
};
