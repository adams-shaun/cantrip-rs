//! Cost changes that function in the command zone (CR 113.6b, 601.2f): eminence, "as long as The Ur-Dragon is in the
//! command zone or on the battlefield, other Dragon spells you cast cost {1} less to cast"
//! (`CardDef::cost_changes_function_in`). Over test cards, the change written as The Ur-Dragon's is.

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_mechanics::{cost_reduction, lands};
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

const COMMAND_OR_BATTLEFIELD: ZoneKinds = ZoneKinds::of(&[ZoneKind::Command, ZoneKind::Battlefield]);

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// "Dragon spells you cast cost {1} less to cast", the subtype read through the words of its source's text (CR 612).
const DRAGONS_COST_LESS: CostChange = cost_reduction::subtype_spells_you_cast::<1, { lands::sub(Subtype::Dragon) }>;

/// Eminence: "As long as this is in the command zone or on the battlefield, other Dragon spells you cast cost {1} less to
/// cast."
static EMINENT: CardDef = CardDef {
    name: "Eminent Cost Dragon",
    cost: mana("{3}{R}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Dragon]),
    power: Some(4),
    toughness: Some(4),
    cost_changes: &[DRAGONS_COST_LESS],
    cost_changes_function_in: COMMAND_OR_BATTLEFIELD,
    ..CardDef::BLANK
};

/// The same change of the battlefield alone (CR 113.6): every cost change printed before eminence.
static BATTLEFIELD_ONLY: CardDef =
    CardDef { name: "Battlefield Cost Dragon", cost_changes_function_in: cantrip_api::ON_THE_BATTLEFIELD, ..EMINENT };

/// The same change of the command zone alone: "as long as this is in the command zone".
static COMMAND_ONLY: CardDef = CardDef { name: "Command Cost Dragon", cost_changes_function_in: ZoneKinds::of(&[ZoneKind::Command]), ..EMINENT };

/// A Dragon spell to cast: {2}{R}.
static DRAGON: CardDef = CardDef {
    name: "Plain Cost Dragon",
    cost: mana("{2}{R}"),
    has_cost: true,
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Dragon]),
    power: Some(3),
    toughness: Some(3),
    ..CardDef::BLANK
};

/// A Dragon whose cost has no generic mana: {R}{R} (CR 118.7a).
static RED_DRAGON: CardDef = CardDef { name: "Red Cost Dragon", cost: mana("{R}{R}"), ..DRAGON };

/// A Goblin, no Dragon: {2}{R}.
static GOBLIN: CardDef = CardDef { name: "Plain Cost Goblin", subtypes: SubtypeSet::of(&[Subtype::Goblin]), ..DRAGON };

static FILLER: CardDef = CardDef { name: "Command Cost Filler", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// An emblem with "Dragon spells you cast cost {1} less to cast", as Saheeli, Filigree Master's has "Artifact spells you cast
/// cost {1} less to cast": an emblem has no types (CR 114.3), and all its abilities function in the command zone (CR 113.6p),
/// whatever `cost_changes_function_in` says.
static EMBLEM: CardDef = CardDef { name: "Command Cost Emblem", cost_changes: &[DRAGONS_COST_LESS], ..CardDef::BLANK };

fn table() -> &'static CardTable {
    Box::leak(Box::new(CardTable::new([&EMINENT, &BATTLEFIELD_ONLY, &COMMAND_ONLY, &DRAGON, &RED_DRAGON, &GOBLIN, &FILLER, &EMBLEM])))
}

