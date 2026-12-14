//! What a permanent enters with because of what it is - a planeswalker its printed loyalty (CR 306.5b), a battle its printed
//! defense (CR 310.4b), a Saga a lore counter (CR 715.3a) - is an ability of the permanent as it would exist on the battlefield
//! (CR 614.12), never of its card, and so is a battle's protector a battle's (CR 310.9a). Over test cards; scenarios show it
//! with Supper for Spiders, Humility, Blood Moon and Blood Sun.

use crate::ops;
use crate::{Cx, Game, Setup};
use cantrip_api::*;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

static WALKER: CardDef =
    CardDef { name: "Intrinsic Test Walker", types: TypeSet::of(&[CardType::Planeswalker]), loyalty: Some(4), ..CardDef::BLANK };
static SIEGE: CardDef = CardDef {
    name: "Intrinsic Test Siege",
    types: TypeSet::of(&[CardType::Battle]),
    subtypes: SubtypeSet::of(&[Subtype::Siege]),
    defense: Some(5),
    ..CardDef::BLANK
};
/// A land too, as Urza's Saga is.
static SAGA: CardDef = CardDef {
    name: "Intrinsic Test Saga",
    types: TypeSet::of(&[CardType::Enchantment, CardType::Land]),
    subtypes: SubtypeSet::of(&[Subtype::Saga]),
    abilities: &[chapter(1, nothing, "I \u{2014} Nothing."), chapter(2, nothing, "II \u{2014} Nothing.")],
    ..CardDef::BLANK
};

/// "It's a Food artifact", losing its other types and subtypes (Supper for Spiders).
static AS_FOOD: EntersAs = EntersAs {
    types: Some(TypeSet::of(&[CardType::Artifact])),
    loses_subtypes_of: &[CardType::Artifact],
    subtypes: &[Subtype::Food],
    ..EntersAs::NONE
};

fn another(_: &dyn LayerQuery, source: ObjectId, id: ObjectId, _: &Chars) -> bool {
    id != source
}

/// "Other permanents lose all abilities."
static HUMBLER: CardDef = CardDef {
    name: "Intrinsic Test Humbler",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[loses_all_abilities(another, "")],
    ..CardDef::BLANK
};

fn land(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Land)
}

fn be_a_mountain(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.set_land_subtypes(SubtypeSet::of(&[Subtype::Mountain]));
}

/// "Lands are Mountains." (Blood Moon's)
static MOON: CardDef = CardDef {
    name: "Intrinsic Test Moon",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[sets_land_subtypes(land, be_a_mountain, "")],
    ..CardDef::BLANK
};

fn saga(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.has_subtype(Subtype::Saga)
}

fn give_read_ahead(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.keywords = chars.keywords.with(Keyword::ReadAhead);
}

/// "Sagas have read ahead."
static READER: CardDef = CardDef {
    name: "Intrinsic Test Reader",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, saga, give_read_ahead, "")],
    ..CardDef::BLANK
};

fn has_loyalty(q: &dyn LayerQuery, source: ObjectId, id: ObjectId, _: &Chars) -> bool {
    id == source && q.state().obj(id).counters(CounterKind::Loyalty) > 0
}

fn add_creature(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.types = c.types.with(CardType::Creature);
}

fn another_loyalty(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.counters[CounterKind::Loyalty as usize] += 1;
    Ok(())
}

/// "As long as it has one or more loyalty counters on it, it's a creature", and it enters with an additional loyalty counter.
static NINJA: CardDef = CardDef {
    name: "Intrinsic Test Ninja",
    text: "It enters with an additional loyalty counter.",
    statics: &[static_ability(Layer::Type, has_loyalty, add_creature, "")],
    enters: Some(another_loyalty),
    ..WALKER
};

fn creature(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, c: &Chars) -> bool {
    c.is(CardType::Creature)
}

/// "Creatures lose all abilities."
static DRESS_DOWN: CardDef = CardDef { name: "Intrinsic Test Dress Down", statics: &[loses_all_abilities(creature, "")], ..HUMBLER };

