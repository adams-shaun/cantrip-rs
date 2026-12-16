//! The layers' sources for a position know which permanents and emblems have texts that list each kind of rules beside their
//! abilities (`StaticSources::rules`, `layers::rule_sources`), so the questions those rules answer (`static_rules`, the casts'
//! `given` lists) visit only those. Checked here against the walk they replace - every permanent on the battlefield, then
//! every emblem, whose texts list the kind - in every position of a game whose texts change: a copy effect, an ability an
//! effect grants, a lost-all-abilities effect (still judged as the question is asked), phasing, a control change, leaving
//! the battlefield, an emblem, and undoing back. Over test cards.

use crate::{Cx, Game, Setup, layers, static_rules};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

/// "Your opponents can't cast spells from graveyards."
fn no_graveyard_casts(_: &dyn Query, asker: &Asker, player: PlayerId, zone: Zone) -> bool {
    player == asker.controller || !zone.is(ZoneKind::Graveyard)
}

/// "You can't lose the game."
fn cant_lose(_: &dyn Query, asker: &Asker, player: PlayerId, _: LossReason) -> bool {
    player == asker.controller
}

static WARDEN: CardDef = CardDef {
    name: "Index Test Warden",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    cast_rules: &[no_graveyard_casts],
    loss_rules: &[cant_lose],
    ..CardDef::BLANK
};

static PLAIN: CardDef =
    CardDef { name: "Index Test Plain", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1), ..CardDef::BLANK };

/// An emblem: no types, its abilities functioning in the command zone (CR 114.3-4).
static EMBLEM: CardDef = CardDef { name: "Index Test Emblem", loss_rules: &[cant_lose], ..CardDef::BLANK };

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&WARDEN, &PLAIN, &EMBLEM])));
    Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() })
}

