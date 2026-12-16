//! A player with hexproof from a quality (CR 702.11c-d, 702.11f; `EffectKind::PlayerHexproofFrom`): Veil of Summer's "you ...
//! gain hexproof from blue and from black until end of turn". No blue or black spell an opponent controls, nor an ability an
//! opponent controls from a blue or black source, can target the player - judged as the spell is cast, on the spell it is
//! on the stack, and again as it resolves (CR 608.2b) - while the player's own spells can, and other colors can. Its colors
//! are the words of the text that made it (CR 612.2), and it ends with the turn. Over test cards played through the game's
//! own priority.

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_mechanics::targets;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// "You gain hexproof from blue and from black until end of turn", in the words the text has now.
fn veil(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let qualities = HexproofFrom::color(Color::Blue).and(HexproofFrom::color(Color::Black));
    let kind = EffectKind::PlayerHexproofFrom(qualities).worded(g.words(item.object));
    g.add_player_effect(item.controller, item.object, kind, Duration::EndOfTurn);
    Ok(())
}
/// "Target player loses 1 life."
fn drain(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Player(p) = item.target(0) {
        g.lose_life(p, 1);
    }
    Ok(())
}

/// "Change the text of target spell by replacing all instances of 'blue' with 'red'" (Sleight of Mind with its choices made).
fn sleight(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Object(spell) = item.target(0) {
        g.add_effect(item.object, spell, EffectKind::ChangeText { from: Word::Color(Color::Blue), to: Word::Color(Color::Red) }, Duration::Indefinite);
    }
    Ok(())
}

