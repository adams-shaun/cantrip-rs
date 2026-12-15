//! Hybrid Phyrexian mana symbols (CR 107.4f: "paid with one mana of either of its component colors or by paying 2 life"),
//! {G/U/P}: the cost's arithmetic (mana value 1, CR 202.3g; both colors, CR 202.2d), the announcement of which are paid with
//! life (CR 601.2b) and the payment of the rest with either color, the advice that offers a cast agreeing with that payment
//! at exactly enough mana or life, a reduction of generic mana leaving it alone (CR 118.7a), a colored one meeting it as
//! the color announced, a ban on paying life (Yasharn's), and compleated (CR 702.150a) counting one paid with life. Over
//! test cards: no printed card is added here.

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_mechanics::compleated::COMPLEATED;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

static LAND: CardDef = CardDef { name: "Hybrid Phyrexian Test Land", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static SORCERY: CardDef = CardDef { name: "Hybrid Phyrexian Test Sorcery", has_cost: true, types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], nothing), ..CardDef::BLANK };
static ONE: CardDef = CardDef { name: "{G/U/P}", cost: mana("{G/U/P}"), ..SORCERY };
static GENERIC_AND_ONE: CardDef = CardDef { name: "{1}{G/U/P}", cost: mana("{1}{G/U/P}"), ..SORCERY };
static TWO: CardDef = CardDef { name: "{G/U/P}{G/U/P}", cost: mana("{G/U/P}{G/U/P}"), ..SORCERY };
static PAIRS: CardDef = CardDef { name: "{G/U/P}{R/W/P}", cost: mana("{G/U/P}{R/W/P}"), ..SORCERY };
static MIXED: CardDef = CardDef { name: "{W/P}{G/U/P}", cost: mana("{W/P}{G/U/P}"), ..SORCERY };
static WHITE_BLACK: CardDef = CardDef { name: "{W/P}{B/P}", cost: mana("{W/P}{B/P}"), ..SORCERY };