fn put(g: &mut Game, def: &'static CardDef, owner: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), owner, Zone::BATTLEFIELD));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    g.state.see_statics();
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// The walk the index replaces: the permanents on the battlefield, then (`emblems`) the emblems in the command zone, in
/// their zones' order, with a text that lists `kind`.
fn walk(cards: &CardTable, s: &GameState, kind: RuleList, emblems: bool) -> Vec<ObjectId> {
    let has = |id: ObjectId| cards.texts_linked(s, id).any(|(c, _)| kind.present(cards.get(c)));
    let command = s.zone(Zone::COMMAND).iter().copied().filter(|&id| emblems && cards.is_emblem(s.obj(id)));
    s.battlefield().iter().copied().chain(command).filter(|&id| has(id)).collect()
}

/// Every kind, alone and with the next, finds what the walk finds, in this position.
fn same_as_the_walk(g: &Game) {
    for (i, &kind) in RuleList::SOURCED.iter().enumerate() {
        for emblems in [false, true] {
            assert_eq!(layers::rule_sources(g.cards, &g.state, kind.bit(), emblems), walk(g.cards, &g.state, kind, emblems), "{kind:?}");
        }
        if let Some(&next) = RuleList::SOURCED.get(i + 1) {
            let mut both = walk(g.cards, &g.state, kind, false);
            both.extend(walk(g.cards, &g.state, next, false));
            both.sort_by_key(|&id| g.state.battlefield().iter().position(|&b| b == id));
            both.dedup();
            assert_eq!(layers::rule_sources(g.cards, &g.state, RuleList::set(&[kind, next]), false), both, "{kind:?} and {next:?}");
        }
    }
}

fn graveyard_barred(g: &mut Game, player: PlayerId) -> bool {
    static_rules::cast_barred(&cx(g), player).contains(Zone::graveyard(player))
}

fn cant_lose_game(g: &mut Game, player: PlayerId) -> bool {
    let c = cx(g);
    static_rules::doesnt_lose(&c, c.cards(), player, LossReason::Life)
}

#[test]
fn the_index_follows_copies_grants_lost_abilities_phasing_control_and_leaving() {
    let mut g = game();
    same_as_the_walk(&g);
    let plain = put(&mut g, &PLAIN, YOU);
    same_as_the_walk(&g);
    assert!(!graveyard_barred(&mut g, THEM));
    let warden = put(&mut g, &WARDEN, YOU);
    same_as_the_walk(&g);
    assert!(graveyard_barred(&mut g, THEM) && !graveyard_barred(&mut g, YOU));
    assert!(cant_lose_game(&mut g, YOU) && !cant_lose_game(&mut g, THEM));
    let before = g.state.mark();

    // A copy effect: the plain permanent now has the warden's text (CR 707.2), and its rules with it.
    let copy = Copiable::of(g.cards.id_of(&WARDEN));
    g.state.update_obj(plain, |o| o.copy = Some(copy));
    same_as_the_walk(&g);
    assert_eq!(layers::rule_sources(g.cards, &g.state, RuleList::CastRules.bit(), false), vec![plain, warden]);

    // An ability an effect grants is no text: nothing listed changes.
    cantrip_api::Game::add_effect(&mut cx(&mut g), warden, plain, EffectKind::AddKeywords(Keywords::of(&[Keyword::Flying])), Duration::EndOfTurn);
    same_as_the_walk(&g);

    // Both lose all their abilities (CR 613.1f): the texts still list the rules, which no longer apply - judged as asked.
    cantrip_api::Game::add_effect(&mut cx(&mut g), warden, warden, EffectKind::LoseAllAbilities, Duration::EndOfTurn);
    same_as_the_walk(&g);
    assert!(graveyard_barred(&mut g, THEM), "the copy still has the rule");
    cantrip_api::Game::add_effect(&mut cx(&mut g), plain, plain, EffectKind::LoseAllAbilities, Duration::EndOfTurn);
    same_as_the_walk(&g);
    assert!(!graveyard_barred(&mut g, THEM), "neither has its abilities");
    assert!(!cant_lose_game(&mut g, YOU));
    g.state.revert(before);
    same_as_the_walk(&g);
    assert!(graveyard_barred(&mut g, THEM));

    // Control changes: whose opponents are barred follows the controller, read as asked.
    g.state.update_obj(warden, |o| o.controller = THEM);
    same_as_the_walk(&g);
    assert!(graveyard_barred(&mut g, YOU) && !graveyard_barred(&mut g, THEM));
    g.state.revert(before);

    // Phased out, it is not on the battlefield (CR 702.26b).
    crate::phasing::phase_out(&mut cx(&mut g), &[warden], None, false);
    same_as_the_walk(&g);
    assert!(layers::rule_sources(g.cards, &g.state, RuleList::CastRules.bit(), false).is_empty());
    assert!(!graveyard_barred(&mut g, THEM));
    g.state.revert(before);
    same_as_the_walk(&g);
    assert!(graveyard_barred(&mut g, THEM));

    // Leaving the battlefield.
    cantrip_api::Game::move_to(&mut cx(&mut g), warden, Zone::graveyard(YOU));
    same_as_the_walk(&g);
    assert!(!graveyard_barred(&mut g, THEM));
    g.state.revert(before);

    // An emblem's rules function from the command zone (CR 114.4), and only the questions that read emblems see them.
    let emblem_card = g.cards.id_of(&EMBLEM);
    let emblem = cantrip_api::Game::create_emblem(&mut cx(&mut g), emblem_card, THEM).expect("an emblem for a player in the game");
    same_as_the_walk(&g);
    assert_eq!(layers::rule_sources(g.cards, &g.state, RuleList::LossRules.bit(), true), vec![warden, emblem]);
    assert!(cant_lose_game(&mut g, THEM));
    g.state.revert(before);
    same_as_the_walk(&g);
    assert!(!cant_lose_game(&mut g, THEM));
}

/// A Room's door with a rule (CR 709.5): its text is the Room's only while it is unlocked.
static RULE_DOOR: CardDef = CardDef {
    name: "Index Test Door",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Room]),
    cast_rules: &[no_graveyard_casts],
    ..CardDef::BLANK
};
static BARE_DOOR: CardDef = CardDef { name: "Index Test Bare Door", cast_rules: &[], ..RULE_DOOR };
static ROOM: CardDef = CardDef { name: "Index Test Door // Index Test Bare Door", split: Some((&RULE_DOOR, &BARE_DOOR)), cast_rules: &[], ..RULE_DOOR };

