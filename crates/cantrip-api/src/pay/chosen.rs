//! The parts that take objects the payer chooses (`What::Chosen`, CR 601.2h, 118.3), or that the core takes for them (the whole
//! hand, cards at random): permanents - "Sacrifice a creature", "Return a land you control to its owner's hand", "Exile a
//! creature you control", "Tap an untapped creature you control" - and cards - "Discard a card", "Discard your hand", "Discard a
//! card at random", "Exile a blue card from your hand", "Exile three cards from your graveyard". Each is a rule
//! with the number it takes and a filter of what it may take (`PayPart::filter`), asked as the spell or ability whose cost it
//! is; the cards write the constructors of `cantrip_api::ability` (`sacrifice(1, creature)`, `tap_untapped`, ...), which give
//! these. What the rules forbid a part to take - a sacrifice a ban reaches, or a resolving spell can't cause - is the core's to
//! judge, from `does` (`cantrip_rules`' `pay::bans`). Each is chosen as the cost is paid (CR 601.2h), after the mana abilities
//! (CR 601.2g): one that takes only tapped permanents may take one tapped for mana (`Does::tapped`).

use super::{Act, Does, PayRule, Payment, Take, What, Zones};
use crate::select::{Choice, Count, Part, SelectFn, Selection, Verdict};
use crate::{PermanentAction, Query};
use cantrip_state::ObjectId;

/// The permanents the payer controls that the part may take: those no other part took (`Payment::permanents`), that pass its
/// filter (`Payment::passes`).
pub fn permanents(q: &dyn Query, p: &Payment) -> Vec<ObjectId> {
    let mut from = p.permanents(q);
    from.retain(|&id| p.passes(q, id));
    from
}

/// What a part takes of `from`: exactly its number, together as it says (`PayPart::together`), the cards called `kind`.
fn take(p: &Payment, from: Vec<ObjectId>, kind: &'static str) -> Take {
    Take { from, rule: p.exactly(p.n).called(kind), slots: Vec::new() }
}

/// "N permanent(s)", as the words of a part say how many it takes.
fn permanents_words(n: u32) -> String {
    format!("{n} permanent{}", if n == 1 { "" } else { "s" })
}

/// Whether every one of `objects` is a creature: what a question of permanents calls them where it is.
fn all_creatures(q: &dyn Query, objects: &[ObjectId]) -> bool {
    objects.iter().all(|&id| q.chars(id).is(crate::CardType::Creature))
}

/// Pays a part with the permanents chosen, all of them or none (`Game::pay_with_permanents`).
fn pay_with(g: &mut dyn crate::Game, p: &Payment, how: PermanentAction, chosen: &[ObjectId]) -> Option<Vec<ObjectId>> {
    let by = if how == PermanentAction::Exile { p.exile_link(g) } else { None };
    g.pay_with_permanents(p.payer(), how, chosen, by).then(|| chosen.to_vec())
}

/// "Sacrifice N [permanents]" (CR 701.21a): that many the payer controls that pass the filter. None a ban forbids, nor one a
/// resolving spell can't cause them to sacrifice (the core's, from `does`). "Sacrifice X Squirrels" is it with X as its number
/// (`measured`, Chatterfang), X announced with the activation up to the permanents there are to sacrifice (`most`).
pub static SACRIFICE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD).counting(),
    takes: |q, p| take(p, permanents(q, p), ""),
    pay: |g, p, chosen| Ok(pay_with(g, p, PermanentAction::Sacrifice, chosen)),
    words: |_, p| format!("Sacrifice {}", permanents_words(p.n)),
    governs: "the number of permanents you sacrifice",
    most: PayRule::COUNTS,
    ..PayRule::NOTHING
};

/// "Sacrifice one or more [permanents]" with the number the activation announces as its X (Radiant Lotus, `measured`): `SACRIFICE`
/// with X one at least (`PayRule::least`), as many taken as X is.
pub static SACRIFICE_X_ONE_OR_MORE: PayRule = PayRule { least: 1, ..SACRIFICE };