/// A planeswalker with compleated for {1}{G/U/P}, loyalty 4.
static WALKER: CardDef = CardDef {
    name: "Hybrid Phyrexian Test Walker",
    cost: mana("{1}{G/U/P}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Planeswalker]),
    loyalty: Some(4),
    replacements: &[COMPLEATED],
    ..CardDef::BLANK
};

fn yours(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed) -> bool {
    matches!(costed, Costed::Spell(_)) && q.controller(source) == player
}
fn generic_less(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    if yours(q, source, player, costed) { CostDelta::less(1) } else { CostDelta::NONE }
}
/// Morophon's "cost {W}{U}{B}{R}{G} less ... This effect reduces only the amount of colored mana you pay".
fn colored_less(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    if yours(q, source, player, costed) { CostDelta::less_colored_only(mana("{W}{U}{B}{R}{G}")) } else { CostDelta::NONE }
}
/// Yasharn's "Players can't pay life ... to cast spells or activate abilities".
fn no_life(_: &dyn Query, _: &Asker, _: PlayerId, _: CostFor, payment: CostPayment) -> bool {
    matches!(payment, CostPayment::Life)
}
static GENERIC: CardDef = CardDef { name: "Hybrid Phyrexian Test Generic Reducer", cost_changes: &[generic_less], ..LAND };
static COLORED: CardDef = CardDef { name: "Hybrid Phyrexian Test Colored Reducer", cost_changes: &[colored_less], ..LAND };
static BAN: CardDef = CardDef { name: "Hybrid Phyrexian Test Life Ban", cost_bans: &[no_life], ..LAND };

/// Your main phase with priority, an empty stack and `life` life.
fn game(life: i32) -> Game {
    let defs: Vec<&'static CardDef> = vec![&LAND, &ONE, &GENERIC_AND_ONE, &TWO, &PAIRS, &MIXED, &WHITE_BLACK, &WALKER, &GENERIC, &COLORED, &BAN];
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new(defs)));
    let deck = || vec![table.id_of(&LAND); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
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
    g.state.update_player(YOU, |p| p.life = life);
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

/// One mana of each of `mana` in the pool.
fn pool(g: &mut Game, mana: &[Mana]) {
    let source = put(g, &LAND, Zone::BATTLEFIELD);
    for &m in mana {
        g.state.add_mana(YOU, m, 1, source, None, ManaLasts::Step, false);
    }
}

fn offered(g: &mut Game, card: ObjectId) -> bool {
    g.run();
    match &g.pending().expect("a question").kind {
        RequestKind::Priority { options } => options.iter().any(|o| crate::actions::looks(g, YOU, o) && o.kind == ActionKind::CastSpell && o.source == Some(card)),
        other => panic!("expected priority, got {other:?}"),
    }
}

/// Casts `card`, answering the announcement of which Phyrexian symbols are paid with life with `with_life` (their indices in
/// it), any announcement of a hybrid symbol's half with the half a reduction takes, and paying from the pool. The spell, and
/// the labels the life was asked with (none where it was not asked).
fn cast(g: &mut Game, card: ObjectId, with_life: &[u8]) -> (ObjectId, Vec<Label>) {
    assert!(offered(g, card), "the cast is offered");
    let r = g.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &r.kind else { unreachable!() };
    let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).expect("offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    let mut asked = Vec::new();
    loop {
        g.run();
        let Some(r) = g.pending().cloned() else { break };
        let answer = match &r.kind {
            RequestKind::ChooseModes { modes, .. } if modes.iter().all(|m| matches!(m, Label::PayLife(_) | Label::PayLifeHybrid(..))) => {
                asked = modes.clone();
                Answer::Modes(with_life.to_vec())
            }
            RequestKind::ChooseModes { .. } => Answer::Modes(Vec::new()),
            RequestKind::PayCosts { options, .. } => {
                let pay = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).or_else(|| options.iter().find(|o| o.kind == ActionKind::AssignMana)).expect("the pool pays");
                Answer::Act(Action::of(pay))
            }
            _ => break,
        };
        g.answer(r.id, r.player, answer).expect("a legal answer");
    }
    let spell = g.state.stack.last().expect("the spell is on the stack").object;
    assert_ne!(spell, card, "a new object on the stack (CR 400.7)");
    (spell, asked)
}

fn life(g: &Game) -> i32 {
    g.state.player(YOU).life
}

fn pool_left(g: &Game) -> u32 {
    g.state.player(YOU).pool.total()
}

/// The symbols paid with life the history records for `spell` (`Event::PaidPhyrexianLife`, what compleated reads).
fn recorded(g: &Game, spell: ObjectId) -> Option<u32> {
    g.log.iter().find_map(|r| match r.event {
        Event::PaidPhyrexianLife { spell: s, symbols } if s == spell => Some(symbols),
        _ => None,
    })
}

#[test]
fn the_symbol_is_parsed_written_and_added_as_its_pair() {
    let tamiyo = mana("{2}{G}{G/U/P}{U}");
    let at = hybrid_phyrexian_index(Color::Green, Color::Blue).expect("a symbol");
    assert_eq!(HYBRID_PHYREXIAN[at], (Color::Green, Color::Blue));
    assert_eq!(tamiyo.hybrid_phyrexian[at], 1);
    assert_eq!((tamiyo.generic, tamiyo.symbols, tamiyo.phyrexian, tamiyo.hybrid), (2, [0, 1, 0, 0, 1, 0], [0; 5], Hybrids::NONE));
    // Either order of its colors is the same symbol, written as the rules list it.
    assert_eq!(mana("{U/G/P}"), mana("{G/U/P}"));
    assert_eq!(tamiyo.to_string(), "{2}{G/U/P}{U}{G}");
    assert_eq!(mana(&tamiyo.to_string()), tamiyo, "written back and read again");
    assert_eq!(mana("{R/W/P}").to_string(), "{R/W/P}");
    // Added, repeated and taken apart as any symbol is.
    assert_eq!(mana("{G/U/P}").plus(&mana("{1}{G/U/P}")), mana("{1}{G/U/P}{G/U/P}"));
    assert_eq!(mana("{G/U/P}").times(3), Some(mana("{G/U/P}{G/U/P}{G/U/P}")));
    assert_eq!((tamiyo.phyrexian_symbols(), tamiyo.has_phyrexian(), mana("{G/U}").has_phyrexian()), (1, true, false));
    // A cost without one prints as it always has: its debug words are unchanged.
    assert!(!format!("{:?}", mana("{1}{B/P}")).contains("hybrid_phyrexian"));
    assert!(format!("{tamiyo:?}").contains("hybrid_phyrexian"));
}

