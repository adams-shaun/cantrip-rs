//! Morph, megamorph and disguise as the core does them (CR 702.37, 702.168, 708), over test cards: a card cast face down for
//! {3} is a 2/2 face-down creature spell with no text, no name, no subtypes and no mana cost (with ward {2} for disguise),
//! which only its controller may look at (CR 708.5), resolves into a face-down permanent with the same values, and is
//! revealed if it goes anywhere else (CR 708.9); a face-down permanent that would have morph or disguise face up is turned
//! face up for that cost as a special action any time its controller has priority (CR 702.37e, 702.168d, 116.2b), whatever
//! put it there (CR 701.40c); megamorph's +1/+1 counter only when its megamorph cost turned it up (CR 702.37b, 708.11).

use crate::actions::payable_options;
use crate::{Cx, Game, Setup, resolve};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

static FILLER: CardDef = CardDef { name: "Morph Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// "Flying / Morph {3}{W}": a 4/5 Bird for {4}{W}.
static SKYWARDEN: CardDef = CardDef {
    name: "Morph Test Skywarden",
    cost: mana("{4}{W}"),
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Bird]),
    keywords: Keywords::of(&[Keyword::Flying]),
    power: Some(4),
    toughness: Some(5),
    text: "Flying\nMorph {3}{W}",
    ways: &[face_down_way(WayKind::Morph, Cost::mana(mana("{3}{W}")), "Morph {3}{W}")],
    ..CardDef::BLANK
};

/// Gift of Doom's shape: an Aura with morph.
static DOOM: CardDef = CardDef {
    name: "Morph Test Doom",
    cost: mana("{4}{B}"),
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    text: "Enchant creature\nMorph {B}",
    enchant: Some(target(a_creature)),
    ways: &[face_down_way(WayKind::Morph, Cost::mana(mana("{B}")), "Morph {B}")],
    ..CardDef::BLANK
};
fn a_creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
    t.object().is_some_and(|id| q.obj(id).zone.is(ZoneKind::Battlefield) && q.chars(id).is(CardType::Creature))
}

/// "Megamorph {2}": a 3/3 for {1}{G}{G}.
static GROWER: CardDef = CardDef {
    name: "Morph Test Grower",
    cost: mana("{1}{G}{G}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    text: "Megamorph {2}",
    ways: &[face_down_way(WayKind::Megamorph, Cost::mana(mana("{2}")), "Megamorph {2}")],
    ..CardDef::BLANK
};

/// "Disguise {1}{U}": a 3/2 for {2}{U}.
static MASK: CardDef = CardDef {
    name: "Morph Test Mask",
    cost: mana("{2}{U}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(2),
    text: "Disguise {1}{U}",
    ways: &[face_down_way(WayKind::Disguise, Cost::mana(mana("{1}{U}")), "Disguise {1}{U}")],
    ..CardDef::BLANK
};

/// "Morph—Pay 5 life.": a 3/4 for {3}{B}.
static CUTTHROAT: CardDef = CardDef {
    name: "Morph Test Cutthroat",
    cost: mana("{3}{B}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(4),
    text: "Morph\u{2014}Pay 5 life.",
    ways: &[face_down_way(WayKind::Morph, Cost { life: 5, ..Cost::NONE }, "Morph\u{2014}Pay 5 life.")],
    ..CardDef::BLANK
};

/// "Morph {X}{G}": a 2/2 for {1}{G}.
static SWELLER: CardDef = CardDef {
    name: "Morph Test Sweller",
    cost: mana("{1}{G}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    text: "Morph {X}{G}",
    ways: &[face_down_way(WayKind::Morph, Cost::mana(mana("{X}{G}")), "Morph {X}{G}")],
    ..CardDef::BLANK
};

/// "You may cast Bird spells as though they had flash" (Rattlechains' kind of permission, CR 601.3, 702.8a).
fn bird_you_cast(q: &dyn Query, asker: &Asker, spell: ObjectId, caster: PlayerId) -> bool {
    caster == asker.controller && q.chars(spell).has_subtype(Subtype::Bird)
}
static BIRD_FLASH: CardDef = CardDef {
    name: "Morph Test Bird Flash",
    types: TypeSet::of(&[CardType::Enchantment]),
    flash_rules: &[bird_you_cast],
    ..CardDef::BLANK
};

/// "You may cast creature spells as though they had flash" (Leyline of Anticipation's kind, CR 601.3, 702.8a).
fn creature_you_cast(q: &dyn Query, asker: &Asker, spell: ObjectId, caster: PlayerId) -> bool {
    caster == asker.controller && q.chars(spell).is(CardType::Creature)
}
static CREATURE_FLASH: CardDef = CardDef {
    name: "Morph Test Creature Flash",
    types: TypeSet::of(&[CardType::Enchantment]),
    flash_rules: &[creature_you_cast],
    ..CardDef::BLANK
};

/// "You may cast colorless nonland spells from the top of your library" (Mystic Forge's, CR 601.3).
fn colorless(q: &dyn Query, _: &Asker, card: ObjectId) -> bool {
    q.chars(card).colors.is_empty()
}
static COLORLESS_FROM_TOP: CardDef = CardDef {
    name: "Morph Test Colorless From Top",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::LibraryTopSpells(colorless, None)],
    ..CardDef::BLANK
};

/// "You may cast white spells from the top of your library".
fn white(q: &dyn Query, _: &Asker, card: ObjectId) -> bool {
    q.chars(card).colors.has(Color::White)
}
static WHITE_FROM_TOP: CardDef = CardDef {
    name: "Morph Test White From Top",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::LibraryTopSpells(white, None)],
    ..CardDef::BLANK
};

/// "You may cast creature spells from the top of your library" (Vizier of the Menagerie's), "instant and sorcery spells"
/// (Johann, Apprentice Sorcerer's), and "you may play lands from the top of your library" (Augur of Autumn's).
fn creature_spell(q: &dyn Query, _: &Asker, card: ObjectId) -> bool {
    q.chars(card).is(CardType::Creature)
}
fn instant_or_sorcery_spell(q: &dyn Query, _: &Asker, card: ObjectId) -> bool {
    q.chars(card).is(CardType::Instant) || q.chars(card).is(CardType::Sorcery)
}
static CREATURE_FROM_TOP: CardDef = CardDef {
    name: "Morph Test Creature From Top",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::LibraryTopSpells(creature_spell, None)],
    ..CardDef::BLANK
};
static INSTANT_FROM_TOP: CardDef = CardDef {
    name: "Morph Test Instant From Top",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::LibraryTopSpells(instant_or_sorcery_spell, None)],
    ..CardDef::BLANK
};
static LANDS_FROM_TOP: CardDef = CardDef {
    name: "Morph Test Lands From Top",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::LibraryTopLands],
    ..CardDef::BLANK
};

/// "Morph {2}": a land (Zoetic Cavern's).
static CAVERN: CardDef = CardDef {
    name: "Morph Test Cavern",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    text: "Morph {2}",
    ways: &[face_down_way(WayKind::Morph, Cost::mana(mana("{2}")), "Morph {2}")],
    ..CardDef::BLANK
};

/// "White spells can't be cast."
fn no_white(q: &dyn Query, _: &Asker, _: PlayerId, spell: ObjectId) -> bool {
    !q.chars(spell).colors.has(Color::White)
}
static NO_WHITE: CardDef = CardDef { name: "Morph Test No White", types: TypeSet::of(&[CardType::Enchantment]), spell_rules: &[no_white], ..CardDef::BLANK };

/// "Colorless spells can't be cast."
fn no_colorless(q: &dyn Query, _: &Asker, _: PlayerId, spell: ObjectId) -> bool {
    !q.chars(spell).colors.is_empty()
}
static NO_COLORLESS: CardDef =
    CardDef { name: "Morph Test No Colorless", types: TypeSet::of(&[CardType::Enchantment]), spell_rules: &[no_colorless], ..CardDef::BLANK };

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// A sorcery whose resolution stands in for an effect that lets you cast a card (CR 608.2g).
static CASTER: CardDef = CardDef { name: "Morph Test Caster", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], nothing), ..CardDef::BLANK };

/// "You may cast creature spells without paying their mana costs."
fn creature_spell_you_cast(q: &dyn Query, asker: &Asker, spell: ObjectId, player: PlayerId) -> bool {
    player == asker.controller && q.chars(spell).is(CardType::Creature)
}
static PRAYERS: CardDef = CardDef {
    name: "Morph Test Prayers",
    types: TypeSet::of(&[CardType::Enchantment]),
    spell_alternatives: &[SpellAlternative { text: "Without paying its mana cost", applies: creature_spell_you_cast, cost: InsteadOfManaCost::WithoutPaying, flash: false, kind: WayKind::Other }],
    ..CardDef::BLANK
};

/// "Split second".
static HUSH: CardDef = CardDef {
    name: "Morph Test Hush",
    types: TypeSet::of(&[CardType::Instant]),
    keywords: Keywords::of(&[Keyword::SplitSecond]),
    spell: spell(&[], nothing),
    ..CardDef::BLANK
};

