//! "[This] has all activated abilities of all creatures your opponents control. You may spend mana as though it were mana of
//! any color to activate those abilities." (Drana and Linvala, CR 609.4b, 113.2c), over test cards: no card in the engine
//! prints it, so a scenario cannot show it. "Those abilities" are the ones this static ability gives, each ability judged as
//! the one it is - whether it is offered, its payment, the mana abilities activated to pay for something else, and the
//! advice of X and of the other choices it announces - and as it was when its activation began (CR 602.2a, 113.7a).

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEY: PlayerId = PlayerId(1);

fn gain_three(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 3);
    Ok(())
}

fn itself(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, _: &Chars) -> bool {
    source == id
}

fn your_creatures(q: &dyn LayerQuery, source: ObjectId, id: ObjectId, chars: &Chars) -> bool {
    q.state().obj(id).zone.is(ZoneKind::Battlefield) && chars.is(CardType::Creature) && q.state().obj(id).controller == q.state().obj(source).controller
}

/// "All activated abilities of all creatures your opponents control", in battlefield order.
fn abilities_of_opposing_creatures(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let s = q.state();
    for &id in s.battlefield() {
        if s.obj(id).controller == s.obj(source).controller || !q.chars(id).is(CardType::Creature) {
            continue;
        }
        for ability in q.chars(id).abilities() {
            if matches!(q.cards().ability(ability), AbilityDef::Activated(a) if !a.special_action) {
                chars.grant_ability_from(ability, id);
            }
        }
    }
}

/// "You may spend mana as though it were mana of any color to activate those abilities."
fn those_abilities(_: &dyn Query, asker: &Asker, spending: &SpendingAsked) -> AnyMana {
    match spending.purpose {
        SpendingFor::Activating(_, ability) if spending.player == asker.controller && ability.acquisition.lent_by(asker.source) => AnyMana::Color,
        _ => AnyMana::No,
    }
}

static FILLER: CardDef = CardDef { name: "Lent Ability Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

static HUNTER: CardDef = CardDef {
    name: "Lent Ability Test Hunter",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(4),
    statics: &[static_ability(Layer::Ability, itself, abilities_of_opposing_creatures, "This creature has all activated abilities of all creatures your opponents control.")],
    spend_any_mana: &[those_abilities],
    ..CardDef::BLANK
};

static BRUTE: CardDef = CardDef {
    name: "Lent Ability Test Brute",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[ability(cost("{R}{R}"), gain_three, "{R}{R}: You gain 3 life.")],
    ..CardDef::BLANK
};

static SAGE: CardDef = CardDef {
    name: "Lent Ability Test Sage",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(cost("{R}"), add_n(Mana::G, 1), "{R}: Add {G}.")],
    ..CardDef::BLANK
};

static ORACLE: CardDef = CardDef {
    name: "Lent Ability Test Oracle",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[ability(cost("{X}{R}"), gain_three, "{X}{R}: You gain 3 life.")],
    ..CardDef::BLANK
};

/// Every choice an activation announces whose advice reads what its mana could pay (CR 601.2b by way of 602.2b): how a Phyrexian
/// and a monocolored hybrid symbol are paid, the modes with a cost of their own, the ways of paying a cost that names some.
static SCHOLAR: CardDef = CardDef {
    name: "Lent Ability Test Scholar",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[
        ability(cost("{R/P}"), gain_three, "{R/P}: You gain 3 life."),
        ability(cost("{2/R}"), gain_three, "{2/R}: You gain 3 life."),
        modal_ability(Cost::NONE, &modes(&[mode(gain_three, "+ {R} - You gain 3 life.").cost(cost("{R}").mana), mode(gain_three, "+ {R}{R}{R} - You gain 3 life.").cost(cost("{R}{R}{R}").mana)]), "Choose one -"),
        ability(Cost::NONE, gain_three, "Pay {R} or {R}{R}{R}: You gain 3 life.")
            .pay_one_of(&[ExtraCost { text: "Pay {R}", cost: cost("{R}") }, ExtraCost { text: "Pay {R}{R}{R}", cost: cost("{R}{R}{R}") }]),
    ],
    ..CardDef::BLANK
};