const fn instant(name: &'static str, color: Color, targets: &'static [TargetSpec], effect: Effect) -> CardDef {
    CardDef { name, colors: Some(ColorSet::of(color)), types: TypeSet::of(&[CardType::Instant]), spell: spell(targets, effect), ..CardDef::BLANK }
}
static VEIL: CardDef = instant("Hexproof From Test Veil", Color::Green, &[], veil);
static BLUE: CardDef = instant("Hexproof From Test Blue Drain", Color::Blue, &[targets::PLAYER], drain);
static RED: CardDef = instant("Hexproof From Test Red Drain", Color::Red, &[targets::PLAYER], drain);
static SLEIGHT: CardDef = instant("Hexproof From Test Sleight", Color::Blue, &[targets::SPELL], sleight);
/// A black artifact with "{T}: Target player loses 1 life."
static PINGER: CardDef = CardDef {
    name: "Hexproof From Test Black Pinger",
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{T}"), drain, "{T}: Target player loses 1 life.").targets(&[targets::PLAYER])],
    ..CardDef::BLANK
};
/// A split card of the blue and the red drain: blue and red in a hand (CR 709.4), one color on the stack as the half cast
/// (CR 709.3).
static SPLIT: CardDef = CardDef {
    name: "Hexproof From Test Blue Drain // Hexproof From Test Red Drain",
    colors: Some(ColorSet(ColorSet::of(Color::Blue).0 | ColorSet::of(Color::Red).0)),
    types: TypeSet::of(&[CardType::Instant]),
    split: Some((&BLUE, &RED)),
    ..CardDef::BLANK
};
static FILLER: CardDef = CardDef { name: "Hexproof From Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// A game of two, each deck starting with `spells` (P0's, then P1's), which are in the opening hands.
fn game(spells: [&[&'static CardDef]; 2]) -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&VEIL, &BLUE, &RED, &SLEIGHT, &PINGER, &SPLIT, &FILLER])));
    let filler = table.id_of(&FILLER);
    let deck = |spells: &[&'static CardDef]| {
        let mut d: Vec<CardId> = spells.iter().map(|&s| table.id_of(s)).collect();
        d.extend(std::iter::repeat_n(filler, 30));
        d
    };
    let mut g = Game::new(table, &Setup { decks: vec![deck(spells[0]), deck(spells[1])], ..Default::default() });
    g.verify = true;
    g
}

fn permanent(g: &mut Game, def: &'static CardDef, controller: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), controller, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, id);
    id
}

/// Runs the game, passing, until `stop` says the question asked is the one wanted.
fn until(g: &mut Game, stop: impl Fn(&Game, &Request) -> bool) -> Request {
    for _ in 0..400 {
        g.run();
        let request = g.pending().cloned().expect("a question");
        if stop(g, &request) {
            return request;
        }
        let answer = match &request.kind {
            RequestKind::Priority { .. } => Answer::Pass,
            RequestKind::DeclareAttackers { .. } => Answer::Attack(Vec::new()),
            RequestKind::DiscardToHandSize { count, hand } => Answer::Cards(hand.iter().copied().take(*count as usize).collect()),
            other => panic!("unexpected question {other:?}"),
        };
        g.answer(request.id, request.player, answer).unwrap();
    }
    panic!("the question never came");
}

/// `player`'s next priority in a main phase of turn `turn`.
fn priority(g: &mut Game, turn: u32, player: PlayerId) -> Request {
    until(g, |g, r| r.player == player && g.state.turn.number == turn && g.state.turn.step() == Step::PrecombatMain && matches!(r.kind, RequestKind::Priority { .. }))
}

/// The option to cast `spell`, or to activate an ability of `spell`'s permanent, in `ask`.
fn option<'a>(g: &Game, ask: &'a Request, kind: ActionKind, def: &'static CardDef) -> &'a ActionOption {
    let RequestKind::Priority { options } = &ask.kind else { panic!("not a priority") };
    let card = g.cards.id_of(def);
    options.iter().find(|o| o.kind == kind && o.source.is_some_and(|s| g.state.obj(s).card == card)).expect("offered")
}

/// The players `def`'s spell is offered to target at `player`'s priority `ask`.
fn spell_targets(g: &Game, ask: &Request, def: &'static CardDef) -> Vec<Target> {
    option(g, ask, ActionKind::CastSpell, def).target_candidates.clone()
}

/// `player` casts `def` at `ask`, targeting `targets`. Whether the game took the cast.
fn cast(g: &mut Game, ask: &Request, def: &'static CardDef, targets: &[Target]) -> bool {
    let mut action = Action::of(option(g, ask, ActionKind::CastSpell, def));
    action.targets = targets.to_vec();
    g.answer(ask.id, ask.player, Answer::Act(action)).is_ok()
}

fn resolve_all(g: &mut Game) {
    until(g, |g, r| g.state.stack.is_empty() && matches!(r.kind, RequestKind::Priority { .. }));
}

/// P0's Veil has resolved on turn 1, with P1 to act next in the main phase; `permanents` were on the battlefield from the start.
fn veiled(spells: &[&'static CardDef], permanents: &[(&'static CardDef, PlayerId)]) -> Game {
    let mut g = game([&[&VEIL, &BLUE], spells]);
    for &(def, controller) in permanents {
        permanent(&mut g, def, controller);
    }
    let ask = priority(&mut g, 1, P0);
    assert!(cast(&mut g, &ask, &VEIL, &[]));
    resolve_all(&mut g);
    assert!(g.state.effects.iter().any(|e| e.controller == P0 && matches!(e.kind, EffectKind::PlayerHexproofFrom(_))));
    g
}

/// A blue spell an opponent controls can't target the player, as it is offered or as it is cast; a red one can.
#[test]
fn an_opponents_blue_spell_cant_target_the_player_and_a_red_one_can() {
    let mut g = veiled(&[&BLUE, &RED], &[]);
    let ask = until(&mut g, |_, r| r.player == P1 && matches!(r.kind, RequestKind::Priority { .. }));
    assert_eq!(spell_targets(&g, &ask, &BLUE), vec![Target::Player(P1)], "the blue spell is offered only P1");
    let mut both = spell_targets(&g, &ask, &RED);
    both.sort_by_key(|t| t.player());
    assert_eq!(both, vec![Target::Player(P0), Target::Player(P1)], "the red spell may target either");
    assert!(!cast(&mut g, &ask, &BLUE, &[Target::Player(P0)]), "a cast of the blue spell at P0 is refused");
    let ask = until(&mut g, |_, r| r.player == P1 && matches!(r.kind, RequestKind::Priority { .. }));
    assert!(cast(&mut g, &ask, &RED, &[Target::Player(P0)]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(P0).life, 19);
}

/// The player's own blue spell may target them: hexproof is only against opponents (CR 702.11c-d).
#[test]
fn the_players_own_blue_spell_can_target_them() {
    let mut g = veiled(&[], &[]);
    let ask = priority(&mut g, 1, P0);
    let mut both = spell_targets(&g, &ask, &BLUE);
    both.sort_by_key(|t| t.player());
    assert_eq!(both, vec![Target::Player(P0), Target::Player(P1)]);
    assert!(cast(&mut g, &ask, &BLUE, &[Target::Player(P0)]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(P0).life, 19);
}

/// An ability an opponent controls from a black source can't target the player; one of theirs can target its controller.
#[test]
fn an_ability_of_an_opponents_black_permanent_cant_target_the_player() {
    let mut g = veiled(&[], &[(&PINGER, P1), (&PINGER, P0)]);
    let pinger = g.cards.id_of(&PINGER);
    let of = |g: &Game, p: PlayerId| *g.state.battlefield().iter().find(|&&id| g.state.obj(id).card == pinger && g.state.obj(id).controller == p).unwrap();
    let (theirs, mine) = (of(&g, P1), of(&g, P0));
    let can = |g: &Game, source: ObjectId, controller: PlayerId, p: PlayerId| {
        crate::layers::can_target(g.cards, &g.state, &g.log, &g.ability_asker(source, controller, 0), Target::Player(p))
    };
    assert!(!can(&g, theirs, P1, P0), "P1's black source's ability can't target P0");
    assert!(can(&g, theirs, P1, P1));
    assert!(can(&g, mine, P0, P0), "P0's own black source's ability can");
    let ask = until(&mut g, |_, r| r.player == P1 && matches!(r.kind, RequestKind::Priority { .. }));
    let activation = option(&g, &ask, ActionKind::ActivateAbility, &PINGER);
    let mut action = Action::of(activation);
    action.targets = vec![Target::Player(P0)];
    assert!(g.answer(ask.id, P1, Answer::Act(action.clone())).is_err(), "the activation at P0 is refused");
    action.targets = vec![Target::Player(P1)];
    assert!(g.answer(ask.id, P1, Answer::Act(action)).is_ok(), "the activation at P1 is taken");
}

/// A blue spell cast at the player before the effect began has an illegal target as it resolves (CR 608.2b) and doesn't
/// resolve; a red one does.
#[test]
fn a_blue_spell_already_targeting_the_player_doesnt_resolve() {
    for (def, life) in [(&BLUE, 20), (&RED, 19)] {
        let mut g = game([&[&VEIL], &[def]]);
        let ask = until(&mut g, |g, r| r.player == P1 && g.state.turn.step() == Step::PrecombatMain && matches!(r.kind, RequestKind::Priority { .. }));
        assert!(cast(&mut g, &ask, def, &[Target::Player(P0)]));
        let ask = until(&mut g, |_, r| r.player == P0 && matches!(r.kind, RequestKind::Priority { .. }));
        assert!(cast(&mut g, &ask, &VEIL, &[]));
        resolve_all(&mut g);
        assert_eq!(g.state.player(P0).life, life, "{}", def.name);
    }
}

/// A split card in a hand, blue and red there, is judged as the half it would be cast as (CR 601.2a-c, 709.3;
/// `layers::targeting_readers` names the player): its red half may target the player, its blue half may not.
#[test]
fn a_split_card_is_judged_as_the_half_it_is_cast_as() {
    let mut g = veiled(&[&SPLIT], &[]);
    let ask = until(&mut g, |_, r| r.player == P1 && matches!(r.kind, RequestKind::Priority { .. }));
    let RequestKind::Priority { options } = &ask.kind else { unreachable!() };
    let card = g.cards.id_of(&SPLIT);
    let half = |way: u8| {
        let o = options.iter().find(|o| o.kind == ActionKind::CastSpell && o.index == way && o.source.is_some_and(|s| g.state.obj(s).card == card));
        let mut targets = o.expect("the half is offered").target_candidates.clone();
        targets.sort_by_key(|t| t.player());
        targets
    };
    assert_eq!(half(cantrip_state::WAY_SPLIT_LEFT), vec![Target::Player(P1)], "the blue half is offered only P1");
    assert_eq!(half(cantrip_state::WAY_SPLIT_RIGHT), vec![Target::Player(P0), Target::Player(P1)], "the red half may target either");
}

/// "Until end of turn": on the next turn the opponent's blue spell may target the player again.
#[test]
fn the_hexproof_ends_with_the_turn() {
    let mut g = veiled(&[&BLUE], &[]);
    let ask = priority(&mut g, 2, P1);
    assert!(!g.state.effects.iter().any(|e| matches!(e.kind, EffectKind::PlayerHexproofFrom(_))));
    assert!(cast(&mut g, &ask, &BLUE, &[Target::Player(P0)]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(P0).life, 19);
}

/// A text change of the spell's "blue" to "red" before it resolves (CR 612.2) gives hexproof from red and from black: the
/// red spell can't target the player, the blue one can.
#[test]
fn the_colors_are_the_words_of_its_text() {
    let mut g = game([&[&VEIL, &SLEIGHT], &[&BLUE, &RED]]);
    let ask = priority(&mut g, 1, P0);
    assert!(cast(&mut g, &ask, &VEIL, &[]));
    let veil = g.state.stack.last().unwrap().object;
    let ask = until(&mut g, |_, r| r.player == P0 && matches!(r.kind, RequestKind::Priority { .. }));
    assert!(cast(&mut g, &ask, &SLEIGHT, &[Target::Object(veil)]));
    resolve_all(&mut g);
    let red_and_black = HexproofFrom::color(Color::Red).and(HexproofFrom::color(Color::Black));
    assert!(g.state.effects.iter().any(|e| e.kind == EffectKind::PlayerHexproofFrom(red_and_black)), "{:?}", g.state.effects);
    let ask = until(&mut g, |_, r| r.player == P1 && matches!(r.kind, RequestKind::Priority { .. }));
    assert_eq!(spell_targets(&g, &ask, &RED), vec![Target::Player(P1)]);
    assert!(spell_targets(&g, &ask, &BLUE).contains(&Target::Player(P0)));
}