/// A vanilla 2/2 creature card for {1}: no morph.
static BEAR: CardDef = CardDef {
    name: "Morph Test Bear",
    cost: generic(1),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

/// "As this creature is turned face up, put four +1/+1 counters on it." (CR 708.11): Bubble Smuggler's.
fn four_counters(g: &mut dyn cantrip_api::Game, asker: &Asker) {
    g.add_counters(asker.source, CounterKind::PlusOne, 4);
}

/// A 2/1 with disguise {1}{U} and that ability.
static BUBBLER: CardDef = CardDef {
    name: "Morph Test Bubbler",
    cost: mana("{1}{U}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(1),
    text: "Disguise {1}{U}\nAs this creature is turned face up, put four +1/+1 counters on it.",
    ways: &[face_down_way(WayKind::Disguise, Cost::mana(mana("{1}{U}")), "Disguise {1}{U}")],
    as_turned_face_up: Some(four_counters),
    ..CardDef::BLANK
};

fn creature(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature)
}

/// "All creatures lose all abilities" (Humility's, Dress Down's).
static HUMBLER: CardDef = CardDef {
    name: "Morph Test Humbler",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[loses_all_abilities(creature, "")],
    ..CardDef::BLANK
};

/// "As long as enchanted creature is face down, it can't be turned face up" (Unable to Scream's): a rule of the Aura's, true
/// of the permanent it is attached to (CR 101.2, 708.7).
fn attached(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.obj(asker.source).attached_to == Some(id)
}
static SHROUDER: CardDef = CardDef {
    name: "Morph Test Shrouder",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    face_up_bans: &[attached],
    ..CardDef::BLANK
};

/// "Permanents your opponents control can't be turned face up during your turn" (Karlov Watchdog's).
fn opponents_during_your_turn(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.state().turn.active == asker.controller && q.obj(id).controller != asker.controller
}
static WATCHER: CardDef = CardDef {
    name: "Morph Test Watcher",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    face_up_bans: &[opponents_during_your_turn],
    ..CardDef::BLANK
};

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// Your main phase with priority and an empty stack.
fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &SKYWARDEN, &GROWER, &MASK, &CUTTHROAT, &SWELLER, &BIRD_FLASH, &CREATURE_FLASH, &COLORLESS_FROM_TOP, &WHITE_FROM_TOP, &CREATURE_FROM_TOP, &INSTANT_FROM_TOP, &LANDS_FROM_TOP, &CAVERN, &HUSH, &PRAYERS, &NO_WHITE, &NO_COLORLESS, &CASTER, &BEAR, &HUMBLER, &SHROUDER, &WATCHER, &BUBBLER, &REDUCER, &DOOM])));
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
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_push(zone, id);
    id
}

/// `n` of `mana` in your pool, from nothing in particular; a priority already offered is offered again, with it.
fn add(g: &mut Game, mana: Mana, n: u32) {
    let source = g.state.zone(Zone::library(YOU))[0];
    g.state.add_mana(YOU, mana, n, source, None, ManaLasts::Step, false);
    reoffer(g);
}

/// Has the waiting priority offered again, of the position as the test changed it.
fn reoffer(g: &mut Game) {
    if let Some(at) = g.state.agenda.len().checked_sub(1)
        && g.state.agenda[at].pending.as_ref().is_some_and(|r| matches!(r.kind, RequestKind::Priority { .. }))
    {
        g.state.update_frame(at, |f| f.pending = None);
    }
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

fn options(g: &mut Game) -> Vec<ActionOption> {
    match next(g).kind {
        RequestKind::Priority { options } => options.into_iter().filter(|o| o.looks.worth_trying()).collect(),
        other => panic!("expected priority, got {other:?}"),
    }
}

/// The option to cast `card` face down by its first way (morph, megamorph or disguise), if it is offered.
fn face_down_cast(g: &mut Game, card: ObjectId) -> Option<ActionOption> {
    options(g).into_iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == 1)
}

/// The option to turn `permanent` face up `by` that special action, if it is offered.
fn turn_up_option(g: &mut Game, permanent: ObjectId, by: TurnUp) -> Option<ActionOption> {
    let chars = g.chars(permanent);
    options(g).into_iter().find(|o| {
        o.kind == ActionKind::ActivateAbility && o.source == Some(permanent) && chars.abilities().nth(o.index as usize).and_then(|a| g.cards.turn_up(a)) == Some(by)
    })
}

/// Takes `option` and pays for it from the pool, giving back the next question.
fn take(g: &mut Game, option: &ActionOption) -> Request {
    let r = next(g);
    g.answer(r.id, r.player, Answer::Act(Action::of(option))).expect("a legal answer");
    loop {
        let r = next(g);
        let RequestKind::PayCosts { options, .. } = &r.kind else { return r };
        let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("the pool pays").clone();
        g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
    }
}

/// Casts `card` face down, paying {3} from the pool; the spell.
fn cast_face_down(g: &mut Game, card: ObjectId) -> ObjectId {
    let option = face_down_cast(g, card).expect("casting it face down is offered");
    take(g, &option);
    let spell = g.state.stack.last().expect("the spell is on the stack").object;
    assert_eq!(g.state.obj(card).became, Some(spell));
    spell
}

/// Passes priority until the stack is empty.
fn resolve_all(g: &mut Game) {
    while !g.state.stack.is_empty() {
        let r = next(g);
        assert!(matches!(r.kind, RequestKind::Priority { .. }), "unexpected {:?}", r.kind);
        g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
    }
    g.run();
}

/// What a face-down spell or permanent is (CR 708.2a): a nameless 2/2 creature with no subtypes, no color, no keywords
/// and no mana cost.
fn assert_face_down_values(g: &Game, id: ObjectId) {
    let c = g.chars(id);
    assert!(g.state.obj(id).face_down);
    assert_eq!(c.name, "");
    assert_eq!((c.power, c.toughness), (Some(2), Some(2)));
    assert!(c.is(CardType::Creature));
    assert_eq!(c.types, TypeSet::of(&[CardType::Creature]));
    assert_eq!(c.subtypes, SubtypeSet::NONE);
    assert!(c.colors.is_empty());
    assert_eq!(c.keywords, Keywords::NONE);
    assert_eq!(Query::mana_value(g, id), 0);
}

fn has_ward(g: &Game, id: ObjectId) -> bool {
    g.chars(id).abilities().any(|a| matches!(g.cards.ability(a), AbilityDef::Triggered(t) if t.ward))
}

/// CR 702.37a, 702.37c, 708.4: cast for {3} rather than its mana cost, two mana does not pay it; on the stack it is a 2/2
/// face-down creature spell with no text, no name, no subtypes and no mana cost, under its caster.
#[test]
fn a_card_cast_by_morph_is_a_nameless_two_two_face_down_creature_spell_for_three() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add(&mut g, Mana::C, 2);
    assert!(face_down_cast(&mut g, card).is_none(), "{{2}} does not pay {{3}}");
    add(&mut g, Mana::C, 1);
    let spell = cast_face_down(&mut g, card);
    assert_eq!(g.state.player(YOU).pool.total(), 0, "it cost exactly {{3}}");
    assert!(g.state.obj(spell).zone.is(ZoneKind::Stack));
    assert_eq!(g.state.obj(spell).controller, YOU);
    assert_face_down_values(&g, spell);
    assert_eq!(g.chars(spell).card, g.cards.id_of(&intrinsic::MORPHED));
    // CR 708.7: a spell can't be turned face up.
    add(&mut g, Mana::W, 4);
    assert!(turn_up_option(&mut g, spell, TurnUp::Morph).is_none());
}

/// CR 708.5: you may look at a face-down spell you control; an opponent may not.
#[test]
fn only_its_controller_may_look_at_a_face_down_spell() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    assert!(!crate::hidden_from(&g.state, YOU, spell));
    assert!(crate::hidden_from(&g.state, THEM, spell));
}

/// CR 702.37c, 708.3: it resolves into a face-down permanent with the same characteristics, which entered face down.
#[test]
fn a_face_down_spell_resolves_into_a_face_down_permanent() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    assert!(g.state.obj(permanent).zone.is(ZoneKind::Battlefield));
    assert_face_down_values(&g, permanent);
    assert!(!crate::hidden_from(&g.state, YOU, permanent));
    assert!(crate::hidden_from(&g.state, THEM, permanent));
    assert!(g.log.iter().any(|r| matches!(r.event, Event::EnteredFaceDown { permanent: p, .. } if p == permanent)));
}

/// CR 702.37e: turned face up for exactly its morph cost, {3}{W} - not for {2}{W} - as a special action of its controller's
/// with priority, it is the card it is (CR 708.8).
#[test]
fn a_morph_is_turned_face_up_for_its_morph_cost_by_its_controller() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    add(&mut g, Mana::W, 1);
    add(&mut g, Mana::C, 2);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Morph).is_none(), "{{2}}{{W}} does not pay {{3}}{{W}}");
    // Never for its mana cost: it was cast face down, not manifested (CR 701.40b).
    add(&mut g, Mana::W, 4);
    assert!(turn_up_option(&mut g, permanent, TurnUp::ManaCost).is_none());
    // Only its controller, with priority, may (CR 702.37e).
    assert!(!payable_options(&mut cx(&mut g), THEM).iter().any(|o| o.source == Some(permanent)));
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    add(&mut g, Mana::W, 1);
    add(&mut g, Mana::C, 3);
    let option = turn_up_option(&mut g, permanent, TurnUp::Morph).expect("turning it face up is offered");
    let r = take(&mut g, &option);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "a special action leaves its player priority");
    assert!(g.state.stack.is_empty(), "a special action doesn't use the stack");
    assert_eq!(g.state.player(YOU).pool.total(), 0, "it cost exactly {{3}}{{W}}");
    assert!(!g.state.obj(permanent).face_down);
    let c = g.chars(permanent);
    assert_eq!((c.name, c.power, c.toughness), ("Morph Test Skywarden", Some(4), Some(5)));
    assert!(c.has(Keyword::Flying));
    assert_eq!(g.state.obj(permanent).counters(CounterKind::PlusOne), 0, "morph puts no counter");
    assert!(g.log.iter().any(|r| matches!(r.event, Event::TurnedFaceUp { permanent: p, player } if p == permanent && player == YOU)));
}

