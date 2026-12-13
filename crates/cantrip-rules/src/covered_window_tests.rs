//! The chance to activate mana abilities before a cost is paid (CR 601.2g) is the player's whether or not the mana they have
//! already covers what is owed. A seat with auto-mana - every seat that never says otherwise - has a covered cost paid from
//! the pool at once, nothing asked; a seat without it (`Player::manual_mana`) is asked until it closes the window (owner
//! rulings 2026-12-06, #3838), whatever its life total, while a mana ability can be activated in it - one from the hand
//! included - and closes by itself where none can.
use crate::{Game, Setup};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);

static PLAIN: CardDef = CardDef {
    name: "Covered Window Plain Mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::C), "{T}: Add {C}.")], ..CardDef::BLANK
};
static SPELL: CardDef = CardDef {
    name: "Covered Window Spell", cost: mana("{2}"), has_cost: true, types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK
};
static FILLER: CardDef = CardDef { name: "Covered Window Filler", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
/// A mana ability that works from the hand, as Elvish Spirit Guide's does (CR 113.6).
static GUIDE: CardDef = CardDef {
    name: "Covered Window Guide", types: TypeSet::of(&[CardType::Creature]),
    abilities: &[mana_ability(EXILE_THIS, add(Mana::G), "Exile this card from your hand: Add {G}.").from(ZoneKind::Hand)],
    ..CardDef::BLANK
};

/// A game in `YOU`'s first main phase with `sources` plain mana sources, the spell in a hand that holds nothing else but
/// `hand`, and `YOU` with auto-mana or without: the sources and the spell.
fn game(sources: usize, hand: &[&'static CardDef], manual: bool) -> (Game, Vec<ObjectId>, ObjectId) {
    let cards = Box::leak(Box::new(CardTable::new([&PLAIN, &SPELL, &FILLER, &GUIDE])));
    // No opening hand for `YOU`: the hand holds what the test puts there.
    let setup = Setup {
        decks: vec![vec![cards.id_of(&FILLER); 20]; 2],
        variant: vec![crate::SeatVariant { starting_hand_size: Some(0), ..crate::SeatVariant::default() }],
        manual_mana: if manual { vec![YOU] } else { Vec::new() },
        ..Setup::default()
    };
    let mut game = Game::new(cards, &setup);
    let plain: Vec<ObjectId> = (0..sources).map(|_| {
        let id = game.state.push_obj(Obj::new(game.cards.id_of(&PLAIN), YOU, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
        id
    }).collect();
    for &def in hand.iter().chain([&&SPELL]) {
        let id = game.state.push_obj(Obj::new(game.cards.id_of(def), YOU, Zone::hand(YOU)));
        game.state.zone_push(Zone::hand(YOU), id);
    }
    let spell = *game.state.zone(Zone::hand(YOU)).last().expect("the spell");
    game.verify = true;
    game.run();
    for _ in 0..40 {
        if game.state.turn.step() == Step::PrecombatMain && game.pending().is_some_and(|r| r.player == YOU) { break; }
        let request = game.pending().cloned().expect("priority");
        game.answer(request.id, request.player, Answer::Pass).expect("pass");
    }
    (game, plain, spell)
}

fn take(game: &mut Game, pick: impl Fn(&ActionOption) -> bool) {
    let request = game.pending().cloned().expect("a question");
    let options = match &request.kind {
        RequestKind::Priority { options } | RequestKind::PayCosts { options, .. } => options,
        other => panic!("{other:?}"),
    };
    let option = options.iter().find(|o| pick(o)).unwrap_or_else(|| panic!("not offered: {options:?}"));
    game.answer(request.id, YOU, Answer::Act(Action::of(option))).expect("taken");
}

/// The first two sources tapped at priority, then the spell cast: its {2} is covered by the pool before it is paid.
fn cast_covered(game: &mut Game, plain: &[ObjectId], spell: ObjectId) {
    for &p in &plain[..2] {
        take(game, |o| o.kind == ActionKind::ActivateAbility && o.source == Some(p));
    }
    take(game, |o| o.kind == ActionKind::CastSpell && o.source == Some(spell));
}

/// The window, its mana covered: the sources of the mana abilities it offers, and whether it may be closed.
fn covered_window(game: &Game) -> (Vec<ObjectId>, bool) {
    let request = game.pending().cloned().expect("a question");
    let RequestKind::PayCosts { mana_abilities: true, remaining, options, .. } = &request.kind else {
        panic!("the window for mana abilities is asked: {:?}", request.kind)
    };
    assert!(remaining.is_zero(), "the pool covers the {{2}}");
    let abilities = options.iter().filter(|o| o.kind == ActionKind::ActivateAbility).filter_map(|o| o.source).collect();
    (abilities, options.iter().any(|o| o.kind == ActionKind::ConfirmCasting))
}

/// Paid, and the spell cast: the next question is priority with it on the stack.
fn paid(game: &Game) {
    let request = game.pending().cloned().expect("priority");
    assert!(matches!(request.kind, RequestKind::Priority { .. }), "nothing more is asked: {:?}", request.kind);
    assert_eq!(game.state.stack.len(), 1, "the spell, cast");
}

#[test]
fn a_seat_with_auto_mana_pays_a_covered_cost_at_once() {
    let (mut game, plain, spell) = game(4, &[], false);
    cast_covered(&mut game, &plain, spell);
    paid(&game);
    assert_eq!(game.state.player(YOU).pool.total(), 0);
}

#[test]
fn a_seat_without_auto_mana_is_asked_a_covered_window_and_closes_it() {
    let (mut game, plain, spell) = game(4, &[], true);
    cast_covered(&mut game, &plain, spell);
    assert_eq!(covered_window(&game), (vec![plain[2], plain[3]], true));
    // A mana ability activated in it, its mana not needed (CR 601.2g): the window is asked again, the other still offered.
    take(&mut game, |o| o.kind == ActionKind::ActivateAbility && o.source == Some(plain[2]));
    assert_eq!(covered_window(&game), (vec![plain[3]], true));
    take(&mut game, |o| o.kind == ActionKind::ConfirmCasting);
    paid(&game);
    assert_eq!(game.state.player(YOU).pool.total(), 1, "the {{C}} made in the window is left");
}

/// A covered window is asked of a seat without auto-mana where a mana ability can be activated in it, one that works from
/// the hand included (the owner ruled on 2026-12-06, #3838, that this is not treated as a leak of the hand): with its
/// permanents' sources all tapped, it is asked with the guide in hand, and not with a land in its place or an empty hand.
#[test]
fn a_covered_window_with_nothing_on_the_battlefield_to_activate_is_asked_for_a_mana_ability_in_hand() {
    for (hand, asked) in [(&[&GUIDE][..], true), (&[&FILLER][..], false), (&[][..], false)] {
        let (mut game, plain, spell) = game(2, hand, true);
        cast_covered(&mut game, &plain, spell);
        if asked {
            let (abilities, closable) = covered_window(&game);
            assert!(closable);
            assert_eq!(abilities.len(), 1, "the guide's own ability is offered");
            take(&mut game, |o| o.kind == ActionKind::ConfirmCasting);
        }
        paid(&game);
    }
}

/// With auto-mana, the same position asks nothing, a mana ability in hand or not.
#[test]
fn a_seat_with_auto_mana_is_asked_nothing_whatever_its_hand_holds() {
    for hand in [&[&GUIDE][..], &[&FILLER][..], &[][..]] {
        let (mut game, plain, spell) = game(2, hand, false);
        cast_covered(&mut game, &plain, spell);
        paid(&game);
    }
}

/// An action taken with priority says whether the seat has auto-mana from then on (`Action::manual_mana`): the cast that
/// says it has none is asked its covered window, and one that says it has it again is not.
#[test]
fn an_action_says_whether_the_seat_has_auto_mana() {
    let (mut game, plain, spell) = game(4, &[], false);
    for &p in &plain[..2] {
        take(&mut game, |o| o.kind == ActionKind::ActivateAbility && o.source == Some(p));
    }
    let request = game.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &request.kind else { panic!("priority") };
    let cast = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).expect("castable");
    game.answer(request.id, YOU, Answer::Act(Action { manual_mana: Some(true), ..Action::of(cast) })).expect("cast");
    assert!(game.state.player(YOU).manual_mana);
    assert_eq!(covered_window(&game).1, true);
    take(&mut game, |o| o.kind == ActionKind::ConfirmCasting);
    paid(&game);
    // The next action says auto-mana: it holds again.
    let request = game.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &request.kind else { panic!("priority") };
    let tap = options.iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(plain[2])).expect("a source");
    game.answer(request.id, YOU, Answer::Act(Action { manual_mana: Some(false), ..Action::of(tap) })).expect("tapped");
    assert!(!game.state.player(YOU).manual_mana);
}

/// The declaration goes with the action that made it: it is part of the position (two states that differ only in it are not
/// the same position, which the next covered payment tells apart), the game-log tree undoes and redoes it with the action,
/// and an action given up takes it back with everything else the action did (CR 734.1).
#[test]
fn the_declaration_goes_with_its_action_through_the_tree_and_a_take_back() {
    let (mut game, plain, spell) = game(4, &[], false);
    for &p in &plain[..2] {
        take(&mut game, |o| o.kind == ActionKind::ActivateAbility && o.source == Some(p));
    }
    let request = game.pending().cloned().expect("priority");
    let RequestKind::Priority { options } = &request.kind else { panic!("priority") };
    let cast = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).expect("castable");
    let cast = Answer::Act(Action { manual_mana: Some(true), ..Action::of(cast) });
    let root = game.checkpoint();
    let before = game.state.clone();
    game.answer(request.id, YOU, cast).expect("cast");
    let child = game.checkpoint();
    assert!(game.state.player(YOU).manual_mana);
    let mut other = game.state.clone();
    other.update_player(YOU, |p| p.manual_mana = false);
    assert!(other != game.state, "the declaration is part of the position");
    game.goto(root);
    assert!(game.state == before && !game.state.player(YOU).manual_mana);
    game.goto(child);
    assert!(game.state.player(YOU).manual_mana);
    assert_eq!(covered_window(&game).1, true);
    take(&mut game, |o| o.kind == ActionKind::CancelCasting);
    let request = game.pending().cloned().expect("priority");
    assert!(matches!(request.kind, RequestKind::Priority { .. }), "given up: {:?}", request.kind);
    assert_eq!(game.state.stack.len(), 0);
    assert!(!game.state.player(YOU).manual_mana, "taken back with the cast");
}
