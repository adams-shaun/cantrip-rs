//! A static ability that lets a player pay life rather than the mana of a colored symbol in a cost (CR 601.2h,
//! `CardDef::life_for_symbols`: K'rrik, Son of Yawgmoth's "For each {B} in a cost, you may pay 2 life rather than pay that
//! mana"): the announcement of which symbols are paid so, the life paid with the mana and the rest paid with mana, the cost
//! and its mana value unchanged, a hybrid symbol with such a half reached and generic mana never, the ability its
//! controller's alone, several abilities one choice, too little life or a ban on paying it refusing it, and the advice that
//! offers a cast agreeing with all of it. Over test cards: no printed card is added here.

use crate::{Cx, Game, Setup, pay, static_rules};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

static LAND: CardDef = CardDef { name: "Symbol Life Test Land", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static SORCERY: CardDef = CardDef { name: "Symbol Life Test Sorcery", has_cost: true, types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], nothing), ..CardDef::BLANK };
static ONE_BB: CardDef = CardDef { name: "{1}{B}{B}", cost: mana("{1}{B}{B}"), ..SORCERY };
static BB: CardDef = CardDef { name: "{B}{B}", cost: mana("{B}{B}"), ..SORCERY };
static TWO: CardDef = CardDef { name: "{2}", cost: mana("{2}"), ..SORCERY };
static ONE_B: CardDef = CardDef { name: "{1}{B}", cost: mana("{1}{B}"), ..SORCERY };
static HYBRID: CardDef = CardDef { name: "{B/R}", cost: mana("{B/R}"), ..SORCERY };
static RED: CardDef = CardDef { name: "{R}", cost: mana("{R}"), ..SORCERY };

/// "You may pay 2 life rather than pay that mana": for the source's controller.
fn you_pay(_: &dyn Query, asker: &Asker, payer: PlayerId) -> bool {
    payer == asker.controller
}
static RULE: CardDef = CardDef { name: "Symbol Life Test Rule", life_for_symbols: &[LifeForSymbol { color: Color::Black, life: 2, payer: you_pay }], ..LAND };
static OTHER_RULE: CardDef = CardDef { name: "Symbol Life Test Other Rule", ..RULE };
/// Yasharn's "Players can't pay life ... to cast spells or activate abilities".
fn no_life(_: &dyn Query, _: &Asker, _: PlayerId, _: CostFor, payment: CostPayment) -> bool {
    matches!(payment, CostPayment::Life)
}
static BAN: CardDef = CardDef { name: "Symbol Life Test Life Ban", cost_bans: &[no_life], ..LAND };
fn any_permanent(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
    true
}
/// {B}, "As an additional cost to cast this spell, sacrifice a permanent".
static B_SACRIFICE: CardDef = CardDef { name: "{B} and a sacrifice", cost: mana("{B}"), additional_cost: Some(Cost::sacrifice(1, any_permanent)), ..SORCERY };
static TWOBRID: CardDef = CardDef { name: "{2/B}", cost: mana("{2/B}"), ..SORCERY };
/// Mycosynth Lattice's "Players may spend mana as though it were mana of any color".
fn any_color(_: &dyn Query, _: &Asker, _: &Spending) -> AnyMana {
    AnyMana::Color
}
static ANY_COLOR: CardDef = CardDef { name: "Symbol Life Test Any Color", spend_any_mana: &[any_color], ..LAND };

/// Your main phase with priority, an empty stack and `life` life.
fn game(life: i32) -> Game {
    let defs: Vec<&'static CardDef> = vec![&LAND, &ONE_BB, &BB, &TWO, &ONE_B, &HYBRID, &RED, &RULE, &OTHER_RULE, &BAN, &TWOBRID, &ANY_COLOR, &B_SACRIFICE];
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

fn put_for(g: &mut Game, def: &'static CardDef, zone: Zone, controller: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), controller, zone));
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    put_for(g, def, zone, YOU)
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
        RequestKind::Priority { options } => options.iter().any(|o| o.looks.worth_trying() && o.kind == ActionKind::CastSpell && o.source == Some(card)),
        other => panic!("expected priority, got {other:?}"),
    }
}