/// CR 702.37b, 708.11: turned face up for its megamorph cost it gets a +1/+1 counter as it is turned face up.
#[test]
fn a_megamorph_turned_up_for_its_megamorph_cost_gets_a_counter() {
    let mut g = game();
    let card = put(&mut g, &GROWER, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    add(&mut g, Mana::C, 2);
    let option = turn_up_option(&mut g, permanent, TurnUp::Morph).expect("turning it face up is offered");
    take(&mut g, &option);
    assert!(!g.state.obj(permanent).face_down);
    assert_eq!(g.state.obj(permanent).counters(CounterKind::PlusOne), 1);
    assert_eq!((g.chars(permanent).power, g.chars(permanent).toughness), (Some(4), Some(4)));
    // The counter is on it as it is turned face up (CR 708.11): put before the turning up is recorded.
    let put_at = g.log.iter().position(|r| matches!(r.event, Event::CountersPut { object, .. } if object == permanent)).expect("the counter");
    let up_at = g.log.iter().position(|r| matches!(r.event, Event::TurnedFaceUp { permanent: p, .. } if p == permanent)).expect("turned up");
    assert!(put_at < up_at);
}

/// CR 708.11: "As this permanent is turned face up" is applied while it is turned up, by the special action or by an effect, so
/// what triggers on its being turned up sees the counters; a permanent that has lost all its abilities (CR 613.1f) has none.
#[test]
fn an_as_turned_face_up_ability_is_applied_as_it_is_turned_up_by_any_means() {
    let mut g = game();
    let card = put(&mut g, &BUBBLER, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    assert_eq!(g.state.obj(permanent).counters(CounterKind::PlusOne), 0, "face down it has no abilities");
    add(&mut g, Mana::U, 1);
    add(&mut g, Mana::C, 1);
    let option = turn_up_option(&mut g, permanent, TurnUp::Disguise).expect("turning it face up is offered");
    take(&mut g, &option);
    assert_eq!(g.state.obj(permanent).counters(CounterKind::PlusOne), 4);
    assert_eq!((g.chars(permanent).power, g.chars(permanent).toughness), (Some(6), Some(5)));
    let put_at = g.log.iter().position(|r| matches!(r.event, Event::CountersPut { object, .. } if object == permanent)).expect("the counters");
    let up_at = g.log.iter().position(|r| matches!(r.event, Event::TurnedFaceUp { permanent: p, .. } if p == permanent)).expect("turned up");
    assert!(put_at < up_at, "put as it is turned up, not afterward");
    // Manifested, then turned up by an effect: the ability counts the same.
    let manifested = manifest(&mut g, &BUBBLER);
    crate::ops::turn_face_up(&mut cx(&mut g), manifested, YOU);
    assert_eq!(g.state.obj(manifested).counters(CounterKind::PlusOne), 4);
    // Losing all abilities, it would have none face up (CR 708.11, 613.1f).
    let silenced = manifest(&mut g, &BUBBLER);
    loses_all_abilities_now(&mut g, silenced);
    crate::ops::turn_face_up(&mut cx(&mut g), silenced, YOU);
    assert!(!g.state.obj(silenced).face_down);
    assert_eq!(g.state.obj(silenced).counters(CounterKind::PlusOne), 0);
}

/// CR 701.40b-c, 702.37b: a manifested megamorph card turned face up for its mana cost gets no counter; turned face up for
/// its megamorph cost, it does.
#[test]
fn a_manifested_megamorph_gets_its_counter_only_when_its_megamorph_cost_turns_it_up() {
    for (by, pool, counters) in [(TurnUp::ManaCost, &[Mana::C, Mana::G, Mana::G][..], 0), (TurnUp::Morph, &[Mana::C, Mana::C][..], 1)] {
        let mut g = game();
        let card = put(&mut g, &GROWER, Zone::library(YOU));
        let manifested = cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(&mut g), card, YOU, FaceDown::Manifested, false)
            .expect("nothing is asked")
            .expect("it enters face down");
        for &m in pool {
            add(&mut g, m, 1);
        }
        let option = turn_up_option(&mut g, manifested, by).expect("turning it face up is offered");
        take(&mut g, &option);
        assert!(!g.state.obj(manifested).face_down);
        assert_eq!(g.state.obj(manifested).counters(CounterKind::PlusOne), counters, "turned up by {by:?}");
        assert_eq!(g.state.player(YOU).pool.total(), 0);
    }
}

/// CR 701.40c: a manifested card with morph may be turned face up for its morph cost as well as for its mana cost.
#[test]
fn a_manifested_card_with_morph_is_turned_face_up_for_its_morph_cost() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::library(YOU));
    let manifested = cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(&mut g), card, YOU, FaceDown::Manifested, false)
        .expect("nothing is asked")
        .expect("it enters face down");
    add(&mut g, Mana::W, 1);
    add(&mut g, Mana::C, 3);
    // {3}{W} pays its morph cost and not its mana cost, {4}{W}.
    assert!(turn_up_option(&mut g, manifested, TurnUp::ManaCost).is_none());
    let option = turn_up_option(&mut g, manifested, TurnUp::Morph).expect("its morph cost is offered");
    take(&mut g, &option);
    assert!(!g.state.obj(manifested).face_down);
    assert_eq!(g.chars(manifested).name, "Morph Test Skywarden");
    assert_eq!(g.state.player(YOU).pool.total(), 0);
}

/// CR 702.168a-b, 702.168d: cast by disguise it is a 2/2 with ward {2} on the stack and on the battlefield, and turned face
/// up for its disguise cost it has no ward.
#[test]
fn a_disguised_card_has_ward_two_face_down_and_none_face_up() {
    let mut g = game();
    let card = put(&mut g, &MASK, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    assert_face_down_values(&g, spell);
    assert!(has_ward(&g, spell));
    assert_eq!(g.chars(spell).card, g.cards.id_of(&intrinsic::DISGUISED));
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    assert_face_down_values(&g, permanent);
    assert!(has_ward(&g, permanent));
    add(&mut g, Mana::U, 1);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Disguise).is_none(), "{{U}} does not pay {{1}}{{U}}");
    add(&mut g, Mana::C, 1);
    let option = turn_up_option(&mut g, permanent, TurnUp::Disguise).expect("its disguise cost is offered");
    take(&mut g, &option);
    assert!(!g.state.obj(permanent).face_down);
    assert_eq!(g.chars(permanent).name, "Morph Test Mask");
    assert!(!has_ward(&g, permanent));
}

/// CR 708.9: a face-down spell countered goes to its owner's graveyard face up, revealed to all players.
#[test]
fn a_countered_face_down_spell_is_revealed_and_goes_to_the_graveyard() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve::counter(&mut cx(&mut g), spell);
    let gone = g.state.obj(spell).became.expect("it left the stack");
    assert!(g.state.obj(gone).zone.is(ZoneKind::Graveyard));
    assert!(!g.state.obj(gone).face_down);
    assert_eq!(g.chars(gone).name, "Morph Test Skywarden");
    assert!(!crate::hidden_from(&g.state, THEM, gone));
    assert!(g.log.iter().any(|r| matches!(r.event, Event::Revealed { player, card } if player == YOU && card == gone)));
}

/// CR 702.37e, 118.3: a morph cost that is not mana - "Pay 5 life" - is paid as a cost is, and not offered to a player who
/// can't pay it.
#[test]
fn a_morph_cost_of_life_is_paid_in_life() {
    let mut g = game();
    let card = put(&mut g, &CUTTHROAT, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    g.state.update_player(YOU, |p| p.life = 4);
    reoffer(&mut g);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Morph).is_none(), "4 life does not pay 5");
    g.state.update_player(YOU, |p| p.life = 20);
    reoffer(&mut g);
    let option = turn_up_option(&mut g, permanent, TurnUp::Morph).expect("its morph cost is offered");
    take(&mut g, &option);
    assert!(!g.state.obj(permanent).face_down);
    assert_eq!(g.state.player(YOU).life, 15);
}

/// CR 707.2, 707.10, 708.2: a copy of a face-down spell (Double Major's) copies the face-down values and not the face-down
/// status: a face-up nameless 2/2 spell every player sees as that, which becomes a face-up nameless 2/2 token that can't be
/// turned face up (the Clone example of CR 707.2) - never a copy of the card behind it.
#[test]
fn a_copy_of_a_face_down_spell_is_a_face_up_nameless_two_two() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    let copy = crate::ops::copy_spell(&mut cx(&mut g), spell, THEM, false).expect("nothing is asked").expect("it is copied");
    assert!(!g.state.obj(copy).face_down);
    assert!(!crate::hidden_from(&g.state, YOU, copy) && !crate::hidden_from(&g.state, THEM, copy));
    let c = g.chars(copy);
    assert_eq!((c.name, c.power, c.toughness), ("", Some(2), Some(2)));
    reoffer(&mut g);
    resolve_all(&mut g);
    let theirs: Vec<ObjectId> = g.state.zone(Zone::BATTLEFIELD).iter().copied().filter(|&id| g.state.obj(id).controller == THEM).collect();
    let [token] = theirs[..] else { panic!("one token: {theirs:?}") };
    assert!(g.state.obj(token).token && !g.state.obj(token).face_down);
    let c = g.chars(token);
    assert_eq!((c.name, c.power, c.toughness), ("", Some(2), Some(2)));
    assert_eq!(c.keywords, Keywords::NONE);
    // It is face up: no morph cost turns it up (CR 707.2's Clone).
    g.state.update_turn(|t| t.priority = THEM);
    assert!(!payable_options(&mut cx(&mut g), THEM).iter().any(|o| o.source == Some(token) && o.kind == ActionKind::ActivateAbility));
}

