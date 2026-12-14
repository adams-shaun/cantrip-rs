//! "Whenever [a player] plays a land" (CR 305.1, 116.2a, 603.2; `triggers::land_played_by`): the player is the one who played it and
//! the event is the play, whatever a replacement effect made of the land entering (CR 614.1) - exiled instead (Containment
//! Priest), or under another player's control (Gather Specimens, which no card here does yet, so a probe stands in for it) - and
//! the play counts as one made by the special action or as an effect resolves (CR 608.2g, 305.2a), never a land put onto the
//! battlefield (CR 305.4).

use std::sync::OnceLock;

use cantrip_api::*;
use cantrip_mechanics::{history, triggers};
use cantrip_rules::{Game as RulesGame, Setup};
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);
const THIRD: PlayerId = PlayerId(2);

static LAND: CardDef = CardDef { name: "Land play land", oracle: true, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
static FILLER: CardDef = CardDef { name: "Land play filler", ..CardDef::BLANK };

fn you_gain_one(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 1);
    Ok(())
}

/// "That player gains `N` life": the player the trigger is about.
fn that_player_gains<const N: i32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Player(player) = item.subject else { panic!("the trigger is about the player who played the land") };
    g.gain_life(player, N);
    Ok(())
}

/// One of each: 1 life for its controller's own land play, 10 for the opponent who plays one, 100 for any player who does.
static WATCHER: CardDef = CardDef {
    name: "Land play watcher",
    types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[
        triggered(triggers::YOU_PLAY_A_LAND, you_gain_one, "Whenever you play a land, you gain 1 life."),
        triggered(triggers::AN_OPPONENT_PLAYS_A_LAND, that_player_gains::<10>, "Whenever an opponent plays a land, that player gains 10 life."),
        triggered(triggers::A_PLAYER_PLAYS_A_LAND, that_player_gains::<100>, "Whenever a player plays a land, that player gains 100 life."),
    ],
    ..CardDef::BLANK
};

/// What the watchers of all three players give the one who played a land: 1 and 100 from their own, 110 from each opponent's.
const ONE_PLAY: i32 = 321;

fn entering_under_an_opponent(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && z.controller != asker.controller)
}

fn under_your_control(_: &dyn Query, asker: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.controller = asker.controller;
    }
}

/// Gather Specimens's replacement, of any permanent.
static USURPER: CardDef = CardDef {
    name: "Land play usurper",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, entering_under_an_opponent, under_your_control, "It enters under your control instead.")],
    ..CardDef::BLANK
};

fn entering(_: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield))
}

fn exile_instead(q: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.to = Zone::exile(q.obj(z.object).owner);
    }
}

/// Containment Priest's replacement, of any permanent.
static WARDEN: CardDef = CardDef {
    name: "Land play warden",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, entering, exile_instead, "Exile it instead.")],
    ..CardDef::BLANK
};

fn the_land_in_hand(g: &dyn Game, player: PlayerId) -> ObjectId {
    let land = g.card_id(&LAND);
    g.state().zone(Zone::hand(player)).iter().copied().find(|&id| g.obj(id).card == land).expect("a land in hand")
}

fn play_it_now(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let land = the_land_in_hand(g, item.controller);
    assert!(g.could_play_land_during_resolution(land));
    g.play_land_during_resolution(land)?;
    Ok(())
}

fn put_it(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let land = the_land_in_hand(g, item.controller);
    g.put_onto_battlefield(land, item.controller, false)?;
    Ok(())
}

/// "Play a land card from your hand", as this resolves (CR 608.2g).
static PLAY_NOW: CardDef = CardDef {
    name: "Land play now",
    oracle: true,
    cost: ManaCost::ZERO,
    has_cost: true,
    types: TypeSet::of(&[CardType::Instant]),
    spell: Some(SpellDef { targets: &[], effect: play_it_now }),
    ..CardDef::BLANK
};

/// "Put a land card from your hand onto the battlefield" (CR 305.4).
static PUT: CardDef = CardDef { name: "Land put", spell: Some(SpellDef { targets: &[], effect: put_it }), ..PLAY_NOW };

fn table() -> &'static CardTable {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    TABLE.get_or_init(|| CardTable::new([&LAND, &FILLER, &WATCHER, &USURPER, &WARDEN, &PLAY_NOW, &PUT]))
}

