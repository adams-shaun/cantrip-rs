//! What the source of mana was is settled as it produces the mana (CR 106.3, `ManaFrom::kinds`), whatever that source is by the
//! time the mana is spent or asked about, over test cards: mana one land made while it was a creature and while it was not is
//! two lots, told apart for its payer where a permanent asks about mana from creatures and nowhere else, ordinary or
//! restricted (CR 106.6); a permanent sacrificed for its mana is what it last was (CR 608.2h), and a card in a hand is no
//! permanent (CR 109.2). A take-back (CR 734.1) and mana one player loses and another adds (CR 106.13) keep it.

use crate::{Cx, Game, Setup};
use cantrip_api::Game as Rules;
use cantrip_api::*;
use cantrip_mechanics::statics;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);
const CREATURE: SourceKinds = SourceKinds::of(SourceKind::Creature);

/// A land that makes {R} again and again: ordinary, or for creature spells only.
static CAVE: CardDef = CardDef {
    name: "Source Test Cave",
    types: TypeSet::of(&[CardType::Land]),
    subtypes: SubtypeSet::of(&[Subtype::Cave]),
    abilities: &[
        mana_ability(life(1), add(Mana::R), "Pay 1 life: Add {R}."),
        mana_ability(life(1), add(Mana::R).only_for(ManaRestriction::CREATURE_SPELLS), "Pay 1 life: Add {R}. Spend this mana only to cast creature spells."),
    ],
    ..CardDef::BLANK
};

fn every_land(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, so_far: &Chars) -> bool {
    so_far.is(CardType::Land)
}

/// Every land is a creature too while this is on the battlefield; it may be sacrificed for {G}.
static QUICKENER: CardDef = CardDef {
    name: "Source Test Quickener",
    types: TypeSet::of(&[CardType::Artifact]),
    statics: &[
        static_ability(Layer::Type, every_land, statics::creature_too, "All lands are 1/1 creatures that are still lands."),
        static_ability(Layer::PtSet, every_land, statics::base_pt::<1, 1>, "All lands are 1/1 creatures that are still lands.").continues(),
    ],
    abilities: &[mana_ability(SACRIFICE_THIS, add(Mana::G), "Sacrifice this artifact: Add {G}.")],
    ..CardDef::BLANK
};

static TREASURE: CardDef = CardDef {
    name: "Source Test Treasure",
    types: TypeSet::of(&[CardType::Artifact]),
    subtypes: SubtypeSet::of(&[Subtype::Treasure]),
    abilities: &[mana_ability(TAP.and(SACRIFICE_THIS), add(Mana::R), "{T}, Sacrifice this artifact: Add {R}.")],
    ..CardDef::BLANK
};

/// A creature card that makes mana from the hand.
static GUIDE: CardDef = CardDef {
    name: "Source Test Guide",
    cost: mana("{G}"),
    types: TypeSet::of(&[CardType::Creature, CardType::Artifact]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(EXILE_THIS, add(Mana::R), "Exile this card from your hand: Add {R}.").from(ZoneKind::Hand)],
    ..CardDef::BLANK
};

/// Asks of the mana spent on spells whether it came from creatures.
static ASKER: CardDef = CardDef {
    name: "Source Test Asker",
    types: TypeSet::of(&[CardType::Enchantment]),
    mana_told_apart: ManaAsked::from(SourceKind::Creature),
    ..CardDef::BLANK
};

/// Its back face is the one that asks.
static TURNCOAT: CardDef = CardDef { name: "Source Test Turncoat", types: TypeSet::of(&[CardType::Enchantment]), back: Some(&TURNED), ..CardDef::BLANK };
static TURNED: CardDef = CardDef { name: "Source Test Turned", ..ASKER };

/// Asks whether it produced the mana spent itself.
static SELFISH: CardDef = CardDef { name: "Source Test Selfish", types: TypeSet::of(&[CardType::Land]), mana_told_apart: ManaAsked::OWN, ..CardDef::BLANK };