/// The same of a mana ability (CR 605.3a), one that no other mana ability of its source leaves unjudged.
static DRUID: CardDef = CardDef {
    name: "Lent Ability Test Druid",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(cost("{R/P}"), add_n(Mana::G, 1), "{R/P}: Add {G}.")],
    ..CardDef::BLANK
};

static MONK: CardDef = CardDef {
    name: "Lent Ability Test Monk",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(Cost::NONE, add_n(Mana::G, 1), "Pay {R} or {R}{R}{R}: Add {G}.")
        .pay_one_of(&[ExtraCost { text: "Pay {R}", cost: cost("{R}") }, ExtraCost { text: "Pay {R}{R}{R}", cost: cost("{R}{R}{R}") }])],
    ..CardDef::BLANK
};

static MARTYR: CardDef = CardDef {
    name: "Lent Ability Test Martyr",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[ability(cost("{R}").and(SACRIFICE_THIS), gain_three, "{R}, Sacrifice this creature: You gain 3 life.")],
    ..CardDef::BLANK
};

/// A creature spell that costs {G}.
static CUB: CardDef = CardDef {
    name: "Lent Ability Test Cub",
    types: TypeSet::of(&[CardType::Creature]),
    cost: cost("{G}").mana,
    power: Some(1),
    toughness: Some(1),
    ..CardDef::BLANK
};

/// Another effect that lends abilities: "Creatures you control have all activated abilities of creatures your opponents
/// control."
static BANNER: CardDef = CardDef {
    name: "Lent Ability Test Banner",
    types: TypeSet::of(&[CardType::Artifact]),
    statics: &[static_ability(Layer::Ability, your_creatures, abilities_of_opposing_creatures, "Creatures you control have all activated abilities of creatures your opponents control.")],
    ..CardDef::BLANK
};

fn exile_opposing_creatures(g: &mut dyn cantrip_api::Game, a: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let theirs = opposing_creatures(g, a);
    g.exile_all(&theirs);
    g.add_mana(a.controller, Mana::W, 1);
    Ok(())
}

fn take_opposing_creatures(g: &mut dyn cantrip_api::Game, a: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let theirs = opposing_creatures(g, a);
    g.gain_control_of_all(a.source, &theirs, a.controller, Duration::EndOfTurn);
    g.add_mana(a.controller, Mana::W, 1);
    Ok(())
}

fn opposing_creatures(g: &dyn cantrip_api::Game, a: &Asker) -> Vec<ObjectId> {
    g.state().battlefield().iter().copied().filter(|&id| g.controller(id) != a.controller && g.chars(id).is(CardType::Creature)).collect()
}

static VOID_ROCK: CardDef = CardDef {
    name: "Lent Ability Test Void Rock",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, Adds { pool: ManaPool([1, 0, 0, 0, 0, 0]), ..add_by(exile_opposing_creatures) }, "{T}: Exile all creatures your opponents control. Add {W}.")],
    ..CardDef::BLANK
};

static LURE_ROCK: CardDef = CardDef {
    name: "Lent Ability Test Lure Rock",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, Adds { pool: ManaPool([1, 0, 0, 0, 0, 0]), ..add_by(take_opposing_creatures) }, "{T}: Gain control of all creatures your opponents control until end of turn. Add {W}.")],
    ..CardDef::BLANK
};

/// Your main phase with priority and an empty battlefield.
fn game() -> Game {
    let table: &'static CardTable =
        Box::leak(Box::new(CardTable::new([&FILLER, &HUNTER, &BRUTE, &SAGE, &ORACLE, &CUB, &SCHOLAR, &DRUID, &MONK, &MARTYR, &BANNER, &VOID_ROCK, &LURE_ROCK])));
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    for player in [YOU, THEY] {
        g.state.update_player(player, |p| p.turn_began = 1);
    }
    g
}

