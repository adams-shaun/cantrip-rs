//! Resolving exile payments of as many objects as the payer chooses, from the battlefield and from a graveyard (CR 118.11,
//! 118.12): parts of rules of their own (`cantrip_api::pay`), counted by `may_pay_counted` from the payment's receipts.
use super::*;
use crate::Game as RulesGame;
use cantrip_api::pay;
use cantrip_state::{Frame, FrameKind};
use std::sync::OnceLock;
const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);
const ASK: Question = Question::new("Exile", "exile objects?", "", "Exile", "Decline");
static BODY: CardDef = CardDef { name: "Exile test body", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1), ..CardDef::BLANK };
static HYBRID_A: CardDef = CardDef { name: "Artifact creature for exile", types: TypeSet::of(&[CardType::Artifact,CardType::Creature]), ..CardDef::BLANK };
static HYBRID_B: CardDef = CardDef { name: "Enchantment land for exile", types: TypeSet::of(&[CardType::Enchantment,CardType::Land]), ..CardDef::BLANK };
fn exile_proposal(_: &dyn Query, _: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ZoneChange(z) if z.from.is(ZoneKind::Battlefield) && z.to.is(ZoneKind::Exile))
}
fn return_instead(q: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ZoneChange(z) = p { z.to = Zone::hand(q.obj(z.object).owner); }
}
static REPLACE: CardDef = CardDef { name: "Exile payment redirect", types: TypeSet::of(&[CardType::Enchantment]), replacements: &[replacement(ReplacementKind::ZoneChange, exile_proposal, return_instead, "return it to its owner's hand instead")], ..CardDef::BLANK };
fn four_types(q: &dyn Query, ids: &[ObjectId]) -> bool {
    [CardType::Artifact, CardType::Creature, CardType::Enchantment, CardType::Land]
        .iter().all(|&kind| ids.iter().any(|&id| q.chars(id).is(kind)))
}
fn up_to_all(from: Vec<ObjectId>) -> pay::Take {
    let rule = select::Selection::new(select::Count::UpTo(from.len() as u32));
    pay::Take { from, rule, slots: Vec::new() }
}
fn exile(g: &mut dyn cantrip_api::Game, chosen: &[ObjectId]) -> Result<Option<Vec<ObjectId>>, Suspend> {
    g.exile_all(chosen);
    Ok(Some(chosen.to_vec()))
}
/// "Exile any number of permanents" (Tetravus's shape): any of the battlefield's, its source's included, none at all too.
static BATTLE: pay::PayRule = pay::PayRule {
    does: pay::Does::new(pay::Act::Remove, pay::Zones::BATTLEFIELD, pay::Zones::EXILE),
    takes: |q, p| up_to_all(p.others(q.state().battlefield().to_vec())),
    pay: |g, _, chosen| exile(g, chosen),
    words: |_, _| "Exile any number of permanents".into(),
    ..pay::PayRule::NOTHING
};
/// "Exile cards from your graveyard with an artifact, a creature, an enchantment and a land among them" (Winter, Cynical
/// Opportunist's shape): payable only where the graveyard has them, and a choice short of them pays nothing.
static GRAVE: pay::PayRule = pay::PayRule {
    does: pay::Does::new(pay::Act::Remove, pay::Zones::GRAVEYARD, pay::Zones::EXILE),
    takes: |q, p| up_to_all(p.graveyard(q)),
    able: |q, p| four_types(q, &p.graveyard(q)),
    pay: |g, _, chosen| if four_types(g, chosen) { exile(g, chosen) } else { Ok(None) },
    words: |_, _| "Exile cards with four card types".into(),
    ..pay::PayRule::NOTHING
};
fn cx(g: &mut RulesGame) -> Cx<'_> { Cx { g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None } }
fn position(answers: Vec<Answer>) -> (RulesGame, ObjectId, ObjectId, ObjectId) {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    let cards = TABLE.get_or_init(|| CardTable::new([&BODY,&REPLACE,&HYBRID_A,&HYBRID_B]));
    let mut g = RulesGame::new(cards, &crate::Setup { decks: vec![vec![],vec![]], ..Default::default() });
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.update_turn(|t| { t.active=YOU; t.priority=YOU; t.set_step(Step::PrecombatMain); });
    let put = |g: &mut RulesGame, player, zone| { let id = g.state.push_obj(Obj::new(cards.id_of(&BODY), player, zone)); g.state.zone_push(zone,id); id };
    let source = put(&mut g,YOU,Zone::BATTLEFIELD);
    let theirs = put(&mut g,THEM,Zone::BATTLEFIELD);
    let grave = put(&mut g,YOU,Zone::graveyard(YOU));
    let mut frame = Frame::new(FrameKind::Act { player: YOU });
    frame.answers = answers.into_iter().map(|a| (Some(YOU),a)).collect();
    g.state.frame_push(frame);
    (g,source,theirs,grave)
}
fn action(kind: ActionKind) -> Answer { Answer::Act(Action::of(&ActionOption::simple(kind))) }
#[test]
fn decline_and_zero_payment_are_distinct() {
    for (kind, expected) in [(ActionKind::DeclineCost,None),(ActionKind::PayCost,Some(0))] {
        let (mut g,source,_,_) = position(vec![action(kind),Answer::Cards(vec![])]);
        let cost = part(&BATTLE, 0);
        assert_eq!({ let mut c = cx(&mut g); let asker = crate::pay::resolution::test_asker(&c, YOU, source); may_pay_counted(&mut c, asker,source,&cost,&ASK) },Ok(expected));
    }
}
#[test]
fn opposing_permanent_is_a_valid_payment_and_receipted() {
    let (mut g,source,theirs,_) = position(vec![]);
    g.state.agenda[0].answers = vec![(Some(YOU),action(ActionKind::PayCost)),(Some(YOU),Answer::Cards(vec![theirs]))];
    let cost = part(&BATTLE, 0);
    assert_eq!({ let mut c = cx(&mut g); let asker = crate::pay::resolution::test_asker(&c, YOU, source); may_pay_counted(&mut c, asker,source,&cost,&ASK) },Ok(Some(1)));
    assert!(g.state.obj(theirs).became.is_some_and(|id| g.state.obj(id).zone.is(ZoneKind::Exile)));
    assert!(g.log.iter().any(|r| matches!(r.event,Event::ResolutionCostObjectPaid { object, .. } if object == theirs)));
}
#[test]
fn second_candidate_shape_requires_its_complete_set() {
    let (mut g,source,_,_) = position(vec![]);
    let cost = part(&GRAVE, 0);
    assert_eq!({ let mut c = cx(&mut g); let asker = crate::pay::resolution::test_asker(&c, YOU, source); may_pay_counted(&mut c, asker,source,&cost,&ASK) },Ok(None));
}