/// Casts `card`, answering the announcement of which symbols are paid with life with `with_life` (their indices in it) and
/// paying the rest from the pool. The spell, if the cast was made, and the labels the life was asked with.
fn cast(g: &mut Game, card: ObjectId, with_life: &[u8]) -> (Option<ObjectId>, Vec<Label>) {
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
            RequestKind::ChooseModes { modes, .. } if modes.iter().all(|m| matches!(m, Label::PayLifeFor(..))) => {
                asked = modes.clone();
                Answer::Modes(with_life.to_vec())
            }
            // A {2/B} announced as {B}, none of them as {2}.
            RequestKind::ChooseModes { modes, .. } if modes.iter().all(|m| matches!(m, Label::PayGeneric(..))) => Answer::Modes(Vec::new()),
            RequestKind::PayCosts { options, .. } => {
                let Some(pay) = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).or_else(|| options.iter().find(|o| o.kind == ActionKind::AssignMana)) else { break };
                Answer::Act(Action::of(pay))
            }
            _ => break,
        };
        g.answer(r.id, r.player, answer).expect("a legal answer");
    }
    (g.state.stack.last().map(|item| item.object).filter(|&spell| spell != card), asked)
}

fn life(g: &Game) -> i32 {
    g.state.player(YOU).life
}

fn pool_left(g: &Game) -> u32 {
    g.state.player(YOU).pool.total()
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// One {B} paid with 2 life and the other with mana, the generic with mana: the cost and the spell's mana value are what they
/// were (K'rrik's ruling: "doesn't modify or reduce costs you pay").
#[test]
fn one_black_symbol_is_paid_with_life_and_the_rest_with_mana() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    pool(&mut g, &[Mana::C, Mana::B]);
    let card = put(&mut g, &ONE_BB, Zone::hand(YOU));
    let (spell, asked) = cast(&mut g, card, &[0]);
    let spell = spell.expect("cast");
    assert_eq!(asked, vec![Label::PayLifeFor(Mana::B, Mana::B, 2); 2], "each {{B}} is asked about, the generic mana never");
    assert_eq!((life(&g), pool_left(&g)), (18, 0));
    let mut g2 = g;
    assert_eq!(cx(&mut g2).mana_value(spell), 3, "its mana value is unchanged");
}

/// With nothing in the pool, a cost of {B}{B} is offered on life alone and paid with 4.
#[test]
fn a_cast_is_offered_on_life_alone_for_its_black_symbols() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    let (spell, _) = cast(&mut g, card, &[0, 1]);
    assert!(spell.is_some());
    assert_eq!(life(&g), 16);
}

/// None chosen, the symbols are paid with mana and no life is paid.
#[test]
fn none_chosen_pays_mana_alone() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    pool(&mut g, &[Mana::B, Mana::B]);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    let (spell, _) = cast(&mut g, card, &[]);
    assert!(spell.is_some());
    assert_eq!((life(&g), pool_left(&g)), (20, 0));
}

/// Generic mana is never paid with life (K'rrik's ruling), and a symbol of another color is not either.
#[test]
fn generic_mana_and_other_colors_are_not_paid_with_life() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    let two = put(&mut g, &TWO, Zone::hand(YOU));
    let one_b = put(&mut g, &ONE_B, Zone::hand(YOU));
    let red = put(&mut g, &RED, Zone::hand(YOU));
    assert!(!offered(&mut g, two));
    assert!(!offered(&mut g, one_b), "its {{1}} still needs mana");
    assert!(!offered(&mut g, red));
}

/// A hybrid symbol with a black half may be paid with life, as that half.
#[test]
fn a_hybrid_symbol_with_a_black_half_is_paid_with_life() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    let card = put(&mut g, &HYBRID, Zone::hand(YOU));
    let (spell, asked) = cast(&mut g, card, &[0]);
    assert!(spell.is_some());
    assert_eq!(asked, vec![Label::PayLifeFor(Mana::B, Mana::R, 2)]);
    assert_eq!(life(&g), 18);
}

/// The ability is its controller's: an opponent's does nothing for you.
#[test]
fn an_opponents_ability_does_not_reach_you() {
    let mut g = game(20);
    put_for(&mut g, &RULE, Zone::BATTLEFIELD, THEM);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    assert!(!offered(&mut g, card));
}

/// Two such abilities give each symbol one choice, never two payments: one label per symbol, 2 life each.
#[test]
fn two_abilities_give_one_choice_for_each_symbol() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    put(&mut g, &OTHER_RULE, Zone::BATTLEFIELD);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    let (spell, asked) = cast(&mut g, card, &[0, 1]);
    assert!(spell.is_some());
    assert_eq!(asked.len(), 2);
    assert_eq!(life(&g), 16);
}