/// CR 707.12, 702.37c, 708.4, 707.10f: a copy of a card that is cast face down by its morph (Kaervek, the Punisher's) is a
/// face-down spell, and becomes a face-down token: a nameless 2/2 that entered face down, only its controller may look at and
/// its morph cost turns up - apart from the copy of a face-down spell, above, which is face up.
#[test]
fn a_copy_of_a_card_cast_face_down_becomes_a_face_down_token() {
    let (g, token) = face_down_copy_resolved(&SKYWARDEN);
    assert_face_down_values(&g, token);
    assert!(g.state.obj(token).token && !g.state.obj(token).card_copy);
    assert!(g.log.iter().any(|r| matches!(r.event, Event::EnteredFaceDown { permanent, controller: YOU } if permanent == token)));
    assert!(!crate::hidden_from(&g.state, YOU, token) && crate::hidden_from(&g.state, THEM, token));
    let mut g = g;
    add(&mut g, Mana::W, 4);
    let up = turn_up_option(&mut g, token, TurnUp::Morph).expect("its morph cost turns it up");
    take(&mut g, &up);
    let c = g.chars(token);
    assert_eq!((c.name, c.power, c.toughness), ("Morph Test Skywarden", Some(4), Some(5)));
}

/// CR 708.3, 708.2a: an Aura card's copy cast face down is a creature spell that targets nothing, and enters as the face-down
/// creature it is, attached to nothing and asked nothing.
#[test]
fn a_copy_of_an_aura_cast_face_down_enters_as_the_face_down_creature_it_is() {
    let (g, token) = face_down_copy_resolved(&DOOM);
    assert_face_down_values(&g, token);
    assert!(g.state.obj(token).attached_to.is_none());
}

/// CR 702.37b, 702.37e: a face-down token of a card cast by its megamorph turns up for that cost with the +1/+1 counter.
#[test]
fn a_face_down_token_cast_by_megamorph_turns_up_with_its_counter() {
    let (mut g, token) = face_down_copy_resolved(&GROWER);
    add(&mut g, Mana::C, 2);
    let up = turn_up_option(&mut g, token, TurnUp::Morph).expect("its megamorph cost turns it up");
    take(&mut g, &up);
    assert_eq!(g.state.obj(token).counters(CounterKind::PlusOne), 1);
    assert_eq!((g.chars(token).name, g.chars(token).power, g.chars(token).toughness), ("Morph Test Grower", Some(4), Some(4)));
}

/// CR 708.2, 708.10: a face-down token that becomes a copy of a creature until end of turn stays the face-down 2/2, with no morph
/// cost to turn it up for while it is that creature underneath; once the copying ends it is the card it was cast as again.
#[test]
fn a_face_down_token_that_was_a_copy_for_a_turn_turns_up_as_the_card_it_was_cast_as() {
    let (mut g, token) = face_down_copy_resolved(&SKYWARDEN);
    let bear = Copiable::of(g.cards.id_of(&BEAR));
    cantrip_api::Game::become_copy(&mut cx(&mut g), token, token, bear, Duration::EndOfTurn);
    assert_face_down_values(&g, token);
    add(&mut g, Mana::W, 4);
    assert!(turn_up_option(&mut g, token, TurnUp::Morph).is_none(), "the creature it is a copy of has no morph");
    g.state.effects_retain(|e| !matches!(e.kind, EffectKind::RestoreCopy(_)));
    reoffer(&mut g);
    assert_face_down_values(&g, token);
    let up = turn_up_option(&mut g, token, TurnUp::Morph).expect("its morph cost turns it up again");
    take(&mut g, &up);
    assert_eq!((g.chars(token).name, g.chars(token).power, g.chars(token).toughness), ("Morph Test Skywarden", Some(4), Some(5)));
}

/// CR 707.2, 708.2, 708.10: what copies a face-down token copies its face-down values, and is itself face up.
#[test]
fn a_token_copy_of_a_face_down_token_is_a_face_up_nameless_two_two() {
    let (mut g, token) = face_down_copy_resolved(&SKYWARDEN);
    let made = cantrip_api::Game::create_token_copies(&mut cx(&mut g), token, YOU, 1).expect("nothing is asked");
    let c = g.chars(made[0]);
    assert!(!g.state.obj(made[0]).face_down);
    assert_eq!((c.name, c.power, c.toughness, c.keywords), ("", Some(2), Some(2), Keywords::NONE));
}

/// Casts `def` face down and resolves it as the cast copy of a card it would be had an effect made it (CR 707.12): the token.
fn face_down_copy_resolved(def: &'static CardDef) -> (Game, ObjectId) {
    let mut g = game();
    let card = put(&mut g, def, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    g.state.update_obj(spell, |o| o.card_copy = true);
    reoffer(&mut g);
    resolve_all(&mut g);
    let there: Vec<ObjectId> = g.state.zone(Zone::BATTLEFIELD).to_vec();
    let [token] = there[..] else { panic!("one token: {there:?}") };
    (g, token)
}

/// CR 702.37e-f, 107.3a: an X in a morph cost is announced as the special action is taken, paid as that much generic mana,
/// and kept on the permanent for its other abilities to read.
#[test]
fn an_x_in_a_morph_cost_is_announced_paid_and_kept() {
    let mut g = game();
    let card = put(&mut g, &SWELLER, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    add(&mut g, Mana::G, 1);
    add(&mut g, Mana::C, 3);
    let option = turn_up_option(&mut g, permanent, TurnUp::Morph).expect("turning it face up is offered");
    let r = next(&mut g);
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    let mut announced = false;
    loop {
        let r = next(&mut g);
        let RequestKind::PayCosts { options, announcing, .. } = &r.kind else { break };
        if *announcing {
            g.answer(r.id, r.player, Answer::Announce(2)).expect("X = 2 is legal");
            announced = true;
            continue;
        }
        let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("the pool pays").clone();
        g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
    }
    assert!(announced, "X is announced");
    assert!(!g.state.obj(permanent).face_down);
    assert_eq!(g.state.player(YOU).pool.total(), 1, "X = 2 paid {{2}}{{G}} of the four");
    assert_eq!(g.state.obj(permanent).x, 2, "the X chosen is kept (CR 702.37f)");
}

/// CR 708.9: a face-down permanent - cast face down or manifested - that leaves the battlefield is revealed by its owner as
/// it moves, and arrives face up.
#[test]
fn a_face_down_permanent_that_leaves_the_battlefield_is_revealed() {
    for manifest in [false, true] {
        let mut g = game();
        let permanent = if manifest {
            let card = put(&mut g, &SKYWARDEN, Zone::library(YOU));
            cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(&mut g), card, YOU, FaceDown::Manifested, false)
                .expect("nothing is asked")
                .expect("it enters face down")
        } else {
            let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
            add(&mut g, Mana::C, 3);
            let spell = cast_face_down(&mut g, card);
            resolve_all(&mut g);
            g.state.obj(spell).became.expect("it resolved")
        };
        crate::ops::move_to(&mut cx(&mut g), permanent, Zone::graveyard(YOU));
        let gone = g.state.obj(permanent).became.expect("it left the battlefield");
        assert!(!g.state.obj(gone).face_down, "manifested: {manifest}");
        assert!(!crate::hidden_from(&g.state, THEM, gone));
        assert!(g.log.iter().any(|r| matches!(r.event, Event::Revealed { player, card } if player == YOU && card == gone)), "manifested: {manifest}");
    }
}

/// CR 702.37c, 708.4, 307.1: cast face down it is a creature spell with no text, cast when a sorcery could be: not with
/// another spell on the stack. A permission to cast spells as though they had flash is judged on the face-down spell
/// (CR 601.3e): one for Bird spells, which the card is, gives it none - the card's own cast still has it - and one for
/// creature spells does.
#[test]
fn a_face_down_cast_has_the_speed_of_the_face_down_spell() {
    // (permission, the face-down cast offered with a spell on the stack, the card's own cast offered then)
    for (permission, face_down, own) in [(None, false, false), (Some(&BIRD_FLASH), false, true), (Some(&CREATURE_FLASH), true, true)] {
        let mut g = game();
        if let Some(p) = permission {
            put(&mut g, p, Zone::BATTLEFIELD);
        }
        let first = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
        let second = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
        add(&mut g, Mana::C, 3);
        cast_face_down(&mut g, first);
        add(&mut g, Mana::C, 4);
        add(&mut g, Mana::W, 1);
        let offered = options(&mut g);
        let cast = |index: u8| offered.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(second) && o.index == index);
        assert_eq!(cast(1), face_down, "face down, {:?}", permission.map(|p| p.name));
        assert_eq!(cast(0), own, "its own cast, {:?}", permission.map(|p| p.name));
    }
}

/// CR 601.3e, 702.37c, 708.4: a permission to cast spells of some kind is judged on the face-down spell a morph casts: Mystic
/// Forge's "colorless nonland spells from the top of your library" lets the white card on top be cast face down, a
/// colorless 2/2, and not for its mana cost; one for white spells the other way about.
#[test]
fn a_permission_is_judged_on_the_face_down_spell() {
    // (permission, the face-down cast offered, the card's own cast offered)
    for (permission, face_down, own) in [(&COLORLESS_FROM_TOP, true, false), (&WHITE_FROM_TOP, false, true)] {
        let mut g = game();
        put(&mut g, permission, Zone::BATTLEFIELD);
        let card = g.state.push_obj(Obj::new(g.cards.id_of(&SKYWARDEN), YOU, Zone::library(YOU)));
        g.state.zone_insert(Zone::library(YOU), 0, card);
        add(&mut g, Mana::W, 1);
        add(&mut g, Mana::C, 4);
        let offered = options(&mut g);
        let cast = |index: u8| offered.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == index);
        assert_eq!(cast(1), face_down, "face down, under {}", permission.name);
        assert_eq!(cast(0), own, "for its mana cost, under {}", permission.name);
    }
}