fn red_and_draw(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.draw(asker.controller, 1);
    Ok(())
}

/// A draw no take-back reverses (Chromatic Sphere's shape).
static SPHERE: CardDef = CardDef {
    name: "Source Test Sphere",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(cost("{1}, {T}").and(SACRIFICE_THIS), add(Mana::R).by(red_and_draw), "{1}, {T}, Sacrifice this artifact: Add {R}. Draw a card.")],
    ..CardDef::BLANK
};

static IMP: CardDef = CardDef { name: "Source Test Imp", cost: mana("{R}"), types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1), ..CardDef::BLANK };
static TWINS: CardDef = CardDef { name: "Source Test Twins", cost: mana("{R}{R}"), ..IMP };
static PAIR: CardDef = CardDef { name: "Source Test Pair", cost: mana("{1}{R}"), ..IMP };
static BRUTE: CardDef = CardDef { name: "Source Test Brute", cost: mana("{R}{R}{R}{R}"), ..IMP };

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&CAVE, &QUICKENER, &TREASURE, &GUIDE, &ASKER, &TURNCOAT, &SELFISH, &SPHERE,&IMP, &TWINS, &PAIR, &BRUTE])));
    let deck = || vec![table.id_of(&CAVE); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    g.verify = true;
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

fn cx(g: &mut Game, source: ObjectId) -> Cx<'_> {
    Cx { g, frame: 0, cursor: 0, mana_source: Some(source), entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().expect("a question")
}

fn options(r: &Request) -> Vec<ActionOption> {
    match &r.kind {
        RequestKind::Priority { options } | RequestKind::PayCosts { options, .. } => options.clone(),
        other => panic!("expected priority or a payment, got {other:?}"),
    }
}

/// The next question that is not a mana ability window to close or a cost order to take: what a payment asks, or priority.
fn settled(g: &mut Game) -> Request {
    loop {
        let r = next(g);
        match &r.kind {
            RequestKind::PayCosts { mana_abilities: true, options, .. } => {
                let confirm = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("the window closes");
                g.answer(r.id, r.player, Answer::Act(Action::of(confirm))).expect("close the mana window");
            }
            RequestKind::ChooseCostPayment { choices, .. } => {
                let chosen = choices.iter().position(|c| c.kind == CostPaymentKind::Tap).or_else(|| choices.iter().position(|c| c.kind == CostPaymentKind::Mana)).unwrap_or(0);
                g.answer(r.id, r.player, Answer::CostPayment(chosen)).expect("a legal cost order");
            }
            _ => return r,
        }
    }
}

fn act(g: &mut Game, r: &Request, pick: impl Fn(&ActionOption) -> bool) {
    let offered = options(r);
    let o = offered.iter().find(|o| pick(o)).unwrap_or_else(|| panic!("not offered: {:?}", offered.iter().map(|o| (o.kind, o.source, o.index, o.kinds)).collect::<Vec<_>>()));
    g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("a legal answer");
}

fn activate(g: &mut Game, source: ObjectId, index: u8) {
    let r = next(g);
    act(g, &r, |o| o.kind == ActionKind::ActivateAbility && o.source == Some(source) && o.index == index);
    g.run();
}

fn cast(g: &mut Game, card: ObjectId) {
    let r = next(g);
    act(g, &r, |o| o.kind == ActionKind::CastSpell && o.source == Some(card));
}

/// The lots in your pool of mana `source` made: what it was as it made each, and how much.
fn lots(g: &Game, source: ObjectId) -> Vec<(SourceKinds, u32)> {
    g.state.mana_from_of(YOU).filter(|e| e.source == source).map(|e| (e.kinds, e.pool.total())).collect()
}

/// The Cave's {R} made while it is a creature, then its {R} made while it is not, of its `index`th ability.
fn two_lots(g: &mut Game, index: u8) -> ObjectId {
    let cave = put(g, &CAVE, Zone::BATTLEFIELD);
    let quickener = put(g, &QUICKENER, Zone::BATTLEFIELD);
    activate(g, cave, index);
    activate(g, quickener, 0);
    activate(g, cave, index);
    let cave_is = SourceKinds::of(SourceKind::Cave);
    assert_eq!(lots(g, cave), [(CREATURE.and(cave_is), 1), (cave_is, 1)], "what it was as it made each, not what it is now");
    cave
}

/// A permanent sacrificed for its own mana is what it last was (CR 608.2h); a card that makes mana from a hand is no creature
/// and no artifact, words that mean a permanent (CR 109.2), but it is an artifact source (CR 109.2c).
#[test]
fn a_sacrificed_source_is_what_it_was_and_a_card_in_a_hand_is_no_permanent() {
    let mut g = game();
    let treasure = put(&mut g, &TREASURE, Zone::BATTLEFIELD);
    let guide = put(&mut g, &GUIDE, Zone::hand(YOU));
    activate(&mut g, treasure, 0);
    activate(&mut g, guide, 0);
    let artifact_source = SourceKinds::of(SourceKind::ArtifactSource);
    let of_treasure = SourceKinds::of(SourceKind::Treasure).and(SourceKinds::of(SourceKind::Artifact)).and(artifact_source);
    assert_eq!(lots(&g, treasure), [(of_treasure, 1)]);
    assert_eq!(lots(&g, guide), [(artifact_source, 1)]);
}

/// An ability's source that has phased out by the time the ability adds its mana is what it last was phased in (CR 608.2h,
/// 702.26b): the Cave, a creature by the Quickener, which phases out with it.
#[test]
fn a_source_that_has_phased_out_is_what_it_last_was() {
    let mut g = game();
    let cave = put(&mut g, &CAVE, Zone::BATTLEFIELD);
    let quickener = put(&mut g, &QUICKENER, Zone::BATTLEFIELD);
    cantrip_api::Game::phase_out(&mut cx(&mut g, cave), &[cave, quickener]);
    cx(&mut g, cave).add_mana(YOU, Mana::R, 1);
    assert_eq!(lots(&g, cave), [(CREATURE.and(SourceKinds::of(SourceKind::Cave)), 1)]);
}

/// Where a permanent asks about mana from creatures, the payer chooses between the two lots of one land, each answer spends the
/// one it names, and the history says which. An answer naming a lot the pool does not hold is refused.
#[test]
fn two_lots_of_one_source_are_a_choice_where_a_rule_asks() {
    for (index, creatures) in [(0, true), (0, false), (1, true), (1, false)] {
        let mut g = game();
        put(&mut g, &ASKER, Zone::BATTLEFIELD);
        let imp = put(&mut g, &IMP, Zone::hand(YOU));
        let cave = two_lots(&mut g, index);
        cast(&mut g, imp);
        let r = settled(&mut g);
        let mut offered: Vec<(Option<ObjectId>, SourceKinds)> = options(&r).iter().filter(|o| o.kind == ActionKind::AssignMana).map(|o| (o.source, o.kinds)).collect();
        offered.sort_by_key(|&(_, kinds)| kinds.0);
        assert_eq!(offered, [(None, SourceKinds::NONE), (None, CREATURE)], "only what is asked about is told: neither which land nor that it is a Cave");
        let mut forged = Action::of(options(&r).iter().find(|o| o.kind == ActionKind::AssignMana && !o.kinds.is_empty()).unwrap());
        forged.kinds = SourceKinds::of(SourceKind::Cave);
        assert!(g.answer(r.id, r.player, Answer::Act(forged)).is_err(), "no such lot");
        act(&mut g, &r, |o| o.kind == ActionKind::AssignMana && o.kinds.has(SourceKind::Creature) == creatures);
        g.run();
        assert_eq!(lots(&g, cave).iter().map(|&(kinds, n)| (kinds.has(SourceKind::Creature), n)).collect::<Vec<_>>(), [(!creatures, 1)], "the other lot is left");
        let spell = g.state.stack.last().expect("the Imp is cast").object;
        let from_creatures = cx(&mut g, cave).history().mana_from_spent_to_cast(spell, SourceKind::Creature);
        assert_eq!(from_creatures, u32::from(creatures));
        assert_eq!(cx(&mut g, cave).history().mana_from_spent_to_cast(spell, SourceKind::Cave), 1, "it was a Cave both times");
    }
}

/// Both lots spent on one spell are counted each as what it was.
#[test]
fn two_lots_of_one_source_spent_together_are_counted_apart() {
    let mut g = game();
    let twins = put(&mut g, &TWINS, Zone::hand(YOU));
    let cave = two_lots(&mut g, 0);
    cast(&mut g, twins);
    assert!(matches!(settled(&mut g).kind, RequestKind::Priority { .. }), "paid one way");
    let spell = g.state.stack.last().expect("the Twins are cast").object;
    assert_eq!(cx(&mut g, cave).history().mana_from_spent_to_cast(spell, SourceKind::Creature), 1);
    assert_eq!(cx(&mut g, cave).history().mana_from_spent_to_cast(spell, SourceKind::Cave), 2);
}

/// Where all the mana there is pays, there is nothing to choose (CR 601.2h), though a permanent asks and the lots differ: not
/// which of them pays the {1} and which the {R}, restricted or not.
#[test]
fn nothing_is_asked_where_both_lots_are_spent() {
    for restriction in [None, Some(ManaRestriction::CREATURE_SPELLS)] {
        let mut g = game();
        put(&mut g, &ASKER, Zone::BATTLEFIELD);
        let pair = put(&mut g, &PAIR, Zone::hand(YOU));
        let cave = put(&mut g, &CAVE, Zone::BATTLEFIELD);
        for kinds in [CREATURE, SourceKinds::of(SourceKind::Cave)] {
            g.state.add_mana_riding(YOU, Mana::R, 1, cave, restriction, ManaLasts::Step, kinds, 0);
        }
        cast(&mut g, pair);
        assert!(matches!(settled(&mut g).kind, RequestKind::Priority { .. }), "paid without a question");
        let spell = g.state.stack.last().expect("the Pair is cast").object;
        assert_eq!(cx(&mut g, cave).history().mana_from_spent_to_cast(spell, SourceKind::Creature), 1);
    }
}

/// Where nothing asks, the two lots are alike and the payer is asked nothing.
#[test]
fn two_lots_of_one_source_ask_nothing_where_no_rule_asks() {
    for index in [0, 1] {
        let mut g = game();
        let imp = put(&mut g, &IMP, Zone::hand(YOU));
        two_lots(&mut g, index);
        cast(&mut g, imp);
        assert!(matches!(settled(&mut g).kind, RequestKind::Priority { .. }), "paid without a question");
        assert_eq!(g.state.stack.len(), 1);
    }
}

/// Lots under different restrictions (CR 106.6) are told apart by them, and what the source of each was is said of it where that
/// differs: one spell may be paid with either. Alike in that, nothing more is said of them.
#[test]
fn lots_under_different_restrictions_say_what_their_source_was_where_it_differs() {
    let mut g = game();
    put(&mut g, &ASKER, Zone::BATTLEFIELD);
    let cave = put(&mut g, &CAVE, Zone::BATTLEFIELD);
    let quickener = put(&mut g, &QUICKENER, Zone::BATTLEFIELD);
    activate(&mut g, cave, 0);
    activate(&mut g, quickener, 0);
    activate(&mut g, cave, 1);
    // The Quickener's {G} is out of the way: it could pay for what the first {R} could, and is no creature's.
    g.state.spend_mana(YOU, None, Mana::G, 1, cantrip_state::ManaPick::Any, &mut Vec::new());
    let rows: Vec<_> = g.state.mana_from_of(YOU).map(|e| (e.restriction.is_some(), e.kinds.has(SourceKind::Creature))).collect();
    assert_eq!(rows, [(false, true), (true, false)]);
    let told = |g: &Game| g.mana_told_apart(YOU).iter().map(|p| (p.source, p.kinds)).collect::<Vec<_>>();
    assert_eq!(told(&g), [(None, CREATURE)], "the first {{R}} is a creature's, the other not");
    g.state.spend_mana(YOU, None, Mana::R, 1, cantrip_state::ManaPick::Any, &mut Vec::new());
    g.state.add_mana_riding(YOU, Mana::R, 1, quickener, None, ManaLasts::Step, SourceKinds::of(SourceKind::Cave), 0);
    assert!(told(&g).is_empty(), "neither is a creature's");
}

/// Nothing asks which creature made the mana, so that of three is one option (CR 601.2h), ordinary or restricted, beside that
/// of what is no creature; each answer spends the lot it says, and the spell is told how much creatures made.
#[test]
fn the_mana_of_three_creatures_is_one_option() {
    for (restriction, creatures) in [None, Some(ManaRestriction::CREATURE_SPELLS)].into_iter().flat_map(|r| [(r, true), (r, false)]) {
        let mut g = game();
        put(&mut g, &ASKER, Zone::BATTLEFIELD);
        let cave = put(&mut g, &CAVE, Zone::BATTLEFIELD);
        for _ in 0..3 {
            let imp = put(&mut g, &IMP, Zone::BATTLEFIELD);
            g.state.add_mana_riding(YOU, Mana::R, 1, imp, restriction, ManaLasts::Step, CREATURE, 0);
        }
        g.state.add_mana_riding(YOU, Mana::R, 1, cave, restriction, ManaLasts::Step, SourceKinds::of(SourceKind::Cave), 0);
        assert_eq!(g.mana_told_apart(YOU).iter().map(|p| (p.source, p.kinds)).collect::<Vec<_>>(), [(None, CREATURE)]);
        let imp = put(&mut g, &IMP, Zone::hand(YOU));
        cast(&mut g, imp);
        let r = settled(&mut g);
        let offered: Vec<_> = options(&r).into_iter().filter(|o| o.kind == ActionKind::AssignMana).map(|o| (o.source, o.kinds)).collect();
        assert_eq!(offered.len(), 2, "{offered:?}");
        assert!(offered.contains(&(None, CREATURE)) && offered.contains(&(None, SourceKinds::NONE)), "{offered:?}");
        act(&mut g, &r, |o| o.kind == ActionKind::AssignMana && o.kinds.has(SourceKind::Creature) == creatures);
        g.run();
        let spell = g.state.stack.last().expect("the Imp is cast").object;
        assert_eq!(cx(&mut g, cave).history().mana_from_spent_to_cast(spell, SourceKind::Creature), u32::from(creatures));
        assert_eq!(lots(&g, cave).len(), usize::from(creatures), "the other mana is left");
    }
}

/// {R} a creature made and {R} an artifact made, added to your pool.
fn a_creatures_and_an_artifacts(g: &mut Game) {
    let source = put(g, &CAVE, Zone::BATTLEFIELD);
    for kinds in [CREATURE, SourceKinds::of(SourceKind::Artifact)] {
        g.state.add_mana_riding(YOU, Mana::R, 1, source, None, ManaLasts::Step, kinds, 0);
    }
}

/// What asks may be there only after the payment (CR 601.2h), so whatever is in sight asks, in any public zone and by either
/// face, its own card's under a copy effect too. What is hidden never does: the payer would learn of it, or the table of
/// theirs (CR 400.2).
#[test]
fn a_card_in_any_public_zone_asks_and_a_hidden_one_does_not() {
    let asks = |zone: Zone, def: &'static CardDef, change: &dyn Fn(&mut Game, ObjectId)| {
        let mut g = game();
        let id = put(&mut g, def, zone);
        change(&mut g, id);
        a_creatures_and_an_artifacts(&mut g);
        let told = g.mana_told_apart(YOU);
        assert!(told.iter().all(|p| p.kinds == CREATURE), "only what is asked about");
        !told.is_empty()
    };
    let as_it_is = |_: &mut Game, _: ObjectId| {};
    let face_down = |g: &mut Game, id: ObjectId| g.state.update_obj(id, |o| o.face_down = true);
    for zone in [Zone::BATTLEFIELD, Zone::STACK, Zone::COMMAND, Zone::PHASED_OUT, Zone::graveyard(YOU), Zone::graveyard(THEM), Zone::exile(YOU), Zone::exile(THEM)] {
        assert!(asks(zone, &ASKER, &as_it_is), "{zone:?}");
        assert!(!asks(zone, &IMP, &as_it_is), "nothing asks in {zone:?}");
        assert!(!asks(zone, &ASKER, &face_down), "face down in {zone:?}");
    }
    for p in [YOU, THEM] {
        for zone in [Zone::hand(p), Zone::library(p), Zone::sideboard(p)] {
            assert!(!asks(zone, &ASKER, &as_it_is), "{zone:?}");
        }
    }
    assert!(asks(Zone::BATTLEFIELD, &TURNCOAT, &as_it_is), "its back face asks");
    let as_an_imp = |g: &mut Game, id: ObjectId| {
        let imp = Copiable::of(g.cards.id_of(&IMP));
        g.state.update_obj(id, |o| o.copy = Some(imp));
    };
    assert!(asks(Zone::BATTLEFIELD, &ASKER, &as_an_imp), "its own card asks once the copy effect ends");
    let as_an_asker = |g: &mut Game, id: ObjectId| {
        let asker = Copiable::of(g.cards.id_of(&ASKER));
        g.state.update_obj(id, |o| o.copy = Some(asker));
    };
    assert!(asks(Zone::BATTLEFIELD, &IMP, &as_an_asker), "a copy asks");
}