fn game(board: &[&'static CardDef]) -> (Game, &'static CardTable) {
    let table: &'static CardTable =
        Box::leak(Box::new(CardTable::new([&WALKER, &SIEGE, &SAGA, &HUMBLER, &MOON, &READER, &NINJA, &DRESS_DOWN, &KAITO, &DOUBLE])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    for def in board {
        put(&mut game, table, def, Zone::BATTLEFIELD);
    }
    (game, table)
}

fn put(game: &mut Game, table: &CardTable, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = game.state.push_obj(Obj::new(table.id_of(def), P0, zone));
    let timestamp = game.state.timestamp();
    game.state.update_obj(id, |o| o.timestamp = timestamp);
    game.state.zone_push(zone, id);
    game.state.see_statics();
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// Its loyalty, defense and lore counters, and its protector.
fn own(cx: &Cx, id: ObjectId) -> (i32, i32, i32, Option<PlayerId>) {
    let o = cx.s().obj(id);
    assert!(o.zone.is(ZoneKind::Battlefield));
    (o.counters(CounterKind::Loyalty), o.counters(CounterKind::Defense), o.counters(CounterKind::Lore), o.marks.protector)
}

/// `def`, put onto the battlefield from your hand beside `board`, as `becomes` says it is.
fn entered(board: &[&'static CardDef], def: &'static CardDef, becomes: Option<&'static EntersAs>) -> (i32, i32, i32, Option<PlayerId>) {
    let (mut game, table) = game(board);
    let card = put(&mut game, table, def, Zone::hand(P0));
    let becomes = becomes.map(|what| Becomes { what, card: table.id_of(def), words: Words::NONE });
    let mut cx = cx(&mut game);
    let new = ops::put_onto_battlefield_along(&mut cx, Vec::new(), &[(card, P0, false)], ZoneReason::Other, &[], becomes).expect("nothing is asked");
    own(&cx, new[0])
}

/// A token made with `values`, beside `board`.
fn token(board: &[&'static CardDef], values: impl Fn(&CardTable) -> Copiable) -> (i32, i32, i32, Option<PlayerId>) {
    let (mut game, table) = game(board);
    let mut cx = cx(&mut game);
    let new = ops::create_token_copies(&mut cx, values(table), P0, 1).expect("nothing is asked");
    own(&cx, new[0])
}

/// The three, each as what it is, and as a Food artifact that has lost its other types, or a copy "except it's a Demon creature"
/// (CR 707.9b, 205.1a): no planeswalker, battle or Saga, so none of the counters, and nobody protects it.
#[test]
fn only_a_planeswalker_a_battle_and_a_saga_enter_with_their_counters() {
    for (def, is) in [(&WALKER, (4, 0, 0, None)), (&SIEGE, (0, 5, 0, Some(P1))), (&SAGA, (0, 0, 1, None))] {
        let demon = |table: &CardTable| Copiable::of(table.id_of(def)).typed(TypeSet::of(&[CardType::Creature]), SubtypeSet::of(&[Subtype::Demon]));
        assert_eq!(entered(&[], def, None), is, "{}", def.name);
        assert_eq!(entered(&[], def, Some(&AS_FOOD)), (0, 0, 0, None), "{} as Food", def.name);
        assert_eq!(token(&[], |table| Copiable::of(table.id_of(def))), is, "a token of {}", def.name);
        assert_eq!(token(&[], demon), (0, 0, 0, None), "a Demon of {}", def.name);
        // Under a static ability that changes nothing of it (the judged path).
        assert_eq!(entered(&[&DRESS_DOWN], def, None), is, "{} judged", def.name);
        assert_eq!(token(&[&DRESS_DOWN], |table| Copiable::of(table.id_of(def))), is, "a token of {} judged", def.name);
    }
}

/// CR 613.1f, 614.12: one that would have lost all its abilities there has none of these. A battle is still a battle, and
/// protected (CR 310.9a is no ability of it). A Saga land whose land types an effect sets has lost its own too (CR 305.7; the
/// Secrets of Strixhaven Update Bulletin: Urza's Saga under Blood Moon enters with none) - and one given read ahead after
/// that has no chapter left, and so no number to choose (CR 715.3b, 715.2d).
#[test]
fn one_that_would_have_lost_all_its_abilities_enters_with_none_of_them() {
    for (def, is) in [(&WALKER, (0, 0, 0, None)), (&SIEGE, (0, 0, 0, Some(P1))), (&SAGA, (0, 0, 0, None))] {
        assert_eq!(entered(&[&HUMBLER], def, None), is, "{}", def.name);
        assert_eq!(token(&[&HUMBLER], |table| Copiable::of(table.id_of(def))), is, "a token of {}", def.name);
    }
    assert_eq!(entered(&[&MOON], &SAGA, None), (0, 0, 0, None));
    assert_eq!(entered(&[&MOON, &READER], &SAGA, None), (0, 0, 0, None));
}

/// One to cast.
static SAGA_SPELL: CardDef = CardDef { name: "Intrinsic Test Saga Spell", types: TypeSet::of(&[CardType::Enchantment]), ..SAGA };

fn be_creature(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.types = TypeSet::of(&[CardType::Creature]);
}

/// "As long as it has one or more loyalty counters on it, it's a 3/4 creature" and no planeswalker (Kaito, Bane of Nightmares, on
/// his controller's turn).
static KAITO: CardDef = CardDef { name: "Intrinsic Test Kaito", statics: &[static_ability(Layer::Type, has_loyalty, be_creature, "")], ..WALKER };

fn enters_tapped(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.tapped = true;
    Ok(())
}

/// A planeswalker with an "enters tapped" of its own.
static TAPPED_WALKER: CardDef = CardDef { name: "Intrinsic Test Tapped Walker", text: "It enters tapped.", enters: Some(enters_tapped), ..WALKER };

fn a_permanent_enters(_: &dyn Query, asker: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && z.object != asker.source && !z.tapped)
}

fn a_creature_enters(q: &dyn Query, asker: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && z.object != asker.source && q.chars(z.object).is(CardType::Creature))
}

fn a_planeswalker_enters(q: &dyn Query, asker: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && z.object != asker.source && q.chars(z.object).is(CardType::Planeswalker))
}

fn tapped(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ZoneChange(z) = p {
        z.tapped = true;
    }
}

fn untapped(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ZoneChange(z) = p {
        z.tapped = false;
    }
}

fn one_more<const KIND: usize>(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ZoneChange(z) = p {
        z.counters[KIND] += 1;
    }
}

const LOYALTY: usize = CounterKind::Loyalty as usize;
const PLUS_ONE: usize = CounterKind::PlusOne as usize;

/// "Other permanents enter tapped."
static TAPPER: CardDef = CardDef {
    name: "Intrinsic Test Tapper",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, a_permanent_enters, tapped, "permanents enter tapped")],
    ..CardDef::BLANK
};
/// "Other creatures enter with an additional +1/+1 counter." (Deanna Troi's)
static TROI: CardDef = CardDef {
    name: "Intrinsic Test Troi",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, a_creature_enters, one_more::<PLUS_ONE>, "an additional +1/+1 counter")],
    ..CardDef::BLANK
};
fn exiled(q: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ZoneChange(z) = p {
        z.to = Zone::exile(q.obj(z.object).owner);
    }
}