/// CR 601.3e, 305.1, 708.2a, 708.4: a land card with morph on top of the library is offered by each permission for what it
/// lets be done with it, as itself: a permission for creature spells casts it face down, one for lands plays it, both at once
/// offer both, and one for spells the face-down 2/2 is not (white, an instant) or a land with no such way nothing. It is never
/// cast as the land it is, and not face down where its {3} can't be paid.
#[test]
fn a_land_on_top_of_the_library_is_offered_as_what_each_permission_allows() {
    // (permissions, the card on top, mana, the face-down cast offered, the land play offered)
    for (permissions, top, mana, face_down, played) in [
        (&[&CREATURE_FROM_TOP][..], &CAVERN, 3, true, false),
        (&[&COLORLESS_FROM_TOP][..], &CAVERN, 3, true, false),
        (&[&LANDS_FROM_TOP][..], &CAVERN, 3, false, true),
        (&[&CREATURE_FROM_TOP, &LANDS_FROM_TOP][..], &CAVERN, 3, true, true),
        (&[&CREATURE_FROM_TOP, &LANDS_FROM_TOP][..], &CAVERN, 2, false, true),
        (&[&CREATURE_FROM_TOP, &LANDS_FROM_TOP][..], &FILLER, 3, false, true),
        (&[&WHITE_FROM_TOP, &INSTANT_FROM_TOP][..], &CAVERN, 3, false, false),
    ] {
        let mut g = game();
        for &permission in permissions {
            put(&mut g, permission, Zone::BATTLEFIELD);
        }
        let card = g.state.push_obj(Obj::new(g.cards.id_of(top), YOU, Zone::library(YOU)));
        g.state.zone_insert(Zone::library(YOU), 0, card);
        add(&mut g, Mana::C, mana);
        let offered: Vec<(ActionKind, u8)> = options(&mut g).iter().filter(|o| o.source == Some(card)).map(|o| (o.kind, o.index)).collect();
        let mut expected = Vec::new();
        if played {
            expected.push((ActionKind::PlayLand, 0));
        }
        if face_down {
            expected.push((ActionKind::CastSpell, 1));
        }
        for action in &expected {
            assert!(offered.contains(action), "{action:?} of {} with {mana} mana under {:?}", top.name, permissions.iter().map(|p| p.name).collect::<Vec<_>>());
        }
        assert_eq!(offered.len(), expected.len(), "{offered:?} of {} with {mana} mana under {:?}", top.name, permissions.iter().map(|p| p.name).collect::<Vec<_>>());
    }
}

/// CR 601.3e, 702.37c, 708.4, 118.9a: as an effect has a card cast for its own costs, its morph is a way of its own, judged as
/// the face-down spell: the only one of a land card, beside the card itself for a creature card, with a mana value of 0 and the
/// characteristics of a nameless 2/2. Cast without paying its mana cost, or for another cost, it has none. One that has to be
/// cast if able has only those that could be paid for.
#[test]
fn a_cast_as_an_effect_resolves_has_the_face_down_way_apart_and_only_for_the_cards_own_costs() {
    let free = CastTerms { instead: Some(ManaCost::ZERO), ..CastTerms::default() };
    let discarding = CastTerms { discard: 1, ..CastTerms::default() };
    let required = CastTerms { if_able: true, ..CastTerms::default() };
    for (def, terms, mana, expected) in [
        (&CAVERN, CastTerms::default(), 0, &[(1, 0)][..]),
        (&CAVERN, free, 0, &[][..]),
        (&CAVERN, discarding, 0, &[][..]),
        (&CAVERN, required, 2, &[][..]),
        (&CAVERN, required, 3, &[(1, 0)][..]),
        (&FILLER, CastTerms::default(), 0, &[][..]),
        (&SKYWARDEN, CastTerms::default(), 0, &[(0, 5), (1, 0)][..]),
        (&SKYWARDEN, free, 0, &[(0, 5)][..]),
        (&SKYWARDEN, required, 4, &[(1, 0)][..]),
        (&BEAR, CastTerms::default(), 0, &[(0, 1)][..]),
    ] {
        let mut g = game();
        add(&mut g, Mana::C, mana);
        let card = put(&mut g, def, Zone::exile(YOU));
        let mut resolving = resolving(&mut g);
        let ways = crate::cast::ways::cast_ways_as(&mut resolving, card, terms);
        assert_eq!(ways.iter().map(|w| (w.way, w.mana_value)).collect::<Vec<_>>(), expected, "{}, {mana} mana", def.name);
        if ways.iter().any(|w| w.way == 1) {
            let spell = crate::cast::as_cast::spell_chars_as_cast(&mut resolving, card, 1, YOU);
            assert_eq!((spell.name, spell.power, spell.is(CardType::Creature), spell.is(CardType::Land)), ("", Some(2), true, false), "{}", def.name);
        }
    }
}

/// CR 118.9a, 702.37c: a card cast face down as an effect resolves is cast for its morph's {3}, its one alternative cost, so a
/// permanent that has creature spells cast for nothing (Primal Prayers' for {E}) is no way to pay for it: without {3}, an effect
/// that requires the cast has none, while a creature card is cast as itself.
#[test]
fn a_card_cast_face_down_by_an_effect_is_cast_for_no_other_alternative_cost() {
    for (def, mana, expected) in [(&CAVERN, 0, &[][..]), (&CAVERN, 3, &[1][..]), (&SKYWARDEN, 0, &[0][..])] {
        let mut g = game();
        put(&mut g, &PRAYERS, Zone::BATTLEFIELD);
        add(&mut g, Mana::C, mana);
        let card = put(&mut g, def, Zone::exile(YOU));
        let ways = crate::cast::ways::cast_ways_as(&mut resolving(&mut g), card, CastTerms { if_able: true, ..CastTerms::default() });
        assert_eq!(ways.iter().map(|w| w.way).collect::<Vec<_>>(), expected, "{}, {mana} mana", def.name);
    }
}

/// CR 702.61a: with a split second spell on the stack under what resolves, a card is cast face down by the effect no more than
/// as itself.
#[test]
fn split_second_under_a_resolving_effect_keeps_a_card_from_being_cast_face_down() {
    for (hushed, expected) in [(false, &[1][..]), (true, &[][..])] {
        let mut g = game();
        let card = put(&mut g, &CAVERN, Zone::exile(YOU));
        if hushed {
            let hush = put(&mut g, &HUSH, Zone::STACK);
            let ability = AbilityRef { card: g.cards.id_of(&HUSH), index: 0 };
            g.state.stack_push(crate::actions::stack_item(StackKind::Spell, hush, ability, THEM, &[]));
        }
        let ways = crate::cast::ways::cast_ways_as(&mut resolving(&mut g), card, CastTerms::default());
        assert_eq!(ways.iter().map(|w| w.way).collect::<Vec<_>>(), expected, "split second: {hushed}");
    }
}

/// The engine as a sorcery of yours resolves, an effect that may let you cast a card (CR 608.2g).
fn resolving(g: &mut Game) -> Cx<'_> {
    let caster = put(g, &CASTER, Zone::STACK);
    let ability = AbilityRef { card: g.cards.id_of(&CASTER), index: 0 };
    g.state.stack_push(crate::actions::stack_item(StackKind::Spell, caster, ability, YOU, &[]));
    let serial = g.state.stack.last().expect("the caster").serial;
    g.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
    let frame = g.state.agenda.len() - 1;
    Cx { frame, ..cx(g) }
}

/// CR 101.2, 601.3e, 708.4: a ban on casting spells is judged on the spell each way would cast, as an effect resolving lets
/// you cast the card (CR 608.2g): "white spells can't be cast" leaves the white card its face-down cast, a colorless spell,
/// and "colorless spells can't be cast" its own; both leave it none.
#[test]
fn a_ban_judges_the_face_down_spell_apart_during_resolution() {
    for (bans, castable) in [(&[&NO_WHITE][..], &[1][..]), (&[&NO_COLORLESS][..], &[0][..]), (&[&NO_WHITE, &NO_COLORLESS][..], &[][..])] {
        let mut g = game();
        for &ban in bans {
            put(&mut g, ban, Zone::BATTLEFIELD);
        }
        let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
        let ways = crate::cast::ways::cast_ways_as(&mut resolving(&mut g), card, CastTerms::default());
        assert_eq!(ways.iter().map(|w| w.way).collect::<Vec<_>>(), castable, "{:?}", bans.iter().map(|b| b.name).collect::<Vec<_>>());
    }
}

/// `def` manifested from your library (CR 701.40a).
fn manifest(g: &mut Game, def: &'static CardDef) -> ObjectId {
    let card = put(g, def, Zone::library(YOU));
    cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(g), card, YOU, FaceDown::Manifested, false)
        .expect("nothing is asked")
        .expect("it enters face down")
}

/// "It loses all abilities" (Turn to Frog's, Kenrith's Transformation's) from a resolved effect on `id`, which still applies
/// once it is turned face up (CR 708.8).
fn loses_all_abilities_now(g: &mut Game, id: ObjectId) {
    let timestamp = g.state.timestamp();
    g.state.effect_push(ContinuousEffect { source: id, controller: THEM, timestamp, affected: id, kind: EffectKind::LoseAllAbilities, duration: Duration::EndOfTurn, words: Words::NONE });
    reoffer(g);
}