/// A seat without auto-mana chooses between lots that differ in anything a printed card asks about, whatever the game holds; not
/// between lots that differ in nothing.
#[test]
fn a_seat_without_auto_mana_is_asked_whatever_the_game_holds() {
    let mut g = game();
    g.state.update_player(YOU, |p| p.manual_mana = true);
    a_creatures_and_an_artifacts(&mut g);
    assert_eq!(g.mana_told_apart(YOU).iter().map(|p| p.kinds).collect::<Vec<_>>(), [CREATURE, SourceKinds::of(SourceKind::Artifact)]);
    assert!(g.mana_told_apart(THEM).is_empty());
    g.state.update_player(YOU, |p| p.manual_mana = false);
    assert!(g.mana_told_apart(YOU).is_empty());
}

/// Where "mana produced by [this]" is asked about, each permanent's mana is told apart, since any of them may become a copy of
/// the one that asks; mana whose source has left is not, nor one source's that is alone in the rest.
#[test]
fn where_a_permanent_asks_about_its_own_mana_each_permanents_is_told_apart() {
    // Who made each {R}: the one that asks, a land, another land, and two Treasures that have left.
    let told = |from: &[usize]| {
        let mut g = game();
        let sources = [put(&mut g, &SELFISH, Zone::BATTLEFIELD), put(&mut g, &CAVE, Zone::BATTLEFIELD), put(&mut g, &CAVE, Zone::BATTLEFIELD),
            put(&mut g, &TREASURE, Zone::GONE), put(&mut g, &TREASURE, Zone::GONE)];
        for &i in from {
            g.state.add_mana_riding(YOU, Mana::R, 1, sources[i], None, ManaLasts::Step, SourceKinds::NONE, 0);
        }
        g.mana_told_apart(YOU).iter().map(|p| sources.iter().position(|&s| Some(s) == p.source).unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(told(&[0, 1]), [0], "the land's is the rest");
    assert_eq!(told(&[0, 1, 2]), [0, 1, 2]);
    assert_eq!(told(&[1, 2]), [1, 2], "before the one that asks has made any");
    assert_eq!(told(&[1, 3]), [1], "what has left is the rest");
    assert_eq!(told(&[3, 4]), [0usize; 0], "what has left asks nothing again");
    assert_eq!(told(&[0, 3, 4]), [0]);
}

/// CR 734.1: a cast is taken back, the Quickener's sacrifice for {G} made during it with it, but not the Sphere's draw nor the
/// Cave's {R} that paid for it. That {R} was made by a Cave that was no creature then, as the history goes on saying, though
/// the Quickener that makes it one is back.
#[test]
fn a_take_back_keeps_what_the_source_was_as_it_made_the_mana_that_stays_spent() {
    let mut g = game();
    let cave = put(&mut g, &CAVE, Zone::BATTLEFIELD);
    let quickener = put(&mut g, &QUICKENER, Zone::BATTLEFIELD);
    let sphere = put(&mut g, &SPHERE, Zone::BATTLEFIELD);
    let brute = put(&mut g, &BRUTE, Zone::hand(YOU));
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, brute);
    activate(&mut g, quickener, 0);
    activate(&mut g, cave, 0);
    activate(&mut g, sphere, 0);
    let r = settled(&mut g);
    act(&mut g, &r, |o| o.kind == ActionKind::AssignMana && o.mana == Some(Mana::R));
    let r = next(&mut g);
    act(&mut g, &r, |o| o.kind == ActionKind::CancelCasting);
    assert!(matches!(next(&mut g).kind, RequestKind::Priority { .. }), "the cast is taken back");
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library - 1, "the Sphere's draw stays");
    assert!(g.state.battlefield().contains(&quickener), "the Quickener's sacrifice does not");
    assert!(cx(&mut g, cave).chars(cave).is(CardType::Creature));
    let spent: Vec<_> = g.log.iter().filter_map(|rec| match rec.event {
        Event::ManaSpent { source, on, kinds, .. } => Some((source, on, kinds)),
        _ => None,
    }).collect();
    assert_eq!(spent, [(cave, sphere, SourceKinds::of(SourceKind::Cave))]);
}

