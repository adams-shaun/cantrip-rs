//! "Cast from your hand" and "from anywhere other than your hand" are asked of whose hand (CR 109.5, 400.3, 601.2a): a card in a
//! hand is in its owner's, so a spell cast from another player's hand (Sen Triplets, Silent-Blade Oni) was cast from a hand, but
//! not from its caster's. No implemented card casts from another player's hand, so these pin the shared questions on a state
//! built for it; a spell taken over on the stack is shown by the scenarios (Twinned Vision, Otterball Antics, Antiquities on the
//! Loose stolen by Sudden Substitution).

use cantrip_api::*;
use cantrip_mechanics::triggers::{you_cast_a_spell_from_outside_your_hand, you_cast_an_instant_or_sorcery_from_your_hand};
use cantrip_mechanics::{cast_from_outside_your_hand, cast_from_your_hand, history, obj_cast_from_your_hand};
use cantrip_rules::{Game as RulesGame, Setup};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

static INSTANT: CardDef = CardDef { name: "Hand test instant", types: TypeSet::of(&[CardType::Instant]), ..CardDef::BLANK };
static SOURCE: CardDef = CardDef { name: "Hand test source", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

struct Table {
    game: RulesGame,
    source: ObjectId,
    cards: &'static CardTable,
}

impl Table {
    fn new() -> Self {
        let cards = Box::leak(Box::new(CardTable::new([&INSTANT, &SOURCE])));
        let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let source = game.state.push_obj(Obj::new(cards.id_of(&SOURCE), YOU, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        Table { game, source, cards }
    }

    /// An instant card owned by `owner`, in `zone`, controlled by `controller`, recorded as cast from `cast_from`.
    fn instant(&mut self, owner: PlayerId, controller: PlayerId, zone: Zone, cast_from: Option<ZoneKind>) -> ObjectId {
        let mut obj = Obj::new(self.cards.id_of(&INSTANT), owner, zone);
        obj.controller = controller;
        obj.cast_from = cast_from;
        let id = self.game.state.push_obj(obj);
        self.game.state.zone_push(zone, id);
        id
    }
}

fn cast_event(spell: ObjectId, player: PlayerId) -> Event {
    Event::SpellCast { spell, player, nth: 1, options: 0 }
}

#[test]
fn a_spell_cast_from_another_players_hand_was_not_cast_from_its_casters_hand() {
    let mut t = Table::new();
    // You cast their card from their hand: on the stack under your control, owned by them.
    let theirs = t.instant(THEM, YOU, Zone::STACK, Some(ZoneKind::Hand));
    let mine = t.instant(YOU, YOU, Zone::STACK, Some(ZoneKind::Hand));
    let flashed_back = t.instant(YOU, YOU, Zone::STACK, Some(ZoneKind::Graveyard));
    // A copy was not cast (CR 707.10): cast from no zone.
    let copy = t.instant(YOU, YOU, Zone::STACK, None);
    let g = &t.game;

    assert!(!cast_from_your_hand(g, theirs, YOU), "their hand is not yours");
    assert!(cast_from_your_hand(g, theirs, THEM), "it was cast from their hand");
    assert!(cast_from_outside_your_hand(g, theirs, YOU), "their hand is somewhere other than yours");
    assert!(!obj_cast_from_your_hand(g.obj(theirs), YOU));

    assert!(cast_from_your_hand(g, mine, YOU));
    assert!(obj_cast_from_your_hand(g.obj(mine), YOU));
    assert!(!cast_from_outside_your_hand(g, mine, YOU));

    assert!(!cast_from_your_hand(g, flashed_back, YOU));
    assert!(cast_from_outside_your_hand(g, flashed_back, YOU));

    assert!(!cast_from_your_hand(g, copy, YOU), "a copy was not cast from your hand");
    assert!(!cast_from_outside_your_hand(g, copy, YOU), "nor from anywhere else");
}

#[test]
fn a_card_about_to_be_cast_from_another_players_hand_is_cast_from_outside_yours() {
    let mut t = Table::new();
    // Before it is cast (a cost worked out, Bilbo, Thief in the Night) the zone is the one the card is in.
    let theirs = t.instant(THEM, THEM, Zone::hand(THEM), None);
    let mine = t.instant(YOU, YOU, Zone::hand(YOU), None);
    let g = &t.game;
    assert!(cast_from_outside_your_hand(g, theirs, YOU));
    assert!(!cast_from_outside_your_hand(g, mine, YOU));
}

#[test]
fn the_cast_triggers_ask_whose_hand() {
    let mut t = Table::new();
    let theirs = t.instant(THEM, YOU, Zone::STACK, Some(ZoneKind::Hand));
    let mine = t.instant(YOU, YOU, Zone::STACK, Some(ZoneKind::Hand));
    let g = &t.game;
    let me = g.ability_asker(t.source, YOU, 0);

    assert!(you_cast_an_instant_or_sorcery_from_your_hand(g, &me, &cast_event(theirs, YOU)).is_none());
    assert!(you_cast_an_instant_or_sorcery_from_your_hand(g, &me, &cast_event(mine, YOU)).is_some());
    assert!(you_cast_a_spell_from_outside_your_hand(g, &me, &cast_event(theirs, YOU)).is_some());
    assert!(you_cast_a_spell_from_outside_your_hand(g, &me, &cast_event(mine, YOU)).is_none());
}

#[test]
fn a_recorded_cast_was_from_your_hand_only_if_the_card_is_yours() {
    let mut t = Table::new();
    let theirs = t.instant(THEM, YOU, Zone::STACK, Some(ZoneKind::Hand));
    let mine = t.instant(YOU, YOU, Zone::STACK, Some(ZoneKind::Hand));
    let cast = |spell, from| Cast { spell, player: YOU, types: TypeSet::of(&[CardType::Instant]), from, way: 0, by: Grant::NONE, fact: 0 };
    let g = &t.game;
    assert!(!history::from_your_hand(g, &cast(theirs, ZoneKind::Hand), YOU));
    assert!(history::from_your_hand(g, &cast(mine, ZoneKind::Hand), YOU));
    assert!(!history::from_your_hand(g, &cast(mine, ZoneKind::Exile), YOU));
}

/// "If you cast it from your hand" (Myojin of Night's Reach, Patched Plaything): `player` cast it, and from their own hand. A card
/// of their hand cast by another player (Sen Triplets) and then taken back was in their hand, but they did not cast it.
#[test]
fn if_you_cast_it_from_your_hand_asks_who_cast_it_and_whose_hand() {
    let mut t = Table::new();
    let mine = t.instant(YOU, YOU, Zone::STACK, Some(ZoneKind::Hand));
    let theirs_cast_by_you = t.instant(THEM, THEM, Zone::STACK, Some(ZoneKind::Hand));
    let never_cast = t.instant(YOU, YOU, Zone::STACK, None);
    for (spell, player) in [(mine, YOU), (theirs_cast_by_you, YOU)] {
        let event = Event::Cast(Cast { spell, player, types: TypeSet::of(&[CardType::Instant]), from: ZoneKind::Hand, way: 0, by: Grant::NONE, fact: 0 });
        t.game.log.push(Record { serial: 0, turn: 1, step: Step::PrecombatMain, active: YOU, cause: Cause::Turn, event });
    }
    let g = &t.game;
    assert!(history::you_cast_it_from_your_hand(g, mine, YOU));
    assert!(!history::you_cast_it_from_your_hand(g, mine, THEM), "they did not cast it");
    assert!(!history::you_cast_it_from_your_hand(g, theirs_cast_by_you, YOU), "you cast it, but from their hand");
    assert!(!history::you_cast_it_from_your_hand(g, theirs_cast_by_you, THEM), "from their hand, but they did not cast it");
    assert!(!history::you_cast_it_from_your_hand(g, never_cast, YOU), "never cast");
}