/// The Humbler on the battlefield: all creatures lose all abilities.
fn humble(g: &mut Game) {
    let humbler = put(g, &HUMBLER, Zone::BATTLEFIELD);
    g.state.update_obj(humbler, |o| o.controller = THEM);
    g.state.see_statics();
    reoffer(g);
}

/// CR 702.37e, 708.8: a face-down permanent that would have no morph cost face up - an effect has it lose all its abilities,
/// which would still apply to it face up - can't be turned face up for its morph cost (Whisperwood Elemental's ruling:
/// "unlike a face-down creature that was cast using the morph ability"); without the effect it can.
#[test]
fn a_morph_that_would_lose_its_abilities_face_up_is_not_turned_up_for_its_morph_cost() {
    for (lose, by_static) in [(false, false), (true, false), (true, true)] {
        let mut g = game();
        let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
        add(&mut g, Mana::C, 3);
        let spell = cast_face_down(&mut g, card);
        resolve_all(&mut g);
        let permanent = g.state.obj(spell).became.expect("it resolved");
        add(&mut g, Mana::W, 4);
        match (lose, by_static) {
            (true, false) => loses_all_abilities_now(&mut g, permanent),
            (true, true) => humble(&mut g),
            _ => {}
        }
        assert_eq!(turn_up_option(&mut g, permanent, TurnUp::Morph).is_some(), !lose, "loses all abilities: {lose}, by a static ability: {by_static}");
        // It is still a face-down 2/2 that turning up would make the card it is, with flying taken as well.
        assert_eq!(g.chars_if_face_up(permanent).has(Keyword::Flying), !lose);
        assert_eq!(g.chars_if_face_up(permanent).name, "Morph Test Skywarden");
        assert_eq!(g.chars(permanent).name, "");
    }
}

/// CR 702.168d, 708.8: as morph's, for disguise.
#[test]
fn a_disguised_permanent_that_would_lose_its_abilities_face_up_is_not_turned_up_for_its_disguise_cost() {
    for lose in [false, true] {
        let mut g = game();
        let card = put(&mut g, &MASK, Zone::hand(YOU));
        add(&mut g, Mana::C, 3);
        let spell = cast_face_down(&mut g, card);
        resolve_all(&mut g);
        let permanent = g.state.obj(spell).became.expect("it resolved");
        add(&mut g, Mana::U, 4);
        if lose {
            humble(&mut g);
        }
        assert_eq!(turn_up_option(&mut g, permanent, TurnUp::Disguise).is_some(), !lose, "loses all abilities: {lose}");
    }
}

/// CR 701.40b, 116.2b: a manifested creature card is turned face up for its mana cost by a special action the rules give it,
/// no ability of its card, so it may be after it loses its abilities (Whisperwood Elemental's ruling); its morph cost it may
/// not (CR 701.40c, 702.37e).
#[test]
fn a_manifested_card_that_lost_its_abilities_is_turned_up_for_its_mana_cost_but_not_its_morph_cost() {
    for by_static in [false, true] {
        let mut g = game();
        let manifested = manifest(&mut g, &SKYWARDEN);
        add(&mut g, Mana::W, 5);
        if by_static {
            humble(&mut g);
        } else {
            loses_all_abilities_now(&mut g, manifested);
        }
        assert!(turn_up_option(&mut g, manifested, TurnUp::Morph).is_none(), "by a static ability: {by_static}");
        let option = turn_up_option(&mut g, manifested, TurnUp::ManaCost).expect("its mana cost is still offered");
        take(&mut g, &option);
        assert!(!g.state.obj(manifested).face_down);
        assert!(!g.chars(manifested).has(Keyword::Flying), "the effect still applies face up (CR 708.8)");
    }
}

/// CR 708.10, 702.37e: a face-down permanent that is a copy of a card with morph would be that card face up, so it is
/// turned face up for that card's morph cost; one whose card has morph but that is a copy of a card without would have none
/// face up, and is not.
#[test]
fn a_face_down_copy_is_turned_up_for_the_morph_cost_of_what_it_copies() {
    let mut g = game();
    let bear = manifest(&mut g, &BEAR);
    let skywarden = g.cards.id_of(&SKYWARDEN);
    g.state.update_obj(bear, |o| o.copy = Some(Copiable::of(skywarden)));
    let morph = manifest(&mut g, &SKYWARDEN);
    let plain = g.cards.id_of(&BEAR);
    g.state.update_obj(morph, |o| o.copy = Some(Copiable::of(plain)));
    add(&mut g, Mana::W, 5);
    assert_eq!(g.chars(bear).name, "", "still a face-down 2/2 (CR 708.10)");
    assert!(turn_up_option(&mut g, bear, TurnUp::Morph).is_some());
    assert!(turn_up_option(&mut g, morph, TurnUp::Morph).is_none());
}

/// Puts the Shrouder onto the battlefield under `THEM`, attached to `permanent`: it can't be turned face up.
fn shroud(g: &mut Game, permanent: ObjectId) -> ObjectId {
    let aura = put(g, &SHROUDER, Zone::BATTLEFIELD);
    g.state.update_obj(aura, |o| {
        o.controller = THEM;
        o.attached_to = Some(permanent);
    });
    g.state.see_statics();
    reoffer(g);
    aura
}

/// The Shrouder no longer attached to anything: the ban on the permanent it was on lifts.
fn unshroud(g: &mut Game, aura: ObjectId) {
    g.state.update_obj(aura, |o| o.attached_to = None);
    reoffer(g);
}

/// CR 101.2, 708.7, 701.40b, 702.37e: "can't be turned face up" beats the special actions that would, for its mana cost and
/// for its morph cost - and the one for its mana cost the rules give back to a face-down permanent that lost its abilities
/// (Unable to Scream's own "loses all abilities") - and they are offered again once it lifts.
#[test]
fn a_face_down_permanent_that_cant_be_turned_face_up_is_offered_no_way_to_until_that_ends() {
    for humbled in [false, true] {
        let mut g = game();
        let manifested = manifest(&mut g, &SKYWARDEN);
        add(&mut g, Mana::W, 5);
        if humbled {
            humble(&mut g);
        }
        assert!(turn_up_option(&mut g, manifested, TurnUp::ManaCost).is_some(), "humbled: {humbled}");
        let aura = shroud(&mut g, manifested);
        for by in [TurnUp::ManaCost, TurnUp::Morph, TurnUp::Disguise] {
            assert!(turn_up_option(&mut g, manifested, by).is_none(), "{by:?}, humbled: {humbled}");
        }
        unshroud(&mut g, aura);
        assert_eq!(turn_up_option(&mut g, manifested, TurnUp::Morph).is_some(), !humbled);
        let option = turn_up_option(&mut g, manifested, TurnUp::ManaCost).expect("its mana cost is offered again");
        take(&mut g, &option);
        assert!(!g.state.obj(manifested).face_down);
    }
}

/// CR 101.2, 702.168d: as for a manifested card, for a card cast face down by disguise: its disguise cost doesn't turn it up
/// while it can't be turned face up, and does again after.
#[test]
fn a_disguised_permanent_that_cant_be_turned_face_up_is_not_turned_up_for_its_disguise_cost() {
    let mut g = game();
    let card = put(&mut g, &MASK, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    add(&mut g, Mana::U, 2);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Disguise).is_some());
    let aura = shroud(&mut g, permanent);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Disguise).is_none());
    unshroud(&mut g, aura);
    let option = turn_up_option(&mut g, permanent, TurnUp::Disguise).expect("its disguise cost is offered again");
    take(&mut g, &option);
    assert!(!g.state.obj(permanent).face_down);
    assert_eq!(g.chars(permanent).name, "Morph Test Mask");
}

/// CR 101.2, 708.7: an effect that says to turn a face-down permanent face up - manifested, cloaked, or cast by morph - does
/// nothing to one that can't be: it stays face down, and nothing triggers on its turning up; once the ban ends, the same
/// instruction turns it up.
#[test]
fn an_effect_does_not_turn_up_a_permanent_that_cant_be_turned_face_up() {
    for how in [Some(FaceDown::Manifested), Some(FaceDown::Cloaked), None] {
        let mut g = game();
        let permanent = match how {
            Some(how) => {
                let card = put(&mut g, &SKYWARDEN, Zone::library(YOU));
                cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(&mut g), card, YOU, how, false)
                    .expect("nothing is asked")
                    .expect("it enters face down")
            }
            None => {
                let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
                add(&mut g, Mana::C, 3);
                let spell = cast_face_down(&mut g, card);
                resolve_all(&mut g);
                g.state.obj(spell).became.expect("it resolved")
            }
        };
        let aura = shroud(&mut g, permanent);
        crate::ops::turn_face_up(&mut cx(&mut g), permanent, THEM);
        assert!(g.state.obj(permanent).face_down, "{how:?}");
        assert!(!g.log.iter().any(|r| matches!(r.event, Event::TurnedFaceUp { .. })), "{how:?}");
        unshroud(&mut g, aura);
        crate::ops::turn_face_up(&mut cx(&mut g), permanent, THEM);
        assert!(!g.state.obj(permanent).face_down, "{how:?}");
        assert!(g.log.iter().any(|r| matches!(r.event, Event::TurnedFaceUp { permanent: p, player } if p == permanent && player == THEM)));
    }
}

