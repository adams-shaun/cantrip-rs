//! The words an ability reads that an effect gave its object (CR 612.1, 612.3): those of the text that gave it, or of the card
//! that lent it (`layers::granted_words`), never the object's own, whatever has changed them - as the ability triggers, as it
//! looks back at an object that has gone (CR 603.10a), and where the one that lent it was given it too. Over test cards whose
//! text says "Goblin", and over the printed cards that lend the abilities of others.

use crate::{layers, Cx, Game, Setup};
use cantrip_api::*;
use cantrip_mechanics::lands;
use cantrip_state::{Frame, FrameKind};

pub(crate) const YOU: PlayerId = PlayerId(0);

/// One life where the ability's text says "Goblin", as printed; 100 where it has been changed to "Elf".
pub(crate) fn tell_word(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let changed = g.words(item.object).subtype(Subtype::Goblin) == Subtype::Elf;
    g.gain_life(item.controller, if changed { 100 } else { 1 });
    Ok(())
}

pub(crate) fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

fn bears(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, chars: &Chars) -> bool {
    chars.name == BEAR.name
}

fn give<const N: usize>(view: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.grant_ability_from(AbilityRef::delayed(view.cards().id_of([&LORD, &MOURNER, &TRAINER][N]), 0), ObjectId::NONE);
}

fn another_dies(_: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    matches!(event, Event::ZoneChange { old, from, to, .. } if *old != source && from.is(ZoneKind::Battlefield) && to.is(ZoneKind::Graveyard)).then_some(Fired::default())
}

pub(crate) static FILLER: CardDef = CardDef { name: "Given Words Filler", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
pub(crate) static BEAR: CardDef = CardDef { name: "Given Words Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
static OTHER: CardDef = CardDef { name: "Given Words Other", ..BEAR };
/// "Bears have 'When this creature dies, [something about Goblins].'"
static LORD: CardDef = CardDef {
    name: "Given Words Lord",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, bears, give::<0>, "Bears have \"When this creature dies, gain Goblin life.\"")],
    delayed: &[triggered(cantrip_mechanics::triggers::THIS_DIES, tell_word, "When this creature dies, gain Goblin life.")],
    ..CardDef::BLANK
};
/// "Bears have 'Whenever another creature dies, [something about Goblins].'"
static MOURNER: CardDef = CardDef {
    name: "Given Words Mourner",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, bears, give::<1>, "Bears have \"Whenever another creature dies, gain Goblin life.\"")],
    delayed: &[triggered(when(EventMask::ZONE_CHANGE, another_dies), tell_word, "Whenever another creature dies, gain Goblin life.")],
    ..CardDef::BLANK
};
/// "Bears have '{T}: [something about Goblins].'"
static TRAINER: CardDef = CardDef {
    name: "Given Words Trainer",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, bears, give::<2>, "Bears have \"{T}: Gain Goblin life.\"")],
    delayed: &[ability(TAP, tell_word, "{T}: Gain Goblin life.")],
    ..CardDef::BLANK
};
/// A creature that prints such an ability: "{T}: [something about Goblins]."
static TEACHER: CardDef = CardDef { name: "Given Words Teacher", abilities: &[ability(TAP, tell_word, "{T}: Gain Goblin life.")], ..BEAR };
/// A creature that prints "When this creature dies, [something about Goblins]."
static MARTYR: CardDef = CardDef { name: "Given Words Martyr", abilities: &[triggered(cantrip_mechanics::triggers::THIS_DIES, tell_word, "When this creature dies, gain Goblin life.")], ..BEAR };
static SWAMP: CardDef = CardDef {
    name: "Swamp",
    types: TypeSet::of(&[CardType::Land]),
    subtypes: SubtypeSet::of(&[Subtype::Swamp]),
    ..CardDef::BLANK
};
fn tap_a_swamp(q: &dyn Query, asker: &Asker, event: &Event) -> Option<Fired> {
    matches!(event, Event::TappedForMana { permanent, .. } if q.chars(*permanent).has_subtype(q.words(asker.source).subtype(Subtype::Swamp))).then_some(Fired::default())
}
fn add_black(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_mana(item.controller, Mana::B, 1);
    Ok(())
}
/// "Whenever you tap a Swamp for mana, add an additional {B}." (Crypt Ghast's.)
static GHAST: CardDef = CardDef {
    name: "Given Words Ghast",
    abilities: &[triggered(when_asked(EventMask::TAPPED, tap_a_swamp), add_black, "Whenever you tap a Swamp for mana, add an additional {B}.").mana_ability(TriggeredMana::One(Mana::B))],
    ..BEAR
};
/// "When you control no Islands, [nothing]." (Dand\u{e2}n's, without the sacrifice.)
static DIVER: CardDef = CardDef { name: "Given Words Diver", abilities: &[state_triggered(lands::you_control_no_islands, nothing, "When you control no Islands, nothing.")], ..BEAR };
static ISLAND: CardDef = CardDef { name: "Island", subtypes: SubtypeSet::of(&[Subtype::Island]), ..SWAMP };