/// "If another permanent would enter, exile it instead."
static EXILER: CardDef = CardDef {
    name: "Intrinsic Test Exiler",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, a_permanent_enters, exiled, "exiled instead")],
    ..CardDef::BLANK
};
/// "Other creatures enter untapped."
static UNTAPPER: CardDef = CardDef {
    name: "Intrinsic Test Untapper",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, a_creature_enters, untapped, "creatures enter untapped")],
    ..CardDef::BLANK
};
/// "Planeswalkers enter with an additional loyalty counter." (Oath of Gideon's)
static OATH: CardDef = CardDef {
    name: "Intrinsic Test Oath",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, a_planeswalker_enters, one_more::<LOYALTY>, "an additional loyalty counter")],
    ..CardDef::BLANK
};

fn is_tapped(q: &dyn LayerQuery, _: ObjectId, id: ObjectId, _: &Chars) -> bool {
    q.state().obj(id).tapped
}

/// "Tapped permanents lose all abilities."
static FREEZER: CardDef = CardDef { name: "Intrinsic Test Freezer", statics: &[loses_all_abilities(is_tapped, "")], ..HUMBLER };

/// "Return this spell's target to the battlefield with an additional +1/+1 counter on it if it's a creature and an additional
/// loyalty counter on it if it's a planeswalker" (Semester's End's), here of the one card in your graveyard.
fn return_it(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let card = g.state().zone(Zone::graveyard(item.controller))[0];
    let parts = &[(CounterKind::PlusOne, EnteringIs::Type(CardType::Creature)), (CounterKind::Loyalty, EnteringIs::Type(CardType::Planeswalker))];
    g.put_onto_battlefield_with_counters_if(card, item.controller, false, CountersIf { amount: 1, parts })?;
    Ok(())
}