/// "Sacrifice one or more [permanents]" with nothing announced (Plumb the Forbidden's additional cost): as many as the payer
/// chooses as the cost is paid (CR 601.2h) of those the payer controls that pass the filter, one at least, which its number
/// says (`PayPart::n`, 1). None a ban forbids. A choice of none pays nothing, and the action is taken back (CR 734.1).
pub static SACRIFICE_ONE_OR_MORE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD).counting(),
    takes: |q, p| {
        let from = permanents(q, p);
        let rule = Selection::new(Count::UpTo(u32::try_from(from.len()).unwrap_or(u32::MAX)));
        Take { from, rule, slots: Vec::new() }
    },
    able: |q, p| permanents(q, p).len() >= p.n as usize,
    pay: |g, p, chosen| Ok(if chosen.len() < p.n as usize { None } else { pay_with(g, p, PermanentAction::Sacrifice, chosen) }),
    words: |_, _| "Sacrifice one or more permanents".into(),
    ..PayRule::NOTHING
};

/// "Return N [permanents] you control to their owner's hand": paid with each one returned, though a replacement sends it
/// elsewhere (CR 118.11): a commander put into the command zone instead (CR 903.9b) is still returned for it.
pub static RETURN: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::HAND).counting(),
    takes: |q, p| take(p, permanents(q, p), ""),
    pay: |g, p, chosen| Ok(pay_with(g, p, PermanentAction::ReturnToHand, chosen)),
    words: |_, p| format!("Return to hand {}", permanents_words(p.n)),
    ..PayRule::NOTHING
};

/// "Return N tapped [permanents] you control to their owner's hand" (web-slinging, CR 702.188a): tapped as the cost is paid,
/// after the mana abilities (CR 601.2g-h), so one tapped for mana while paying may be returned (Spider-Sense's ruling,
/// 2025-09-19); and one another part of the same cost taps, paid before it in any order (CR 601.2h by way of 602.2b: "{T},
/// Return a tapped creature you control" may return the source).
pub static RETURN_TAPPED: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::HAND).counting().of_tapped(),
    takes: |q, p| {
        let mut from = permanents(q, p);
        from.retain(|&id| q.obj(id).tapped || p.tapped_by_others().contains(&id));
        let kind = if all_creatures(q, &from) { "tapped creature" } else { "tapped permanent" };
        take(p, from, kind)
    },
    pay: |g, p, chosen| Ok(pay_with(g, p, PermanentAction::ReturnToHand, chosen)),
    words: |_, p| format!("Return to hand {}", permanents_words(p.n)),
    ..PayRule::NOTHING
};

/// "Exile N [permanents] you control" (CR 118.3): The Soul Stone's and Food Chain's "Exile a creature you control", Soul
/// Exchange's additional cost. An ability's are exiled with its source (CR 607.2a: cards "exiled with" it), a permanent
/// spell's with the spell (CR 607.2q, `Payment::exile_link`); an ability's are its cost objects for "the exiled creature"
/// (`Query::cost_objects`, CR 608.2h).
pub static EXILE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::EXILE).counting(),
    takes: |q, p| {
        let from = permanents(q, p);
        let kind = if all_creatures(q, &from) { "creature" } else { "permanent" };
        take(p, from, kind)
    },
    pay: |g, p, chosen| Ok(pay_with(g, p, PermanentAction::Exile, chosen)),
    words: |_, p| format!("Exile {}", permanents_words(p.n)),
    ..PayRule::NOTHING
};

/// "Tap N untapped [permanents] you control" (CR 118.3, 701.26a): not the {T} symbol (CR 107.5), so a creature that came
/// under its controller's control this turn may be tapped for it, and so may the source; but not one another part of the cost
/// taps, its {T} the source ("{T}, Tap an untapped creature you control", CR 118.3, 602.2b). "Tap X untapped artifacts you
/// control" is it with X as its number (`tap_x_untapped`, Secluded Starforge), X announced with the activation up to the
/// permanents there are to tap (`most`).
pub static TAP: PayRule = PayRule {
    does: Does::new(Act::Tap, Zones::BATTLEFIELD, Zones::NONE).counting(),
    takes: |q, p| {
        let mut from = permanents(q, p);
        from.retain(|&id| !q.obj(id).tapped && !p.tapped_by_others().contains(&id));
        take(p, from, "")
    },
    pay: |g, p, chosen| Ok(pay_with(g, p, PermanentAction::Tap, chosen)),
    words: |_, p| format!("Tap {}", permanents_words(p.n)),
    governs: "the number of permanents you tap",
    most: PayRule::COUNTS,
    ..PayRule::NOTHING
};