fn put(g: &mut Game, def: &'static CardDef, owner: PlayerId, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), owner, zone));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn mana(g: &mut Game, mana: Mana, n: u32) {
    g.state.add_mana(YOU, mana, n, ObjectId::NONE, None, ManaLasts::Step, false);
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

fn answer(g: &mut Game, r: &Request, a: Answer) -> Request {
    g.answer(r.id, r.player, a).expect("a legal answer");
    next(g)
}

/// The options `r` offers that look payable (`advice::looks_payable`): what a client lights up.
fn options<'r>(g: &Game, r: &'r Request) -> Vec<&'r ActionOption> {
    match &r.kind {
        RequestKind::Priority { options } | RequestKind::PayCosts { options, .. } => options.iter().filter(|o| crate::actions::looks(g, r.player, o)).collect(),
        other => panic!("no options are offered: {other:?}"),
    }
}

fn activations<'r>(g: &Game, r: &'r Request, source: ObjectId) -> Vec<&'r ActionOption> {
    options(g, r).into_iter().filter(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(source)).collect()
}

/// How `id` has each of its abilities now, by the index it is offered as.
fn acquisitions(g: &Game, id: ObjectId) -> Vec<AbilityAcquisition> {
    let chars = g.chars(id);
    let slots = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).map(|(slot, _)| slot);
    slots.map(|slot| crate::layers::instance(g.cards, &g.state, &g.log, id, &chars, slot)).collect()
}

/// Pays with the pool until the question is another one.
fn pay(g: &mut Game, mut r: Request) -> Request {
    for _ in 0..8 {
        let RequestKind::PayCosts { options, .. } = &r.kind else { return r };
        let o = options.iter().find(|o| o.kind == ActionKind::AssignMana).or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting));
        let o = o.unwrap_or_else(|| panic!("the pool pays: {options:?}")).clone();
        r = answer(g, &r, Answer::Act(Action::of(&o)));
    }
    r
}

/// CR 609.4b, 113.2c: the Hunter has the Brute's ability three ways - the Hunter's own static ability lends it, the Banner's
/// lends it, and a resolved effect gave it. Only the first is one of "those abilities": with white mana it alone is offered,
/// and paid for; with red, all three are.
#[test]
fn each_instance_of_an_ability_is_judged_as_the_one_it_is() {
    for lent_first in [true, false] {
        let mut g = game();
        let brute = put(&mut g, &BRUTE, THEY, Zone::BATTLEFIELD);
        let (hunter, banner);
        if lent_first {
            hunter = put(&mut g, &HUNTER, YOU, Zone::BATTLEFIELD);
            banner = put(&mut g, &BANNER, YOU, Zone::BATTLEFIELD);
        } else {
            banner = put(&mut g, &BANNER, YOU, Zone::BATTLEFIELD);
            hunter = put(&mut g, &HUNTER, YOU, Zone::BATTLEFIELD);
        }
        let timestamp = g.state.timestamp();
        let given = AbilityRef { card: g.cards.id_of(&BRUTE), index: 0 };
        g.state.effect_push(ContinuousEffect { source: hunter, controller: YOU, timestamp, affected: hunter, kind: EffectKind::AddAbility(given), duration: Duration::EndOfTurn, words: Words::NONE });
        let had = acquisitions(&g, hunter);
        assert_eq!(had.len(), 3, "each gives an ability of its own (CR 113.2c): {had:?}");
        let lent: Vec<usize> = (0..3).filter(|&i| had[i].lent_by(hunter)).collect();
        assert_eq!(lent, [if lent_first { 0 } else { 1 }], "{had:?}");
        assert_eq!(had[lent[0]].origin, brute);
        assert!(had.iter().any(|a| a.lent_by(banner)));

        mana(&mut g, Mana::W, 2);
        let r = next(&mut g);
        let offered = activations(&g, &r, hunter);
        assert_eq!(offered.iter().map(|o| usize::from(o.index)).collect::<Vec<_>>(), lent, "white mana pays for the ability the Hunter lent itself alone");
        let act = Answer::Act(Action::of(offered[0]));
        let r = answer(&mut g, &r, act);
        let r = pay(&mut g, r);
        assert!(matches!(r.kind, RequestKind::Priority { .. }), "{:?}", r.kind);
        assert_eq!(g.state.stack.len(), 1, "the ability is on the stack");
        assert_eq!(g.state.player(YOU).pool.total(), 0, "{{W}}{{W}} paid {{R}}{{R}}");

        mana(&mut g, Mana::R, 2);
        assert_eq!(crate::advice::options_with_mana_to_spare(&g, YOU).iter().filter(|o| o.source == Some(hunter)).count(), 3, "red mana pays for each");
    }
}