fn game() -> Game {
    game_with(&[])
}

/// A game of every card, the test cards and `more`, its main phase reached.
pub(crate) fn game_with(more: &[&'static CardDef]) -> Game {
    let cards: &'static CardTable = Box::leak(Box::new(CardTable::new(
        cantrip_cards::all().into_iter().filter(|c| c.name != SWAMP.name && c.name != ISLAND.name)
            .chain([&FILLER, &BEAR, &OTHER, &LORD, &MOURNER, &TRAINER, &TEACHER, &SWAMP, &GHAST, &DIVER, &ISLAND, &MARTYR])
            .chain(more.iter().copied()),
    )));
    let deck = || vec![cards.id_of(&FILLER); 20];
    let mut g = Game::new(cards, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.number = 3;
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.verify = true;
    g
}

pub(crate) fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: Some(YOU), producing: None, reached: None }
}

pub(crate) fn real(g: &Game, name: &str) -> &'static CardDef {
    g.cards.get(g.cards.find(name).expect("the card"))
}

pub(crate) fn put_in(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let mut obj = Obj::new(g.cards.id_of(def), YOU, zone);
    obj.timestamp = g.state.timestamp();
    let id = g.state.push_obj(obj);
    g.state.zone_push(zone, id);
    if !def.statics.is_empty() {
        g.state.see_statics();
    }
    id
}

pub(crate) fn put(g: &mut Game, def: &'static CardDef) -> ObjectId {
    put_in(g, def, Zone::BATTLEFIELD)
}

/// Replaces all instances of one word of `id`'s text with another (Artificial Evolution, Magical Hack).
pub(crate) fn change(g: &mut Game, id: ObjectId, from: Subtype, to: Subtype) {
    cantrip_mechanics::text_change::change(&mut cx(g), id, id, (Word::Subtype(from), Word::Subtype(to)), Duration::Indefinite);
}

/// Koh, the Face Stealer with `def` exiled with it and chosen, and the card in exile.
pub(crate) fn koh_with(g: &mut Game, def: &'static CardDef) -> (ObjectId, ObjectId) {
    let koh = real(g, "Koh, the Face Stealer");
    let koh = put(g, koh);
    let card = put(g, def);
    (koh, choose_for(g, koh, card))
}

/// Exiles `card` with Koh and chooses it.
pub(crate) fn choose_for(g: &mut Game, koh: ObjectId, card: ObjectId) -> ObjectId {
    let mut cx = cx(g);
    let by = cx.cards().linked_to(cx.s(), koh);
    let exiled = cantrip_api::Game::exile_with(&mut cx, &[card], by, false)[0];
    cantrip_api::Game::remember_chosen_object(&mut cx, by, exiled);
    exiled
}

/// Passes until a player may act with nothing waiting to be put on the stack.
pub(crate) fn to_priority(g: &mut Game) {
    loop {
        g.run();
        let r = g.pending().cloned().expect("a question");
        let answer = match &r.kind {
            RequestKind::Priority { .. } => return,
            RequestKind::OrderTriggers { sources, .. } => Answer::Order((0..sources.len() as u32).collect()),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, answer).expect("a legal answer");
    }
}

fn resolve_all(g: &mut Game) {
    while !g.state.stack.is_empty() {
        let r = g.pending().cloned().expect("a question");
        g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
        to_priority(g);
    }
}