/// "N card(s)", as the words of a part say how many it takes.
fn cards_words(n: u32) -> String {
    format!("{n} card{}", if n == 1 { "" } else { "s" })
}

/// What a part takes of the payer's hand (`Payment::hand`): exactly its number of the cards that pass its filter, the whole hand
/// shown with them, together as it says.
pub fn of_hand(q: &dyn Query, p: &Payment) -> Take {
    let from = p.hand(q);
    let mut rule = p.exactly(p.n);
    if p.filtered() {
        let eligible: Vec<ObjectId> = from.iter().copied().filter(|&c| p.passes(q, c)).collect();
        rule.among = (eligible != from).then_some(eligible);
    }
    Take { from, rule, slots: Vec::new() }
}

/// Discards `chosen` together (CR 701.9a); those a filtered part took pay an instruction that names a characteristic of them,
/// so none of them is put into a hidden zone unrevealed (CR 701.9c, `Game::discard_paying`).
fn discard_them(g: &mut dyn crate::Game, p: &Payment, chosen: &[ObjectId]) -> Result<Option<Vec<ObjectId>>, crate::Suspend> {
    if !chosen.is_empty() {
        g.discard_paying(chosen, if p.filtered() { chosen } else { &[] });
    }
    Ok(Some(chosen.to_vec()))
}

/// "Discard N cards", or "Discard N [kind of] cards" with a filter (CR 701.9): that many of the payer's hand, the source apart.
/// None a resolving spell can't cause them to discard (the core's, from `does`).
pub static DISCARD: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::GRAVEYARD).counting().adding(),
    takes: of_hand,
    pay: discard_them,
    words: |_, p| format!("Discard {}", cards_words(p.n)),
    ..PayRule::NOTHING
};

/// "Discard one or more [kind of] cards" (CR 701.9) with nothing announced: as many of the payer's hand, the source apart, that
/// pass the filter as they choose as they pay, one at least, which its number says (`PayPart::n`, 1); the whole hand shown with
/// them. Loamcrafter Faun's "you may discard one or more land cards" (`Game::may_pay_counted`, which says how many). One that
/// names a characteristic of the cards puts none of them into a hidden zone unrevealed (CR 701.9c), and each is shown only as
/// the action is committed (RX-9: the core's, from `does`). None a resolving spell can't cause the payer to discard. A choice of
/// none pays nothing.
pub static DISCARD_ONE_OR_MORE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::GRAVEYARD),
    takes: |q, p| {
        let from = p.hand(q);
        let eligible: Vec<ObjectId> = from.iter().copied().filter(|&c| p.passes(q, c)).collect();
        let mut rule = Selection::new(Count::UpTo(u32::try_from(eligible.len()).unwrap_or(u32::MAX)));
        rule.among = (eligible != from).then_some(eligible);
        Take { from, rule, slots: Vec::new() }
    },
    able: |q, p| p.hand(q).iter().filter(|&&c| p.passes(q, c)).count() >= p.n as usize,
    pay: |g, p, chosen| if chosen.len() < p.n as usize { Ok(None) } else { discard_them(g, p, chosen) },
    words: |_, _| "Discard one or more cards".into(),
    ..PayRule::NOTHING
};

/// "Discard N cards at random" (CR 701.9b): that many of the payer's hand, the source apart, which the core takes at random
/// with nothing asked, after every other part (CR 601.2h).
pub static DISCARD_AT_RANDOM: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::GRAVEYARD).counting().adding().at_random(),
    takes: of_hand,
    pay: discard_them,
    words: |_, p| format!("Discard {} at random", cards_words(p.n)),
    ..PayRule::NOTHING
};

/// "Discard your hand" (CR 701.9): every card of it, the source apart, with nothing asked; paid with an empty hand. Not while a
/// card of it can't be discarded for it (CR 118.3: a resolving spell that can't cause its payer to discard).
pub static DISCARD_HAND: PayRule = PayRule {
    does: Does { what: What::All, ..Does::new(Act::Remove, Zones::HAND, Zones::GRAVEYARD) },
    takes: |q, p| {
        let from = p.hand(q);
        let rule = Selection::new(Count::Exactly(from.len() as u32));
        Take { from, rule, slots: Vec::new() }
    },
    pay: discard_them,
    words: |_, _| "Discard your hand".into(),
    ..PayRule::NOTHING
};