/// Three players, each with a watcher; `permanent`, if any, is THEM's. It is YOUR precombat main phase of turn 1, with priority, a
/// land in your hand and `spell` beside it.
fn game(permanent: Option<&'static CardDef>, spell: &'static CardDef) -> RulesGame {
    let cards = table();
    let filler = cards.id_of(&FILLER);
    let mut mine = vec![cards.id_of(&LAND), cards.id_of(spell)];
    mine.resize(20, filler);
    let mut game = RulesGame::new(cards, &Setup { decks: vec![mine, vec![filler; 20], vec![filler; 20]], seed: 1, ..Setup::default() });
    game.verify = true;
    game.state.update_turn(|t| {
        t.number = 1;
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
        t.began = true;
    });
    let permanents = [YOU, THEM, THIRD].map(|p| (&WATCHER, p));
    for (def, player) in permanents.into_iter().chain(permanent.map(|def| (def, THEM))) {
        let id = game.state.push_obj(Obj::new(cards.id_of(def), player, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
    }
    game.state.frame_push(Frame::new(FrameKind::Priority));
    game.run();
    game
}

/// You take the offered action of that kind, and everyone passes, taking every order offered, until the stack is empty and you have
/// priority again: what each player's life total went up by.
fn act(game: &mut RulesGame, kind: ActionKind) -> [i32; 3] {
    let life = |g: &RulesGame| [YOU, THEM, THIRD].map(|p| g.state.player(p).life);
    let before = life(game);
    let request = game.pending().cloned().expect("a question");
    let RequestKind::Priority { options } = &request.kind else { panic!("expected priority, got {:?}", request.kind) };
    let option = options.iter().find(|o| o.kind == kind).expect("offered");
    game.answer(request.id, request.player, Answer::Act(Action::of(option))).unwrap();
    for _ in 0..64 {
        game.run();
        let request = game.pending().cloned().expect("a question");
        let answer = match &request.kind {
            RequestKind::Priority { .. } if game.state.stack.is_empty() && request.player == YOU => {
                let after = life(game);
                return [0, 1, 2].map(|i| after[i] - before[i]);
            }
            RequestKind::Priority { .. } => Answer::Pass,
            RequestKind::PayCosts { options, .. } => {
                Answer::Act(Action::of(options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("nothing to pay")))
            }
            RequestKind::OrderTriggers { sources, .. } => Answer::Order((0..sources.len() as u32).collect()),
            other => panic!("unexpected request: {other:?}"),
        };
        game.answer(request.id, request.player, answer).unwrap();
    }
    panic!("the stack never emptied");
}

/// The land as it is now, wherever the play took it, and who the record says played it.
fn played(game: &RulesGame) -> (ObjectId, PlayerId) {
    let mut plays = game.log.iter().filter_map(|r| match r.event {
        Event::LandPlayed { land, player, .. } => Some((land, player)),
        _ => None,
    });
    let one = plays.next().expect("a land was played");
    assert!(plays.next().is_none(), "once");
    one
}

#[test]
fn a_land_played_triggers_for_the_player_who_played_it() {
    let mut game = game(None, &FILLER);
    assert_eq!(act(&mut game, ActionKind::PlayLand), [ONE_PLAY, 0, 0]);
    let (land, player) = played(&game);
    assert_eq!((player, game.state.obj(land).controller), (YOU, YOU));
    assert_eq!(history::land_played_from(&game, land), Some(Zone::hand(YOU)));
}

/// CR 614.1, 110.2a: it enters under an opponent's control, and it is still you who played it.
#[test]
fn a_land_that_enters_under_an_opponents_control_was_played_by_the_player_who_played_it() {
    let mut game = game(Some(&USURPER), &FILLER);
    assert_eq!(act(&mut game, ActionKind::PlayLand), [ONE_PLAY, 0, 0]);
    let (land, player) = played(&game);
    assert_eq!((player, game.state.obj(land).controller, game.state.obj(land).zone), (YOU, THEM, Zone::BATTLEFIELD));
}

/// CR 614.1a: what is replaced is the land entering, not the play.
#[test]
fn a_land_exiled_instead_of_entering_was_played() {
    let mut game = game(Some(&WARDEN), &FILLER);
    assert_eq!(act(&mut game, ActionKind::PlayLand), [ONE_PLAY, 0, 0]);
    let (land, _) = played(&game);
    assert!(game.state.obj(land).zone.is(ZoneKind::Exile));
    assert_eq!(history::land_played_from(&game, land), Some(Zone::hand(YOU)), "the zone it was played from, not where it is");
}

/// CR 608.2g, 305.2a: a land an effect has its controller play as it resolves is played, once, entering or not.
#[test]
fn a_land_played_as_an_effect_resolves_triggers() {
    for permanent in [None, Some(&USURPER), Some(&WARDEN)] {
        let mut game = game(permanent, &PLAY_NOW);
        assert_eq!(act(&mut game, ActionKind::CastSpell), [ONE_PLAY, 0, 0]);
        assert_eq!(played(&game).1, YOU);
    }
}

/// CR 305.4: "put" is not "play".
#[test]
fn a_land_put_onto_the_battlefield_by_an_effect_is_not_played() {
    let mut game = game(None, &PUT);
    assert_eq!(act(&mut game, ActionKind::CastSpell), [0, 0, 0]);
    assert!(!game.log.iter().any(|r| matches!(r.event, Event::LandPlayed { .. })));
    assert_eq!(game.state.battlefield().iter().filter(|&&id| game.state.obj(id).card == game.cards.id_of(&LAND)).count(), 1, "it was put there");
}
