//! The order of the timestamps that objects receive at once (CR 613.7m, `timestamp_order`): turn order whatever the order they are
//! listed in, for cards, tokens, what becomes attached and what turns over; and when the player whose objects they are is asked
//! for the rest of it, and when not. Over test cards, in games of three and four.

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{ContinuousEffect, DayNight, Frame, FrameKind, RetainedStatic, StaticDefinition};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);

const CREATURES: StaticAffects = |_, _, _, c| c.is(CardType::Creature);
const HOST: StaticAffects = |q, me, id, _| q.state().obj(me).attached_to == Some(id);
const ITSELF: StaticAffects = |_, me, id, _| me == id;

fn never(_: &dyn Query, _: ObjectId, _: &Event) -> Option<Fired> {
    None
}
const fn sized<const N: i32>(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    (c.power, c.toughness) = (Some(N), Some(N));
}
fn flies(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.keywords = c.keywords.with(Keyword::Flying);
}
fn lands(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.keywords = Keywords(c.keywords.0 & !Keywords::of(&[Keyword::Flying]).0);
}
fn grows(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    (c.power, c.toughness) = (c.power.map(|p| p + 1), c.toughness.map(|t| t + 1));
}

static BEAR: CardDef = CardDef { name: "Order Test Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
static CALF: CardDef = CardDef { name: "Order Test Calf", ..BEAR };
static STONE: CardDef = CardDef { name: "Order Test Stone", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
static FOUR: CardDef = CardDef { name: "Order Test Four", statics: &[static_ability(Layer::PtSet, CREATURES, sized::<4>, "Creatures have base power and toughness 4/4.")], ..STONE };
static ONE: CardDef = CardDef { name: "Order Test One", statics: &[static_ability(Layer::PtSet, CREATURES, sized::<1>, "Creatures have base power and toughness 1/1.")], ..STONE };
static WINGS: CardDef = CardDef { name: "Order Test Wings", statics: &[static_ability(Layer::Ability, CREATURES, flies, "Creatures have flying.")], ..STONE };
static WEIGHT: CardDef = CardDef { name: "Order Test Weight", statics: &[static_ability(Layer::Ability, CREATURES, lands, "Creatures lose flying.")], ..STONE };
static WARDS: CardDef = CardDef {
    name: "Order Test Wards",
    statics: &[static_ability(Layer::Ability, CREATURES, |_, _, c| c.keywords = c.keywords.with(Keyword::Vigilance), "Creatures have vigilance.")],
    ..STONE
};
static ANTHEM: CardDef = CardDef { name: "Order Test Anthem", statics: &[static_ability(Layer::PtModify, CREATURES, grows, "Creatures get +1/+1.")], ..STONE };
static CHORUS: CardDef = CardDef { name: "Order Test Chorus", ..ANTHEM };
static FLOCK: CardDef = CardDef {
    name: "Order Test Flock",
    statics: &[static_ability(
        Layer::Ability,
        |_, _, _, c| c.is(CardType::Creature) && c.has(Keyword::Flying),
        |_, _, c| c.keywords = c.keywords.with(Keyword::Haste),
        "Creatures with flying have haste.",
    )],
    ..STONE
};
/// "Creatures lose all abilities" in words no list knows.
static HUSH: CardDef = CardDef { name: "Order Test Hush", statics: &[static_ability(Layer::Ability, CREATURES, lands, "Creatures are struck from the sky.")], ..STONE };
/// "Lands have 'Creatures have base power and toughness 4/4'" and "... 1/1", what either gives having its holder's timestamp.
static PATRON: CardDef = CardDef { name: "Order Test Patron", delayed: &[AbilityDef::Static(FOUR.statics[0]), AbilityDef::Static(ONE.statics[0])], ..STONE };
/// "Target permanent gains 'Creatures with flying have haste.'", and one that says it from exile.
static LESSON: CardDef = CardDef { name: "Order Test Lesson", delayed: &[AbilityDef::Static(FLOCK.statics[0])], ..STONE };
static ELEGY: CardDef = CardDef { name: "Order Test Elegy", statics: &[StaticDef { from: ZoneKind::Exile, ..FLOCK.statics[0] }], ..STONE };
static VAIN: CardDef = CardDef { name: "Order Test Vain", statics: &[static_ability(Layer::PtSet, ITSELF, sized::<7>, "This creature has base power and toughness 7/7.")], ..BEAR };
static PROUD: CardDef = CardDef { name: "Order Test Proud", ..VAIN };
static HAMMER: CardDef = CardDef {
    name: "Order Test Hammer",
    subtypes: SubtypeSet::of(&[Subtype::Equipment]),
    statics: &[static_ability(Layer::Ability, HOST, lands, "Equipped creature loses flying.")],
    ..STONE
};
static CAPE: CardDef = CardDef { name: "Order Test Cape", statics: &[static_ability(Layer::Ability, HOST, flies, "Equipped creature has flying.")], ..HAMMER };
static CLOAK: CardDef = CardDef { name: "Order Test Cloak", statics: &[static_ability(Layer::PtModify, HOST, grows, "Equipped creature gets +1/+1.")], ..HAMMER };
static STAGE: CardDef = CardDef { name: "Order Test Stage", text: "{2}, {T}: This creature becomes a copy of target creature.", ..BEAR };
static WEAVE: CardDef = CardDef { name: "Order Test Weave", text: "Each other creature becomes a copy of target creature until end of turn.", ..STONE };
static DAY_FOUR: CardDef = CardDef { name: "Order Test Day Four", keywords: Keywords::of(&[Keyword::Daybound]), back: Some(&NIGHT_FOUR), ..BEAR };
static NIGHT_FOUR: CardDef = CardDef { name: "Order Test Night Four", keywords: Keywords::of(&[Keyword::Nightbound]), statics: FOUR.statics, ..BEAR };
static DAY_ONE: CardDef = CardDef { name: "Order Test Day One", keywords: Keywords::of(&[Keyword::Daybound]), back: Some(&NIGHT_ONE), ..BEAR };
static NIGHT_ONE: CardDef = CardDef { name: "Order Test Night One", keywords: Keywords::of(&[Keyword::Nightbound]), statics: ONE.statics, ..BEAR };

/// A meld pair whose combined back face sets power and toughness.
static LEFT: CardDef = CardDef { name: "Order Test Left", meld: Some(Meld { with: "Order Test Right", into: &WHOLE }), ..BEAR };
static RIGHT: CardDef = CardDef { name: "Order Test Right", meld: Some(Meld { with: "Order Test Left", into: &WHOLE }), ..BEAR };
static WHOLE: CardDef = CardDef { name: "Order Test Whole", statics: FOUR.statics, ..BEAR };

fn in_graveyards(q: &dyn Query) -> Vec<(ObjectId, PlayerId)> {
    // The last player's first, which is no order of the rules.
    let mut seats: Vec<PlayerId> = q.state().seats().collect();
    seats.reverse();
    seats.into_iter().flat_map(|p| q.state().zone(Zone::graveyard(p)).iter().map(move |&card| (card, p)).collect::<Vec<_>>()).collect()
}
fn return_all(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    let cards = in_graveyards(&*g);
    g.put_all_onto_battlefield(&cards)?;
    Ok(())
}
fn copy_all(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    let copies: Vec<(Copiable, PlayerId)> = in_graveyards(&*g).into_iter().map(|(card, p)| (Copiable::of(g.obj(card).card), p)).collect();
    g.create_token_copies_together(&copies)?;
    Ok(())
}
fn return_all_face_down(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    let cards: Vec<ObjectId> = in_graveyards(&*g).into_iter().map(|(card, _)| card).collect();
    g.put_all_onto_battlefield_face_down(&cards, P1, FaceDown::Bare, false)?;
    Ok(())
}
fn attach_all(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    let equipment: Vec<ObjectId> = g.state().battlefield().iter().copied().filter(|&id| g.chars(id).has_subtype(Subtype::Equipment)).collect();
    let host = g.state().battlefield().iter().copied().find(|&id| g.chars(id).name == BEAR.name).expect("a Bear");
    cantrip_mechanics::attach::attach_together(g, &equipment, host)?;
    Ok(())
}
fn return_all_to_the_next(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    let cards: Vec<(ObjectId, PlayerId)> = in_graveyards(&*g).into_iter().map(|(card, p)| (card, PlayerId((p.0 + 1) % 3))).collect();
    g.put_all_onto_battlefield(&cards)?;
    Ok(())
}
static EFFECTS: CardDef = CardDef {
    name: "Order Test Effects",
    abilities: &[
        triggered(when(EventMask::LIFE_CHANGE, never), return_all, "Whenever ..., return all cards to the battlefield."),
        triggered(when(EventMask::LIFE_CHANGE, never), copy_all, "Whenever ..., create a token that's a copy of each card."),
        triggered(when(EventMask::LIFE_CHANGE, never), attach_all, "Whenever ..., attach all Equipment to a Bear."),
        triggered(when(EventMask::LIFE_CHANGE, never), return_all_face_down, "Whenever ..., return all cards to the battlefield face down."),
        triggered(when(EventMask::LIFE_CHANGE, never), return_all_to_the_next, "Whenever ..., return all cards under the next player's control."),
    ],
    ..STONE
};
const RETURN: u8 = 0;
const COPY: u8 = 1;
const ATTACH: u8 = 2;
const FACE_DOWN: u8 = 3;
const GIVE_AWAY: u8 = 4;

/// A game of `players` on P1's turn 5, nothing under way, their libraries of `library`.
fn game_of(players: usize, library: &'static CardDef) -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &BEAR, &CALF, &STONE, &FOUR, &ONE, &WINGS, &WEIGHT, &WARDS, &ANTHEM, &CHORUS, &FLOCK, &HUSH, &PATRON, &LESSON, &ELEGY, &VAIN, &PROUD, &HAMMER, &CAPE, &CLOAK, &STAGE, &WEAVE, &EFFECTS, &DAY_FOUR, &DAY_ONE, &LEFT, &RIGHT,
    ])));
    let mut g = Game::new(table, &Setup { decks: vec![vec![table.id_of(library); 20]; players], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        (t.number, t.active, t.priority, t.began) = (5, P1, P1, true);
        t.set_step(Step::PrecombatMain);
    });
    g
}
fn game() -> Game {
    game_of(3, &STONE)
}

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn put(g: &mut Game, def: &'static CardDef, player: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), player, Zone::BATTLEFIELD));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    g.state.see_statics();
    id
}
fn bury(g: &mut Game, defs: &[&'static CardDef], player: PlayerId) {
    for def in defs {
        let id = g.state.push_obj(Obj::new(g.cards.id_of(def), player, Zone::graveyard(player)));
        g.state.zone_push(Zone::graveyard(player), id);
    }
}

/// Ability `index` of an Effects of P1's, resolving, up to its first question or its end.
fn resolve(g: &mut Game, index: u8) {
    let source = put(g, &EFFECTS, P1);
    let item = crate::actions::stack_item(StackKind::Triggered, source, AbilityRef { card: g.cards.id_of(&EFFECTS), index }, P1, &[]);
    g.state.stack_push(item);
    let serial = g.state.stack.last().unwrap().serial;
    g.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
    g.run();
}

/// Who is asked which comes first, and of which; none where the game has gone on to something else.
fn asked(g: &Game) -> Option<(PlayerId, Vec<&'static str>)> {
    let r = g.pending()?;
    match &r.kind {
        RequestKind::ChooseCards { cards, rule, purpose: Purpose::Choose, .. } if rule.kind.contains("where their effects conflict, the last one wins") => {
            Some((r.player, cards.iter().map(|&id| g.cards.get(g.cards.current(g.state.obj(id))).name).collect()))
        }
        _ => None,
    }
}
fn first(g: &mut Game, name: &str) {
    let r = g.pending().cloned().expect("a question");
    let RequestKind::ChooseCards { cards, .. } = &r.kind else { panic!("{:?}", r.kind) };
    let chosen = *cards.iter().find(|&&id| g.cards.get(g.cards.current(g.state.obj(id))).name == name).expect(name);
    g.answer(r.id, r.player, Answer::Cards(vec![chosen])).unwrap();
    g.run();
}

/// The permanents, the test's source left out, in the order of their timestamps.
fn in_order(g: &Game) -> Vec<(PlayerId, &'static str)> {
    let mut all: Vec<&Obj> = g.state.battlefield().iter().map(|&id| g.state.obj(id)).filter(|o| g.cards.get(o.card).name != EFFECTS.name).collect();
    all.sort_by_key(|o| o.timestamp);
    all.into_iter().map(|o| (o.controller, g.cards.get(g.cards.current(o)).name)).collect()
}
fn the(g: &Game, def: &CardDef) -> ObjectId {
    g.state.battlefield().iter().copied().find(|&id| g.cards.get(g.cards.current(g.state.obj(id))).name == def.name).expect(def.name)
}
fn chars(g: &mut Game, def: &CardDef) -> Chars {
    let id = the(g, def);
    cx(g).chars(id)
}

/// CR 613.7m: the active player's are the earlier, then each other player's in turn order, whatever the instruction lists first:
/// here the last player's. One object each, so nobody is asked anything.
#[test]
fn turn_order_is_the_cores_for_cards_and_tokens() {
    for effect in [RETURN, COPY] {
        for active in [P1, P2, P3] {
            let mut g = game();
            g.state.update_turn(|t| t.active = active);
            let defs = [&FOUR, &ONE, &WINGS];
            for (seat, def) in defs.iter().enumerate() {
                bury(&mut g, &[def], PlayerId(seat as u8));
            }
            resolve(&mut g, effect);
            assert_eq!(asked(&g), None);
            let expected: Vec<_> = (0..3).map(|i| (active.0 + i) % 3).map(|seat| (PlayerId(seat), defs[seat as usize].name)).collect();
            assert_eq!(in_order(&g), expected, "effect {effect}, {active:?} active");
        }
    }
}

/// Two that set power and toughness: their controller says which is the earlier, and the later one wins (CR 613.4b, 613.7). The
/// Bear and the Calf enter with them and are in no question, and the order listed is the default.
#[test]
fn the_player_orders_what_conflicts() {
    for effect in [RETURN, COPY] {
        for (earlier, size) in [(&ONE, 4), (&FOUR, 1)] {
            let mut g = game();
            bury(&mut g, &[&BEAR, &FOUR, &CALF, &ONE], P2);
            resolve(&mut g, effect);
            assert_eq!(asked(&g), Some((P2, vec![FOUR.name, ONE.name])));
            first(&mut g, earlier.name);
            assert_eq!(asked(&g), None, "the last of two is not asked about");
            assert_eq!(chars(&mut g, &BEAR).power, Some(size));
            let later = if std::ptr::eq(earlier, &ONE) { &FOUR } else { &ONE };
            assert_eq!(in_order(&g).into_iter().map(|(_, name)| name).collect::<Vec<_>>(), [BEAR.name, earlier.name, CALF.name, later.name]);
        }
    }
}

/// Each player orders their own, the active player first (CR 101.4), and every one of a player's comes before every one of the next.
#[test]
fn each_player_orders_their_own_in_turn_order() {
    let mut g = game();
    g.state.update_turn(|t| t.active = P2);
    for p in [P1, P2, P3] {
        bury(&mut g, &[&FOUR, &ONE], p);
    }
    resolve(&mut g, RETURN);
    for (player, name) in [(P2, &ONE), (P3, &FOUR), (P1, &ONE)] {
        assert_eq!(asked(&g), Some((player, vec![FOUR.name, ONE.name])));
        first(&mut g, name.name);
    }
    assert_eq!(asked(&g), None);
    assert_eq!(in_order(&g), [(P2, ONE.name), (P2, FOUR.name), (P3, FOUR.name), (P3, ONE.name), (P1, ONE.name), (P1, FOUR.name)]);
}

/// Three that conflict are two questions, and two that are the same but for which they are don't have an order of their own: once
/// only they are left, nothing is asked. They are offered while the third can come between them.
#[test]
fn two_that_are_the_same_are_not_ordered_between_them() {
    let mut g = game();
    bury(&mut g, &[&FOUR, &ONE, &FOUR], P1);
    resolve(&mut g, RETURN);
    assert_eq!(asked(&g), Some((P1, vec![FOUR.name, ONE.name, FOUR.name])));
    first(&mut g, FOUR.name);
    assert_eq!(asked(&g), Some((P1, vec![ONE.name, FOUR.name])));
    first(&mut g, ONE.name);
    assert_eq!(asked(&g), None);
    assert_eq!(chars(&mut g, &FOUR).name, FOUR.name);
    assert_eq!(in_order(&g).into_iter().map(|(_, name)| name).collect::<Vec<_>>(), [FOUR.name, ONE.name, FOUR.name]);
    for (effect, defs) in [(RETURN, [&FOUR, &FOUR]), (COPY, [&ONE, &ONE])] {
        let mut g = game();
        bury(&mut g, &defs, P1);
        resolve(&mut g, effect);
        assert_eq!(asked(&g), None);
    }
}

/// Asked: an ability given and taken (CR 613.1f), and what reads an addition, entering with it. Not asked: creatures with no static
/// ability, additions of one kind or another, what acts on its own object alone, and Equipment that acts on nothing until it is
/// attached, which gives it a new timestamp (CR 613.7e).
#[test]
fn what_is_asked_about_and_what_is_not() {
    let asks: [(&[&'static CardDef], bool); 12] = [
        (&[&WINGS, &WEIGHT], true),
        (&[&WINGS, &FLOCK], true),
        (&[&WINGS, &WARDS, &FLOCK], true),
        (&[&FOUR, &VAIN], true),
        // Words that are not known to say it only adds: it may take what the other gives.
        (&[&WINGS, &HUSH], true),
        (&[&WEIGHT, &HAMMER], false),
        (&[&BEAR, &CALF, &STONE], false),
        (&[&WINGS, &WARDS], false),
        (&[&ANTHEM, &CHORUS], false),
        (&[&WINGS, &ANTHEM, &FOUR], false),
        (&[&VAIN, &PROUD], false),
        (&[&HAMMER, &CAPE], false),
    ];
    for (defs, expected) in asks {
        let mut g = game();
        bury(&mut g, defs, P1);
        resolve(&mut g, RETURN);
        assert_eq!(asked(&g).is_some(), expected, "{:?}", defs.iter().map(|d| d.name).collect::<Vec<_>>());
    }
}

/// Two additions are asked about while an older effect reads what they add: it can come to depend on them (CR 613.8a).
#[test]
fn additions_are_asked_about_while_something_older_reads_them() {
    let mut g = game();
    put(&mut g, &FLOCK, P3);
    put(&mut g, &BEAR, P3);
    bury(&mut g, &[&WINGS, &WARDS], P1);
    resolve(&mut g, RETURN);
    assert_eq!(asked(&g), Some((P1, vec![WINGS.name, WARDS.name])));
    first(&mut g, WARDS.name);
    let bear = chars(&mut g, &BEAR);
    assert!([Keyword::Flying, Keyword::Vigilance, Keyword::Haste].into_iter().all(|k| bear.has(k)));
    // One that enters with them reads it as well, and once it is the earliest the two are still asked about.
    let mut g = game();
    put(&mut g, &BEAR, P3);
    bury(&mut g, &[&WINGS, &WARDS, &FLOCK], P1);
    resolve(&mut g, RETURN);
    first(&mut g, FLOCK.name);
    assert_eq!(asked(&g), Some((P1, vec![WINGS.name, WARDS.name])));
}

/// What reads them may be an ability a spell gave something, whatever became of the spell (CR 613.7a), or function in another zone
/// (CR 113.6b).
#[test]
fn an_ability_given_or_in_another_zone_reads_them_too() {
    let mut g = game();
    let stone = put(&mut g, &STONE, P3);
    let (timestamp, ability) = (g.state.timestamp(), AbilityRef::delayed(g.cards.id_of(&LESSON), 0));
    let kind = EffectKind::AddAbility(ability);
    g.state.effect_push(ContinuousEffect { source: stone, controller: P3, timestamp, affected: stone, kind, duration: Duration::Indefinite, words: Words::NONE });
    g.state.see_statics();
    bury(&mut g, &[&WINGS, &WARDS], P1);
    resolve(&mut g, RETURN);
    assert_eq!(asked(&g), Some((P1, vec![WINGS.name, WARDS.name])));

    let mut g = game();
    let elegy = g.state.push_obj(Obj::new(g.cards.id_of(&ELEGY), P3, Zone::exile(P3)));
    g.state.zone_push(Zone::exile(P3), elegy);
    bury(&mut g, &[&WINGS, &WARDS], P1);
    resolve(&mut g, RETURN);
    assert_eq!(asked(&g), Some((P1, vec![WINGS.name, WARDS.name])));
}

/// A permanent that becomes a copy keeps its timestamp (CR 707.4): one that can is ordered with what it could conflict with, and
/// every two that differ are while the game has a card that can make one, wherever it is (here in the libraries).
#[test]
fn what_can_become_a_copy_is_asked_about() {
    for (library, defs, expected) in [
        (&STONE, [&STAGE, &FOUR], true),
        (&STONE, [&STAGE, &BEAR], false),
        (&STONE, [&STAGE, &STAGE], false),
        (&WEAVE, [&BEAR, &CALF], false),
        (&STONE, [&BEAR, &CALF], false),
    ] {
        let mut g = game_of(3, library);
        bury(&mut g, &defs, P1);
        resolve(&mut g, RETURN);
        assert_eq!(asked(&g).is_some(), expected, "{:?}", defs.map(|d| d.name));
    }
    // Something in the game that a Bear and a Calf could each become, one the one and one the other.
    let mut g = game_of(3, &WEAVE);
    bury(&mut g, &[&FOUR], P3);
    bury(&mut g, &[&BEAR, &CALF], P1);
    resolve(&mut g, RETURN);
    assert_eq!(asked(&g), Some((P1, vec![BEAR.name, CALF.name])));
}

/// CR 702.26, 613.8a: what reads two additions is phased out as they enter, and comes back with its older timestamp.
#[test]
fn what_is_phased_out_reads_them_too() {
    let mut g = game();
    let flock = put(&mut g, &FLOCK, P3);
    g.state.zone_remove(Zone::BATTLEFIELD, flock);
    g.state.update_obj(flock, |o| o.zone = Zone::PHASED_OUT);
    g.state.zone_push(Zone::PHASED_OUT, flock);
    bury(&mut g, &[&WINGS, &WARDS], P1);
    resolve(&mut g, RETURN);
    assert_eq!(asked(&g), Some((P1, vec![WINGS.name, WARDS.name])));
}

/// An older effect that outlasted the permanent it came from keeps that one's timestamp (CR 611.3a), and reads them still.
#[test]
fn what_outlasted_its_source_reads_them_too() {
    let mut g = game();
    let source = put(&mut g, &FLOCK, P3);
    let definition = StaticDefinition { card: g.cards.id_of(&FLOCK), index: 0 };
    let kind = EffectKind::RetainedStatic(RetainedStatic { definition, first: definition, by: None, acquired: Acquired::OWN });
    let timestamp = g.state.obj(source).timestamp;
    g.state.zone_remove(Zone::BATTLEFIELD, source);
    g.state.update_obj(source, |o| o.zone = Zone::graveyard(P3));
    g.state.effect_push(ContinuousEffect { source, controller: P3, timestamp, affected: source, kind, duration: Duration::EndOfTurn, words: Words::NONE });
    bury(&mut g, &[&WINGS, &WARDS], P1);
    resolve(&mut g, RETURN);
    assert_eq!(asked(&g), Some((P1, vec![WINGS.name, WARDS.name])));
}

/// What a card of the game can meld into is something a permanent could become a copy of (CR 713.5c, 707.2).
#[test]
fn what_a_card_melds_into_is_counted() {
    for (library, expected) in [(&LEFT, true), (&BEAR, false)] {
        let mut g = game_of(3, library);
        put(&mut g, &WEAVE, P3);
        bury(&mut g, &[&BEAR, &CALF], P1);
        resolve(&mut g, RETURN);
        assert_eq!(asked(&g), expected.then(|| (P1, vec![BEAR.name, CALF.name])), "{}", library.name);
    }
}

/// CR 613.7m: it is who controls them as they enter that counts, not who owns them, for turn order and for who is asked.
#[test]
fn whoever_controls_them_orders_them() {
    let mut g = game();
    g.state.update_turn(|t| t.active = P2);
    for p in [P1, P2, P3] {
        bury(&mut g, &[&FOUR, &ONE], p);
    }
    resolve(&mut g, GIVE_AWAY);
    for player in [P2, P3, P1] {
        assert_eq!(asked(&g), Some((player, vec![FOUR.name, ONE.name])));
        first(&mut g, ONE.name);
    }
    assert_eq!(in_order(&g), [P2, P3, P1].into_iter().flat_map(|p| [(p, ONE.name), (p, FOUR.name)]).collect::<Vec<_>>());
    assert!(g.state.battlefield().iter().map(|&id| g.state.obj(id)).filter(|o| g.cards.get(o.card).name != EFFECTS.name).all(|o| o.controller != o.owner));
}

/// The timestamps of one set have none between them, with a question as without one (CR 613.7m-n).
#[test]
fn the_timestamps_of_one_set_are_one_block() {
    for effect in [RETURN, COPY] {
        let mut g = game();
        bury(&mut g, &[&FOUR, &BEAR, &ONE], P1);
        bury(&mut g, &[&WINGS, &CALF], P2);
        resolve(&mut g, effect);
        first(&mut g, ONE.name);
        let mut stamps: Vec<u32> = g.state.battlefield().iter().map(|&id| g.state.obj(id)).filter(|o| g.cards.get(o.card).name != EFFECTS.name).map(|o| o.timestamp).collect();
        stamps.sort_unstable();
        assert_eq!(stamps.len(), 5);
        assert!(stamps.windows(2).all(|two| two[1] == two[0] + 1), "effect {effect}: {stamps:?}");
    }
}

/// Something older that can become a copy of what gives abilities (CR 707.4, 613.7a): each ability it gives has its holder's
/// timestamp, so a Bear and a Calf are ordered, which nothing but that could tell apart.
#[test]
fn what_could_come_to_give_abilities_is_counted() {
    for (older, expected) in [(&STAGE, true), (&STONE, false)] {
        let mut g = game_of(3, &PATRON);
        put(&mut g, older, P3);
        bury(&mut g, &[&BEAR, &CALF], P1);
        resolve(&mut g, RETURN);
        assert_eq!(asked(&g).is_some(), expected, "{}", older.name);
    }
}

/// An Equipment attached that becomes a copy of another stays attached and keeps its timestamp, so two attached at once are ordered by
/// what either could become; and two that are attached to nothing are not, as attaching them gives each a new one (CR 613.7e).
#[test]
fn what_is_attached_is_ordered_by_what_it_could_become() {
    for (library, expected) in [(&WEAVE, true), (&STONE, false)] {
        let mut g = game_of(3, library);
        bury(&mut g, &[&HAMMER], P3);
        for def in [&BEAR, &CAPE, &CLOAK] {
            put(&mut g, def, P1);
        }
        resolve(&mut g, ATTACH);
        assert_eq!(asked(&g), expected.then(|| (P1, vec![CAPE.name, CLOAK.name])));
    }
    let mut g = game_of(3, &WEAVE);
    bury(&mut g, &[&HAMMER, &CAPE, &CLOAK], P1);
    resolve(&mut g, RETURN);
    assert_eq!(asked(&g), None);
}

/// Face down a permanent has nothing of what it copies (CR 613.2b, 708.2), and turned face up it has a new timestamp (CR 613.7f): two
/// that enter so are not ordered, and the question would say of them that they are two different cards.
#[test]
fn what_enters_face_down_is_not_ordered() {
    let mut g = game_of(3, &WEAVE);
    bury(&mut g, &[&FOUR, &ONE], P1);
    resolve(&mut g, FACE_DOWN);
    assert_eq!(asked(&g), None);
    assert_eq!(g.state.battlefield().iter().filter(|&&id| g.state.obj(id).face_down).count(), 2);
}

/// CR 613.7e, 613.7m: Equipment one instruction attaches to one creature: their controller says which is attached first, and the
/// later decides whether the creature flies. One already there receives no timestamp and is not asked about.
#[test]
fn what_is_attached_together_is_ordered() {
    for (earlier, flying) in [(&HAMMER, true), (&CAPE, false)] {
        let mut g = game();
        for def in [&BEAR, &HAMMER, &CAPE] {
            put(&mut g, def, P1);
        }
        resolve(&mut g, ATTACH);
        assert_eq!(asked(&g), Some((P1, vec![HAMMER.name, CAPE.name])));
        first(&mut g, earlier.name);
        assert_eq!(asked(&g), None);
        assert_eq!(chars(&mut g, &BEAR).has(Keyword::Flying), flying);
    }
    let mut g = game();
    let bear = put(&mut g, &BEAR, P1);
    let hammer = put(&mut g, &HAMMER, P1);
    put(&mut g, &CAPE, P1);
    g.state.update_obj(hammer, |o| o.attached_to = Some(bear));
    resolve(&mut g, ATTACH);
    assert_eq!(asked(&g), None);
    assert!(chars(&mut g, &BEAR).has(Keyword::Flying));
    // Two of one kind are the same, though one was attached to something before and has had a new timestamp since it entered.
    let mut g = game();
    put(&mut g, &BEAR, P1);
    put(&mut g, &HAMMER, P1);
    let moved = put(&mut g, &HAMMER, P1);
    g.state.give_new_timestamp(moved);
    resolve(&mut g, ATTACH);
    assert_eq!(asked(&g), None);
}

/// CR 613.7g, 613.7m, 702.145c: as it becomes night, every permanent with daybound turns over at once, the active player's first, and
/// each player orders their own where what they turn into conflicts.
#[test]
fn what_turns_over_at_nightfall_is_ordered() {
    let mut g = game();
    g.state.update_turn(|t| t.active = P2);
    put(&mut g, &DAY_FOUR, P1);
    put(&mut g, &DAY_FOUR, P2);
    put(&mut g, &DAY_ONE, P2);
    g.state.update_turn(|t| t.day_night = DayNight::Night);
    g.state.frame_push(Frame::new(FrameKind::Settle));
    g.run();
    assert_eq!(asked(&g), Some((P2, vec![DAY_FOUR.name, DAY_ONE.name])));
    first(&mut g, DAY_ONE.name);
    assert_eq!(in_order(&g), [(P2, NIGHT_ONE.name), (P2, NIGHT_FOUR.name), (P1, NIGHT_FOUR.name)]);
}

/// CR 104.3a, 800.4a: a player who concedes as the order is asked leaves before anything enters, and it is asked again of those left.
/// The one asked leaves with theirs.
#[test]
fn a_concession_at_the_question_has_it_asked_again() {
    for effect in [RETURN, COPY] {
        for leaver in [P1, P2, P3] {
            let mut g = game_of(4, &STONE);
            for p in [P1, P2, P3] {
                bury(&mut g, &[&FOUR, &ONE], p);
            }
            resolve(&mut g, effect);
            first(&mut g, ONE.name);
            assert_eq!(asked(&g).map(|(p, _)| p), Some(P2));
            assert!(in_order(&g).is_empty(), "nothing has entered yet");
            g.concede(leaver);
            g.run();
            let left: Vec<PlayerId> = [P1, P2, P3].into_iter().filter(|&p| p != leaver).collect();
            for &p in &left {
                assert_eq!(asked(&g).map(|(p, _)| p), Some(p), "effect {effect}, {leaver:?} left");
                first(&mut g, ONE.name);
            }
            assert_eq!(in_order(&g), left.iter().flat_map(|&p| [(p, ONE.name), (p, FOUR.name)]).collect::<Vec<_>>());
        }
    }
}