/// Karlov Watchdog's "permanents your opponents control can't be turned face up during your turn" (CR 101.2, 708.7): judged
/// as each turn-up is tried, so its controller's opponent's face-down permanent can't be turned up during its controller's
/// turn - by the special action or by an effect - and can during the opponent's own; its controller's own can, whenever.
#[test]
fn a_ban_on_opponents_permanents_during_your_turn_holds_only_then() {
    let mut g = game();
    let watcher = put(&mut g, &WATCHER, Zone::BATTLEFIELD);
    g.state.update_obj(watcher, |o| o.controller = THEM);
    g.state.see_statics();
    let yours = manifest(&mut g, &SKYWARDEN);
    let card = put(&mut g, &BEAR, Zone::library(YOU));
    let theirs = cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(&mut g), card, THEM, FaceDown::Manifested, false)
        .expect("nothing is asked")
        .expect("it enters face down");
    add(&mut g, Mana::W, 5);
    assert!(turn_up_option(&mut g, yours, TurnUp::ManaCost).is_some(), "your own turn");
    g.state.update_turn(|t| t.active = THEM);
    reoffer(&mut g);
    for by in [TurnUp::ManaCost, TurnUp::Morph] {
        assert!(turn_up_option(&mut g, yours, by).is_none(), "{by:?} during their turn");
    }
    crate::ops::turn_face_up(&mut cx(&mut g), yours, YOU);
    assert!(g.state.obj(yours).face_down);
    crate::ops::turn_face_up(&mut cx(&mut g), theirs, THEM);
    assert!(!g.state.obj(theirs).face_down, "the Watcher's controller's own permanent is no opponent's");
    g.state.update_turn(|t| t.active = YOU);
    reoffer(&mut g);
    let option = turn_up_option(&mut g, yours, TurnUp::ManaCost).expect("offered again on your turn");
    take(&mut g, &option);
    assert!(!g.state.obj(yours).face_down);
}

/// CR 613.1f, 101.2: "can't be turned face up" is the source's static ability, so the source losing its abilities ends it -
/// a Karlov Watchdog that loses all abilities no longer stops its opponents' face-down permanents being turned up, by the
/// special action or by an effect.
#[test]
fn a_ban_ends_when_its_source_loses_its_abilities() {
    let mut g = game();
    let watcher = put(&mut g, &WATCHER, Zone::BATTLEFIELD);
    g.state.update_obj(watcher, |o| o.controller = THEM);
    g.state.see_statics();
    let manifested = manifest(&mut g, &SKYWARDEN);
    let other = manifest(&mut g, &SKYWARDEN);
    add(&mut g, Mana::W, 5);
    g.state.update_turn(|t| t.active = THEM);
    reoffer(&mut g);
    assert!(turn_up_option(&mut g, manifested, TurnUp::ManaCost).is_none(), "the Watcher's ban holds");
    loses_all_abilities_now(&mut g, watcher);
    crate::ops::turn_face_up(&mut cx(&mut g), other, THEM);
    assert!(!g.state.obj(other).face_down, "an effect turns it up");
    let option = turn_up_option(&mut g, manifested, TurnUp::ManaCost).expect("offered once the Watcher has no abilities");
    take(&mut g, &option);
    assert!(!g.state.obj(manifested).face_down);
}

/// CR 101.2, 701.58g: a cloaked sorcery card that can't be turned face up is not one that "would turn face up", so an effect
/// that says to turn it face up neither turns it up nor has it revealed; once the ban ends, the same instruction reveals it
/// and leaves it face down.
#[test]
fn a_cloaked_sorcery_that_cant_be_turned_face_up_is_not_revealed_by_an_effect() {
    let mut g = game();
    let card = put(&mut g, &CASTER, Zone::library(YOU));
    let cloaked = cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(&mut g), card, YOU, FaceDown::Cloaked, false)
        .expect("nothing is asked")
        .expect("it enters face down");
    let revealed = |g: &Game| g.log.iter().any(|r| matches!(r.event, Event::Revealed { card, .. } if card == cloaked));
    let aura = shroud(&mut g, cloaked);
    crate::ops::turn_face_up(&mut cx(&mut g), cloaked, THEM);
    assert!(g.state.obj(cloaked).face_down);
    assert!(!revealed(&g));
    unshroud(&mut g, aura);
    crate::ops::turn_face_up(&mut cx(&mut g), cloaked, THEM);
    assert!(g.state.obj(cloaked).face_down);
    assert!(revealed(&g));
}

/// `n` of `mana` in your pool that may be spent only as `restriction` says (CR 106.6).
fn add_restricted(g: &mut Game, mana: Mana, n: u32, restriction: ManaRestriction) {
    let source = g.state.zone(Zone::library(YOU))[0];
    g.state.add_mana(YOU, mana, n, source, Some(restriction), ManaLasts::Step, false);
    reoffer(g);
}

/// A Skywarden cast face down (for unrestricted {3}) and resolved: a face-down permanent that turns up for {3}{W}.
fn face_down_skywarden() -> (Game, ObjectId) {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    (g, permanent)
}

/// CR 106.6, 116.2b, 702.37e: mana to be spent only to turn permanents face up pays the morph cost of a face-down permanent,
/// and "turn creatures face up" does too, since a face-down permanent is a creature (CR 708.2); the special action takes the
/// pool exactly as unrestricted mana does.
#[test]
fn mana_for_turning_face_up_pays_a_morph_cost() {
    for restriction in [ManaRestriction::TURN_FACE_UP, ManaRestriction::TURN_CREATURES_FACE_UP, ManaRestriction::ENCHANTMENT_SPELLS_OR_UNLOCKING_DOORS_OR_TURNING_UP] {
        let (mut g, permanent) = face_down_skywarden();
        add_restricted(&mut g, Mana::W, 1, restriction);
        add_restricted(&mut g, Mana::C, 3, restriction);
        let option = turn_up_option(&mut g, permanent, TurnUp::Morph).unwrap_or_else(|| panic!("{} pays for turning it up", restriction.name()));
        take(&mut g, &option);
        assert!(!g.state.obj(permanent).face_down, "{}", restriction.name());
        assert_eq!(g.state.player(YOU).pool.total() + g.state.restricted_of(YOU).map(|(_, pool)| pool.total()).sum::<u32>(), 0, "{}", restriction.name());
    }
}

/// CR 106.6: mana that names other things is no help to turning a permanent face up: not that for enchantment spells, nor
/// that for unlocking doors, nor that for creature spells.
#[test]
fn mana_for_something_else_does_not_pay_for_turning_face_up() {
    for restriction in [ManaRestriction::ENCHANTMENT_SPELLS, ManaRestriction::UNLOCK_DOORS, ManaRestriction::CREATURE_SPELLS, ManaRestriction::ABILITIES] {
        let (mut g, permanent) = face_down_skywarden();
        add_restricted(&mut g, Mana::W, 1, restriction);
        add_restricted(&mut g, Mana::C, 3, restriction);
        assert!(turn_up_option(&mut g, permanent, TurnUp::Morph).is_none(), "{} does not pay for turning it up", restriction.name());
    }
}

/// CR 106.6: mana to be spent only to turn permanents face up pays for nothing else: not the {1} of a creature spell, with
/// the face-down permanent on the battlefield.
#[test]
fn mana_for_turning_face_up_casts_no_spell() {
    let (mut g, _) = face_down_skywarden();
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    add_restricted(&mut g, Mana::C, 3, ManaRestriction::TURN_FACE_UP);
    assert!(!options(&mut g).iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(bear)));
}

/// CR 106.6, 708.4, 702.37c: mana to be spent only to cast face-down spells pays the {3} of casting a morph card face down
/// (and "turn creatures face up" with it, as a union), and the spell is face down on the stack where the payment is judged
/// again.
#[test]
fn mana_for_face_down_spells_casts_a_card_face_down() {
    for restriction in [ManaRestriction::FACE_DOWN_SPELLS, ManaRestriction::FACE_DOWN_SPELLS_OR_TURNING_CREATURES_FACE_UP] {
        let mut g = game();
        let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
        add_restricted(&mut g, Mana::C, 3, restriction);
        let spell = cast_face_down(&mut g, card);
        assert!(g.state.obj(spell).face_down, "{}", restriction.name());
        assert_eq!(g.state.restricted_of(YOU).map(|(_, pool)| pool.total()).sum::<u32>(), 0, "{}", restriction.name());
    }
}

/// CR 106.6, 708.4: it pays for no other spell: not the face-up cast of the same card (CR 601.2, whose cost is {4}{W}), nor a
/// spell that is not a morph card at all.
#[test]
fn mana_for_face_down_spells_pays_no_face_up_spell() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    add_restricted(&mut g, Mana::W, 1, ManaRestriction::FACE_DOWN_SPELLS);
    add_restricted(&mut g, Mana::C, 4, ManaRestriction::FACE_DOWN_SPELLS);
    let options = options(&mut g);
    assert!(options.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == 1), "face down is paid");
    assert!(!options.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == 0), "face up is not");
    assert!(!options.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(bear)), "a spell that is not face down is not");
}

/// CR 106.6, 116.2b: it does not turn a permanent face up either, which is a special action and not casting a spell.
#[test]
fn mana_for_face_down_spells_does_not_turn_a_permanent_face_up() {
    let (mut g, permanent) = face_down_skywarden();
    add_restricted(&mut g, Mana::W, 1, ManaRestriction::FACE_DOWN_SPELLS);
    add_restricted(&mut g, Mana::C, 3, ManaRestriction::FACE_DOWN_SPELLS);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Morph).is_none());
}