/// CR 202.3g: each counts 1 toward the mana value; CR 107.4f, 202.2d: it is both its colors, so it counts toward devotion to
/// either once (CR 700.5) and to both together once.
#[test]
fn mana_value_colors_and_devotion() {
    let tamiyo = mana("{2}{G}{G/U/P}{U}");
    assert_eq!(tamiyo.mana_value(), 5);
    assert_eq!(mana("{G/U/P}{R/W/P}").mana_value(), 2);
    assert_eq!(tamiyo.colors(), ColorSet::NONE.with(Color::Green).with(Color::Blue));
    assert_eq!(mana("{R/W/P}").colors(), ColorSet::NONE.with(Color::Red).with(Color::White));
    assert_eq!((tamiyo.symbols_of(Color::Green), tamiyo.symbols_of(Color::Blue), tamiyo.symbols_of(Color::Red)), (2, 2, 0));
    assert_eq!(tamiyo.symbols_among(ColorSet::NONE.with(Color::Green).with(Color::Blue)), 3);
    // The test walker's color, as the layers have it from its mana cost.
    let mut g = game(20);
    let walker = put(&mut g, &WALKER, Zone::hand(YOU));
    assert_eq!(g.chars(walker).colors, ColorSet::NONE.with(Color::Green).with(Color::Blue));
}

/// Paid with one mana of either of its colors (CR 107.4f): green, or blue, and no life.
#[test]
fn it_is_paid_with_either_color() {
    for color in [Mana::G, Mana::U] {
        let mut g = game(20);
        let card = put(&mut g, &ONE, Zone::hand(YOU));
        pool(&mut g, &[color]);
        let (spell, asked) = cast(&mut g, card, &[]);
        assert_eq!(asked, vec![Label::PayLifeHybrid(Color::Green, Color::Blue)], "its life is announced (CR 601.2b)");
        assert_eq!((pool_left(&g), life(&g), recorded(&g, spell)), (0, 20, None), "{color:?}");
    }
}

/// Paid with 2 life (CR 107.4f, 119.4): no mana at all. The spell's mana value is still 1 (CR 202.3g; Lukka, Bound to
/// Ruin's ruling: "A hybrid Phyrexian mana symbol contributes 1 toward the mana value of a card, even if life is paid for
/// it").
#[test]
fn it_is_paid_with_two_life() {
    let mut g = game(20);
    let card = put(&mut g, &ONE, Zone::hand(YOU));
    let (spell, _) = cast(&mut g, card, &[0]);
    assert_eq!((life(&g), recorded(&g, spell)), (18, Some(1)));
    assert_eq!(Query::mana_value(&g, spell), 1, "paid with life, its mana value is still 1");
}

