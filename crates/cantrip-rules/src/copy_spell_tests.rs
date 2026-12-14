//! A copy of a spell was paid for by no one (CR 707.10): what the mana spent on the original did to it (CR 106.6: Cavern of
//! Souls' "can't be countered", Arena of Glory's haste) is not the copy's. Over test cards: no printed card in the engine
//! copies a creature or legendary spell, the only spells such mana pays for.

use crate::actions::stack_item;
use crate::{Cx, Game, Setup, ops};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);

static BEAST: CardDef = CardDef {
    name: "Copy Test Beast",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..CardDef::BLANK
};

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

#[test]
fn a_copy_of_a_spell_made_uncounterable_and_hasty_by_its_mana_is_neither() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&BEAST])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let spell = game.state.push_obj(Obj::new(table.id_of(&BEAST), YOU, Zone::STACK));
    game.state.zone_push(Zone::STACK, spell);
    game.state.update_obj(spell, |o| o.marks.cant_be_countered = true);
    let haste = EffectKind::AddKeywords(Keywords::of(&[Keyword::Haste]));
    let timestamp = game.state.timestamp();
    game.state.effect_push(ContinuousEffect { source: spell, controller: YOU, timestamp, affected: spell, kind: haste, duration: Duration::EndOfTurn, words: Words::NONE });
    game.state.stack_push(stack_item(StackKind::Spell, spell, AbilityRef { card: table.id_of(&BEAST), index: 0 }, YOU, &[]));
    game.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    let copy = ops::copy_spell(&mut cx(&mut game), spell, YOU, false).ok().flatten().expect("the spell is copied");
    assert_ne!(copy, spell);
    let (original, copied) = (game.state.obj(spell).marks, game.state.obj(copy).marks);
    let hasty = |id| crate::layers::chars(game.cards, &game.state, &game.log, id).has(Keyword::Haste);
    assert!(original.cant_be_countered && hasty(spell), "the original keeps what its mana gave it");
    assert!(!copied.cant_be_countered && !hasty(copy), "the copy keeps what only the original's mana gave it");
    assert_eq!(game.state.stack.len(), 2);
}

static WALKER: CardDef = CardDef {
    name: "Copy Test Walker",
    types: TypeSet::of(&[CardType::Planeswalker]),
    supertypes: Supertypes { basic: false, legendary: true, snow: false, world: false },
    loyalty: Some(3),
    ..CardDef::BLANK
};

/// "The copy isn't legendary and has starting loyalty X" (CR 707.9b): the copy has the exceptions as its copiable values
/// on the stack, keeps them as the token it becomes (CR 707.10f), and enters with that loyalty (CR 306.5b). The original
/// is untouched.
#[test]
fn a_copy_of_a_spell_with_exceptions_has_them_on_the_stack_and_as_its_token() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&WALKER])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let spell = game.state.push_obj(Obj::new(table.id_of(&WALKER), YOU, Zone::STACK));
    game.state.zone_push(Zone::STACK, spell);
    game.state.stack_push(stack_item(StackKind::Spell, spell, AbilityRef { card: table.id_of(&WALKER), index: u8::MAX }, YOU, &[]));
    game.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    let values = cantrip_api::Query::copiable_values(&game, spell).nonlegendary().with_loyalty(5);
    let copy = ops::copy_spell_as(&mut cx(&mut game), spell, YOU, false, Some(values)).ok().flatten().expect("the spell is copied");
    let chars = |game: &Game, id| crate::layers::chars(game.cards, &game.state, &game.log, id);
    assert!(chars(&game, spell).supertypes.legendary, "the original is still legendary");
    assert!(!chars(&game, copy).supertypes.legendary, "the copy isn't legendary on the stack");
    let at = game.state.stack.len() - 1;
    let item = game.state.stack[at];
    assert_eq!(item.object, copy);
    ops::resolve_copy_as_token(&mut cx(&mut game), &item, at).expect("the copy resolves");
    let token = *game.state.battlefield().iter().find(|&&id| game.state.obj(id).token).expect("the copy became a token");
    assert!(!chars(&game, token).supertypes.legendary);
    assert_eq!(game.state.obj(token).counters(CounterKind::Loyalty), 5, "it enters with the excepted loyalty");
}