/// Exiles `chosen` together (CR 406.2): an ability's cost with the object whose ability it is (CR 607.2a), where a linked ability
/// that says "exiled with it" finds them (`Payment::linked`).
fn exile_them(g: &mut dyn crate::Game, p: &Payment, chosen: &[ObjectId]) -> Result<Option<Vec<ObjectId>>, crate::Suspend> {
    if !chosen.is_empty() {
        match p.linked {
            Some(by) => { g.exile_with(chosen, by, false); }
            None => { g.exile_all(chosen); }
        }
    }
    Ok(Some(chosen.to_vec()))
}

/// What a part takes of `from`, the cards it starts from: exactly its number of those that pass its filter, all of `from` shown
/// with them, together as it says.
fn of_cards(q: &dyn Query, p: &Payment, from: Vec<ObjectId>) -> Take {
    let mut rule = p.exactly(p.n);
    if p.filtered() {
        let eligible: Vec<ObjectId> = from.iter().copied().filter(|&c| p.passes(q, c)).collect();
        rule.among = (eligible != from).then_some(eligible);
    }
    Take { from, rule, slots: Vec::new() }
}

/// "Exile N [kind of] cards from your hand" (CR 118.3), other than the source: a pitch spell's ("exile a blue card from your
/// hand", Force of Will's) and evoke's (CR 702.74a). Shown only as the action is committed (RX-9: the core's, from `does`).
pub static EXILE_FROM_HAND: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::EXILE).counting().adding(),
    takes: of_hand,
    pay: exile_them,
    words: |_, p| format!("Exile {} from hand", cards_words(p.n)),
    ..PayRule::NOTHING
};

/// "Exile N [kind of] cards from your graveyard", other than the source (CR 118.3): escape's (CR 702.138a), squad's paid over
/// and over (CR 702.157a), forage's three. "Exile X artifact cards from your graveyard" is it with X as its number (`measured`,
/// Winter, Cursed Rider), X announced with the activation up to the cards there are to exile (`most`) and those the mana
/// abilities could put there first.
pub static EXILE_FROM_GRAVEYARD: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE).counting().adding(),
    takes: |q, p| of_cards(q, p, p.graveyard(q)),
    pay: exile_them,
    words: |_, p| format!("Exile {} from graveyard", cards_words(p.n)),
    governs: "the number of cards you exile",
    most: PayRule::COUNTS,
    ..PayRule::NOTHING
};

/// "From a single graveyard" (CR 601.2h): the cards chosen are all of one graveyard. A selection part, so the answer is checked by
/// it and a client offers only the cards of the graveyard of the first card chosen.
fn of_one_graveyard(q: &dyn Query, choice: &Choice, _: u32) -> Verdict {
    let Some(&first) = choice.selected.first() else { return Verdict::any(choice) };
    let zone = q.obj(first).zone;
    Verdict::each(choice, |c| q.obj(c).zone == zone)
}

const OF_ONE_GRAVEYARD: Part = crate::select::part(&(of_one_graveyard as SelectFn), 0, "from a single graveyard");

/// "Exile N [kind of] cards from a single graveyard" (Night Soil) or "Exile a [kind of] card from a graveyard" (Thelon of
/// Havenwood): the cards of one graveyard, any player's, the payer's first. Only the graveyards that hold that many of them are
/// shown (CR 601.2h, 118.3), and where more than one does, the cards chosen are all of one of them.
pub static EXILE_FROM_A_GRAVEYARD: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE).counting(),
    takes: |q, p| {
        let source = p.asker.source;
        let payer = p.payer();
        let seats = std::iter::once(payer).chain(q.state().seats().filter(|&s| s != payer));
        let mut graveyards = 0;
        let mut from = Vec::new();
        for seat in seats {
            let cards = p.others(q.state().zone(cantrip_state::Zone::graveyard(seat)).iter().copied().filter(|&c| c != source && p.passes(q, c)).collect());
            if cards.len() >= p.n as usize {
                graveyards += 1;
                from.extend(cards);
            }
        }
        let rule = p.exactly(p.n);
        Take { from, rule: if graveyards > 1 { rule.with(OF_ONE_GRAVEYARD) } else { rule }, slots: Vec::new() }
    },
    pay: exile_them,
    words: |_, p| format!("Exile {} from a single graveyard", cards_words(p.n)),
    ..PayRule::NOTHING
};