/// A life total of exactly 2 may pay the 2 life (CR 119.4: "only if their life total is greater than or equal to the
/// amount of the payment"): offered with no mana at all, and paid down to 0.
#[test]
fn a_life_total_of_exactly_two_pays_it() {
    let mut g = game(2);
    let card = put(&mut g, &ONE, Zone::hand(YOU));
    assert!(offered(&mut g, card), "2 life covers it");
    let (spell, asked) = cast(&mut g, card, &[0]);
    assert_eq!(asked, vec![Label::PayLifeHybrid(Color::Green, Color::Blue)]);
    assert_eq!((life(&g), recorded(&g, spell)), (0, Some(1)));
}

/// The same choice among Phyrexian symbols of one color each - {W/P}{B/P} at 3 life, life for one of them - is the
/// player's too: the cast is offered with only white mana (the {B/P} paid with life) and with only black, not with red.
/// The advice once paid the symbols with life in WUBRG order, the {W/P} first, and offered no cast with white mana.
#[test]
fn which_single_color_symbol_takes_the_life_is_open_to_the_offer() {
    for (color, with_life) in [(Mana::W, 1u8), (Mana::B, 0)] {
        let mut g = game(3);
        let card = put(&mut g, &WHITE_BLACK, Zone::hand(YOU));
        pool(&mut g, &[color]);
        let (spell, asked) = cast(&mut g, card, &[with_life]);
        assert_eq!(asked, vec![Label::PayLife(Color::White), Label::PayLife(Color::Black)]);
        assert_eq!((pool_left(&g), life(&g), recorded(&g, spell)), (0, 1, Some(1)), "{color:?}");
    }
    let mut g = game(3);
    let card = put(&mut g, &WHITE_BLACK, Zone::hand(YOU));
    pool(&mut g, &[Mana::R]);
    assert!(!offered(&mut g, card));
}

/// Neither a mana of its colors nor 2 life (CR 119.4): the cast is not offered - red mana and 1 life, or no mana at all.
/// Either one alone is exactly enough, and the cast offered is paid.
#[test]
fn it_is_refused_when_neither_way_can_pay_and_offered_at_exactly_enough() {
    let mut g = game(1);
    let card = put(&mut g, &ONE, Zone::hand(YOU));
    pool(&mut g, &[Mana::R]);
    assert!(!offered(&mut g, card), "red mana pays no {{G/U/P}}, and 1 life no 2");

    let mut g = game(1);
    let card = put(&mut g, &ONE, Zone::hand(YOU));
    pool(&mut g, &[Mana::U]);
    let (_, asked) = cast(&mut g, card, &[]);
    assert_eq!(asked.len(), 1, "asked though 1 life covers no symbol now: only announced, before the window that could change it (CR 601.2b, 601.2g)");
    assert_eq!((pool_left(&g), life(&g)), (0, 1));

    let mut g = game(3);
    let card = put(&mut g, &GENERIC_AND_ONE, Zone::hand(YOU));
    pool(&mut g, &[Mana::C]);
    let (_, _) = cast(&mut g, card, &[0]);
    assert_eq!((pool_left(&g), life(&g)), (0, 1));

    let mut g = game(1);
    let card = put(&mut g, &GENERIC_AND_ONE, Zone::hand(YOU));
    pool(&mut g, &[Mana::C]);
    assert!(!offered(&mut g, card), "{{1}} paid, the {{G/U/P}} not");
}

/// "Players can't pay life ... to cast spells" (Yasharn's, CR 101.2): only mana pays it then. Its life may still be
/// announced (CR 601.2b), before the window that could take the ban away; announced with none, the mana pays it.
#[test]
fn a_ban_on_paying_life_leaves_only_its_colors() {
    let mut g = game(20);
    put(&mut g, &BAN, Zone::BATTLEFIELD);
    let card = put(&mut g, &ONE, Zone::hand(YOU));
    assert!(!offered(&mut g, card), "no mana, and no life may be paid");

    let mut g = game(20);
    put(&mut g, &BAN, Zone::BATTLEFIELD);
    let card = put(&mut g, &ONE, Zone::hand(YOU));
    pool(&mut g, &[Mana::G]);
    let (_, asked) = cast(&mut g, card, &[]);
    assert_eq!(asked.len(), 1);
    assert_eq!((pool_left(&g), life(&g)), (0, 20));
}