/// "That player loses all unspent mana and you add the mana lost this way" (CR 106.13, Drain Power): what produced the mana and
/// what that was, its restriction and its rider are unchanged; that it lasted was said of the player who lost it.
#[test]
fn mana_lost_to_another_player_keeps_what_made_it() {
    let mut g = game();
    let cave = put(&mut g, &CAVE, Zone::BATTLEFIELD);
    let only = Some(ManaRestriction::CREATURE_SPELLS);
    g.state.add_mana_riding(THEM, Mana::R, 2, cave, only, ManaLasts::Turn, CREATURE, 7);
    g.state.add_mana_riding(THEM, Mana::U, 1, cave, None, ManaLasts::Step, SourceKinds::NONE, 0);
    let rows = |g: &Game, player| g.state.mana_from_of(player).map(|e| (e.source, e.restriction, e.lasts, e.kinds, e.rider, e.pool.total())).collect::<Vec<_>>();
    cx(&mut g, cave).give_unspent_mana(THEM, YOU);
    assert_eq!(rows(&g, THEM), []);
    let yours = [(cave, only, ManaLasts::Step, CREATURE, 7, 2), (cave, None, ManaLasts::Step, SourceKinds::NONE, 0, 1)];
    assert_eq!(rows(&g, YOU), yours);
    assert_eq!(g.state.player(YOU).pool.get(Mana::U), 1);
    // A player who loses mana and adds it again has what they had.
    g.state.add_mana_riding(YOU, Mana::G, 1, cave, None, ManaLasts::Turn, SourceKinds::NONE, 0);
    let before = rows(&g, YOU);
    cx(&mut g, cave).give_unspent_mana(YOU, YOU);
    assert_eq!(rows(&g, YOU), before);
}