/// CR 602.2a, 113.7a (Drana and Linvala's ruling: "once an ability has been activated, it doesn't matter if Drana and Linvala
/// loses that ability"): the Brute leaves the battlefield, or comes under the Hunter's controller's control, in the window for
/// mana abilities (CR 601.2g). The Hunter no longer has the ability, but the one on the stack is still one of those it was
/// lent, so {W}{W} pays its {R}{R}.
#[test]
fn the_lender_leaving_or_changing_controller_while_costs_are_paid_changes_nothing() {
    for rock in [&VOID_ROCK, &LURE_ROCK] {
        let mut g = game();
        let brute = put(&mut g, &BRUTE, THEY, Zone::BATTLEFIELD);
        let hunter = put(&mut g, &HUNTER, YOU, Zone::BATTLEFIELD);
        let rock = put(&mut g, rock, YOU, Zone::BATTLEFIELD);
        mana(&mut g, Mana::W, 1);
        let r = next(&mut g);
        let act = Answer::Act(Action::of(activations(&g, &r, hunter).first().expect("{W} and the Rock's {W} could pay {R}{R}")));
        let r = answer(&mut g, &r, act);
        let act = Answer::Act(Action::of(activations(&g, &r, rock).first().expect("the Rock may be activated in the window")));
        let r = answer(&mut g, &r, act);
        assert!(g.chars(hunter).abilities().next().is_none(), "the Hunter no longer has the ability");
        assert!(g.state.obj(brute).became.is_some() || g.controller(brute) == YOU);
        let r = pay(&mut g, r);
        assert!(matches!(r.kind, RequestKind::Priority { .. }), "the activation is made: {:?}", r.kind);
        assert_eq!(g.state.stack.len(), 1, "the ability is on the stack");
        assert_eq!(g.state.player(YOU).pool.total(), 0);
    }
}

/// CR 605.3a, 609.4b: the Sage's "{R}: Add {G}", lent by the Hunter's own ability, is paid with {W} while a spell that costs {G}
/// is cast, so the spell is offered with {W} alone; lent by the Banner instead, it isn't, and neither is the ability.
#[test]
fn a_lent_mana_ability_is_paid_as_one_of_those_while_paying_for_something_else() {
    for by_hunter in [true, false] {
        let mut g = game();
        put(&mut g, &SAGE, THEY, Zone::BATTLEFIELD);
        let holder = if by_hunter {
            put(&mut g, &HUNTER, YOU, Zone::BATTLEFIELD)
        } else {
            put(&mut g, &BANNER, YOU, Zone::BATTLEFIELD);
            put(&mut g, &BRUTE, YOU, Zone::BATTLEFIELD)
        };
        let cub = put(&mut g, &CUB, YOU, Zone::hand(YOU));
        mana(&mut g, Mana::W, 1);
        let r = next(&mut g);
        let cast = options(&g, &r).into_iter().find(|o| o.source == Some(cub)).cloned();
        assert_eq!(cast.is_some(), by_hunter, "{{W}} makes {{G}} only through the Hunter's own lending");
        assert_eq!(!activations(&g, &r, holder).is_empty(), by_hunter);
        let Some(cast) = cast else { continue };
        let r = answer(&mut g, &r, Answer::Act(Action::of(&cast)));
        let act = Answer::Act(Action::of(activations(&g, &r, holder).first().expect("offered while paying")));
        let mut r = answer(&mut g, &r, act);
        // The ability's own {R}, then the spell's {G}.
        r = pay(&mut g, r);
        assert!(matches!(r.kind, RequestKind::Priority { .. }), "the spell is cast: {:?}", r.kind);
        assert_eq!(g.state.stack.len(), 1);
        assert_eq!(g.state.player(YOU).pool.total(), 0);
    }
}

