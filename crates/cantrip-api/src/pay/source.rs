//! The parts that take the object whose cost it is (`What::Source`), never chosen: "Sacrifice this permanent", "Exile this
//! card", "Return this permanent to its owner's hand", "Discard this card", "Put this card on the bottom of its owner's
//! library", "Unattach this Equipment". Each says what it does and to which, and the core pays it as any part: what the rules
//! forbid it to take - a sacrifice a ban reaches, a discard a resolving spell can't cause - is the core's to judge, from
//! `does` (`cantrip_rules`' `pay::bans`), and nothing is asked for it. Cards write the constants of `cantrip_api::ability`
//! (`SACRIFICE_THIS`, `EXILE_THIS`, ...), which are these.

use super::{Act, Does, PayRule, Payment, Take, What, Zones};
use crate::card::LibraryPlace;
use crate::{is_live, Query};
use cantrip_state::{ObjectId, Zone, ZoneKind};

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
                Take { from, rule }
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