/// Two of them, one paid with life and the other with mana: each is announced on its own (CR 601.2b).
#[test]
fn two_symbols_are_paid_differently() {
    let mut g = game(20);
    let card = put(&mut g, &TWO, Zone::hand(YOU));
    pool(&mut g, &[Mana::U]);
    let (spell, asked) = cast(&mut g, card, &[1]);
    assert_eq!(asked.len(), 2);
    assert_eq!((pool_left(&g), life(&g), recorded(&g, spell)), (0, 18, Some(1)));

    // Two pairs, numbered in the order the rules list them: {R/W/P} before {G/U/P}.
    let mut g = game(20);
    let card = put(&mut g, &PAIRS, Zone::hand(YOU));
    pool(&mut g, &[Mana::R]);
    let (_, asked) = cast(&mut g, card, &[1]);
    assert_eq!(asked, vec![Label::PayLifeHybrid(Color::Red, Color::White), Label::PayLifeHybrid(Color::Green, Color::Blue)]);
    assert_eq!((pool_left(&g), life(&g)), (0, 18));
}

/// With life for one symbol of two kinds - {W/P} and {G/U/P} at 3 life - which is paid with life is the player's: the cast
/// is offered with only white mana (the {G/U/P} paid with life) and with only green (the {W/P} paid with life), and paid so;
/// not with red.
#[test]
fn which_symbol_takes_the_life_is_open_to_the_offer() {
    for (color, with_life) in [(Mana::W, 1u8), (Mana::G, 0)] {
        let mut g = game(3);
        let card = put(&mut g, &MIXED, Zone::hand(YOU));
        pool(&mut g, &[color]);
        let (spell, asked) = cast(&mut g, card, &[with_life]);
        assert_eq!(asked, vec![Label::PayLife(Color::White), Label::PayLifeHybrid(Color::Green, Color::Blue)]);
        assert_eq!((pool_left(&g), life(&g), recorded(&g, spell)), (0, 1, Some(1)), "{color:?}");
    }
    let mut g = game(3);
    let card = put(&mut g, &MIXED, Zone::hand(YOU));
    pool(&mut g, &[Mana::R]);
    assert!(!offered(&mut g, card));
}

/// CR 118.7a: a reduction of generic mana takes only the generic mana: {1}{G/U/P} a {1} less is {G/U/P}, still paid with
/// either color or 2 life, never by the reduction.
#[test]
fn a_generic_reduction_leaves_it_alone() {
    let mut g = game(20);
    put(&mut g, &GENERIC, Zone::BATTLEFIELD);
    let card = put(&mut g, &GENERIC_AND_ONE, Zone::hand(YOU));
    pool(&mut g, &[Mana::G]);
    cast(&mut g, card, &[]);
    assert_eq!((pool_left(&g), life(&g)), (0, 20));

    let mut g = game(20);
    put(&mut g, &GENERIC, Zone::BATTLEFIELD);
    let card = put(&mut g, &GENERIC_AND_ONE, Zone::hand(YOU));
    cast(&mut g, card, &[0]);
    assert_eq!(life(&g), 18);

    let mut g = game(1);
    put(&mut g, &GENERIC, Zone::BATTLEFIELD);
    let card = put(&mut g, &GENERIC_AND_ONE, Zone::hand(YOU));
    assert!(!offered(&mut g, card), "the reduction takes the {{1}}, not the {{G/U/P}}");
}