/// CR 609.4b, 107.3a: the advice of how much X could be paid for "{X}{R}" reads what may pay it as its payment does: X is 2 with
/// {W}{W}{W}.
#[test]
fn the_advice_of_x_reads_what_may_pay_for_the_ability() {
    let mut g = game();
    put(&mut g, &ORACLE, THEY, Zone::BATTLEFIELD);
    let hunter = put(&mut g, &HUNTER, YOU, Zone::BATTLEFIELD);
    mana(&mut g, Mana::W, 3);
    let r = next(&mut g);
    let act = Answer::Act(Action::of(activations(&g, &r, hunter).first().expect("X may be 0")));
    let r = answer(&mut g, &r, act);
    let RequestKind::PayCosts { source, x_cost, least, most, .. } = &r.kind else { panic!("X is announced: {:?}", r.kind) };
    let advised = crate::advice::most_affordable_x(&crate::advice::Advice::new(&g), YOU, *source, x_cost.as_deref().expect("an X paid in mana"), *least, *most);
    assert_eq!(advised, Some(2));
}

/// CR 613.8b: two Hunters under opposing players each have what the other has, so each one's effect depends on the other's:
/// a dependency loop, applied in timestamp order, whichever entered the battlefield zone's list first. The earlier takes the
/// other side's own abilities before the later has any lent it; the later then takes the earlier's, the lent one among them.
#[test]
fn two_that_lend_from_each_other_are_applied_in_timestamp_order() {
    for (yours_first, swapped) in [(true, false), (false, false), (true, true), (false, true)] {
        let mut g = game();
        let sage = put(&mut g, &SAGE, YOU, Zone::BATTLEFIELD);
        let brute = put(&mut g, &BRUTE, THEY, Zone::BATTLEFIELD);
        let (first, second) = if yours_first { (YOU, THEY) } else { (THEY, YOU) };
        let (mut earlier, mut later) = (put(&mut g, &HUNTER, first, Zone::BATTLEFIELD), put(&mut g, &HUNTER, second, Zone::BATTLEFIELD));
        if swapped {
            let stamp = g.state.timestamp();
            g.state.update_obj(earlier, |o| o.timestamp = stamp);
            (earlier, later) = (later, earlier);
        }
        let of = |def: &'static CardDef| AbilityRef { card: g.cards.id_of(def), index: 0 };
        let (yours, theirs) = ((sage, of(&SAGE)), (brute, of(&BRUTE)));
        // What is across the table from the earlier Hunter, and what is on its own side.
        let (across, beside) = if g.controller(earlier) == YOU { (theirs, yours) } else { (yours, theirs) };
        assert_eq!(g.chars(earlier).abilities().collect::<Vec<_>>(), [across.1], "the later had none to lend yet");
        assert_eq!(g.chars(later).abilities().collect::<Vec<_>>(), [beside.1, across.1], "the earlier's lent ability is lent on");
        let (a, b) = (acquisitions(&g, earlier), acquisitions(&g, later));
        assert_eq!(a.iter().map(|i| (i.origin, i.lent_by(earlier))).collect::<Vec<_>>(), [(across.0, true)]);
        assert_eq!(b.iter().map(|i| (i.origin, i.lent_by(later))).collect::<Vec<_>>(), [(beside.0, true), (earlier, true)]);
    }
}

