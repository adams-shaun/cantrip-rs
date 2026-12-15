//! Restricted mana that outlasts its step (CR 106.4, 106.6, 500.5): Klauth, Unrivaled Ancient's "add X mana in any
//! combination of colors. Spend this mana only to cast spells. Until end of turn, you don't lose this mana as steps and
//! phases end." Played through a real turn: the mana stays through the steps and phases it outlasts, still restricted, and
//! is lost as its lifetime ends; going back in the game-log tree brings it back.
use crate::Game;
use crate::Setup;
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);
const SPELLS: ManaRestriction = ManaRestriction::INSTANT_OR_SORCERY_SPELLS;

/// One {G} that only the step it is added in has, {B} until end of combat, and three mana of the player's choice until end
/// of turn - all of it only for instant and sorcery spells.
fn add_lasting(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_restricted_mana(item.controller, Mana::G, 1, SPELLS);
    g.add_mana_with(item.controller, Mana::B, 1, Some(SPELLS), ManaLasts::Combat);
    g.add_mana_in_any_combination_with(&Asker::new(item.object, item.controller), ColorSet(0b11111), 3, Some(SPELLS), ManaLasts::Turn)
}
fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}
static LAND: CardDef = CardDef { name: "Lasting-mana filler", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
static PROBE: CardDef = CardDef {
    name: "Lasting restricted mana probe",
    cost: mana("{0}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], add_lasting),
    ..CardDef::BLANK
};
static SORCERY: CardDef = CardDef { name: "Lasting-mana sorcery", cost: mana("{G}{G}"), spell: spell(&[], nothing), ..PROBE };
static ARTIFACT: CardDef = CardDef { name: "Lasting-mana artifact", cost: mana("{G}"), has_cost: true, types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

/// Klauth, Unrivaled Ancient's mana: two in any combination of colors, only to cast spells, until end of turn.
fn add_for_spells(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_mana_in_any_combination_with(&Asker::new(item.object, item.controller), ColorSet(0b11111), 2, Some(ManaRestriction::SPELLS), ManaLasts::Turn)
}
static SPELLS_PROBE: CardDef = CardDef { name: "Spells mana probe", spell: spell(&[], add_for_spells), ..PROBE };
static PUMP: CardDef = CardDef {
    name: "Spells-mana ability",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{G}"), nothing, "{G}: Nothing happens.")],
    ..CardDef::BLANK
};

fn game() -> (Game, ObjectId, ObjectId, ObjectId) {
    game_of(&PROBE)
}

fn game_of(probe: &'static CardDef) -> (Game, ObjectId, ObjectId, ObjectId) {
    let cards = Box::leak(Box::new(CardTable::new([&LAND, &PROBE, &SORCERY, &ARTIFACT, &SPELLS_PROBE, &PUMP])));
    let mut deck = vec![cards.id_of(probe), cards.id_of(&SORCERY), cards.id_of(&ARTIFACT)];
    deck.extend(vec![cards.id_of(&LAND); 20]);
    let mut g = Game::new(cards, &Setup { decks: vec![deck, vec![cards.id_of(&LAND); 23]], ..Default::default() });
    g.verify = true;
    let in_hand = |def: &'static CardDef| *g.state.zone(Zone::hand(YOU)).iter().find(|&&id| g.state.obj(id).card == g.cards.id_of(def)).expect("in the opening hand");
    let (probe, sorcery, artifact) = (in_hand(probe), in_hand(&SORCERY), in_hand(&ARTIFACT));
    (g, probe, sorcery, artifact)
}

/// Passes, declares no attackers or blockers and discards as asked until `stop` says the question is the one wanted.
fn until(g: &mut Game, stop: impl Fn(&Game, &Request) -> bool) -> Request {
    for _ in 0..10_000 {
        g.run();
        let r = g.pending().cloned().expect("a question");
        if stop(g, &r) {
            return r;
        }
        let answer = match &r.kind {
            RequestKind::Priority { .. } => Answer::Pass,
            RequestKind::DeclareAttackers { .. } => Answer::Attack(Vec::new()),
            RequestKind::DeclareBlockers { .. } => Answer::Block(Vec::new()),
            RequestKind::DiscardToHandSize { count, hand } => Answer::Cards(hand.iter().copied().take(*count as usize).collect()),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, answer).unwrap();
    }
    panic!("the question never came");
}

fn your_priority_in(step: Step) -> impl Fn(&Game, &Request) -> bool {
    move |g, r| r.player == YOU && g.state.turn.step() == step && g.state.stack.is_empty() && matches!(r.kind, RequestKind::Priority { .. })
}

fn castable(g: &Game, r: &Request, card: ObjectId) -> bool {
    let RequestKind::Priority { options } = &r.kind else { return false };
    options.iter().any(|o| crate::actions::looks(g, YOU, o) && o.kind == ActionKind::CastSpell && o.source == Some(card))
}

fn cast(g: &mut Game, r: &Request, card: ObjectId) {
    let RequestKind::Priority { options } = &r.kind else { panic!("priority") };
    let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).expect("offered");
    g.answer(r.id, r.player, Answer::Act(Action::of(option))).unwrap();
    g.run();
}

fn restricted(g: &Game) -> ManaPool {
    g.state.restricted_of(YOU).filter(|&(r, _)| r == SPELLS).map(|(_, pool)| pool).next().unwrap_or_default()
}

/// "Spend this mana only to cast spells" (CR 106.6, 601.2g-h): Klauth's mana casts an artifact spell and a sorcery on a
/// later phase, and never pays for an activated ability.
#[test]
fn mana_only_for_spells_casts_any_spell_and_activates_nothing() {
    let (mut g, probe, sorcery, artifact) = game_of(&SPELLS_PROBE);
    let pump = g.state.push_obj(Obj::new(g.cards.id_of(&PUMP), YOU, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, pump);
    g.state.see_statics();
    let activatable = |g: &Game, r: &Request| {
        let RequestKind::Priority { options } = &r.kind else { return false };
        options.iter().any(|o| crate::actions::looks(g, YOU, o) && o.kind == ActionKind::ActivateAbility && o.source == Some(pump))
    };
    let r = until(&mut g, your_priority_in(Step::PrecombatMain));
    cast(&mut g, &r, probe);
    let r = until(&mut g, |_, r| matches!(r.kind, RequestKind::ChooseColors { .. }));
    g.answer(r.id, r.player, Answer::Colors(vec![Color::Green, Color::Green])).unwrap();
    let r = until(&mut g, your_priority_in(Step::PrecombatMain));
    let spells = |g: &Game| g.state.restricted_of(YOU).filter(|&(r, _)| r == ManaRestriction::SPELLS).map(|(_, pool)| pool.get(Mana::G)).sum::<u32>();
    assert_eq!(spells(&g), 2);
    assert!(castable(&g, &r, artifact) && castable(&g, &r, sorcery), "any spell");
    assert!(!activatable(&g, &r), "no activated ability");

    let r = until(&mut g, your_priority_in(Step::PostcombatMain));
    assert_eq!(spells(&g), 2, "until end of turn");
    assert!(!activatable(&g, &r));
    cast(&mut g, &r, artifact);
    let r = until(&mut g, |g, r| g.state.stack.is_empty() && your_priority_in(Step::PostcombatMain)(g, r));
    assert_eq!(spells(&g), 1, "the artifact spell was paid with it");
    assert!(!activatable(&g, &r), "the {{G}} left still activates nothing");
}

#[test]
fn restricted_mana_lasts_through_the_steps_and_phases_it_outlasts_and_stays_restricted() {
    let (mut g, probe, sorcery, artifact) = game();
    let r = until(&mut g, your_priority_in(Step::PrecombatMain));
    cast(&mut g, &r, probe);
    // It resolves: the player chooses the three colors of the mana that lasts until end of turn.
    let r = until(&mut g, |_, r| matches!(r.kind, RequestKind::ChooseColors { .. }));
    g.answer(r.id, r.player, Answer::Colors(vec![Color::Green, Color::Green, Color::Red])).unwrap();
    let r = until(&mut g, your_priority_in(Step::PrecombatMain));
    assert_eq!(restricted(&g), ManaPool([0, 0, 1, 1, 3, 0]), "{{B}}{{R}}{{G}}{{G}}{{G}}, all of it for instants and sorceries");
    assert!(g.state.player(YOU).pool.is_empty());
    assert!(!castable(&g, &r, artifact), "the mana is spent only as its restriction allows");

    // The main phase ends and the combat phase goes by: the step's {G} is lost with the main phase, the {B} with combat.
    let r = until(&mut g, your_priority_in(Step::BeginCombat));
    assert_eq!(restricted(&g), ManaPool([0, 0, 1, 1, 2, 0]), "only the step's {{G}} is lost as the main phase ends");
    assert!(!castable(&g, &r, artifact));
    let r = until(&mut g, your_priority_in(Step::PostcombatMain));
    assert_eq!(restricted(&g), ManaPool([0, 0, 0, 1, 2, 0]), "the {{B}} lasted until end of combat");
    assert!(!castable(&g, &r, artifact), "on a later phase the mana is still restricted");
    assert!(castable(&g, &r, sorcery), "and still pays what it may");
    let postcombat = g.at;

    // Spent on a sorcery in the second main phase.
    cast(&mut g, &r, sorcery);
    let _ = until(&mut g, |g, r| g.state.stack.is_empty() && your_priority_in(Step::PostcombatMain)(g, r));
    assert_eq!(restricted(&g), ManaPool([0, 0, 0, 1, 0, 0]));

    // The end step still has it; it is lost as the turn ends.
    let _ = until(&mut g, your_priority_in(Step::End));
    assert_eq!(restricted(&g), ManaPool([0, 0, 0, 1, 0, 0]), "until end of turn: not lost as the second main phase ends");
    let _ = until(&mut g, |g, _| g.state.turn.number == 2);
    assert!(!g.state.has_restricted_mana(YOU), "lost as the turn ends");
    assert_eq!(g.state.mana_from_of(YOU).count(), 0);

    // Back in the second main phase, the mana is as it was, every lifetime with it.
    g.goto(postcombat);
    assert_eq!(restricted(&g), ManaPool([0, 0, 0, 1, 2, 0]));
    assert!(g.state.mana_from_of(YOU).all(|e| e.restriction == Some(SPELLS) && e.lasts == ManaLasts::Turn));
    assert_eq!(g.state.mana_lasting_past(YOU, Some(SPELLS), ManaLasts::Combat), ManaPool([0, 0, 0, 1, 2, 0]));
}