/// A Commander game in `YOU`'s first main phase with `YOU` holding priority, each player's commanders those given, in the
/// command zone; returns them, `YOU`'s first.
fn setup(yours: &[&'static CardDef], theirs: &[&'static CardDef]) -> (Game, Vec<ObjectId>) {
    let cards = table();
    let deck = vec![cards.id_of(&FILLER); 20];
    let commanders = vec![yours.iter().map(|&d| cards.id_of(d)).collect(), theirs.iter().map(|&d| cards.id_of(d)).collect()];
    let mut g = Game::new(cards, &Setup { decks: vec![deck.clone(), deck], commander: true, commanders, ..Default::default() });
    g.verify = true;
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.number = 1;
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g.state.frame_push(Frame::new(FrameKind::Priority));
    let mut commanders: Vec<ObjectId> = g.state.zone(Zone::COMMAND).to_vec();
    commanders.sort_by_key(|&id| g.state.obj(id).owner != YOU);
    (g, commanders)
}

fn put(game: &mut Game, def: &'static CardDef, player: PlayerId, zone: Zone) -> ObjectId {
    let id = game.state.push_obj(Obj::new(game.cards.id_of(def), player, zone));
    game.state.zone_push(zone, id);
    game.state.see_statics();
    id
}

/// What `YOU` casting `spell` costs, every cost change and the commander tax applied (CR 601.2f, 903.8).
fn total(game: &mut Game, spell: ObjectId) -> ManaCost {
    let printed = game.cards.get(game.state.obj(spell).card).cost;
    crate::cast::cost::apply_cost_changes_total(&cx(game), YOU, Costed::Spell(spell), printed, &[]).0
}

fn give(game: &mut Game, mana: &[(Mana, u32)]) {
    let source = put(game, &FILLER, YOU, Zone::BATTLEFIELD);
    for &(m, n) in mana {
        game.state.add_mana(YOU, m, n, source, None, ManaLasts::Step, false);
    }
}

fn options(g: &mut Game) -> Vec<ActionOption> {
    g.run();
    match &g.pending().expect("priority").kind {
        RequestKind::Priority { options } => options.iter().filter(|o| crate::actions::looks(g, YOU, o)).cloned().collect(),
        other => panic!("{other:?}"),
    }
}

fn offered(g: &mut Game, spell: ObjectId) -> bool {
    options(g).iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell))
}

fn answer(g: &mut Game, answer: Answer) {
    let request = g.pending().cloned().unwrap();
    g.answer(request.id, request.player, answer).unwrap();
    g.run();
}

/// Casts `spell` and pays its total from the mana pool, and asserts that it is on the stack - a new object (CR 400.7) - and
/// the pool spent.
fn cast(g: &mut Game, spell: ObjectId) {
    let card = g.state.obj(spell).card;
    let opts = options(g);
    let option = opts.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).expect("the cast is offered");
    answer(g, Answer::Act(Action::of(option)));
    loop {
        let Some(r) = g.pending().cloned() else { break };
        match &r.kind {
            RequestKind::ChooseCostPayment { choices, .. } => {
                let chosen = choices.iter().position(|c| c.kind == CostPaymentKind::Mana).unwrap_or(0);
                answer(g, Answer::CostPayment(chosen));
            }
            RequestKind::PayCosts { announcing: false, options, .. } => {
                let option = options
                    .iter()
                    .find(|o| o.kind == ActionKind::ConfirmCasting)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::AssignMana))
                    .expect("the pool pays the total");
                answer(g, Answer::Act(Action::of(option)));
            }
            _ => break,
        }
    }
    let on_stack = g.state.stack.last().map(|item| g.state.obj(item.object));
    assert!(on_stack.is_some_and(|o| o.card == card && o.zone == Zone::STACK), "the spell was cast");
    assert_eq!(pool(g), 0, "the pool paid the whole total");
}

fn pool(g: &Game) -> u32 {
    [Mana::W, Mana::U, Mana::B, Mana::R, Mana::G, Mana::C].iter().map(|&m| g.state.player(YOU).pool.get(m)).sum()
}