static RETURNER: CardDef =
    CardDef { name: "Intrinsic Test Returner", types: TypeSet::of(&[CardType::Instant]), spell: spell(&[], return_it), ..CardDef::BLANK };

/// How a permanent entered, or is in exile where it was exiled instead: its loyalty, defense, lore and +1/+1 counters, whether it's tapped, and the hints of each order of
/// replacement effects its controller was asked for.
#[derive(Debug, PartialEq)]
struct Way {
    counters: (i32, i32, i32, i32),
    tapped: bool,
    asked: Vec<Vec<String>>,
}

/// `cast`, cast from your hand beside `board`, with `back` in your graveyard: how the permanent it becomes, or else the card it
/// returns, entered, each order of replacement effects answered with the effect whose hint has `first` in it, and any after the
/// first that has none such with the first offered.
fn cast(board: &[&'static CardDef], cast: &'static CardDef, back: Option<&'static CardDef>, first: &str) -> Way {
    use cantrip_state::{Frame, FrameKind};
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &WALKER, &SIEGE, &SAGA, &SAGA_SPELL, &NINJA, &KAITO, &TAPPED_WALKER, &TAPPER, &TROI, &UNTAPPER, &OATH, &FREEZER, &DRESS_DOWN, &RETURNER, &MOON, &EXILER,
    ])));
    let deck = || vec![table.id_of(&SAGA); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.active = P0;
        t.priority = P0;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.state.update_player(P0, |p| p.turn_began = 1);
    for def in board {
        put(&mut g, table, def, Zone::BATTLEFIELD);
    }
    let card = put(&mut g, table, cast, Zone::hand(P0));
    let returning = back.map(|def| put(&mut g, table, def, Zone::graveyard(P0)));
    let mut asked = Vec::new();
    let mut begun = false;
    for _ in 0..60 {
        g.run();
        let moved = returning.or_else(|| g.state.obj(card).became.filter(|_| cast.spell.is_none())).unwrap_or(card);
        if let Some(new) = g.state.obj(moved).became.filter(|&new| matches!(g.state.obj(new).zone.kind(), ZoneKind::Battlefield | ZoneKind::Exile)) {
            let o = g.state.obj(new);
            let n = |kind| o.counters(kind);
            let counters = (n(CounterKind::Loyalty), n(CounterKind::Defense), n(CounterKind::Lore), n(CounterKind::PlusOne));
            return Way { counters, tapped: o.tapped, asked };
        }
        let r = g.pending().cloned().expect("a question");
        let reply = match &r.kind {
            RequestKind::Priority { options } => match options.iter().find(|o| o.source == Some(card)) {
                Some(option) if !begun => {
                    begun = true;
                    Answer::Act(Action::of(option))
                }
                _ => Answer::Pass,
            },
            RequestKind::PayCosts { options, .. } => {
                let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("it costs nothing");
                Answer::Act(Action::of(pay))
            }
            RequestKind::ChooseReplacement { hints, .. } => {
                assert_eq!(r.player, P0, "its controller orders them (CR 616.1)");
                let pick = hints.iter().position(|h| h.contains(first));
                assert!(pick.is_some() || !asked.is_empty(), "no {first:?} in {hints:?}");
                let pick = pick.unwrap_or(0);
                asked.push(hints.iter().map(|h| h.to_string()).collect());
                Answer::Index(pick as u8)
            }
            other => panic!("unexpected question {other:?}"),
        };
        g.answer(r.id, r.player, reply).expect("a legal answer");
    }
    panic!("it never entered");
}

const ITS_LOYALTY: &str = "its loyalty counters";

/// CR 616.1, 306.5b: one that loyalty counters make a creature, which loses its abilities there. Its printed loyalty and the
/// additional counter of its own are asked in order, and either one applied leaves it without the other.
#[test]
fn its_printed_loyalty_is_ordered_with_its_own_additional_counter() {
    for (first, loyalty) in [(ITS_LOYALTY, 4), ("additional", 1)] {
        let way = cast(&[&DRESS_DOWN], &NINJA, None, first);
        assert_eq!((way.counters, way.asked.len()), ((loyalty, 0, 0, 0), 1), "{first} first: {way:?}");
    }
}