/// Too little life for any symbol: the cast is not offered without the mana (CR 119.4), and with it nothing is asked.
#[test]
fn too_little_life_pays_nothing_with_life() {
    let mut g = game(1);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    assert!(!offered(&mut g, card));
    let mut g = game(3);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    pool(&mut g, &[Mana::B]);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    let (spell, asked) = cast(&mut g, card, &[0]);
    assert!(spell.is_some());
    assert_eq!(asked.len(), 2, "both are asked about");
    assert_eq!((life(&g), pool_left(&g)), (1, 0), "one paid with 2 life, the other with the {{B}}");
}

/// Under a ban on paying life to cast spells (Yasharn's), nothing is paid with life: the {B} is paid with mana. The choice
/// is still asked, before the mana abilities' window that could take the ban away (CR 601.2g-h), with none advised.
#[test]
fn a_ban_on_paying_life_leaves_the_mana_to_pay() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    put(&mut g, &BAN, Zone::BATTLEFIELD);
    pool(&mut g, &[Mana::B, Mana::B]);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    let (spell, asked) = cast(&mut g, card, &[]);
    assert!(spell.is_some());
    assert_eq!(asked.len(), 2, "asked before the window, which could take the ban away");
    assert_eq!((life(&g), pool_left(&g)), (20, 0));
}

/// A symbol chosen to be paid with life under a ban the window did not take away (CR 601.2h, 119.4) is refused as it is
/// paid, and the cast taken back (CR 734.1): the card in the hand, the life and the pool as they were.
#[test]
fn life_chosen_under_a_ban_still_there_at_payment_is_refused_and_the_cast_taken_back() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    put(&mut g, &BAN, Zone::BATTLEFIELD);
    pool(&mut g, &[Mana::B, Mana::B]);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    let (spell, asked) = cast(&mut g, card, &[0]);
    assert!(spell.is_none(), "refused");
    assert_eq!(asked.len(), 2);
    assert!(g.state.zone(Zone::hand(YOU)).contains(&card), "taken back to the hand");
    assert!(g.state.stack.is_empty());
    assert_eq!((life(&g), pool_left(&g)), (20, 2));
}

/// Where nothing in the window could take a ban on paying life away, a cast payable only with life is not offered.
#[test]
fn under_a_ban_no_cast_is_offered_on_life_alone() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    put(&mut g, &BAN, Zone::BATTLEFIELD);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    assert!(!offered(&mut g, card));
}

/// A cost whose own sacrifice may take the ban away, paid before the life in the order its payer chooses (CR 601.2h), is
/// offered on life alone: the ban is not counted for it (`Available::covers_taking`).
#[test]
fn under_a_ban_a_cost_that_sacrifices_is_offered_on_life_alone() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    put(&mut g, &BAN, Zone::BATTLEFIELD);
    let card = put(&mut g, &B_SACRIFICE, Zone::hand(YOU));
    assert!(offered(&mut g, card));
    let bb = put(&mut g, &BB, Zone::hand(YOU));
    assert!(!offered(&mut g, bb), "one that sacrifices nothing is not");
}

/// Where mana may be spent as though it were mana of any color (CR 609.4b, Mycosynth Lattice's), a {B} is still a {B} in the
/// cost, which life may pay: with nothing in the pool, {B}{B} is offered on life alone and paid with 4.
#[test]
fn with_mana_of_any_color_a_cast_is_still_offered_on_life_alone() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    put(&mut g, &ANY_COLOR, Zone::BATTLEFIELD);
    let card = put(&mut g, &BB, Zone::hand(YOU));
    let (spell, asked) = cast(&mut g, card, &[0, 1]);
    assert!(spell.is_some());
    assert_eq!(asked.len(), 2);
    assert_eq!((life(&g), pool_left(&g)), (16, 0));
}

/// Where mana may be spent as though it were mana of any color, the {B} of {1}{B} is paid with 2 life and the {1} with {C};
/// with none chosen, {C}{C} pays the whole of it as any color may.
#[test]
fn with_mana_of_any_color_a_symbol_is_paid_with_life_or_with_any_mana() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    put(&mut g, &ANY_COLOR, Zone::BATTLEFIELD);
    pool(&mut g, &[Mana::C]);
    let card = put(&mut g, &ONE_B, Zone::hand(YOU));
    let (spell, _) = cast(&mut g, card, &[0]);
    assert!(spell.is_some());
    assert_eq!((life(&g), pool_left(&g)), (18, 0));
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    put(&mut g, &ANY_COLOR, Zone::BATTLEFIELD);
    pool(&mut g, &[Mana::C, Mana::C]);
    let card = put(&mut g, &ONE_B, Zone::hand(YOU));
    let (spell, _) = cast(&mut g, card, &[]);
    assert!(spell.is_some());
    assert_eq!((life(&g), pool_left(&g)), (20, 0));
}