/// CR 613.8b: four Hunters on each side are one dependency loop, each applied once in timestamp order: what each has is what
/// the opposing creatures have as it is applied, up to as many abilities as an object holds.
#[test]
fn many_that_lend_from_each_other_are_one_loop_applied_once_each() {
    let mut g = game();
    let (sage, brute) = (put(&mut g, &SAGE, YOU, Zone::BATTLEFIELD), put(&mut g, &BRUTE, THEY, Zone::BATTLEFIELD));
    let hunters: Vec<ObjectId> = (0..8).map(|i| put(&mut g, &HUNTER, PlayerId(i % 2), Zone::BATTLEFIELD)).collect();
    let mut expected: Vec<(ObjectId, Vec<AbilityRef>)> = [sage, brute].iter().map(|&id| (id, g.chars(id).abilities().collect())).collect();
    for &hunter in &hunters {
        let mut has: Vec<AbilityRef> = expected.iter().filter(|(id, _)| g.controller(*id) != g.controller(hunter)).flat_map(|(_, has)| has.iter().copied()).collect();
        has.truncate(cantrip_state::MAX_ABILITIES);
        expected.push((hunter, has));
    }
    for (id, has) in expected {
        assert_eq!(g.chars(id).abilities().collect::<Vec<_>>(), has);
    }
}

/// CR 609.4b, 601.2b by way of 602.2b: the advice of each choice an activation announces reads what may pay for the ability as
/// its payment does. With {W}{W}, "{R/P}" needs no life and "{2/R}" no {2}, and the mode and the way that cost {R} could be
/// paid, those that cost {R}{R}{R} could not.
#[test]
fn the_advice_of_each_choice_reads_what_may_pay_for_the_ability() {
    for (lender, index, expected) in [(&SCHOLAR, 0, vec![]), (&SCHOLAR, 1, vec![]), (&SCHOLAR, 2, vec![0]), (&SCHOLAR, 3, vec![0]), (&DRUID, 0, vec![]), (&MONK, 0, vec![0])] {
        let mut g = game();
        put(&mut g, lender, THEY, Zone::BATTLEFIELD);
        let hunter = put(&mut g, &HUNTER, YOU, Zone::BATTLEFIELD);
        mana(&mut g, Mana::W, 2);
        let r = next(&mut g);
        let act = Answer::Act(Action::of(activations(&g, &r, hunter).into_iter().find(|o| o.index == index).expect("{W}{W} pays for it")));
        let r = answer(&mut g, &r, act);
        let RequestKind::ChooseModes { affordable, .. } = &r.kind else { panic!("the choice is announced: {:?}", r.kind) };
        assert_eq!(*affordable, expected, "{}, ability {index}", lender.name);
    }
}

/// CR 601.2h, 609.4b, 611.3a: the Hunter's own lent "{R}, Sacrifice this creature" is offered with {W} and paid with it: the mana
/// is spent while the Hunter, whose ability lets it be spent so, is still there.
#[test]
fn a_lent_ability_that_sacrifices_the_permanent_with_the_rule_is_paid_before_it_leaves() {
    let mut g = game();
    put(&mut g, &MARTYR, THEY, Zone::BATTLEFIELD);
    let hunter = put(&mut g, &HUNTER, YOU, Zone::BATTLEFIELD);
    mana(&mut g, Mana::W, 1);
    let r = next(&mut g);
    let act = Answer::Act(Action::of(activations(&g, &r, hunter).first().expect("{W} pays the {R}")));
    let r = answer(&mut g, &r, act);
    let r = pay(&mut g, r);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "the activation is made: {:?}", r.kind);
    assert_eq!(g.state.stack.len(), 1, "the ability is on the stack");
    assert!(!g.state.battlefield().contains(&hunter), "the Hunter was sacrificed");
}