/// From the command zone, eminence makes another Dragon spell cost {1} less (CR 113.6b): offered for the reduced total, and
/// paid with it.
#[test]
fn a_dragon_spell_costs_less_with_the_eminent_commander_in_the_command_zone() {
    let (mut g, _) = setup(&[&EMINENT], &[]);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{1}{R}"));
    give(&mut g, &[(Mana::R, 1)]);
    assert!(!offered(&mut g, dragon), "one mana does not pay {{1}}{{R}}");
    let (mut g, _) = setup(&[&EMINENT], &[]);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    give(&mut g, &[(Mana::R, 1), (Mana::C, 1)]);
    cast(&mut g, dragon);
}

/// The client's menu row reads the same total (`cast_total`): the command zone's change is found by the same path.
#[test]
fn the_menu_row_shows_the_reduced_total() {
    let (mut g, _) = setup(&[&EMINENT], &[]);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    give(&mut g, &[(Mana::R, 2)]);
    let option = options(&mut g).into_iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(dragon)).expect("offered");
    assert_eq!(crate::advice::cast_total(&crate::advice::Advice::new(&g), YOU, &option), Some((mana("{2}{R}"), mana("{1}{R}"), 0)));
}

/// From the battlefield too, and once: the commander, cast, functions there alone, not from the command zone as well.
#[test]
fn on_the_battlefield_it_reduces_once() {
    let (mut g, commanders) = setup(&[&EMINENT], &[]);
    let commander = crate::ops::move_to(&mut cx(&mut g), commanders[0], Zone::BATTLEFIELD);
    assert_eq!(g.state.obj(commander).zone, Zone::BATTLEFIELD);
    assert!(g.state.zone(Zone::COMMAND).is_empty());
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{1}{R}"));
    // A card that is no commander, on the battlefield, as well.
    let (mut g, _) = setup(&[&GOBLIN], &[]);
    put(&mut g, &EMINENT, YOU, Zone::BATTLEFIELD);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{1}{R}"));
}

/// Two objects with the ability each reduce (CR 601.2f): the commander in the command zone and another on the battlefield.
#[test]
fn two_sources_each_reduce() {
    let (mut g, _) = setup(&[&EMINENT], &[]);
    put(&mut g, &EMINENT, YOU, Zone::BATTLEFIELD);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{R}"));
}

/// "Other Dragon spells": cast from the command zone, the commander is on the stack as its total cost is determined (CR
/// 601.2a, 601.2f), where its eminence doesn't function, so it pays its whole mana cost; the offer agrees.
#[test]
fn the_eminent_commander_does_not_reduce_its_own_cost() {
    let (mut g, commanders) = setup(&[&EMINENT], &[]);
    let commander = commanders[0];
    assert_eq!(total(&mut g, commander), mana("{3}{R}"));
    give(&mut g, &[(Mana::R, 1), (Mana::C, 2)]);
    assert!(!offered(&mut g, commander), "three mana does not pay {{3}}{{R}}");
    let (mut g, commanders) = setup(&[&EMINENT], &[]);
    let commander = commanders[0];
    give(&mut g, &[(Mana::R, 1), (Mana::C, 3)]);
    cast(&mut g, commander);
}

/// "Other" is other than this object, not other than this card: another object with the same ability, on the battlefield,
/// reduces the eminent commander cast from the command zone (CR 601.2f), offered and paid for {2}{R}.
#[test]
fn another_object_with_the_ability_reduces_the_eminent_commanders_cast() {
    let (mut g, commanders) = setup(&[&EMINENT], &[]);
    let commander = commanders[0];
    put(&mut g, &EMINENT, YOU, Zone::BATTLEFIELD);
    assert_eq!(total(&mut g, commander), mana("{2}{R}"));
    give(&mut g, &[(Mana::R, 1), (Mana::C, 2)]);
    cast(&mut g, commander);
}

/// An emblem's cost changes function in the command zone (CR 113.6p), though its card says nothing of where they do; its
/// "you" is the player who has it, not an opponent.
#[test]
fn an_emblems_cost_changes_function_in_the_command_zone() {
    let (mut g, _) = setup(&[&GOBLIN], &[]);
    let emblem = put(&mut g, &EMBLEM, YOU, Zone::COMMAND);
    assert!(g.cards.is_emblem(g.state.obj(emblem)));
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{1}{R}"));
    let (mut g, _) = setup(&[&GOBLIN], &[]);
    put(&mut g, &EMBLEM, THEM, Zone::COMMAND);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{2}{R}"), "an opponent's emblem");
}