pub(crate) fn life_gained(g: &Game) -> i32 {
    i32::from(g.state.player(YOU).life) - 20
}

/// What each of `id`'s abilities of `text`, in the order it has them, reads "Goblin" as: none for one that reads its object's own
/// words.
fn read_by(g: &Game, id: ObjectId, text: &str) -> Vec<Option<Subtype>> {
    let chars = g.chars(id);
    let given = |slot: usize| layers::granted_words_at(g.cards, &g.state, &g.log, id, &chars, slot).map(|w| w.subtype(Subtype::Goblin));
    let is = |a: AbilityRef| matches!(g.cards.ability(a), AbilityDef::Activated(d) if d.text == text);
    chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some_and(is)).map(|(slot, _)| given(slot)).collect()
}

/// An ability that looks back reads the words of the text that gave it as they were just before the event, the giver's leaving
/// with its object included: the static ability's source's, or the ones a resolved effect's text had as it resolved.
#[test]
fn a_given_dies_ability_reads_the_giving_text_as_it_was() {
    for resolved in [false, true] {
        for giver_changed in [false, true] {
            for holder_changed in [false, true] {
                for together in [false, true] {
                    let mut g = game();
                    let bear = put(&mut g, &BEAR);
                    let giver = put(&mut g, if resolved { &FILLER } else { &LORD });
                    if giver_changed {
                        change(&mut g, giver, Subtype::Goblin, Subtype::Elf);
                    }
                    if resolved {
                        let ability = AbilityRef::delayed(g.cards.id_of(&LORD), 0);
                        cantrip_api::Game::add_effect(&mut cx(&mut g), giver, bear, EffectKind::AddAbility(ability), Duration::Indefinite);
                    }
                    if holder_changed {
                        change(&mut g, bear, Subtype::Goblin, Subtype::Elf);
                    }
                    cantrip_api::Game::destroy_all(&mut cx(&mut g), &[bear, giver][..if together { 2 } else { 1 }]);
                    to_priority(&mut g);
                    assert_eq!(g.state.stack.len(), 1);
                    resolve_all(&mut g);
                    assert_eq!(life_gained(&g), if giver_changed { 100 } else { 1 }, "resolved {resolved}, giver {giver_changed}, holder {holder_changed}, together {together}");
                }
            }
        }
    }
}

/// So does one of a permanent that stays, about another that died, where its giver left at the same time.
#[test]
fn a_given_look_back_ability_of_a_permanent_that_stays_reads_the_giving_text_as_it_was() {
    for giver_changed in [false, true] {
        for holder_changed in [false, true] {
            for together in [false, true] {
                let mut g = game();
                let bear = put(&mut g, &BEAR);
                let other = put(&mut g, &OTHER);
                let giver = put(&mut g, &MOURNER);
                if giver_changed {
                    change(&mut g, giver, Subtype::Goblin, Subtype::Elf);
                }
                if holder_changed {
                    change(&mut g, bear, Subtype::Goblin, Subtype::Elf);
                }
                cantrip_api::Game::destroy_all(&mut cx(&mut g), &[other, giver][..if together { 2 } else { 1 }]);
                to_priority(&mut g);
                let times = g.state.stack.len() as i32;
                assert_eq!(times, if together { 2 } else { 1 }, "the Enchantment is seen leaving too");
                resolve_all(&mut g);
                assert_eq!(life_gained(&g), times * if giver_changed { 100 } else { 1 }, "giver {giver_changed}, holder {holder_changed}, together {together}");
            }
        }
    }
}

/// Text changed on a donor on the battlefield (CR 613.1c before 613.1f): the ability it lends is the one its text says now.
/// Text changed on the object it is lent to leaves it alone (CR 612.3).
#[test]
fn an_ability_lent_by_a_creature_on_the_battlefield_reads_that_creatures_text() {
    let text = "{T}: Gain Goblin life.";
    for (donor, holder) in [(None, None), (Some(Subtype::Elf), None), (None, Some(Subtype::Orc)), (Some(Subtype::Elf), Some(Subtype::Orc))] {
        let mut g = game();
        let marvin = real(&g, "Marvin, Murderous Mimic");
        let marvin = put(&mut g, marvin);
        let teacher = put(&mut g, &TEACHER);
        for (id, to) in [(teacher, donor), (marvin, holder)] {
            if let Some(to) = to {
                change(&mut g, id, Subtype::Goblin, to);
            }
        }
        assert_eq!(read_by(&g, marvin, text), [Some(donor.unwrap_or(Subtype::Goblin))], "donor {donor:?}, holder {holder:?}");
    }
}

