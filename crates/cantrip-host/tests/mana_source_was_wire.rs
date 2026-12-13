//! Mana one source made as a Cave, as a Treasure and as neither (CR 106.3), where the spell being paid for asks about Caves,
//! crosses the host protocol as two kinds of mana: the view shows each apart and says what its source was, the payment offers
//! each as its own `AssignMana` option saying the same, an answer taking one by its `OptionId` spends that mana (CR 601.2h)
//! and round-trips to the same option, and an answer naming no option is refused. Restricted mana (CR 106.6) is shown and
//! offered apart the same way; what no rule asks about (the Treasure) is not told.
use cantrip_engine::pay::{PayPlan, SourceWas, auto_pay};
use cantrip_engine::*;
use cantrip_host::{handles::HandleSpace, prompt::prompt, protocol::*, view::player_view};
use std::collections::HashSet;
const YOU: PlayerId = PlayerId(0);
static LAND: CardDef = CardDef { name: "Source wire land", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> { Ok(()) }
static SPELL: CardDef = CardDef {
    name: "Source wire spell", cost: mana("{R}"), has_cost: true, types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], nothing), mana_told_apart: ManaAsked::from(SourceKind::Cave),..CardDef::BLANK
};

/// The game as the spell's payment asks which of `lots` to spend, each one {R} of one source that was these kinds then.
fn paying(lots: &[SourceKinds], restriction: Option<ManaRestriction>) -> Game {
    let cards = Box::leak(Box::new(CardTable::new([&LAND, &SPELL])));
    let mut g = Game::new(cards, &Setup { decks: vec![vec![cards.id_of(&LAND); 20]; 2], ..Default::default() });
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.update_turn(|t| { t.active = YOU; t.priority = YOU; t.set_step(Step::PrecombatMain); });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    let source = g.state.zone(Zone::library(YOU))[0];
    let spell = g.state.push_obj(Obj::new(cards.id_of(&SPELL), YOU, Zone::hand(YOU)));
    g.state.zone_push(Zone::hand(YOU), spell);
    for &kinds in lots {
        g.state.add_mana_riding(YOU, Mana::R, 1, source, restriction, ManaLasts::Step, kinds, 0);
    }
    g.run();
    let request = g.pending().unwrap().clone();
    let RequestKind::Priority { options } = &request.kind else { panic!("priority") };
    let action = Action::of(options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).unwrap());
    g.answer(request.id, YOU, Answer::Act(action)).unwrap();
    g.run();
    g
}

fn crosses_the_wire(restriction: Option<ManaRestriction>) {
    let (cave, treasure) = (SourceKinds::of(SourceKind::Cave), SourceKinds::of(SourceKind::Treasure));
    let g = paying(&[cave, treasure, SourceKinds::NONE], restriction);
    let mut handles = HandleSpace::new();
    let empty = HashSet::new();
    let view = player_view(&g, YOU, &mut handles, &["one".into(), "two".into()], &[false; 2], &empty, &empty, &empty);
    let me = &view.players[0];
    let mut shown: Vec<(&str, bool, i32)> = me.restricted_mana.iter().map(|m| (m.source_was.as_str(), m.source.0 != 0, m.amount)).collect();
    shown.sort();
    let rest = if restriction.is_some() { vec![("", false, 2)] } else { vec![] };
    assert_eq!(me.mana[Mana::R as usize], if restriction.is_some() { 0 } else { 2 }, "only the Cave's is taken out of the ordinary mana");
    assert_eq!(shown, [rest, vec![("Cave", false, 1)]].concat(), "the Cave's mana is shown apart, and says so, not which Cave's, which nothing asks; a Treasure's is not asked about");
    let request = g.pending().unwrap().clone();
    let PromptPayload::PayCostsPromptMessage(pay) = prompt(&g, &request, &mut handles).unwrap().0 else { panic!("pay") };
    let choices: Vec<_> = pay.options.iter().filter(|o| o.kind == ActionKindView::AssignMana).collect();
    let mut was: Vec<&str> = choices.iter().map(|o| o.source_was.as_str()).collect();
    was.sort();
    assert_eq!(was, ["", "Cave"], "each is an option of its own, saying what its source was");
    for option in &choices {
        let wire = TakeActionAnswer::take(option);
        let engine = cantrip_host::answer::translate(&AnswerPayload::TakeActionAnswer(wire.clone()), &request, &handles, &g)
            .unwrap_or_else(|_| panic!("wire translates"));
        assert!(cantrip_engine::check_answer(&g, &request, &engine).is_ok());
        let AnswerPayload::TakeActionAnswer(back) = cantrip_host::answer::payload_of(&engine, &request, &mut handles, &g) else { panic!("an action") };
        assert_eq!(back.option_id, option.option_id, "it round-trips to its own option");
        let mut after = g.fork_for_search();
        after.answer(request.id, YOU, engine).unwrap();
        after.run();
        let left = after.state.mana_from_of(YOU).filter(|m| m.kinds == cave).count();
        assert_eq!(left, usize::from(option.source_was.is_empty()), "the mana the option names is what is spent");
    }
}

