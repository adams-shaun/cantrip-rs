//! The X a spell is announced with (CR 601.2b) judged by everything that may pay for that spell, as the offer of the cast and
//! its payment are, over test cards: the mana the permission it is cast by lets be spent (CR 609.4b, `XCost::any`), in the most
//! X said to be payable (`most_affordable_x`) and in an X its text defines (CR 107.3c, `x_rules::choose`), which is taken back
//! where it could not be paid.

use crate::actions::{most_affordable_x, Advice};
use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static FILLER: CardDef = CardDef { name: "X Paid Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

static BLAST: CardDef = CardDef { name: "X Paid Test Blast", cost: mana("{X}{R}"), types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], nothing), ..CardDef::BLANK };

/// {C}, which mana of any color does not pay and mana of any type does.
static VOID_BLAST: CardDef = CardDef { name: "X Paid Test Void Blast", cost: mana("{X}{C}"), ..BLAST };

static KICKED_BLAST: CardDef = CardDef { name: "X Paid Test Kicked Blast", cost: mana("{R}"), kicker: kicker(mana("{X}{R}")), ..BLAST };

fn opponents(_: &dyn Query, asker: &Asker, player: PlayerId) -> bool {
    player != asker.controller
}

fn graveyard(q: &dyn Query, _: &Asker, player: PlayerId) -> u32 {
    q.state().zone(Zone::graveyard(player)).len() as u32
}

/// Spoils of War's: "X is the number of ... cards in an opponent's graveyard as you cast this spell".
static SPOILS: CardDef = CardDef { name: "X Paid Test Spoils", x_rule: Some(XRule::OfPlayer { players: opponents, value: graveyard }), ..BLAST };

/// Your precombat main phase with priority, nothing anywhere but the libraries.
fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &BLAST, &VOID_BLAST, &KICKED_BLAST, &SPOILS])));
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
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

fn put(g: &mut Game, def: &'static CardDef, owner: PlayerId, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), owner, zone));
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn add(g: &mut Game, player: PlayerId, mana: Mana, n: u32, restriction: Option<ManaRestriction>) {
    g.state.add_mana(player, mana, n, ObjectId::NONE, restriction, ManaLasts::Step, false);
}

/// `def` in exile with a permission on these terms for you to cast it.
fn exiled(g: &mut Game, def: &'static CardDef, grant: PlayGrant) -> ObjectId {
    let card = put(g, def, YOU, Zone::exile(YOU));
    g.state.permission_push(PlayPermission { what: Playable::Card(card), player: YOU, grant, by: Grant { object: card, ability: AbilityRef::default() }, turn: 0 });
    card
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

/// Begins casting `card` by the way `index`, and gives back what is asked first.
fn begin(g: &mut Game, card: ObjectId, index: u8) -> Request {
    let r = next(g);
    let RequestKind::Priority { options } = &r.kind else { panic!("expected priority, got {:?}", r.kind) };
    let option = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == index).expect("it is offered").clone();
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    next(g)
}

/// The most X the announcement `card` is begun to be cast with says could be paid, as the host sends it.
fn most_x(g: &mut Game, card: ObjectId, index: u8) -> Option<u32> {
    let r = begin(g, card, index);
    let RequestKind::PayCosts { source, announcing: true, x_cost, least, most, .. } = &r.kind else { panic!("expected the announcement of X, got {:?}", r.kind) };
    most_affordable_x(&Advice::new(g), YOU, *source, x_cost.as_deref().expect("an X paid in mana"), *least, *most)
}

/// Casts `card`, whose X its text defines, paying from the pool: the X of the spell cast, or `None` where the cast is taken back.
fn cast_with_defined_x(g: &mut Game, card: ObjectId) -> Option<u32> {
    let mut r = begin(g, card, 0);
    while let RequestKind::PayCosts { options, .. } = &r.kind {
        let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("the pool pays").clone();
        g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
        r = next(g);
    }
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "cast or taken back, got {:?}", r.kind);
    g.state.stack.last().map(|item| item.x)
}

const ANY_COLOR: PlayGrant = PlayGrant { any_color: true, ..PlayGrant::CAST };
const ANY_TYPE: PlayGrant = PlayGrant { any_type: true, ..PlayGrant::CAST };

/// CR 609.4b: the most X of a spell cast by a permission of any color or any type counts the mana that permission lets be
/// spent on its symbols, and {C} is no color.
#[test]
fn the_most_x_counts_mana_the_permission_lets_be_spent() {
    let most = |def: &'static CardDef, grant: PlayGrant, pool: &[(Mana, u32)]| {
        let mut g = game();
        let card = exiled(&mut g, def, grant);
        for &(m, n) in pool {
            add(&mut g, YOU, m, n, None);
        }
        most_x(&mut g, card, 0)
    };
    assert_eq!(most(&BLAST, ANY_COLOR, &[(Mana::W, 4)]), Some(3), "white pays the {{R}} as though it were red");
    assert_eq!(most(&BLAST, ANY_TYPE, &[(Mana::W, 4)]), Some(3));
    assert_eq!(most(&VOID_BLAST, ANY_TYPE, &[(Mana::W, 4)]), Some(3), "mana of any type pays {{C}}");
    assert_eq!(most(&VOID_BLAST, ANY_COLOR, &[(Mana::W, 3), (Mana::C, 1)]), Some(3), "one colorless for the {{C}}");
}

/// CR 609.4b, 702.33a: so does the most X of its kicker with {X}.
#[test]
fn the_most_x_of_a_kicker_counts_mana_the_permission_lets_be_spent() {
    let mut g = game();
    let card = exiled(&mut g, &KICKED_BLAST, ANY_COLOR);
    add(&mut g, YOU, Mana::W, 4, None);
    assert_eq!(most_x(&mut g, card, 0), Some(2), "{{R}} and the kicker's {{R}} leave two");
}

/// CR 609.4b, 107.3c: an X the text defines is paid with what the permission lets be spent, so the cast offered is made.
#[test]
fn a_defined_x_is_paid_with_mana_the_permission_lets_be_spent() {
    for grant in [ANY_COLOR, ANY_TYPE] {
        let mut g = game();
        let card = exiled(&mut g, &SPOILS, grant);
        for _ in 0..2 {
            put(&mut g, &FILLER, THEM, Zone::graveyard(THEM));
        }
        add(&mut g, YOU, Mana::W, 3, None);
        assert_eq!(cast_with_defined_x(&mut g, card), Some(2));
    }
}
