//! Evoke a permanent gives spells as they are cast (CR 702.74a, 610.5), over test cards: "Elemental spells you cast from your hand
//! gain evoke {0} as you cast them" (Ashling, the Limitless's kind). A spell has it whatever it is cast for; the permanent is
//! sacrificed only for the evoke cost given with that ability (CR 607.5), not for one its card prints or another giver's.

use cantrip_api::*;
use cantrip_mechanics::{cast_from_your_hand, evoke};
use cantrip_rules::{Game as RulesGame, Setup};
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

fn evoke_cost(q: &dyn Query, asker: &Asker, card: ObjectId, caster: PlayerId) -> Option<Cost> {
    (caster == asker.controller && q.chars(card).has_subtype(Subtype::Elemental)).then_some(Cost::NONE)
}
fn elemental_spell(q: &dyn Query, asker: &Asker, spell: ObjectId, caster: PlayerId) -> bool {
    evoke_cost(q, asker, spell, caster).is_some() && cast_from_your_hand(q, spell, caster)
}

static GIVER: CardDef = CardDef {
    name: "Given Evoke Test Giver",
    types: TypeSet::of(&[CardType::Enchantment]),
    granted_ways: &[evoke::granted(evoke_cost, "Evoke {0}"), GrantedWay { text: "Another way", cost: evoke_cost, from: ZoneKind::Hand, ..GrantedWay::CAST }],
    spell_gains: &[SpellGain { gains: elemental_spell, ability: 0 }],
    delayed: &[evoke::GIVEN_SACRIFICE],
    ..CardDef::BLANK
};

/// An Elemental with evoke {0} of its own.
static ELEMENTAL: CardDef = CardDef {
    name: "Given Evoke Test Elemental",
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Elemental]),
    power: Some(2),
    toughness: Some(2),
    text: "Evoke {0}",
    ways: &[evoke::way(Cost::NONE, "Evoke {0}")],
    abilities: &[evoke::sacrifice_trigger("When this creature enters, if its evoke cost was paid, its controller sacrifices it.")],
    ..CardDef::BLANK
};

fn as_the_elemental(g: &mut dyn Game, entry: &mut Entering) -> Result<(), Suspend> {
    cantrip_mechanics::copy::enter_as_copy(g, entry, |c| c.has_subtype(Subtype::Elemental), |_, copy| copy)
}

/// An Elemental that enters as a copy of another, with evoke {0} its second way of two: its first is no evoke.
static COPIER: CardDef = CardDef {
    name: "Given Evoke Test Copier",
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Elemental]),
    power: Some(1),
    toughness: Some(1),
    text: "Another way {0}. Evoke {0}. You may have this creature enter as a copy of any Elemental on the battlefield.",
    ways: &[way(Cost::NONE, ZoneKind::Hand, "Another way {0}"), evoke::way(Cost::NONE, "Evoke {0}")],
    enters_as_copy: Some(as_the_elemental),
    ..CardDef::BLANK
};