/// "Planeswalkers you control enter with an additional loyalty counter", as one that stops being a planeswalker with loyalty
/// counters on it enters: its printed loyalty first, and that applies to it no more; that first, and it's no planeswalker with a
/// printed loyalty to enter with (CR 616.1f). Never both.
#[test]
fn its_printed_loyalty_and_another_effect_apply_in_the_order_its_controller_chooses() {
    for (first, loyalty) in [(ITS_LOYALTY, 4), ("additional loyalty", 1)] {
        let way = cast(&[&OATH], &KAITO, None, first);
        assert_eq!(way.counters, (loyalty, 0, 0, 0), "{first} first");
        assert_eq!(way.asked.len(), 1, "{way:?}");
        assert!(way.asked[0][0].contains(ITS_LOYALTY), "offered first: {way:?}");
    }
    // The counters of the effect putting it there (`Entering::counters_if`): a creature once it has its loyalty.
    for (first, loyalty, plus_one) in [(ITS_LOYALTY, 4, 1), ("the additional counters", 1, 0)] {
        let way = cast(&[], &RETURNER, Some(&KAITO), first);
        assert_eq!((way.counters, way.asked.len()), ((loyalty, 0, 0, plus_one), 1), "{first} first: {way:?}");
    }
}

/// An effect that takes the ability: "enters tapped" where tapped permanents have none.
#[test]
fn its_counters_are_ordered_with_an_effect_that_takes_the_ability_giving_them() {
    for (def, all) in [(&WALKER, (4, 0, 0, 0)), (&SIEGE, (0, 5, 0, 0)), (&SAGA_SPELL, (0, 0, 1, 0))] {
        for (first, counters) in [("it enters with its", all), ("permanents enter", (0, 0, 0, 0))] {
            let way = cast(&[&FREEZER, &TAPPER], def, None, first);
            assert_eq!((way.counters, way.tapped, way.asked.len()), (counters, true, 1), "{}, {first} first: {way:?}", def.name);
        }
    }
    // Its own "enters tapped" as much as another's.
    for (first, loyalty) in [(ITS_LOYALTY, 4), ("It enters tapped.", 0)] {
        let way = cast(&[&FREEZER], &TAPPED_WALKER, None, first);
        assert_eq!((way.counters, way.tapped, way.asked.len()), ((loyalty, 0, 0, 0), true, 1), "{first} first: {way:?}");
    }
}

/// CR 616.1f, 614.12: an effect about creatures applies to one that is a creature once it has its loyalty, with nothing to
/// order: nothing else applies until then. Nor is anything asked where another effect is the same before and after.
#[test]
fn an_effect_its_loyalty_lets_apply_applies_after_it_unasked() {
    let way = |tapped| Way { counters: (4, 0, 0, 1), tapped, asked: Vec::new() };
    assert_eq!(cast(&[&TROI], &KAITO, None, ""), way(false));
    assert_eq!(cast(&[&TROI, &TAPPER], &KAITO, None, ""), way(true));
}

/// CR 614.6: an effect that exiles it instead leaves nothing of how it would have entered, so where its loyalty comes among that
/// effect and the one it lets apply makes no difference, and nobody is asked.
#[test]
fn its_loyalty_is_not_ordered_where_it_is_exiled_instead() {
    assert_eq!(cast(&[&EXILER, &TROI], &KAITO, None, ""), Way { counters: (0, 0, 0, 0), tapped: false, asked: Vec::new() });
}

/// "Creatures enter untapped", which its loyalty lets apply, beside "permanents enter tapped": with its loyalty first it can be
/// untapped and then tapped, so where its loyalty comes is asked though it makes no difference to "enters tapped" itself.
#[test]
fn its_loyalty_is_ordered_where_it_lets_an_effect_apply_before_another() {
    for (first, tapped, asked) in [(ITS_LOYALTY, true, 2), ("permanents enter", false, 1)] {
        let way = cast(&[&UNTAPPER, &TAPPER], &KAITO, None, first);
        assert_eq!((way.counters, way.tapped, way.asked.len()), ((4, 0, 0, 0), tapped, asked), "{first} first: {way:?}");
    }
}