/// A reduction of colored mana meets it as the color it is announced as (CR 601.2b, 118.7): announced as mana, its {G/U} as
/// {G} or {U}, which Morophon's {W}{U}{B}{R}{G} less takes off - {1}{G/U/P} costs {1}, offered at 1 life with one mana.
#[test]
fn a_colored_reduction_meets_it_as_announced() {
    let mut g = game(1);
    put(&mut g, &COLORED, Zone::BATTLEFIELD);
    let card = put(&mut g, &GENERIC_AND_ONE, Zone::hand(YOU));
    pool(&mut g, &[Mana::C]);
    cast(&mut g, card, &[]);
    assert_eq!((pool_left(&g), life(&g)), (0, 1));

    let mut g = game(1);
    put(&mut g, &COLORED, Zone::BATTLEFIELD);
    let card = put(&mut g, &GENERIC_AND_ONE, Zone::hand(YOU));
    assert!(!offered(&mut g, card), "the {{1}} is still owed");
}

/// What a payment made as a spell or ability resolves asks of the pool (an "unless pays" of a spell's mana cost): each
/// symbol with either color or 2 life of the life the payer has room for (CR 107.4f, 118.13b), mana as though it were of
/// any color paying it as its colors.
#[test]
fn the_pool_pays_it_with_either_color_or_the_life_room() {
    use crate::pay::mana::pool_pays;
    let one = mana("{G/U/P}");
    let two = mana("{G/U/P}{G/U/P}");
    let blue = ManaPool([0, 1, 0, 0, 0, 0]);
    assert!(pool_pays(&ManaPool([0, 0, 0, 0, 1, 0]), &one, 0, AnyMana::No), "{{G}}");
    assert!(pool_pays(&blue, &one, 0, AnyMana::No), "{{U}}");
    assert!(!pool_pays(&ManaPool([0, 0, 0, 1, 0, 0]), &one, 1, AnyMana::No), "{{R}} and room for 1 life");
    assert!(pool_pays(&ManaPool([0, 0, 0, 1, 0, 0]), &one, 2, AnyMana::No), "2 life");
    assert!(pool_pays(&ManaPool([0, 0, 0, 0, 0, 1]), &one, 0, AnyMana::Color), "colorless as though it were green");
    assert!(pool_pays(&blue, &two, 2, AnyMana::No), "{{U}} and 2 life");
    assert!(!pool_pays(&blue, &two, 1, AnyMana::No), "{{U}} and room for 1 life");
}

/// Passes priority until the stack is empty.
fn resolve_all(g: &mut Game) {
    for _ in 0..100 {
        g.run();
        let r = g.pending().cloned().expect("a question");
        match &r.kind {
            RequestKind::Priority { .. } if g.state.stack.is_empty() => return,
            RequestKind::Priority { .. } => g.answer(r.id, r.player, Answer::Pass).expect("a legal answer"),
            other => panic!("unexpected question {other:?}"),
        }
    }
    panic!("the stack did not empty");
}

fn loyalty(g: &Game) -> Vec<i32> {
    let card = g.cards.id_of(&WALKER);
    g.state.battlefield().iter().filter(|&&id| g.state.obj(id).card == card).map(|&id| g.state.obj(id).counters(CounterKind::Loyalty)).collect()
}

/// Compleated (CR 702.150a) counts a hybrid Phyrexian symbol paid with life as it counts any Phyrexian one: the walker enters
/// with two fewer loyalty counters; paid with either color's mana, with all of them.
#[test]
fn compleated_counts_it_paid_with_life() {
    let mut g = game(20);
    let card = put(&mut g, &WALKER, Zone::hand(YOU));
    pool(&mut g, &[Mana::C]);
    cast(&mut g, card, &[0]);
    resolve_all(&mut g);
    assert_eq!((loyalty(&g), life(&g)), (vec![2], 18));

    for color in [Mana::G, Mana::U] {
        let mut g = game(20);
        let card = put(&mut g, &WALKER, Zone::hand(YOU));
        pool(&mut g, &[Mana::C, color]);
        cast(&mut g, card, &[]);
        resolve_all(&mut g);
        assert_eq!((loyalty(&g), life(&g)), (vec![4], 20), "{color:?}");
    }
}