/// CR 106.6, 708.2: the union with turning creatures face up also turns a face-down creature up, as one of its parts.
#[test]
fn mana_for_face_down_spells_or_turning_creatures_face_up_does_both() {
    let (mut g, permanent) = face_down_skywarden();
    add_restricted(&mut g, Mana::W, 1, ManaRestriction::FACE_DOWN_SPELLS_OR_TURNING_CREATURES_FACE_UP);
    add_restricted(&mut g, Mana::C, 3, ManaRestriction::FACE_DOWN_SPELLS_OR_TURNING_CREATURES_FACE_UP);
    let option = turn_up_option(&mut g, permanent, TurnUp::Morph).expect("it pays for turning the creature up");
    take(&mut g, &option);
    assert!(!g.state.obj(permanent).face_down);
}

/// CR 106.6, 105.2c, 708.2: mana to be spent only to cast colorless spells (Shrine of the Forsaken Gods') pays the {3} of
/// casting a white morph card face down - the face-down spell has no color - but not its face-up cast, which is white.
#[test]
fn mana_for_colorless_spells_casts_a_white_card_face_down_and_not_face_up() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add_restricted(&mut g, Mana::C, 3, ManaRestriction::COLORLESS_SPELLS);
    let spell = cast_face_down(&mut g, card);
    assert!(g.state.obj(spell).face_down);
    assert_eq!(g.state.restricted_of(YOU).map(|(_, pool)| pool.total()).sum::<u32>(), 0, "the {{3}} is the restricted mana's");
    // The {4}{W} face up: {W} ordinary mana, and the {4} the restricted mana could pay were the spell not white.
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::hand(YOU));
    add_restricted(&mut g, Mana::C, 4, ManaRestriction::COLORLESS_SPELLS);
    add(&mut g, Mana::W, 1);
    let options = options(&mut g);
    assert!(options.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == 1), "face down is paid");
    assert!(!options.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(card) && o.index == 0), "face up is not");
}

/// CR 106.6, 116.2b: it does not turn a permanent face up, which is a special action and not casting a spell.
#[test]
fn mana_for_colorless_spells_does_not_turn_a_permanent_face_up() {
    let (mut g, permanent) = face_down_skywarden();
    add_restricted(&mut g, Mana::W, 1, ManaRestriction::COLORLESS_SPELLS);
    add_restricted(&mut g, Mana::C, 3, ManaRestriction::COLORLESS_SPELLS);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Morph).is_none());
}

/// "This cost is reduced by {1} for each instant and sorcery card in your graveyard" (Fugitive Codebreaker's disguise).
fn less_per_instant_or_sorcery_in_your_graveyard(q: &dyn Query, _: ObjectId, player: PlayerId, _: Costed, _: &[Target]) -> CostDelta {
    let n = q.state().zone(Zone::graveyard(player)).iter().filter(|&&id| q.chars(id).is(CardType::Instant) || q.chars(id).is(CardType::Sorcery)).count();
    CostDelta::less(n as u32)
}

/// "Disguise {3}{W}. This cost is reduced by {1} for each instant and sorcery card in your graveyard": a 4/5 for {4}{W}.
static REDUCER: CardDef = CardDef {
    name: "Morph Test Reducer",
    cost: mana("{4}{W}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(5),
    text: "Disguise {3}{W}. This cost is reduced by {1} for each instant and sorcery card in your graveyard.",
    ways: &[face_down_way(WayKind::Disguise, Cost::mana(mana("{3}{W}")), "Disguise {3}{W}").turn_up_change(less_per_instant_or_sorcery_in_your_graveyard)],
    ..CardDef::BLANK
};

/// A reduced disguise cost's permanent, cast face down for {3} and resolved, with `spells` instants in its owner's graveyard.
fn face_down_reducer(spells: usize) -> (Game, ObjectId) {
    let mut g = game();
    let card = put(&mut g, &REDUCER, Zone::hand(YOU));
    add(&mut g, Mana::C, 3);
    let spell = cast_face_down(&mut g, card);
    resolve_all(&mut g);
    let permanent = g.state.obj(spell).became.expect("it resolved");
    for _ in 0..spells {
        put(&mut g, &CASTER, Zone::graveyard(YOU));
    }
    (g, permanent)
}

/// CR 702.168a, 702.168d, 118.7a: the card's own reduction of its disguise cost applies as the face-down permanent is turned
/// face up: with two instants or sorceries in the graveyard {3}{W} costs {1}{W}, and only the generic mana is reduced.
#[test]
fn a_cards_own_reduction_of_its_turn_up_cost_applies_when_it_is_turned_up() {
    let (mut g, permanent) = face_down_reducer(2);
    add(&mut g, Mana::W, 1);
    add(&mut g, Mana::C, 1);
    let option = turn_up_option(&mut g, permanent, TurnUp::Disguise).expect("{1}{W} turns it up after the reduction");
    take(&mut g, &option);
    assert!(!g.state.obj(permanent).face_down);
    assert_eq!(g.state.player(YOU).pool.total(), 0, "it paid {{1}}{{W}} and no more");
}

/// CR 118.7a: the reduction never takes the colored {W} off, however many cards are in the graveyard (the cost is {W}, and a
/// pool of generic mana alone does not pay it); and an unreduced cost is not paid with less.
#[test]
fn a_reduction_of_the_turn_up_cost_leaves_its_colored_mana() {
    let (mut g, permanent) = face_down_reducer(5);
    add(&mut g, Mana::C, 3);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Disguise).is_none());
    add(&mut g, Mana::W, 1);
    let option = turn_up_option(&mut g, permanent, TurnUp::Disguise).expect("{W} turns it up");
    take(&mut g, &option);
    assert!(!g.state.obj(permanent).face_down);
    assert_eq!(g.state.player(YOU).pool.total(), 3, "five cards reduce {{3}}{{W}} to {{W}}: it paid one mana");
}

/// CR 702.168d: with no instants or sorceries the cost is the printed {3}{W}, and a pool of {1}{W} does not turn it up.
#[test]
fn a_turn_up_cost_nothing_reduces_is_the_printed_cost() {
    let (mut g, permanent) = face_down_reducer(0);
    add(&mut g, Mana::W, 1);
    add(&mut g, Mana::C, 1);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Disguise).is_none());
    add(&mut g, Mana::C, 2);
    assert!(turn_up_option(&mut g, permanent, TurnUp::Disguise).is_some());
}

/// CR 702.168b, 601.2f: the reduction is of "this cost", the disguise cost to turn it up, and of nothing else of the card: not
/// the {3} of casting it face down, nor the {4}{W} of casting it face up.
#[test]
fn a_reduction_of_the_turn_up_cost_leaves_casting_the_card_alone() {
    let mut g = game();
    let card = put(&mut g, &REDUCER, Zone::hand(YOU));
    for _ in 0..3 {
        put(&mut g, &CASTER, Zone::graveyard(YOU));
    }
    add(&mut g, Mana::W, 1);
    add(&mut g, Mana::C, 1);
    assert!(face_down_cast(&mut g, card).is_none(), "casting it face down is still {{3}}");
    let options = options(&mut g);
    assert!(!options.iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)), "casting it face up is still {{4}}{{W}}");
}

/// CR 118.7, 116.2: the menu row for turning it up says what it costs now, once something changes it: {1}{W} for two cards.
#[test]
fn the_turn_up_row_says_what_the_reduced_cost_is() {
    let (mut g, permanent) = face_down_reducer(2);
    let option = turn_up_option(&mut g, permanent, TurnUp::Disguise);
    assert!(option.is_none(), "nothing in the pool pays for it");
    let ability = g.chars(permanent).abilities().position(|a| g.cards.turn_up(a) == Some(TurnUp::Disguise)).expect("the turn-up ability");
    assert_eq!(crate::special_action_costs(&crate::Advice::new(&g), YOU, permanent, ability as u8), Some(mana("{1}{W}")));
}

/// CR 708.2a: put onto the battlefield face down neither manifested nor cloaked (`FaceDown::Bare`: Yarus, Roar of the Old
/// Gods), a card is a 2/2 creature with no name and no text, turned face up for its morph cost (CR 702.37e) and never for
/// its mana cost (CR 701.40b is a manifested permanent's); a card with no morph or disguise ability has no way up of its own,
/// and an effect turns it up all the same.
#[test]
fn a_card_put_face_down_bare_turns_up_only_by_morph_or_an_effect() {
    let mut g = game();
    let card = put(&mut g, &SKYWARDEN, Zone::library(YOU));
    let down = cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(&mut g), card, YOU, FaceDown::Bare, false)
        .expect("nothing is asked")
        .expect("it enters face down");
    let chars = g.chars(down);
    assert_eq!((chars.name, chars.power, chars.toughness), ("", Some(2), Some(2)));
    assert!(chars.is(CardType::Creature) && !chars.has(Keyword::Flying));
    add(&mut g, Mana::W, 2);
    add(&mut g, Mana::C, 4);
    assert!(turn_up_option(&mut g, down, TurnUp::ManaCost).is_none(), "it was not manifested");
    let option = turn_up_option(&mut g, down, TurnUp::Morph).expect("its morph cost is offered");
    take(&mut g, &option);
    assert_eq!(g.chars(down).name, "Morph Test Skywarden");

    let mut g = game();
    let card = put(&mut g, &BEAR, Zone::library(YOU));
    let down = cantrip_api::Game::put_onto_battlefield_face_down(&mut cx(&mut g), card, YOU, FaceDown::Bare, false)
        .expect("nothing is asked")
        .expect("it enters face down");
    add(&mut g, Mana::G, 4);
    assert!(turn_up_option(&mut g, down, TurnUp::ManaCost).is_none());
    assert!(turn_up_option(&mut g, down, TurnUp::Morph).is_none());
    crate::ops::turn_face_up(&mut cx(&mut g), down, YOU);
    assert!(!g.state.obj(down).face_down);
    assert_eq!(g.chars(down).name, BEAR.name);
}
