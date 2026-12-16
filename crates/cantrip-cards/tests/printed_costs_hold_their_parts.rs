//! A cost holds at most `PayParts::MOST` parts, and a cost joined past it is marked as one no payment pays
//! (`Cost::overflowed`) rather than a panic as a card is compiled. So every cost a card prints is held here to fit: each
//! ability's cost and its ways of paying it, each way of casting the card, its additional, optional, kicker and escalate costs,
//! and what each permission it gives adds (docs/known-issues.md, KI-129).

use cantrip_api::*;

#[test]
fn every_printed_cost_holds_all_its_parts() {
    let table = CardTable::new(cantrip_cards::all());
    let mut wrong = Vec::new();
    for card in table.cards.iter() {
        let mut costs: Vec<(&str, Cost)> = Vec::new();
        for ability in card.abilities.iter().chain(card.delayed) {
            match ability {
                AbilityDef::Activated(a) => {
                    costs.push((a.text, a.cost));
                    costs.extend(a.cost_choice.iter().map(|c| (c.text, c.cost)));
                }
                AbilityDef::Triggered(t) => costs.extend(t.cast_option.map(|o| ("cast option", o.cost))),
                _ => {}
            }
        }
        costs.extend(card.ways.iter().flat_map(|w| [(w.text, w.cost), (w.text, w.turn_up)]));
        costs.extend(card.additional_cost.map(|c| ("additional cost", c)));
        costs.extend(card.additional_choice.iter().map(|c| (c.text, c.cost)));
        costs.extend(card.optional_cost.map(|o| ("optional cost", o.cost)));
        costs.extend(card.kicker.and_then(|k| k.extra).map(|c| ("kicker", c)));
        costs.extend(card.modal.and_then(|m| m.escalate).map(|c| ("escalate", c)));
        for way in card.granted_ways.iter().chain(card.lasting_ways) {
            costs.push((way.text, way.additional));
            costs.extend(way.additional_choice.iter().map(|c| (c.text, c.cost)));
        }
        costs.extend(card.exile_casts.iter().map(|c| (c.text, c.additional)));
        for (what, cost) in costs {
            if cost.overflowed() {
                wrong.push(format!("{}: {what}", card.name));
            }
        }
        // Life is a part (`pay::drawn::LIFE`), and a cast adds to the cost of the way it is cast the life that way asks and the
        // life a cost change adds (CR 118.8, Terror of the Peaks's "an additional 3 life"): each way's cost holds it besides.
        for way in card.ways {
            if way.cost.try_plus_life(1).is_none() {
                wrong.push(format!("{}: {} with life added", card.name, way.text));
            }
        }
    }
    assert!(wrong.is_empty(), "costs with more parts than a cost holds: {wrong:#?}");
}

/// What a cast or an activation joins as it is made (`cantrip_rules`' `add_extra_totals`): each cost's parts but those that take
/// permanents chosen, which each cost keeps on its own, joined with `try_and`; the first choice of an object kept.
fn join(a: Cost, b: Cost) -> Option<Cost> {
    let strip = |c: Cost| Cost { parts: c.parts.without_chosen_permanents(), ..c };
    let (a, mut b) = (strip(a), strip(b));
    if a.choose.is_some() {
        b.choose = None;
    }
    a.try_and(b)
}

fn any_card(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
    true
}

/// The claim of KI-129 proved on the card table, not a sample: whatever a cast joins - the card's additional cost, what any
/// permission in the table adds (a granted or lasting way's, with each of its ways of paying; an exile cast's; retrace's discard
/// of a land card), escalate's, each of its own ways of paying an additional cost, its optional cost, its kicker's (each paid once
/// and paid again, multikicker's, replicate's and escalate's, `Cost::times`) and the cost
/// its targets define - and whatever an activation joins (its cost and each of its ways of paying it), comes to no more than a
/// cost holds. Every permission is tried with every card, more than the game allows, so what passes here passes in play.
#[test]
fn every_join_a_cast_or_an_activation_makes_holds_all_its_parts() {
    let table = CardTable::new(cantrip_cards::all());
    // Retrace's discard of a land card (`cantrip_rules`' `RETRACE`): a discard with a filter, which adds to no other.
    let retrace = discard(1, any_card);
    // The cost the targets define (Urgent Necropsy's collect evidence X) stands as one part that joins no other.
    let of_targets = Cost { parts: pay::PayParts::one(&pay::chosen::FORAGE_BY_EXILING, 1), ..Cost::NONE };
    let mut permissions: Vec<(String, Cost, Vec<Cost>)> = vec![("none".into(), Cost::NONE, Vec::new()), ("retrace".into(), retrace, Vec::new())];
    for card in table.cards.iter() {
        for way in card.granted_ways.iter().chain(card.lasting_ways) {
            permissions.push((format!("{}: {}", card.name, way.text), way.additional, way.additional_choice.iter().map(|c| c.cost).collect()));
        }
        for cast in card.exile_casts {
            permissions.push((format!("{}: {}", card.name, cast.text), cast.additional, Vec::new()));
        }
    }
    let mut most = 0;
    let mut wrong = Vec::new();
    for card in table.cards.iter() {
        let own_choices: Vec<Cost> = if card.additional_choice.is_empty() { vec![Cost::NONE] } else { card.additional_choice.iter().map(|c| c.cost).collect() };
        let optional = [Cost::NONE, card.optional_cost.map_or(Cost::NONE, |o| o.cost)];
        // A cost paid again - multikicker's and replicate's, escalate's for each mode beyond the first - is one cost paid so many
        // times (`Cost::times`), never one more part for each time: each is joined as paid once and as paid many times.
        let again = |c: Option<Cost>, times: u32| c.into_iter().flat_map(move |c| [Some(c), c.times(times)]).flatten();
        let kicker: Vec<Cost> = std::iter::once(Cost::NONE).chain(again(card.kicker.and_then(|k| k.extra), if card.kicker.is_some_and(|k| k.multi) { 7 } else { 1 })).collect();
        let escalate: Vec<Cost> = std::iter::once(Cost::NONE).chain(again(card.modal.and_then(|m| m.escalate), 3)).collect();
        let targets = [Cost::NONE, if card.cost_of_targets.is_some() { of_targets } else { Cost::NONE }];
        for (name, additional, choices) in &permissions {
            let way_choices: Vec<Cost> = if choices.is_empty() { vec![Cost::NONE] } else { choices.clone() };
            let Some(owed) = join(card.additional_cost.unwrap_or(Cost::NONE), *additional) else {
                wrong.push(format!("{}: additional cost with {name}", card.name));
                continue;
            };
            for &e in &escalate {
                for own in &own_choices {
                    for way in &way_choices {
                        for o in optional {
                            for &k in &kicker {
                                for t in targets {
                                    let total = [e, *own, *way, o, k, t].into_iter().try_fold(owed, join);
                                    match total {
                                        Some(total) => most = most.max(total.parts.iter().count()),
                                        None => wrong.push(format!("{}: cast with {name}", card.name)),
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        for ability in card.abilities.iter().chain(card.delayed) {
            if let AbilityDef::Activated(a) = ability {
                for choice in a.cost_choice {
                    match join(a.cost, choice.cost) {
                        Some(total) => most = most.max(total.parts.iter().count()),
                        None => wrong.push(format!("{}: {} with {}", card.name, a.text, choice.text)),
                    }
                }
            }
        }
    }
    wrong.sort();
    wrong.dedup();
    assert!(wrong.is_empty(), "joins with more parts than a cost holds: {wrong:#?}");
    assert!(most <= 3, "a join of {most} parts: KI-129 says three at most");
}