#[test]
fn what_a_source_was_as_it_made_mana_crosses_the_wire() {
    crosses_the_wire(None);
}

#[test]
fn what_the_source_of_restricted_mana_was_crosses_the_wire() {
    crosses_the_wire(Some(ManaRestriction::INSTANT_OR_SORCERY_SPELLS));
}

/// An answer that names the mana alone, and not its option, is refused where it could be either of two lots of one source:
/// nothing in it says which.
#[test]
fn an_answer_that_could_be_either_lot_of_one_source_is_refused() {
    static ASKER: CardDef = CardDef { name: "Source wire permanent", types: TypeSet::of(&[CardType::Enchantment]), mana_told_apart: ManaAsked { own: false, kinds: SourceKinds::ALL }, ..CardDef::BLANK };
    let cards = Box::leak(Box::new(CardTable::new([&LAND, &SPELL, &ASKER])));
    let mut g = Game::new(cards, &Setup { decks: vec![vec![cards.id_of(&LAND); 20]; 2], ..Default::default() });
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.update_turn(|t| { t.active = YOU; t.priority = YOU; t.set_step(Step::PrecombatMain); });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    let source = g.state.zone(Zone::library(YOU))[0];
    let asker = g.state.push_obj(Obj::new(cards.id_of(&ASKER), YOU, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, asker);
    let spell = g.state.push_obj(Obj::new(cards.id_of(&SPELL), YOU, Zone::hand(YOU)));
    g.state.zone_push(Zone::hand(YOU), spell);
    for kind in [SourceKind::Cave, SourceKind::Treasure] {
        g.state.add_mana_riding(YOU, Mana::R, 1, source, None, ManaLasts::Step, SourceKinds::of(kind), 0);
    }
    g.run();
    let request = g.pending().unwrap().clone();
    let RequestKind::Priority { options } = &request.kind else { panic!("priority") };
    let action = Action::of(options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).unwrap());
    g.answer(request.id, YOU, Answer::Act(action)).unwrap();
    g.run();
    let mut handles = HandleSpace::new();
    let request = g.pending().unwrap().clone();
    let PromptPayload::PayCostsPromptMessage(pay) = prompt(&g, &request, &mut handles).unwrap().0 else { panic!("pay") };
    let choices: Vec<_> = pay.options.iter().filter(|o| o.kind == ActionKindView::AssignMana).collect();
    assert_eq!(choices.iter().map(|o| o.source_was.as_str()).collect::<Vec<_>>(), ["Cave", "Treasure"]);
    for option in choices {
        let mut unnamed = TakeActionAnswer::take(option);
        unnamed.option_id = 0;
        assert!(cantrip_host::answer::translate(&AnswerPayload::TakeActionAnswer(unnamed), &request, &handles, &g).is_err());
    }
    // A scenario's `Spend:` names each by what its source was: `R Cave`, never a bare `R`, the mana nothing tells apart.
    let spends = |is: SourceKinds| {
        let mut plan = PayPlan::new(None, [(Mana::R, None, None, SourceWas { is, not: SourceKinds::NONE }, None, None, None)].into());
        auto_pay(&g, &request, &mut plan)
    };
    for kind in [SourceKind::Cave, SourceKind::Treasure] {
        let Ok(Some(Answer::Act(action))) = spends(SourceKinds::of(kind)) else { panic!("{kind:?} is offered") };
        assert_eq!(action.kinds, SourceKinds::of(kind));
    }
    assert!(spends(SourceKinds::NONE).is_err());
}