/// The card table refuses a zone the engine never looks in for cost changes, and the declaration on a card with none.
#[test]
#[should_panic(expected = "cost changes function on the battlefield or in the command zone")]
fn the_table_refuses_cost_changes_in_another_zone() {
    static GRAVEYARD: CardDef = CardDef { name: "Graveyard Cost Dragon", cost_changes_function_in: ZoneKinds::of(&[ZoneKind::Graveyard]), ..EMINENT };
    CardTable::new([&GRAVEYARD]);
}

#[test]
#[should_panic(expected = "it says where cost changes function, and has none")]
fn the_table_refuses_the_zones_of_no_cost_changes() {
    static NONE: CardDef = CardDef { name: "Zones Without Cost Changes", cost_changes: &[], ..EMINENT };
    CardTable::new([&NONE]);
}

/// A spell of another player is not one "you" cast: a card in the command zone has no controller, and its owner is "you"
/// (CR 108.4a, 109.5).
#[test]
fn an_opponents_eminent_commander_does_not_reduce_your_dragons() {
    let (mut g, commanders) = setup(&[&GOBLIN], &[&EMINENT]);
    assert_eq!(g.state.obj(commanders[1]).owner, THEM);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{2}{R}"));
    let theirs = put(&mut g, &DRAGON, THEM, Zone::hand(THEM));
    let (cost, _) = crate::cast::cost::apply_cost_changes_total(&cx(&mut g), THEM, Costed::Spell(theirs), mana("{2}{R}"), &[]);
    assert_eq!(cost, mana("{1}{R}"), "its owner's are");
}

/// Nor does it function in a zone it doesn't name (CR 113.6b): a graveyard, exile, a hand, a library.
#[test]
fn it_does_not_function_from_other_zones() {
    for zone in [Zone::graveyard(YOU), Zone::exile(YOU), Zone::hand(YOU), Zone::library(YOU)] {
        let (mut g, _) = setup(&[&GOBLIN], &[]);
        put(&mut g, &EMINENT, YOU, zone);
        let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
        assert_eq!(total(&mut g, dragon), mana("{2}{R}"), "{zone:?}");
    }
}

/// "As long as [this] is in the command zone" asks where the card is, not whether it is a commander (CR 113.6b, 903.3): a
/// card there that is none functions there as well.
#[test]
fn a_card_in_the_command_zone_that_is_no_commander_functions_there() {
    let (mut g, _) = setup(&[&GOBLIN], &[]);
    let card = put(&mut g, &EMINENT, YOU, Zone::COMMAND);
    assert!(!g.state.obj(card).commander);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{1}{R}"));
}

/// A reduction of generic mana takes only generic mana (CR 118.7a): {R}{R} stays {R}{R}.
#[test]
fn it_reduces_generic_mana_only() {
    let (mut g, _) = setup(&[&EMINENT], &[]);
    let dragon = put(&mut g, &RED_DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{R}{R}"));
    let goblin = put(&mut g, &GOBLIN, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, goblin), mana("{2}{R}"), "a Goblin is no Dragon");
}

/// A cost change of the battlefield alone (every one printed before eminence) does nothing from the command zone (CR
/// 113.6); one of the command zone alone does nothing on the battlefield.
#[test]
fn a_cost_change_functions_only_where_it_says() {
    let (mut g, _) = setup(&[&BATTLEFIELD_ONLY], &[]);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{2}{R}"));
    let (mut g, _) = setup(&[&COMMAND_ONLY], &[]);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{1}{R}"));
    let (mut g, _) = setup(&[&GOBLIN], &[]);
    put(&mut g, &COMMAND_ONLY, YOU, Zone::BATTLEFIELD);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{2}{R}"));
}