fn as_the_first_there(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    let first = g.state().battlefield()[0];
    // Whichever of the two it is.
    let parts = &[(CounterKind::Loyalty, EnteringIs::Type(CardType::Planeswalker)), (CounterKind::Loyalty, EnteringIs::Type(CardType::Creature))];
    let counters = CountersIf { amount: 1, parts };
    entering.enter_as_copy_of(first, g.copiable_values(first), CopyAlso { counters: Some(counters), ..CopyAlso::NONE });
    Ok(())
}

/// "It enters as a copy of [the first permanent there], except it enters with an additional loyalty counter." (Spark Double's)
static DOUBLE: CardDef =
    CardDef { name: "Intrinsic Test Double", types: TypeSet::of(&[CardType::Creature]), enters_as_copy: Some(as_the_first_there), ..CardDef::BLANK };

/// CR 614.12: the counters the instruction putting it there gives it are on the permanent it would be, so one that loyalty
/// counters make no planeswalker has none of its printed ones (Tawnos's Coffin returning Kaito, Bane of Nightmares). The
/// additional one of the copy effect it enters by doesn't take them (Spark Double's ruling: "the appropriate number of loyalty
/// counters as printed on the card plus one"), but the instruction's do, of a copy too.
#[test]
fn the_counters_it_is_put_there_with_are_judged_and_those_of_its_copy_effect_are_not() {
    for (def, given, copied, loyalty) in
        [(&WALKER, 1, None, 5), (&KAITO, 1, None, 1), (&DOUBLE, 0, Some(&KAITO), 5), (&DOUBLE, 1, Some(&KAITO), 2), (&DOUBLE, 1, Some(&WALKER), 6)]
    {
        let (mut game, table) = game(copied.as_slice());
        let card = put(&mut game, table, def, Zone::hand(P0));
        let new = ops::put_onto_battlefield_with(&mut cx(&mut game), &[(card, P0, false)], ZoneReason::Other, &[(CounterKind::Loyalty, given)]);
        let new = new.expect("nothing is asked")[0];
        assert_eq!(game.state.obj(new).counters(CounterKind::Loyalty), loyalty, "{} with {given}, as {:?}", def.name, copied.map(|c| c.name));
    }
}

/// One its move had no entry prepared for (a discarded card put onto the battlefield instead) has its printed loyalty too.
#[test]
fn one_put_there_with_no_entry_prepared_has_its_printed_loyalty() {
    let (mut game, table) = game(&[]);
    let card = put(&mut game, table, &WALKER, Zone::hand(P0));
    let new = ops::move_together(&mut cx(&mut game), &[ops::Moving::to(card, Zone::BATTLEFIELD)], ZoneReason::Other);
    assert_eq!(game.state.obj(new[0]).counters(CounterKind::Loyalty), 4);
}

/// CR 616.1: nobody is asked where the order can't make a difference - a planeswalker, a battle or a Saga beside an additional
/// counter, "enters tapped", its own or another's, and a static ability that would change it no differently for any of them.
#[test]
fn nothing_is_asked_where_no_order_makes_a_difference() {
    let way = |counters, tapped| Way { counters, tapped, asked: Vec::new() };
    assert_eq!(cast(&[], &WALKER, None, ""), way((4, 0, 0, 0), false));
    assert_eq!(cast(&[&OATH], &WALKER, None, ""), way((5, 0, 0, 0), false));
    assert_eq!(cast(&[&OATH, &DRESS_DOWN], &WALKER, None, ""), way((5, 0, 0, 0), false));
    assert_eq!(cast(&[], &RETURNER, Some(&WALKER), ""), way((5, 0, 0, 0), false));
    assert_eq!(cast(&[], &TAPPED_WALKER, None, ""), way((4, 0, 0, 0), true));
    assert_eq!(cast(&[&DRESS_DOWN, &MOON], &TAPPED_WALKER, None, ""), way((4, 0, 0, 0), true));
    for (def, all) in [(&WALKER, (4, 0, 0, 0)), (&SIEGE, (0, 5, 0, 0)), (&SAGA_SPELL, (0, 0, 1, 0))] {
        assert_eq!(cast(&[&TAPPER, &TROI], def, None, ""), way(all, true), "{}", def.name);
    }
}