/// A donor lends an ability it was itself given as the giving text has it: neither the donor's words nor the borrower's. Of
/// two the donor has, its own and the given one, each is lent in its own words.
#[test]
fn an_ability_the_donor_was_given_is_lent_in_the_giving_text() {
    let text = "{T}: Gain Goblin life.";
    for own in [false, true] {
        let mut g = game();
        let marvin = real(&g, "Marvin, Murderous Mimic");
        let marvin = put(&mut g, marvin);
        let bear = put(&mut g, if own { &TEACHER } else { &BEAR });
        let trainer = put(&mut g, if own { &FILLER } else { &TRAINER });
        change(&mut g, trainer, Subtype::Goblin, Subtype::Elf);
        if own {
            let ability = AbilityRef { card: g.cards.id_of(&TEACHER), index: 0 };
            cantrip_api::Game::add_effect(&mut cx(&mut g), trainer, bear, EffectKind::AddAbility(ability), Duration::Indefinite);
        }
        change(&mut g, bear, Subtype::Goblin, Subtype::Orc);
        change(&mut g, marvin, Subtype::Goblin, Subtype::Merfolk);
        assert_eq!(read_by(&g, marvin, text), if own { vec![Some(Subtype::Orc), Some(Subtype::Elf)] } else { vec![Some(Subtype::Elf)] }, "own: {own}");
    }
}

/// A card in exile is a new object, its text as printed (CR 400.7), whatever had changed the permanent it was; what it lends
/// says what the card says, whatever is done to the text of the object it is lent to.
#[test]
fn an_ability_lent_by_a_card_in_exile_reads_the_card() {
    let mut g = game();
    let koh = real(&g, "Koh, the Face Stealer");
    let koh = put(&mut g, koh);
    let teacher = put(&mut g, &TEACHER);
    change(&mut g, teacher, Subtype::Goblin, Subtype::Elf);
    change(&mut g, koh, Subtype::Goblin, Subtype::Orc);
    choose_for(&mut g, koh, teacher);
    assert_eq!(read_by(&g, koh, "{T}: Gain Goblin life."), [Some(Subtype::Goblin)]);
}

/// A state trigger an effect gave its object is asked of the giving text (CR 603.8, 612.3), each time a player would receive
/// priority and after an event alike, and goes on the stack with its words.
#[test]
fn a_lent_state_trigger_is_asked_in_the_lending_cards_words() {
    for (island, leaves) in [(true, false), (true, true), (false, false)] {
        let mut g = game();
        let (koh, _) = koh_with(&mut g, &DIVER);
        let island = island.then(|| put(&mut g, &ISLAND));
        change(&mut g, koh, Subtype::Island, Subtype::Swamp);
        if leaves {
            cantrip_api::Game::return_to_hand(&mut cx(&mut g), &[island.expect("an Island")]);
        }
        to_priority(&mut g);
        let triggered: Vec<_> = g.state.stack.iter().map(|i| (i.object, i.words.is_printed())).collect();
        assert_eq!(triggered, if island.is_some() && !leaves { vec![] } else { vec![(koh, true)] }, "{island:?}, leaves: {leaves}");
    }
}

/// So is a triggered mana ability (CR 605.1b, 605.4a).
#[test]
fn a_lent_triggered_mana_ability_is_asked_in_the_lending_cards_words() {
    let mut g = game();
    let (koh, _) = koh_with(&mut g, &GHAST);
    let swamp = put(&mut g, &SWAMP);
    change(&mut g, koh, Subtype::Swamp, Subtype::Island);
    to_priority(&mut g);
    let r = g.pending().cloned().expect("a question");
    let RequestKind::Priority { options } = &r.kind else { panic!("priority") };
    let tap = options.iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(swamp)).expect("the Swamp's");
    g.answer(r.id, r.player, Answer::Act(Action::of(tap))).expect("a legal answer");
    to_priority(&mut g);
    assert_eq!(g.state.player(YOU).pool.get(Mana::B), 2);
}