/// A {2/B} announced as {B} is paid with 2 life (K'rrik's ruling): with nothing in the pool, the cast is offered for it.
#[test]
fn a_two_or_black_symbol_announced_as_black_is_paid_with_life() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    let card = put(&mut g, &TWOBRID, Zone::hand(YOU));
    let (spell, asked) = cast(&mut g, card, &[0]);
    assert!(spell.is_some());
    assert_eq!(asked, vec![Label::PayLifeFor(Mana::B, Mana::B, 2)]);
    assert_eq!(life(&g), 18);
}

/// The rules gathered, and the arithmetic of what they reach: a hybrid symbol as its reached half, generic mana and {C}
/// never, the life of the symbols chosen, and the advice's search over how many of each kind.
#[test]
fn the_rules_reach_colored_and_hybrid_symbols_only() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    let rules = static_rules::symbol_life(&cx(&mut g), YOU);
    assert_eq!(rules.of(Mana::B), Some(2));
    assert_eq!((rules.of(Mana::R), rules.of(Mana::C)), (None, None));
    assert_eq!(rules.of_symbol((Mana::B, Mana::R)), Some(2));
    assert!(!rules.reaches(&mana("{3}{R}{C}")));
    assert!(rules.reaches(&mana("{2}{B/G}")));
    assert_eq!(rules.most(&mana("{2}{B}{B}{B/R}")), 6);
    assert_eq!(rules.life_of(&mana("{B}{B/R}")), Some(4));
    assert_eq!(rules.life_of(&mana("{R}")), None);
    assert_eq!(static_rules::symbol_life(&cx(&mut g), THEM), static_rules::SymbolLife::NONE);
    // With room for one symbol of three, each kind tried: {B} paid with life leaves {1}{B/R}, {B/R} paid leaves {1}{B}.
    let mut left = Vec::new();
    pay::mana::symbols_paid_with_life(&mana("{1}{B}{B/R}"), &rules, 3, &mut |rest, used| {
        left.push((rest.to_string(), used));
        false
    });
    assert_eq!(left, vec![("{1}{B/R}".to_string(), 2), ("{1}{B}".to_string(), 2)]);
    // A {2/B} not yet announced is reached, as the {B} it may be announced as: paid with 2 life, or as {2}, never both.
    assert!(rules.reaches(&mana("{2/B}")) && !rules.reaches(&mana("{2/R}")));
    assert_eq!(rules.most(&mana("{2/B}{2/R}")), 2);
    let mut left = Vec::new();
    pay::mana::symbols_paid_with_life(&mana("{2/B}"), &rules, 2, &mut |rest, used| {
        left.push((rest.mana_value(), used));
        false
    });
    assert_eq!(left, vec![(0, 2), (2, 0)]);
}

/// CR 609.4b, 601.2h: cast by a permission to spend mana as though it were of any color, the advice of how many symbols to pay
/// with life counts the mana that permission lets pay the rest: two white for {1}{B}{B} leave one {B} for life, not both.
#[test]
fn the_advice_counts_mana_the_permission_lets_be_spent() {
    let mut g = game(20);
    put(&mut g, &RULE, Zone::BATTLEFIELD);
    pool(&mut g, &[Mana::W, Mana::W]);
    let card = put(&mut g, &ONE_BB, Zone::exile(YOU));
    let grant = PlayGrant { any_color: true, ..PlayGrant::CAST };
    g.state.permission_push(PlayPermission { what: Playable::Card(card), player: YOU, grant, by: Grant { object: card, ability: AbilityRef::default() }, turn: 0 });
    assert!(offered(&mut g, card));
    let r = g.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &r.kind else { unreachable!() };
    let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).expect("offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    g.run();
    match &g.pending().expect("a question").kind {
        RequestKind::ChooseModes { affordable, .. } => assert_eq!(*affordable, vec![0], "one symbol paid with life is enough"),
        other => panic!("expected which symbols are paid with life, got {other:?}"),
    }
}