/// The reduction comes off the total cost, the commander tax included (CR 601.2f, 903.8): another Dragon commander cast
/// from the command zone a second time costs {R}{R} plus {2}, less {1}.
#[test]
fn the_reduction_applies_to_the_total_with_the_commander_tax() {
    let (mut g, commanders) = setup(&[&EMINENT, &RED_DRAGON], &[]);
    let red = commanders.iter().copied().find(|&id| g.state.obj(id).card == g.cards.id_of(&RED_DRAGON)).expect("the second commander");
    g.log.push(Record {
        serial: 0,
        turn: 1,
        step: Step::PrecombatMain,
        active: YOU,
        cause: Cause::Turn,
        event: Event::Cast(Cast { spell: red, player: YOU, types: TypeSet::of(&[CardType::Creature]), from: ZoneKind::Command, way: 0, by: Grant::NONE, fact: 0 }),
    });
    assert_eq!(total(&mut g, red), mana("{1}{R}{R}"));
    // The menu row of its cast from the command zone says the same total (`cast_total`, CR 903.8).
    give(&mut g, &[(Mana::R, 3)]);
    let option = options(&mut g).into_iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(red)).expect("offered");
    assert_eq!(crate::advice::cast_total(&crate::advice::Advice::new(&g), YOU, &option), Some((mana("{R}{R}"), mana("{1}{R}{R}"), 0)));
}

/// A commander cast from the command zone before: its menu row says the total with the commander tax (CR 903.8), the total
/// its cast pays; its first cast, nothing to say, as no cost change is in play. (The scenarios
/// `commander-recast-row-shows-the-tax-*` pay it.)
#[test]
fn the_menu_row_of_a_recast_commander_shows_the_tax() {
    let (mut g, commanders) = setup(&[&RED_DRAGON], &[]);
    let red = commanders[0];
    give(&mut g, &[(Mana::R, 4)]);
    let option = options(&mut g).into_iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(red)).expect("offered");
    assert_eq!(crate::advice::cast_total(&crate::advice::Advice::new(&g), YOU, &option), None, "no tax yet, and nothing else changes it");
    g.log.push(Record {
        serial: 0,
        turn: 1,
        step: Step::PrecombatMain,
        active: YOU,
        cause: Cause::Turn,
        event: Event::Cast(Cast { spell: red, player: YOU, types: TypeSet::of(&[CardType::Creature]), from: ZoneKind::Command, way: 0, by: Grant::NONE, fact: 0 }),
    });
    let option = options(&mut g).into_iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(red)).expect("offered");
    assert_eq!(crate::advice::cast_total(&crate::advice::Advice::new(&g), YOU, &option), Some((mana("{R}{R}"), mana("{2}{R}{R}"), 0)));
    assert_eq!(total(&mut g, red), mana("{2}{R}{R}"), "the total the cast pays");
}

/// "Dragon" is a word of its text (CR 612): changed to "Goblin" on the card in the command zone, it reduces Goblin spells.
#[test]
fn the_subtype_is_read_through_its_texts_words() {
    let (mut g, commanders) = setup(&[&EMINENT], &[]);
    let commander = commanders[0];
    let mut c = cx(&mut g);
    cantrip_api::Game::add_effect(&mut c, commander, commander, EffectKind::ChangeText { from: Word::Subtype(Subtype::Dragon), to: Word::Subtype(Subtype::Goblin) }, Duration::Indefinite);
    cantrip_api::Game::end_sentence(&mut c);
    let dragon = put(&mut g, &DRAGON, YOU, Zone::hand(YOU));
    let goblin = put(&mut g, &GOBLIN, YOU, Zone::hand(YOU));
    assert_eq!(total(&mut g, dragon), mana("{2}{R}"));
    assert_eq!(total(&mut g, goblin), mana("{1}{R}"));
}