/// A copy of a lent ability that looked back (CR 707.10: Strionic Resonator) has the words the ability was put on the stack with,
/// though the object it was lent to has gone.
#[test]
fn a_copy_of_a_lent_dies_ability_has_its_words() {
    let mut g = game();
    let (koh, _) = koh_with(&mut g, &MARTYR);
    change(&mut g, koh, Subtype::Goblin, Subtype::Elf);
    cantrip_api::Game::destroy_all(&mut cx(&mut g), &[koh]);
    to_priority(&mut g);
    let serial = g.state.stack.last().expect("the dies ability").serial;
    assert!(matches!(cantrip_api::Game::copy_ability(&mut cx(&mut g), Target::Ability(serial), YOU, false), Ok(Some(_))));
    let words: Vec<_> = g.state.stack.iter().map(|i| (i.copied, i.words.subtype(Subtype::Goblin))).collect();
    assert_eq!(words, [(false, Subtype::Goblin), (true, Subtype::Goblin)]);
}

/// A permanent that becomes a copy keeps an ability an effect gave it, in the giving text. The copied text is the one printed, no
/// text change on the original being copied (CR 707.2), as the permanent's own text changes leave it (CR 613.1a, 613.1c). Marvin,
/// Murderous Mimic borrows each in its own words.
#[test]
fn a_permanent_that_becomes_a_copy_keeps_a_given_ability_in_the_giving_text() {
    let text = "{T}: Gain Goblin life.";
    for changed in [None, Some(Subtype::Orc)] {
        let mut g = game();
        let bear = put(&mut g, &BEAR);
        let giver = put(&mut g, &FILLER);
        change(&mut g, giver, Subtype::Goblin, Subtype::Elf);
        let ability = AbilityRef { card: g.cards.id_of(&TEACHER), index: 0 };
        cantrip_api::Game::add_effect(&mut cx(&mut g), giver, bear, EffectKind::AddAbility(ability), Duration::Indefinite);
        let teacher = put(&mut g, &TEACHER);
        change(&mut g, teacher, Subtype::Goblin, Subtype::Dragon);
        if let Some(to) = changed {
            change(&mut g, bear, Subtype::Goblin, to);
        }
        let mut cx = cx(&mut g);
        let values = cx.copiable_values(teacher);
        cantrip_api::Game::become_copy(&mut cx, giver, bear, values, Duration::Indefinite);
        assert_eq!(read_by(&g, bear, text), [None, Some(Subtype::Elf)], "changed: {changed:?}");
        let marvin = real(&g, "Marvin, Murderous Mimic");
        let marvin = put(&mut g, marvin);
        let own = changed.unwrap_or(Subtype::Goblin);
        assert_eq!(read_by(&g, marvin, text), [Some(own), Some(Subtype::Elf), Some(Subtype::Dragon)], "changed: {changed:?}");
    }
}

/// An ability lent on: Marvin borrows from Koh what the card exiled with Koh lent it, in that card's words, beside what another
/// creature prints, in that creature's.
#[test]
fn an_ability_lent_twice_over_reads_the_card_that_prints_it() {
    let text = "{T}: Gain Goblin life.";
    let mut g = game();
    let marvin = real(&g, "Marvin, Murderous Mimic");
    let marvin = put(&mut g, marvin);
    let (koh, _) = koh_with(&mut g, &TEACHER);
    let teacher = put(&mut g, &TEACHER);
    for (id, to) in [(marvin, Subtype::Merfolk), (koh, Subtype::Orc), (teacher, Subtype::Elf)] {
        change(&mut g, id, Subtype::Goblin, to);
    }
    assert_eq!(read_by(&g, koh, text), [Some(Subtype::Goblin)]);
    assert_eq!(read_by(&g, marvin, text), [Some(Subtype::Goblin), Some(Subtype::Elf)]);
}
