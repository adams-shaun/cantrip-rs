//! A cost exiling cards with N or more mana symbols of a color (Baron Helmut Zemo's boast, a part of its own) names its
//! color in words of its source's text, twice - the cards it may exile and the symbols they count - and a text-changing
//! effect on the source changes both (CR 612.1, 612.2): the cost is judged and paid with the color the words say now
//! (`Query::words`), not the printed one.
use super::*;
use cantrip_api::pay::{Act, Does, PayRule, Payment, Take, Zones};
use crate::pay::executor::choose_part;
use crate::pay::offer::{can_pay_other_fed, Judged};
use crate::Game as RulesGame;
use cantrip_state::{Frame, FrameKind};
use std::sync::OnceLock;
const YOU: PlayerId = PlayerId(0);
/// "Exile any number of black cards from your graveyard with three or more black mana symbols among their mana costs".
static SYMBOLS: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE),
    takes: |q, p| {
        let black = q.words(p.asker.source).color(Color::Black);
        let mut cards = p.graveyard(q);
        cards.retain(|&c| q.chars(c).colors.has(black));
        Take::adding_up(cards, "mana symbols", p.n, |c| q.mana_symbols(c, black) as i32)
    },
    pay: |g, p, chosen| Ok(Some(p.exile(g, chosen))),
    ..PayRule::NOTHING
};
const BLACK_SYMBOLS: Cost = part(&SYMBOLS, 3);
static SOURCE: CardDef = CardDef { name: "Symbol exile source", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
const fn three_of(name: &'static str, mana: Mana, color: Color) -> CardDef {
    let mut cost = ManaCost::ZERO;
    cost.symbols[mana as usize] = 3;
    CardDef { name, types: TypeSet::of(&[CardType::Creature]), has_cost: true, cost, colors: Some(ColorSet::of(color)), power: Some(1), toughness: Some(1), ..CardDef::BLANK }
}
static BLACK: CardDef = three_of("Symbol exile black", Mana::B, Color::Black);
static RED: CardDef = three_of("Symbol exile red", Mana::R, Color::Red);

/// A game with the source on the battlefield and the cards of `graveyard` in its controller's graveyard.
fn position(graveyard: &[&'static CardDef]) -> (RulesGame, ObjectId, Vec<ObjectId>) {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    let cards = TABLE.get_or_init(|| CardTable::new([&SOURCE, &BLACK, &RED]));
    let mut g = RulesGame::new(cards, &crate::Setup { decks: vec![vec![], vec![]], ..Default::default() });
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.update_turn(|t| { t.active = YOU; t.priority = YOU; t.set_step(Step::PrecombatMain); });
    let source = g.state.push_obj(Obj::new(cards.id_of(&SOURCE), YOU, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, source);
    let found = graveyard.iter().map(|&def| {
        let card = g.state.push_obj(Obj::new(cards.id_of(def), YOU, Zone::graveyard(YOU)));
        g.state.zone_push(Zone::graveyard(YOU), card);
        card
    }).collect();
    g.state.frame_push(Frame::new(FrameKind::Act { player: YOU }));
    (g, source, found)
}
fn context(g: &mut RulesGame) -> Cx<'_> {
    Cx { g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None }
}
/// Sleight of Mind on the source: every "`from`" of its text is now "`to`".
fn change(cx: &mut Cx, source: ObjectId, from: Color, to: Color) {
    cantrip_api::Game::add_effect(cx, source, source, EffectKind::ChangeText { from: Word::Color(from), to: Word::Color(to) }, Duration::Indefinite);
    cantrip_api::Game::end_sentence(cx);
}
fn payable(cx: &Cx, source: ObjectId) -> bool {
    can_pay_other_fed(cx, &Asker::new(source, YOU), &BLACK_SYMBOLS, Judged::Activation, None, false)
}

#[test]
fn the_cost_is_judged_with_the_color_its_sources_words_name() {
    let (mut g, source, _) = position(&[&BLACK]);
    let mut cx = context(&mut g);
    assert!(payable(&cx, source), "printed: three black symbols on a black card pay it");
    change(&mut cx, source, Color::Black, Color::Red);
    assert!(!payable(&cx, source), "\"black\" became \"red\": a black card is no longer one it may exile");

    let (mut g, source, _) = position(&[&RED]);
    let mut cx = context(&mut g);
    assert!(!payable(&cx, source), "printed: a red card is no black card");
    change(&mut cx, source, Color::Black, Color::Red);
    assert!(payable(&cx, source), "both words changed: a red card's three red symbols pay it");
}

#[test]
fn a_change_of_another_color_word_leaves_the_cost_as_printed() {
    let (mut g, source, _) = position(&[&BLACK]);
    let mut cx = context(&mut g);
    change(&mut cx, source, Color::Red, Color::Blue);
    assert!(payable(&cx, source));
}

#[test]
fn paying_it_offers_the_cards_and_counts_the_symbols_of_the_changed_color() {
    let (mut g, source, cards) = position(&[&BLACK, &RED]);
    let mut cx = context(&mut g);
    change(&mut cx, source, Color::Black, Color::Red);
    let one = BLACK_SYMBOLS.parts.iter().next().unwrap();
    let asker = Asker { instance: None, source, controller: YOU, by: None, spell: false };
    assert_eq!(choose_part(&mut cx, None, &Payment::new(asker, None, one.n, &[]), &one), Err(crate::Stop::Suspend));
    let RequestKind::ChooseCards { cards: offered, rule, .. } = &g.pending().unwrap().kind else { panic!("the cards are asked") };
    let goal = rule.goal.clone().unwrap();
    assert_eq!((offered.clone(), goal.worth, goal.least), (vec![cards[1]], vec![3], 3), "the red card, its red symbols counted");
}