/// How many counters `id` has that a part removing counters of its kind (`Payment::kind`), or of any kinds, may take.
fn counters_on(q: &dyn Query, p: &Payment, id: ObjectId) -> i32 {
    let obj = q.obj(id);
    match p.kind() {
        Some(kind) => obj.counters(kind).max(0),
        None => obj.counter_array().iter().map(|&n| n.max(0)).sum(),
    }
}

/// "Remove N counters from among [permanents you control]" (CR 118.3, 122.1), of any kinds - Tayam's, Lieutenant Commander
/// Data's, the casts Dawnhand Dissident permits - or of the part's kind ("two +1/+1 counters", Hopeful Initiate's): a -1/-1 or a
/// stun counter pays none of that. What it may take is every permanent the payer controls that passes its filter with such a
/// counter, together holding N at least, nothing asked of the permanents themselves (`What::All`); which counters come off,
/// how many of each kind from each, `pay` asks (`Game::remove_counters_to_pay`). Paid over, it removes N each time
/// (`Does::counts`).
pub static REMOVE_COUNTERS_AMONG: PayRule = PayRule {
    does: Does { what: What::All, ..Does::new(Act::RemoveCounters, Zones::BATTLEFIELD, Zones::NONE).counting() },
    takes: |q, p| {
        let mut from = permanents(q, p);
        from.retain(|&id| counters_on(q, p, id) > 0);
        Take::adding_up(from, "counters", p.n, |id| counters_on(q, p, id))
    },
    pay: |g, p, permanents| g.remove_counters_to_pay(p.payer(), p.asker.source, permanents, p.kind(), p.n),
    words: |_, p| format!("Remove {} counters", p.n),
    ..PayRule::NOTHING
};

/// "Blight N" (CR 701.68a): N -1/-1 counters put on a creature the payer controls, chosen as the cost is paid (CR 601.2h) and put
/// by the payer (CR 118.3, 122.6a); `cantrip_mechanics::blight::cost` gives it, its kind -1/-1 (`PayPart::kind`), which is what
/// the core judges a creature by that can't have them put on it (Melira, from `does`). With no creature to choose it can't be
/// paid (CR 701.68b), X = 0 too: blight X is it with X as its number (`cantrip_mechanics::blight::cost_x`, Soul Immolation), a
/// creature chosen and none put. Paid over, it puts N each time (`Does::counts`).
pub static BLIGHT: PayRule = PayRule {
    does: Does::new(Act::PutCounters, Zones::BATTLEFIELD, Zones::NONE).counting(),
    takes: |q, p| {
        let mut from = permanents(q, p);
        from.retain(|&id| q.chars(id).is(crate::CardType::Creature));
        Take { from, rule: p.exactly(1), slots: Vec::new() }
    },
    pay: |g, p, chosen| {
        for &creature in chosen {
            g.put_counters_to_pay(p.payer(), creature, p.kind().unwrap_or(cantrip_state::CounterKind::MinusOne), p.n);
        }
        Ok(Some(chosen.to_vec()))
    },
    words: |_, p| format!("Blight {}", p.n),
    told: Some((crate::CostPaymentKind::Counters, crate::Purpose::Blight)),
    governs: "the number of -1/-1 counters you put on a creature you control",
    ..PayRule::NOTHING
};

/// Forage's "exile three cards from your graveyard" (CR 701.61a): `EXILE_FROM_GRAVEYARD`, its payment a forage, recorded as it is
/// paid (`Event::Foraged`) for "whenever you forage". Two are two forages, never one part of six cards (no `Does::adds`).
/// `cantrip_mechanics::forage` gives it, beside `FORAGE_BY_SACRIFICING` as the other way to pay (CR 601.2b, 118.3).
pub static FORAGE_BY_EXILING: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE).counting(),
    reports: |p, _| vec![crate::Event::Foraged { player: p.payer(), by: p.asker.source }],
    ..EXILE_FROM_GRAVEYARD
};