static FILLER: CardDef = CardDef { name: "Given Evoke Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// Whether `o` is cast by the `n`th way of `giver`: its evoke cost, or its other.
fn by(giver: ObjectId, n: usize, o: &ActionOption) -> bool {
    o.granted_by.is_some_and(|by| by.object == giver && by.ability == AbilityRef::granted_way(by.ability.card, n))
}

fn creatures(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, chars: &Chars) -> bool {
    chars.is(CardType::Creature)
}
static STRIPPER: CardDef = CardDef {
    name: "Given Evoke Test Stripper",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[loses_all_abilities(creatures, "Creatures lose all abilities.")],
    ..CardDef::BLANK
};

/// `cast_then` with nothing done in response.
fn cast(givers: usize, pick: impl Fn(&[ObjectId], &ActionOption) -> bool) -> (usize, bool) {
    cast_then(&ELEMENTAL, givers, pick, false)
}

/// The Copier cast by the offered cast `pick` accepts, with an Elemental on the battlefield to enter as a copy of.
fn cast_as_a_copy(givers: usize, pick: impl Fn(&[ObjectId], &ActionOption) -> bool) -> (usize, bool) {
    cast_then(&COPIER, givers, pick, false)
}

/// Casts `spell` from a hand with `givers` Givers on the battlefield, by the offered cast `pick` accepts of the Givers
/// and the option, and passes until all is done: the triggered abilities put on the stack, and whether it is still there. With
/// `stripped`, creatures lose all abilities once the first is on the stack. The Copier finds an Elemental to copy and copies it.
fn cast_then(spell: &'static CardDef, givers: usize, pick: impl Fn(&[ObjectId], &ActionOption) -> bool, mut stripped: bool) -> (usize, bool) {
    let cards: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &GIVER, &ELEMENTAL, &COPIER, &STRIPPER])));
    let deck = || vec![cards.id_of(&FILLER); 20];
    let mut g = RulesGame::new(cards, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    g.verify = true;
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    let mut put = |def, zone| {
        let id = g.state.push_obj(Obj::new(cards.id_of(def), YOU, zone));
        g.state.zone_push(zone, id);
        id
    };
    let givers: Vec<ObjectId> = (0..givers).map(|_| put(&GIVER, Zone::BATTLEFIELD)).collect();
    if std::ptr::eq(spell, &COPIER) {
        put(&ELEMENTAL, Zone::BATTLEFIELD);
    }
    let card = put(spell, Zone::hand(YOU));
    g.run();
    let r = g.pending().cloned().expect("a question");
    let RequestKind::Priority { options } = &r.kind else { panic!("not priority: {:?}", r.kind) };
    let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && pick(&givers, o)).expect("the cast is offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    let mut triggered = std::collections::BTreeSet::new();
    for _ in 0..40 {
        g.run();
        triggered.extend(g.state.stack.iter().filter(|i| i.kind == StackKind::Triggered).map(|i| i.serial));
        if stripped && !triggered.is_empty() {
            stripped = false;
            let timestamp = g.state.timestamp();
            let stripper = g.state.push_obj(Obj::new(cards.id_of(&STRIPPER), YOU, Zone::BATTLEFIELD));
            g.state.update_obj(stripper, |o| o.timestamp = timestamp);
            g.state.zone_push(Zone::BATTLEFIELD, stripper);
            g.state.see_statics();
            // The player with priority is asked afresh: an answer goes back to the state its question was asked in.
            g.state.update_frame(g.state.agenda.len() - 1, |f| f.pending = None);
            continue;
        }
        let r = g.pending().cloned().expect("a question");
        let reply = match &r.kind {
            RequestKind::PayCosts { options, .. } => {
                Answer::Act(Action::of(options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("it costs nothing")))
            }
            RequestKind::Priority { .. } if g.state.stack.is_empty() => break,
            RequestKind::Priority { .. } => Answer::Pass,
            RequestKind::May { .. } => Answer::Yes,
            other => panic!("unexpected question {other:?}"),
        };
        g.answer(r.id, r.player, reply).expect("a legal answer");
    }
    assert!(g.state.stack.is_empty(), "all is resolved");
    let there = g.state.battlefield().iter().any(|&id| g.state.obj(id).card == cards.id_of(spell));
    (triggered.len(), there)
}

/// Cast for its mana cost, it has evoke but was not evoked; for the cost given, it is sacrificed by the ability given with it;
/// for its own, by its own. One trigger each, never the other's (CR 607.5). A cost the giver gives that is no evoke cost
/// is not its evoke cost.
#[test]
fn the_permanent_is_sacrificed_only_for_the_evoke_cost_its_ability_came_with() {
    assert_eq!(cast(1, |_, o| o.index == 0 && o.granted_by.is_none()), (0, true), "cast for its mana cost");
    assert_eq!(cast(1, |givers, o| by(givers[0], 0, o)), (1, false), "cast for the evoke cost given");
    assert_eq!(cast(1, |givers, o| by(givers[0], 1, o)), (0, true), "cast for another cost given");
    assert_eq!(cast(1, |_, o| o.index == 1 && o.granted_by.is_none()), (1, false), "cast for its own evoke cost");
}

/// Two permanents give it evoke: two abilities, each with a cost of its own (CR 607.5). The one whose cost was paid triggers.
#[test]
fn of_two_evokes_given_the_one_whose_cost_was_paid_triggers() {
    for paid in [0, 1] {
        assert_eq!(cast(2, |givers, o| by(givers[paid], 0, o)), (1, false), "giver {paid}'s cost");
    }
}

/// The ability on the stack does not depend on the permanent's still having it (CR 113.7a): one that loses all abilities in
/// response is sacrificed all the same.
#[test]
fn it_is_sacrificed_though_it_lost_the_ability_in_response() {
    assert_eq!(cast_then(&ELEMENTAL, 1, |givers, o| by(givers[0], 0, o), true), (1, false));
}

/// A permanent that entered as a copy of a creature with evoke has that creature's ability, "if its evoke cost was paid" (CR
/// 702.74a, 707.2): asked of what it was cast for (CR 400.7d), not of where that cost is among the ways of either card. Cast for
/// the evoke cost a permanent gave it, it is sacrificed once, by the ability that came with that cost (CR 607.5).
#[test]
fn a_permanent_that_entered_as_a_copy_is_sacrificed_only_if_it_was_evoked() {
    assert_eq!(cast_as_a_copy(0, |_, o| o.index == 0), (0, true), "cast for its mana cost");
    assert_eq!(cast_as_a_copy(0, |_, o| o.index == 1), (0, true), "cast for another cost of its own, numbered as the copied card's evoke");
    assert_eq!(cast_as_a_copy(0, |_, o| o.index == 2), (1, false), "cast for its own evoke cost");
    assert_eq!(cast_as_a_copy(1, |givers, o| by(givers[0], 0, o)), (1, false), "cast for the evoke cost given");
    assert_eq!(cast_as_a_copy(1, |givers, o| by(givers[0], 1, o)), (0, true), "cast for another cost given");
}