/// Each write that can change an object's texts or the zones' lists is asked about alone, the index made just before it,
/// so a write that failed to move the position on (`GameState::epoch`) would leave the index the one made before it: an
/// object put onto the battlefield, turned face down and up (CR 708.2), merged with a card under it (CR 702.140e), a Room's
/// door unlocked (CR 709.5), an emblem made (CR 114.4), leaving the battlefield - then each undone, back through the
/// game-log tree and forward again (`step_back`, `step_forward`), and rolled back.
#[test]
fn the_index_follows_each_write_alone_and_each_step_through_the_tree() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&WARDEN, &PLAIN, &EMBLEM, &RULE_DOOR, &BARE_DOOR, &ROOM])));
    let mut g = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let cast_rules = |g: &Game| layers::rule_sources(g.cards, &g.state, RuleList::CastRules.bit(), false);
    let start = g.state.mark();
    same_as_the_walk(&g);

    // Onto the battlefield: the object first, then its place in the battlefield's list.
    let warden = g.state.push_obj(Obj::new(table.id_of(&WARDEN), YOU, Zone::BATTLEFIELD));
    same_as_the_walk(&g);
    g.state.zone_push(Zone::BATTLEFIELD, warden);
    same_as_the_walk(&g);
    assert_eq!(cast_rules(&g), vec![warden]);

    // Face down it has the face-down values' text alone (CR 708.2), and back face up its own.
    let plain_card = table.id_of(&PLAIN);
    g.state.update_obj(warden, |o| {
        o.face_down = true;
        o.marks.face_down_as = Some(plain_card);
    });
    same_as_the_walk(&g);
    assert!(cast_rules(&g).is_empty());
    g.state.update_obj(warden, |o| {
        o.face_down = false;
        o.marks.face_down_as = None;
    });
    same_as_the_walk(&g);
    assert_eq!(cast_rules(&g), vec![warden]);

    // A merged permanent has the text of each card under it (CR 702.140e).
    let plain = g.state.push_obj(Obj::new(plain_card, YOU, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, plain);
    same_as_the_walk(&g);
    let under = g.state.merged_sources_push(&[Copiable::of(table.id_of(&WARDEN))]);
    same_as_the_walk(&g);
    g.state.update_obj(plain, |o| o.copy = Some(Copiable { merged: under, ..Copiable::of(plain_card) }));
    same_as_the_walk(&g);
    assert_eq!(cast_rules(&g), vec![warden, plain]);

    // A Room has the text of its unlocked doors alone (CR 709.5).
    let room = g.state.push_obj(Obj::new(table.id_of(&ROOM), YOU, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, room);
    same_as_the_walk(&g);
    assert_eq!(cast_rules(&g), vec![warden, plain]);
    g.state.update_obj(room, |o| o.marks.doors = DOOR_RIGHT);
    same_as_the_walk(&g);
    assert_eq!(cast_rules(&g), vec![warden, plain]);
    g.state.update_obj(room, |o| o.marks.doors = DOOR_LEFT);
    same_as_the_walk(&g);
    assert_eq!(cast_rules(&g), vec![warden, plain, room]);

    // An emblem, made in the command zone (CR 114.4).
    let emblem = g.state.push_obj(Obj::new(table.id_of(&EMBLEM), THEM, Zone::COMMAND));
    same_as_the_walk(&g);
    g.state.zone_push(Zone::COMMAND, emblem);
    same_as_the_walk(&g);
    assert_eq!(layers::rule_sources(g.cards, &g.state, RuleList::LossRules.bit(), true), vec![warden, plain, emblem]);

    // Leaving the battlefield: off its list.
    g.state.zone_remove(Zone::BATTLEFIELD, warden);
    same_as_the_walk(&g);
    assert_eq!(cast_rules(&g), vec![plain, room]);
    let end = g.state.mark();

    // Back through the game-log tree, part of the way and to the start, and forward again.
    let mut marks = Vec::new();
    while g.state.mark() != start {
        let back = cantrip_state::Mark(g.state.mark().0 - 1);
        marks.push(g.state.step_back(back));
        same_as_the_walk(&g);
    }
    assert!(cast_rules(&g).is_empty());
    while let Some(redos) = marks.pop() {
        g.state.step_forward(redos);
        same_as_the_walk(&g);
    }
    assert_eq!(g.state.mark(), end);
    assert_eq!(cast_rules(&g), vec![plain, room]);

    // Rolled back, entry by entry.
    while g.state.mark() != start {
        let back = cantrip_state::Mark(g.state.mark().0 - 1);
        g.state.revert(back);
        same_as_the_walk(&g);
        g.state.rollback(back);
        same_as_the_walk(&g);
    }
    assert!(cast_rules(&g).is_empty());
}