/// Forage's "sacrifice a Food" (CR 701.61a): `SACRIFICE`, its payment a forage (`Event::Foraged`), as `FORAGE_BY_EXILING`.
pub static FORAGE_BY_SACRIFICING: PayRule = PayRule {
    reports: |p, _| vec![crate::Event::Foraged { player: p.payer(), by: p.asker.source }],
    ..SACRIFICE
};

/// What a behold may take (CR 701.4a): the permanents the payer controls, then the cards of their hand (`Payment::hand`: the spell's
/// own card apart, judged in the hand before it is cast), that pass its filter and have the creature type announced for it, where
/// one was; but those another part took. An activated ability's source is no exception: a permanent may behold itself.
fn beholdable(q: &dyn Query, p: &Payment) -> Vec<ObjectId> {
    let mut from = p.permanents(q);
    from.extend(p.hand(q));
    from.retain(|&id| p.passes(q, id) && p.announced().is_none_or(|t| q.chars(id).has_subtype(t)));
    from
}

/// What a behold takes: exactly its number of those it may take (`beholdable`), called as the card calls them ("Dragon").
fn behold_take(q: &dyn Query, p: &Payment) -> Take {
    Take { from: beholdable(q, p), rule: p.exactly(p.n).called(p.called()), slots: Vec::new() }
}

/// Reveals the cards of a hand among `chosen` (CR 701.4a): a permanent beheld is only chosen.
fn reveal_from_hand(g: &mut dyn crate::Game, p: &Payment, chosen: &[ObjectId]) {
    let shown: Vec<ObjectId> = chosen.iter().copied().filter(|&id| g.obj(id).zone.is(crate::ZoneKind::Hand)).collect();
    if !shown.is_empty() {
        g.reveal(p.payer(), &shown);
    }
}

/// "Behold N [quality]s" (CR 701.4a): for each, a different permanent the payer controls or card of their hand that passes the
/// filter (`PayPart::filter`, called as the card calls it, `PayPart::called`), chosen as the cost is paid (CR 601.2h). Nothing
/// moves: a permanent is only chosen, and a card of the hand is revealed, shown only as the action is committed (RX-9: the
/// core's, from `does`) and revealed while the spell or ability is on the stack (CR 701.20a). Paid once, however often the cost
/// is (no `Does::counts`). `cantrip_mechanics::behold` gives it: Dispelling Exhale, Kinsbaile Aspirant, Kindle the Inner
/// Flame's three Elementals.
pub static BEHOLD: PayRule = PayRule {
    does: Does::new(Act::Nothing, Zones::HAND.and(Zones::BATTLEFIELD), Zones::NONE),
    takes: behold_take,
    pay: |g, p, chosen| {
        reveal_from_hand(g, p, chosen);
        Ok(Some(chosen.to_vec()))
    },
    words: |_, p| format!("Behold {} {}", p.n, p.called()),
    told: Some((crate::CostPaymentKind::Behold, crate::Purpose::Behold)),
    ..PayRule::NOTHING
};

/// "Behold a [quality] and exile it" (Champion of the Clachan, Champions of the Shoal): `BEHOLD`, each one chosen then exiled as
/// the cost is paid (CR 601.2h), a permanent from the battlefield or a card from the hand, linked to the spell and so to the
/// permanent it becomes (CR 607.2q, `Payment::exile_link`), where the creature's own ability finds it. A spell countered leaves
/// it in exile.
pub static BEHOLD_AND_EXILE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND.and(Zones::BATTLEFIELD), Zones::EXILE),
    pay: |g, p, chosen| {
        reveal_from_hand(g, p, chosen);
        let exiled = match p.exile_link(g) {
            Some(by) => g.exile_with(chosen, by, false),
            None => g.exile_all(chosen),
        };
        Ok(Some(exiled))
    },
    words: |_, p| format!("Behold {} {} and exile {}", p.n, p.called(), if p.n == 1 { "it" } else { "them" }),
    ..BEHOLD
};

/// The creature types `n` of the objects a behold may take share (`beholdable`): those it may be announced with (CR 601.2b-c), in
/// `Subtype::CREATURE_TYPES` order.
fn shared_types(q: &dyn Query, p: &Payment) -> Vec<crate::Subtype> {
    let chars: Vec<crate::Chars> = beholdable(q, p).into_iter().map(|id| q.chars(id)).collect();
    crate::Subtype::CREATURE_TYPES.into_iter().filter(|&t| chars.iter().filter(|c| c.has_subtype(t)).count() >= p.n as usize).collect()
}