/// Its entry as the copy test card's `enters` sees it: a +1/+1 counter if the spell it comes from (the one copy `Copied` made)
/// has become it already, a time counter for each kick and a charge counter for each point of X.
fn sees_its_spell(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    let linked = g.history().all().iter().any(|r| matches!(r.event, Event::Copied { copy, .. } if g.obj(copy).became == Some(entering.object)));
    let kicked = g.obj(entering.object).kicked;
    entering.counters[CounterKind::PlusOne as usize] += i32::from(linked);
    entering.counters[CounterKind::Time as usize] += kicked as i32;
    entering.counters[CounterKind::Charge as usize] += entering.x as i32;
    Ok(())
}

static SEER: CardDef = CardDef {
    name: "Copy Test Seer",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    enters: Some(sees_its_spell),
    ..CardDef::BLANK
};

/// Its own replacement sends it to the graveyard instead of the battlefield (CR 614.1a), as Mox Diamond's may.
fn goes_elsewhere(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.instead = Some(Zone::graveyard(entering.controller));
    Ok(())
}

static VANISHER: CardDef = CardDef {
    name: "Copy Test Vanisher",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    enters: Some(goes_elsewhere),
    ..CardDef::BLANK
};

/// A copy of `card`'s spell, kicked twice with X 3, put on the stack and resolved: the copy and the game.
fn resolve_a_copy(card: &'static CardDef) -> (Game, ObjectId) {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([card])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let spell = game.state.push_obj(Obj::new(table.id_of(card), YOU, Zone::STACK));
    game.state.zone_push(Zone::STACK, spell);
    game.state.update_obj(spell, |o| (o.kicked, o.x) = (2, 3));
    let mut item = stack_item(StackKind::Spell, spell, AbilityRef { card: table.id_of(card), index: u8::MAX }, YOU, &[]);
    (item.kicked, item.x) = (2, 3);
    game.state.stack_push(item);
    game.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    let copy = ops::copy_spell(&mut cx(&mut game), spell, YOU, false).ok().flatten().expect("the spell is copied");
    let at = game.state.stack.len() - 1;
    let item = game.state.stack[at];
    ops::resolve_copy_as_token(&mut cx(&mut game), &item, at).expect("the copy resolves");
    (game, copy)
}

/// The token a copy of a permanent spell becomes (CR 707.10f, 608.3f) is judged as it enters as the permanent that spell becomes:
/// the spell has become it already (so "if you cast it", CR 614.1c, 707.12, finds the spell's cast), and it has the kicks and
/// the X the copy copied (CR 707.10).
#[test]
fn the_token_a_copy_becomes_enters_as_the_spell_it_was() {
    let (game, copy) = resolve_a_copy(&SEER);
    let token = *game.state.battlefield().iter().find(|&&id| game.state.obj(id).token).expect("the copy became a token");
    assert_eq!(game.state.obj(copy).became, Some(token));
    let counters = |kind| game.state.obj(token).counters(kind);
    assert_eq!((counters(CounterKind::PlusOne), counters(CounterKind::Time), counters(CounterKind::Charge)), (1, 2, 3));
    assert_eq!((game.state.obj(token).kicked, game.state.obj(token).x), (2, 3));
}

/// A copy whose token never arrives - sent elsewhere instead, it would cease to exist (CR 111.7) - became nothing.
#[test]
fn a_copy_whose_token_does_not_arrive_became_nothing() {
    let (game, copy) = resolve_a_copy(&VANISHER);
    assert!(!game.state.battlefield().iter().any(|&id| game.state.obj(id).token), "no token entered");
    assert_eq!(game.state.obj(copy).became, None);
}