#[test]
fn redirected_payment_counts_the_paid_object_not_its_destination() {
    let (mut g,source,theirs,_) = position(vec![]);
    let redirect = g.state.push_obj(Obj::new(g.cards.id_of(&REPLACE),YOU,Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD,redirect);
    g.state.agenda[0].answers = vec![(Some(YOU),action(ActionKind::PayCost)),(Some(YOU),Answer::Cards(vec![theirs]))];
    let cost = part(&BATTLE, 0);
    assert_eq!({ let mut c = cx(&mut g); let asker = crate::pay::resolution::test_asker(&c, YOU, source); may_pay_counted(&mut c, asker,source,&cost,&ASK) },Ok(Some(1)));
    assert!(g.state.obj(theirs).became.is_some_and(|id| g.state.obj(id).zone == Zone::hand(THEM)));
    assert!(g.log.iter().any(|r| matches!(r.event,Event::ResolutionCostObjectPaid { object, .. } if object == theirs)));
}

#[test]
fn winter_shaped_graveyard_payment_accepts_four_types_among_two_cards() {
    let (mut g,source,_,_) = position(vec![]);
    let a = g.state.push_obj(Obj::new(g.cards.id_of(&HYBRID_A), YOU, Zone::graveyard(YOU)));
    let b = g.state.push_obj(Obj::new(g.cards.id_of(&HYBRID_B), YOU, Zone::graveyard(YOU)));
    g.state.zone_push(Zone::graveyard(YOU), a); g.state.zone_push(Zone::graveyard(YOU), b);
    g.state.agenda[0].answers = vec![(Some(YOU),action(ActionKind::PayCost)),(Some(YOU),Answer::Cards(vec![a,b]))];
    let cost = part(&GRAVE, 0);
    assert_eq!({ let mut c = cx(&mut g); let asker = crate::pay::resolution::test_asker(&c, YOU, source); may_pay_counted(&mut c, asker,source,&cost,&ASK) },Ok(Some(2)));
    assert!(g.state.obj(a).became.is_some_and(|id| g.state.obj(id).zone.is(ZoneKind::Exile)));
    assert!(g.state.obj(b).became.is_some_and(|id| g.state.obj(id).zone.is(ZoneKind::Exile)));
}

#[test]
fn winter_shaped_graveyard_payment_refuses_a_chosen_set_short_of_four_types() {
    let (mut g,source,_,_) = position(vec![]);
    let a = g.state.push_obj(Obj::new(g.cards.id_of(&HYBRID_A), YOU, Zone::graveyard(YOU)));
    let b = g.state.push_obj(Obj::new(g.cards.id_of(&HYBRID_B), YOU, Zone::graveyard(YOU)));
    g.state.zone_push(Zone::graveyard(YOU), a); g.state.zone_push(Zone::graveyard(YOU), b);
    g.state.agenda[0].answers = vec![(Some(YOU),action(ActionKind::PayCost)),(Some(YOU),Answer::Cards(vec![a])),(Some(YOU),action(ActionKind::DeclineCost))];
    let cost = part(&GRAVE, 0);
    assert_eq!({ let mut c = cx(&mut g); let asker = crate::pay::resolution::test_asker(&c, YOU, source); may_pay_counted(&mut c, asker,source,&cost,&ASK) },Ok(None));
    assert_eq!(g.state.obj(a).zone, Zone::graveyard(YOU), "two card types among the chosen cards do not pay");
}