/// "Choose a creature type and behold N creatures of that type" (CR 601.2b-c, 701.4a): `BEHOLD`, the creature type announced
/// first (`PayRule::announces`), of those N of what it may take share, and each beheld has it. Kept on the spell for its
/// resolution (`StackItem::announce_type`). Celestial Reunion prints it, its creatures only (the ruling).
pub static BEHOLD_OF_A_TYPE: PayRule = PayRule {
    able: |q, p| p.announced().is_some() || !shared_types(q, p).is_empty(),
    announces: Some(shared_types),
    ..BEHOLD
};

/// Harmonize's "tapping up to one untapped creature you control" (CR 702.180a): the total cost comes down by generic mana equal
/// to the creature's power, read as the total is determined (never colored mana, CR 601.2f, 118.7a). The creature is chosen as
/// the harmonize cost is (CR 702.180b, 601.2b), before X and any target, and tapped as the total cost is paid (CR 601.2h),
/// after the mana: it is not a {T} ability's cost (CR 107.5), so one with summoning sickness may be tapped. Its question shows
/// what tapping each takes off (`Purpose::TapToReduce`). `cantrip_mechanics::harmonize` writes it into a harmonize way; the
/// core gives it to a spell a permission lets be cast by harmonize (Songcrafter Mage's, `CastTerms::harmonize`). `pay` answers
/// nothing it took, so the creature has no receipt (`CostPart`): nothing reads it once its power has come off the total,
/// and the events the AI observes stay what they were before harmonize was a part.
pub static HARMONIZE: PayRule = PayRule {
    does: Does::new(Act::Tap, Zones::BATTLEFIELD, Zones::NONE),
    takes: |q, p| {
        let mut from = p.permanents(q);
        from.retain(|&id| !q.obj(id).tapped && !p.tapped_by_others().contains(&id) && q.chars(id).is(crate::CardType::Creature));
        Take { from, rule: Selection::new(Count::UpTo(p.n)), slots: Vec::new() }
    },
    less: Some(super::Less { by: |q, _, chosen| chosen.iter().map(|&c| q.chars(c).power.unwrap_or(0).max(0) as u32).sum(), fixed: true }),
    pay: |g, p, chosen| Ok(chosen.iter().all(|&c| g.tap_to_pay(p.payer(), c)).then(Vec::new)),
    words: |_, _| "Tap up to one untapped creature for harmonize".into(),
    told: Some((crate::CostPaymentKind::Tap, crate::Purpose::TapToReduce)),
    ..PayRule::NOTHING
};

/// "Choose [an object]" as an additional cost (CR 601.2b, 601.2h): one object the part's filter accepts (`PayPart::filter`), called
/// as the card calls it (`PayPart::called`), chosen as the cost is paid and nothing done to it. It is chosen among the permanents on
/// the battlefield and the cards in exile, whoever's; the filter says whose and which (Close Encounter's "a creature you control or
/// a warped creature card you own in exile"). Payable only with one to choose (CR 601.2h, 118.3). The question is the choice its
/// card words, no payment's words beside it (`Does::chooses_only`). The spell or ability keeps what it chose, for its effect to
/// name with `Query::cost_objects` ("the chosen creature or card"), and a copy of the spell has the same (CR 707.10).
/// `Cost::choose` gives it.
pub static CHOOSE: PayRule = PayRule {
    does: Does::new(Act::Nothing, Zones::BATTLEFIELD.and(Zones::EXILE), Zones::NONE),
    takes: |q, p| {
        let state = q.state();
        let mut from = state.zone(crate::Zone::BATTLEFIELD).to_vec();
        for seat in state.seats() {
            from.extend(state.zone(crate::Zone::exile(seat)).iter().copied());
        }
        from.retain(|&id| p.passes(q, id));
        let rule = Selection::listed(Count::Exactly(1), &from, from.clone()).called(p.called()).or_fewer();
        Take { from, rule, slots: Vec::new() }
    },
    words: |_, p| format!("Choose {}", p.called()),
    ..PayRule::NOTHING
};
