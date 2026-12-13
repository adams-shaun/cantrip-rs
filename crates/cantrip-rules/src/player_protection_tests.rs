//! A player's protection from a quality of the source (CR 702.16a-c, e, m; `CardDef::player_protection`), and the card type
//! a permanent chooses as it enters (CR 614.12a, 607.2d; `choose::option_as_enters` among `CardType::WORDS`): a test card
//! worded as Serra's Emissary is, "As this creature enters, choose a card type. You and creatures you control have protection
//! from the chosen card type." Every place protection acts on a player asks the one question, `layers::player_protection` -
//! targeting, damage, enchanting - of the source as it is: a spell as it is cast, a permanent through the layers, a source
//! that has left as it last was.

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_mechanics::{choose, protection, targets};
use cantrip_state::{ChoiceRecord, Choices, Entered};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn choose_a_card_type(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    choose::option_as_enters(g, entering, &EMISSARY, 0..CardType::WORDS.len() as u8)
}
fn creatures_you_control(q: &dyn LayerQuery, source: ObjectId, object: ObjectId, so_far: &Chars) -> bool {
    so_far.is(CardType::Creature) && q.state().obj(object).controller == q.state().obj(source).controller
}
static EMISSARY: CardDef = CardDef {
    name: "Protection Test Emissary",
    types: TypeSet::of(&[CardType::Creature]),
    keywords: Keywords::of(&[Keyword::Flash]),
    power: Some(7),
    toughness: Some(7),
    enters: Some(choose_a_card_type),
    labels: CardType::WORDS,
    player_protection: &[protection::YOU_HAVE_PROTECTION_FROM_THE_CHOSEN_CARD_TYPE],
    statics: &[static_ability(
        Layer::Ability,
        creatures_you_control,
        protection::from_chosen_card_type_apply,
        "Creatures you control have protection from the chosen card type.",
    )],
    ..CardDef::BLANK
};

fn you(q: &dyn LayerQuery, source: ObjectId, player: PlayerId) -> bool {
    q.state().obj(source).controller == player
}
fn from_red(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    protection::from_color::<{ Color::Red as u8 }>(view, source, chars);
}
/// "You have protection from red and from mana value 3 or greater."
static ORACLE: CardDef = CardDef {
    name: "Protection Test Red And Dear Ward",
    types: TypeSet::of(&[CardType::Enchantment]),
    player_protection: &[
        PlayerProtectionRule { applies: you, apply: from_red },
        PlayerProtectionRule { applies: you, apply: protection::from_mana_value_at_least_apply::<3> },
    ],
    ..CardDef::BLANK
};

/// "Deals 2 damage to target player."
fn zap(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(p) = targets::player(g, item, 0) {
        g.damage(item.object, Target::Player(p), 2);
    }
    Ok(())
}
/// "Deals 1 damage to each player."
fn quake(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.damage_together(&[(item.object, Target::Player(P0), 1), (item.object, Target::Player(P1), 1)]);
    Ok(())
}
/// "Create a token that's a copy of target creature."
fn copy_it(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Object(id) = item.target(0) {
        g.create_token_copies(id, item.controller, 1)?;
    }
    Ok(())
}
/// "Return all creatures to their owners' hands."
fn bounce(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    let creatures: Vec<ObjectId> = g.state().battlefield().iter().copied().filter(|&id| g.chars(id).is(CardType::Creature)).collect();
    g.return_to_hand(&creatures);
    Ok(())
}
const fn spell_card(name: &'static str, types: &'static [CardType], targets: &'static [TargetSpec], effect: Effect) -> CardDef {
    CardDef { name, types: TypeSet::of(types), spell: spell(targets, effect), ..CardDef::BLANK }
}
static INSTANT: CardDef = spell_card("Protection Test Instant Zap", &[CardType::Instant], &[targets::PLAYER], zap);
static RED_INSTANT: CardDef = CardDef { name: "Protection Test Red Zap", colors: Some(ColorSet::of(Color::Red)), ..INSTANT };
static DEAR_INSTANT: CardDef = CardDef { name: "Protection Test Dear Zap", cost: ManaCost { generic: 3, ..ManaCost::ZERO }, ..INSTANT };
static SORCERY: CardDef = spell_card("Protection Test Sorcery Zap", &[CardType::Sorcery], &[targets::PLAYER], zap);
static KINDRED: CardDef = spell_card("Protection Test Kindred Zap", &[CardType::Kindred, CardType::Instant], &[targets::PLAYER], zap);
static QUAKE: CardDef = spell_card("Protection Test Quake", &[CardType::Sorcery], &[], quake);
static TWIN: CardDef = spell_card("Protection Test Twin", &[CardType::Instant], &[targets::CREATURE], copy_it);
static BOUNCE: CardDef = spell_card("Protection Test Bounce", &[CardType::Instant], &[], bounce);
/// A split card, an instant and a sorcery in a hand (CR 709.4), one of them on the stack (CR 709.3).
static SPLIT: CardDef = CardDef {
    name: "Protection Test Instant Zap // Protection Test Sorcery Zap",
    types: TypeSet::of(&[CardType::Instant, CardType::Sorcery]),
    split: Some((&INSTANT, &SORCERY)),
    ..CardDef::BLANK
};
/// Creature cards with an instant that targets a player as their Adventure (CR 716.3) and as their back face (CR 712.8b).
static ADVENTURER: CardDef = CardDef { name: "Protection Test Adventurer", adventure: Some(&INSTANT), ..BEAR };
static TWO_FACED: CardDef = CardDef { name: "Protection Test Two-Faced Bear", back: Some(&INSTANT), ..BEAR };
/// An artifact with "Sacrifice this: It deals 2 damage to target player."
static BOMB: CardDef = CardDef {
    name: "Protection Test Bomb",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost { sacrifice_self: true, ..Cost::NONE }, zap, "Sacrifice this: It deals 2 damage to target player.").targets(&[targets::PLAYER])],
    ..CardDef::BLANK
};
fn an_artifact(q: &dyn LayerQuery, _: ObjectId, object: ObjectId, chars: &Chars) -> bool {
    q.state().obj(object).zone.is(ZoneKind::Battlefield) && chars.is(CardType::Artifact)
}
fn becomes_a_creature(_: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.types = chars.types.with(CardType::Creature);
    chars.power = Some(1);
    chars.toughness = Some(1);
}
/// "Artifacts are 1/1 creatures in addition to their other types."
static ANIMATOR: CardDef = CardDef {
    name: "Protection Test Animator",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Type, an_artifact, becomes_a_creature, "Artifacts are creatures.")],
    ..CardDef::BLANK
};
static CURSE: CardDef = CardDef {
    name: "Protection Test Curse",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(targets::PLAYER),
    ..CardDef::BLANK
};
/// "Put two +1/+1 counters on target creature."
fn forge(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(creature) = targets::object(g, item, 0) {
        g.add_counters(creature, CounterKind::PlusOne, 2);
    }
    Ok(())
}
/// "Venture into the dungeon." (CR 701.49)
static DESCENT: CardDef = spell_card("Protection Test Descent", &[CardType::Sorcery], &[], |g, item| g.venture(item.controller));
/// A dungeon (CR 309) of two rooms, the one a game ventures into by its name: a room that targets a player, then one that
/// targets a creature, as the Undercity's Trap! and Forge do (`cantrip-script/tests/dungeon_protection.rs` plays the real ones).
static DUNGEON: CardDef = CardDef {
    name: "Undercity",
    types: TypeSet::of(&[CardType::Dungeon]),
    has_cost: false,
    dungeon: &[&[1], &[]],
    abilities: &[
        delayed_trigger(zap, "It deals 2 damage to target player.").targets(&[targets::PLAYER]),
        delayed_trigger(forge, "Put two +1/+1 counters on target creature.").targets(&[targets::CREATURE]),
    ],
    ..CardDef::BLANK
};
static BEAR: CardDef = CardDef { name: "Protection Test Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
static FILLER: CardDef = CardDef { name: "Protection Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// A game of two, each deck starting with `spells` (P0's, then P1's), which are in the opening hands.
fn game(spells: [&[&'static CardDef]; 2]) -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &EMISSARY, &ORACLE, &INSTANT, &RED_INSTANT, &DEAR_INSTANT, &SORCERY, &KINDRED, &QUAKE, &TWIN, &BOUNCE, &SPLIT, &ADVENTURER, &TWO_FACED, &BOMB, &ANIMATOR, &CURSE, &DUNGEON, &DESCENT, &BEAR, &FILLER,
    ])));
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

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn put(g: &mut Game, def: &'static CardDef, controller: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), controller, Zone::BATTLEFIELD));
    g.state.zone_push(Zone::BATTLEFIELD, id);
    if !def.statics.is_empty() {
        g.state.see_statics();
    }
    id
}

/// What the Emissary's text chose, as the permanent keeps it.
fn chose(g: &Game, word: &str) -> Choices {
    let card = g.cards.id_of(&EMISSARY);
    let index = CardType::WORDS.iter().position(|&w| w == word).expect("a card type") as u8;
    Choices::entered(card, Entered { option: Some(ChosenOption { card, index }), ..Default::default() })
}

/// An Emissary of `controller`'s on the battlefield that chose `word` as it entered.
fn emissary(g: &mut Game, controller: PlayerId, word: &str) -> ObjectId {
    let choices = chose(g, word);
    let id = put(g, &EMISSARY, controller);
    g.state.update_obj(id, |o| o.marks.choices = choices);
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
            RequestKind::DeclareBlockers { .. } => Answer::Block(Vec::new()),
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

fn options_of(g: &Game, ask: &Request, kind: ActionKind, def: &'static CardDef) -> Vec<ActionOption> {
    let RequestKind::Priority { options } = &ask.kind else { panic!("not a priority") };
    let card = g.cards.id_of(def);
    options.iter().filter(|o| o.kind == kind && o.source.is_some_and(|s| g.state.obj(s).card == card)).cloned().collect()
}

/// The players an offer may target, P0 first.
fn players(option: &ActionOption) -> Vec<PlayerId> {
    let mut all: Vec<PlayerId> = option.target_candidates.iter().filter_map(|t| t.player()).collect();
    all.sort_unstable_by_key(|p| p.0);
    all
}

/// Takes the one offer of `kind` from `def` at `ask` with `targets`. Whether the game took it.
fn act(g: &mut Game, ask: &Request, kind: ActionKind, def: &'static CardDef, targets: &[Target]) -> bool {
    let mut action = Action::of(&options_of(g, ask, kind, def)[0]);
    action.targets = targets.to_vec();
    g.answer(ask.id, ask.player, Answer::Act(action)).is_ok()
}

/// P0 is asked for the card type an Emissary entering under them chooses, all fifteen offered, and chooses `word`.
fn pick(g: &mut Game, word: &str) {
    let ask = until(g, |_, r| matches!(r.kind, RequestKind::ChooseModes { .. }));
    let RequestKind::ChooseModes { modes, eligible, count, .. } = &ask.kind else { unreachable!() };
    assert_eq!((ask.player, modes.len(), eligible.len(), *count), (P0, 15, 15, 1));
    let at = modes.iter().position(|l| matches!(l, Label::Option(_, i) if CardType::WORDS[usize::from(*i)] == word)).expect("offered");
    g.answer(ask.id, P0, Answer::Modes(vec![at as u8])).unwrap();
}

fn resolve_all(g: &mut Game) -> Request {
    until(g, |g, r| g.state.stack.is_empty() && matches!(r.kind, RequestKind::Priority { .. }))
}

fn life(g: &Game) -> [i32; 2] {
    [g.state.player(P0).life, g.state.player(P1).life]
}

/// The card types static abilities protect `player` from.
fn protected(g: &Game, player: PlayerId) -> TypeSet {
    g.player_static_protection(player).map_or(TypeSet::NONE, |given| given.protection_types)
}

/// CR 614.12a, 607.2d and the ruling "You may choose any card type": the choice is asked as the creature enters, all fifteen
/// card types of CR 205.2a offered, and the permanent keeps it. A token copy of it chooses for itself (CR 707.5); a permanent
/// returned to a hand and cast again is a new object that chooses again (CR 400.7).
#[test]
fn a_card_type_is_chosen_as_it_enters_and_belongs_to_that_object() {
    let mut g = game([&[&EMISSARY, &TWIN, &BOUNCE], &[]]);
    let ask = priority(&mut g, 1, P0);
    assert!(act(&mut g, &ask, ActionKind::CastSpell, &EMISSARY, &[]));
    pick(&mut g, "Sorcery");
    let ask = resolve_all(&mut g);
    let first = *g.state.battlefield().last().unwrap();
    assert_eq!(choose::chosen_card_type(&g, &Asker::new(first, P0)), Some(CardType::Sorcery));
    assert_eq!(protected(&g, P0), TypeSet::of(&[CardType::Sorcery]));
    assert_eq!(protected(&g, P1), TypeSet::NONE);

    assert!(act(&mut g, &ask, ActionKind::CastSpell, &TWIN, &[Target::Object(first)]));
    pick(&mut g, "Creature");
    let ask = resolve_all(&mut g);
    let token = *g.state.battlefield().last().unwrap();
    assert_ne!(token, first);
    assert_eq!(choose::chosen_card_type(&g, &Asker::new(token, P0)), Some(CardType::Creature));
    assert_eq!(protected(&g, P0), TypeSet::of(&[CardType::Creature, CardType::Sorcery]));

    assert!(act(&mut g, &ask, ActionKind::CastSpell, &BOUNCE, &[]));
    let ask = resolve_all(&mut g);
    assert_eq!(protected(&g, P0), TypeSet::NONE);
    assert!(act(&mut g, &ask, ActionKind::CastSpell, &EMISSARY, &[]));
    pick(&mut g, "Battle");
    resolve_all(&mut g);
    assert_eq!(protected(&g, P0), TypeSet::of(&[CardType::Battle]));
}

/// The words offered are the card types of CR 205.2a, those this engine's objects have among them, once each; one only other
/// cards have protects from nothing.
#[test]
fn every_card_type_is_a_word_and_a_type_nothing_has_protects_from_nothing() {
    let mut words = CardType::WORDS.to_vec();
    words.sort_unstable();
    words.dedup();
    assert_eq!(words.len(), 15);
    for t in CardType::ALL {
        assert!(words.contains(&t.name()));
        assert_eq!(CardType::named(t.name()), Some(t));
        let mut g = game([&[], &[]]);
        emissary(&mut g, P0, t.name());
        assert_eq!(protected(&g, P0), TypeSet::of(&[t]));
    }
    let nothing_has: Vec<&str> = words.iter().copied().filter(|w| CardType::named(w).is_none()).collect();
    assert_eq!(nothing_has, ["Conspiracy", "Phenomenon", "Plane", "Scheme", "Vanguard"]);
    let mut g = game([&[], &[]]);
    let scheming = emissary(&mut g, P0, "Scheme");
    assert_eq!(protected(&g, P0), TypeSet::NONE);
    assert!(!g.chars(scheming).has_protection());
}

/// CR 702.16b: no spell of the chosen type can target the player, whoever casts it - their own included - as it is offered
/// and as it is cast; spells of other types can, and the other player is untouched. A kindred instant is an instant.
#[test]
fn spells_of_the_chosen_type_cant_target_the_player() {
    let mut g = game([&[&INSTANT, &SORCERY, &KINDRED], &[&INSTANT]]);
    emissary(&mut g, P0, "Instant");
    let ask = priority(&mut g, 1, P0);
    let offered = |g: &Game, ask: &Request, def| players(&options_of(g, ask, ActionKind::CastSpell, def)[0]);
    assert_eq!(offered(&g, &ask, &INSTANT), [P1]);
    assert_eq!(offered(&g, &ask, &KINDRED), [P1]);
    assert_eq!(offered(&g, &ask, &SORCERY), [P0, P1]);
    let ask = until(&mut g, |_, r| r.player == P1 && matches!(r.kind, RequestKind::Priority { .. }));
    assert_eq!(offered(&g, &ask, &INSTANT), [P1]);
    assert!(!act(&mut g, &ask, ActionKind::CastSpell, &INSTANT, &[Target::Player(P0)]), "a cast at the protected player is refused");
}

/// CR 608.2b: a spell already targeting the player as the protection comes has an illegal target as it resolves.
#[test]
fn a_spell_already_targeting_the_player_doesnt_resolve() {
    for (word, lives) in [("Instant", [20, 20]), ("Sorcery", [18, 20])] {
        let mut g = game([&[&EMISSARY], &[&INSTANT]]);
        let ask = until(&mut g, |g, r| r.player == P1 && g.state.turn.step() == Step::PrecombatMain && matches!(r.kind, RequestKind::Priority { .. }));
        assert!(act(&mut g, &ask, ActionKind::CastSpell, &INSTANT, &[Target::Player(P0)]));
        let ask = until(&mut g, |_, r| r.player == P0 && matches!(r.kind, RequestKind::Priority { .. }));
        assert!(act(&mut g, &ask, ActionKind::CastSpell, &EMISSARY, &[]));
        pick(&mut g, word);
        resolve_all(&mut g);
        assert_eq!(life(&g), lives, "{word}");
    }
}

/// CR 601.2a-c, 709.3: a split card in a hand, an instant and a sorcery there, is judged as the half it is cast as
/// (`layers::targeting_readers` names the player).
#[test]
fn a_split_card_is_judged_as_the_half_it_is_cast_as() {
    let mut g = game([&[&SPLIT], &[]]);
    emissary(&mut g, P1, "Instant");
    let ask = priority(&mut g, 1, P0);
    let halves = options_of(&g, &ask, ActionKind::CastSpell, &SPLIT);
    let half = |way: u8| players(halves.iter().find(|o| o.index == way).expect("the half is offered"));
    assert_eq!(half(cantrip_state::WAY_SPLIT_LEFT), [P0], "the instant half");
    assert_eq!(half(cantrip_state::WAY_SPLIT_RIGHT), [P0, P1], "the sorcery half");
}

/// CR 601.2a-c, 716.3, 712.8b: an instant that is the Adventure or the back face of a creature card is an instant as it is cast,
/// whatever the card in the hand is: a protection from instants keeps it from the player, one from creatures does not.
#[test]
fn an_adventure_and_a_back_face_are_judged_as_the_spell_they_are() {
    for (def, way) in [(&ADVENTURER, cantrip_state::WAY_ADVENTURE), (&TWO_FACED, cantrip_state::WAY_BACK_FACE)] {
        for (word, candidates) in [("Instant", vec![P1]), ("Creature", vec![P0, P1])] {
            let mut g = game([&[def], &[]]);
            emissary(&mut g, P0, word);
            let ask = priority(&mut g, 1, P0);
            let offers = options_of(&g, &ask, ActionKind::CastSpell, def);
            let offer = offers.iter().find(|o| o.index == way).expect("the instant is offered");
            assert_eq!(players(offer), candidates, "{} from {word}", def.name);
        }
    }
}

/// CR 702.16e: damage a source of the type would deal the player is prevented though nothing targets them, from a spell and
/// from a permanent, their own sources included; damage from a source of another type is dealt.
#[test]
fn damage_from_sources_of_the_chosen_type_is_prevented() {
    for (word, lives) in [("Sorcery", [20, 19]), ("Instant", [19, 19])] {
        let mut g = game([&[&QUAKE], &[]]);
        let by = emissary(&mut g, P0, word);
        let ask = priority(&mut g, 1, P0);
        assert!(act(&mut g, &ask, ActionKind::CastSpell, &QUAKE, &[]));
        resolve_all(&mut g);
        assert_eq!(life(&g), lives, "{word}");
        let prevented = g.log.iter().filter(|r| matches!(r.event, Event::DamagePrevented { target: Target::Player(P0), by: b, .. } if b == by)).count();
        assert_eq!(prevented, usize::from(word == "Sorcery"), "{word}");
    }
    // Combat damage: an attacking creature of the other player's, unblocked.
    for (word, left) in [("Creature", 20), ("Land", 18)] {
        let mut g = game([&[], &[]]);
        emissary(&mut g, P1, word);
        let bear = put(&mut g, &BEAR, P0);
        g.state.update_obj(bear, |o| o.controlled_since = 0);
        let ask = until(&mut g, |_, r| matches!(r.kind, RequestKind::DeclareAttackers { .. }));
        g.answer(ask.id, P0, Answer::Attack(vec![(bear, Target::Player(P1))])).unwrap();
        until(&mut g, |g, r| g.state.turn.step() == Step::PostcombatMain && matches!(r.kind, RequestKind::Priority { .. }));
        assert_eq!(life(&g), [20, left], "{word}");
    }
}

/// CR 702.16a "permanents with that card type", through the layers: an artifact another effect makes a creature is one. An
/// ability whose source was sacrificed to it is judged on the source as it last was on the battlefield (CR 113.7a, 608.2h),
/// not on the artifact card in the graveyard.
#[test]
fn a_permanent_is_judged_through_the_layers_and_as_it_last_was() {
    for (animated, candidates) in [(false, vec![P0, P1]), (true, vec![P1])] {
        let mut g = game([&[], &[]]);
        emissary(&mut g, P0, "Creature");
        put(&mut g, &BOMB, P0);
        if animated {
            put(&mut g, &ANIMATOR, P1);
        }
        let ask = priority(&mut g, 1, P0);
        assert_eq!(players(&options_of(&g, &ask, ActionKind::ActivateAbility, &BOMB)[0]), candidates);
    }
    for (animated, lives) in [(false, [18, 20]), (true, [20, 20])] {
        let mut g = game([&[&EMISSARY], &[]]);
        let bomb = put(&mut g, &BOMB, P0);
        if animated {
            put(&mut g, &ANIMATOR, P1);
        }
        let ask = priority(&mut g, 1, P0);
        assert!(act(&mut g, &ask, ActionKind::ActivateAbility, &BOMB, &[Target::Player(P0)]));
        assert!(g.state.obj(bomb).became.is_some(), "the bomb was sacrificed");
        let ask = until(&mut g, |_, r| r.player == P0 && matches!(r.kind, RequestKind::Priority { .. }));
        assert!(act(&mut g, &ask, ActionKind::CastSpell, &EMISSARY, &[]));
        pick(&mut g, "Creature");
        until(&mut g, |g, r| g.state.stack.len() == 1 && matches!(r.kind, RequestKind::Priority { .. }));
        let source = g.state.stack.last().unwrap().object;
        let by = crate::ops::protection_prevents(&cx(&mut g), source, Target::Player(P0), false);
        assert_eq!(by.is_some(), animated, "its damage is a creature's");
        let asker = Asker { instance: None, source, controller: P0, by: None, spell: false };
        assert_eq!(crate::layers::can_target(g.cards, &g.state, &g.log, &asker, Target::Player(P0)), !animated, "and so is the ability (CR 608.2b)");
        resolve_all(&mut g);
        assert_eq!(life(&g), lives);
    }
}

/// CR 702.16a "any sources not on the battlefield that are of that card type", 702.16b: an ability of a card in a graveyard or a
/// hand is judged on that card, unlike a spell that card would be, which is judged as it would be on the stack.
#[test]
fn an_ability_of_a_card_off_the_battlefield_is_judged_on_that_card() {
    for (word, allowed) in [("Creature", false), ("Instant", true)] {
        let mut g = game([&[], &[]]);
        emissary(&mut g, P0, word);
        for zone in [Zone::graveyard(P1), Zone::hand(P1)] {
            let source = g.state.push_obj(Obj::new(g.cards.id_of(&BEAR), P1, zone));
            let ability = Asker { instance: None, source, controller: P1, by: None, spell: false };
            assert_eq!(crate::layers::can_target(g.cards, &g.state, &g.log, &ability, Target::Player(P0)), allowed, "{word}");
            assert!(crate::layers::can_target(g.cards, &g.state, &g.log, &Asker::spell(source, P1), Target::Player(P0)), "{word}");
        }
    }
}

/// CR 309.1, 309.4c, 702.16b, e: a dungeon is the source of its room abilities, so one with protection from dungeons, a player
/// or a creature, can't be targeted by a room and is dealt no damage by it, its own controller's included; from another type
/// the same rooms may do both.
#[test]
fn a_room_ability_is_an_ability_of_a_dungeon() {
    // What a room P1 ventures into may target, aimed at the last of it; a single legal target is taken without a question.
    let enter = |g: &mut Game| {
        let ask = priority(g, 2, P1);
        assert!(act(g, &ask, ActionKind::CastSpell, &DESCENT, &[]));
        let ask = until(g, |g, r| matches!(r.kind, RequestKind::ChooseTarget { .. }) || g.state.stack.last().is_some_and(|i| i.kind == StackKind::Triggered));
        let RequestKind::ChooseTarget { candidates, .. } = &ask.kind else {
            let room = *g.state.stack.last().unwrap();
            return vec![room.target(0)];
        };
        g.answer(ask.id, P1, Answer::Targets(vec![*candidates.last().unwrap()])).unwrap();
        candidates.clone()
    };
    for (word, protected) in [("Dungeon", true), ("Creature", false), ("Land", false), ("Plane", false)] {
        let mut g = game([&[], &[&DESCENT, &DESCENT]]);
        let warded = [emissary(&mut g, P0, word), put(&mut g, &BEAR, P0)];
        let theirs = [put(&mut g, &BEAR, P1), put(&mut g, &BEAR, P1)];
        let trap = enter(&mut g);
        assert_eq!((trap.contains(&Target::Player(P0)), trap.contains(&Target::Player(P1))), (!protected, true), "{word}");
        let source = g.state.stack.last().expect("the room's ability").object;
        assert_eq!(crate::ops::protection_prevents(&cx(&mut g), source, Target::Player(P0), false).is_some(), protected, "{word}");
        resolve_all(&mut g);
        let Some(&Target::Player(hit)) = trap.last() else { panic!("a player") };
        assert_eq!(life(&g)[hit.index()], 18, "{word}");

        let forge = enter(&mut g);
        assert_eq!(warded.map(|it| forge.contains(&Target::Object(it))), [!protected; 2], "{word}");
        assert_eq!(theirs.map(|it| forge.contains(&Target::Object(it))), [true; 2], "{word}");
        resolve_all(&mut g);
        let Some(&Target::Object(grown)) = forge.last() else { panic!("a creature") };
        assert_eq!(g.chars(grown).power, Some(4), "{word}");
    }
}

/// CR 702.16c, 704.5m: an Aura of the type attached to the player is put into its owner's graveyard as a state-based action,
/// can't be cast targeting them, and can't enter attached to them; with another type chosen it may do all three.
#[test]
fn auras_of_the_chosen_type_cant_enchant_the_player() {
    for (word, allowed) in [("Enchantment", false), ("Artifact", true)] {
        let mut g = game([&[], &[&CURSE]]);
        emissary(&mut g, P0, word);
        let curse = put(&mut g, &CURSE, P1);
        g.state.update_obj(curse, |o| o.attached_player = Some(P0));
        assert_eq!(crate::attach::player_allows(&cx(&mut g), curse, P0), allowed);
        assert!(crate::attach::player_allows(&cx(&mut g), curse, P1));
        let (chars, mana_value) = (g.chars(curse), g.mana_value(curse));
        let hosts = crate::attach::aura_hosts(&cx(&mut g), curse, &chars, P1, mana_value, &[curse]);
        assert_eq!(hosts.contains(&Target::Player(P0)), allowed);
        assert!(hosts.contains(&Target::Player(P1)));
        // About to enter, it is judged as it would exist there (CR 614.12): here an artifact too, as the card where it is isn't.
        let would = Chars { types: chars.types.with(CardType::Artifact), ..chars };
        assert!(!crate::attach::aura_hosts(&cx(&mut g), curse, &would, P1, mana_value, &[curse]).contains(&Target::Player(P0)), "{word}");
        assert!(!crate::attach::enters_attachable_to_player(&cx(&mut g), curse, &would, P1, mana_value, P0), "{word}");
        assert_eq!(crate::attach::enters_attachable_to_player(&cx(&mut g), curse, &chars, P1, mana_value, P0), allowed, "{word}");
        let ask = priority(&mut g, 2, P1);
        assert_eq!(crate::layers::live(&g.state, curse), allowed, "{word}");
        assert_eq!(players(&options_of(&g, &ask, ActionKind::CastSpell, &CURSE)[0]).contains(&P0), allowed);
    }
}

/// The choice and the protection follow the permanent, not the player who chose (CR 109.5): its new controller has the
/// protection and the old one none. A permanent that has lost its abilities, or left, gives none (CR 613.1f, 611.3a).
#[test]
fn the_protection_is_its_controllers_while_it_has_its_abilities() {
    let mut g = game([&[], &[]]);
    let it = emissary(&mut g, P0, "Artifact");
    let bear = put(&mut g, &BEAR, P1);
    assert_eq!((protected(&g, P0), protected(&g, P1)), (TypeSet::of(&[CardType::Artifact]), TypeSet::NONE));
    assert!(!g.chars(bear).has_protection());
    assert!(cantrip_api::Game::gain_control(&mut cx(&mut g), it, it, P1, Duration::Indefinite));
    assert_eq!((protected(&g, P0), protected(&g, P1)), (TypeSet::NONE, TypeSet::of(&[CardType::Artifact])));
    assert_eq!(g.chars(bear).protection_types, TypeSet::of(&[CardType::Artifact]));
    cantrip_api::Game::add_effect(&mut cx(&mut g), it, it, EffectKind::LoseAllAbilities, Duration::EndOfTurn);
    assert_eq!(protected(&g, P1), TypeSet::NONE);
    assert!(!g.chars(bear).has_protection());
}

/// CR 607.5, 702.140e: the choice is the text's that made it. A permanent that becomes a copy of the Emissary chose nothing
/// as it entered, so it has no chosen card type; one that is an Emissary under another card in a merged permanent still has
/// the ability, and reads what that card chose.
#[test]
fn only_the_text_that_chose_reads_the_choice() {
    let mut g = game([&[], &[]]);
    let bear = put(&mut g, &BEAR, P0);
    let values = Copiable::of(g.cards.id_of(&EMISSARY));
    cantrip_api::Game::become_copy(&mut cx(&mut g), bear, bear, values, Duration::Indefinite);
    assert_eq!(g.chars(bear).power, Some(7));
    assert_eq!(protected(&g, P0), TypeSet::NONE);

    let mut g = game([&[], &[]]);
    let merged = emissary(&mut g, P0, "Land");
    let under = g.state.merged_sources_push(&[Copiable::of(g.cards.id_of(&EMISSARY))]);
    let top = Copiable { merged: under, ..Copiable::of(g.cards.id_of(&BEAR)) };
    g.state.update_obj(merged, |o| o.copy = Some(top));
    assert_eq!(g.chars(merged).power, Some(2));
    assert_eq!(protected(&g, P0), TypeSet::of(&[CardType::Land]));
    assert_eq!(g.chars(merged).protection_types, TypeSet::of(&[CardType::Land]));
}

/// CR 702.16a, 702.16g: any quality a permanent's protection can be from, a player's can, each an ability of its own: a color
/// and a mana value here.
#[test]
fn a_players_protection_can_be_from_any_quality() {
    let mut g = game([&[], &[&INSTANT, &RED_INSTANT, &DEAR_INSTANT]]);
    put(&mut g, &ORACLE, P0);
    priority(&mut g, 1, P0);
    let hand = g.state.zone(Zone::hand(P1)).to_vec();
    for (def, protected) in [(&INSTANT, false), (&RED_INSTANT, true), (&DEAR_INSTANT, true)] {
        let card = g.cards.id_of(def);
        let spell = g.state.push_obj(Obj::new(card, P1, Zone::STACK));
        let aim = |p| crate::layers::can_target(g.cards, &g.state, &g.log, &Asker::spell(spell, P1), Target::Player(p));
        assert_eq!((aim(P0), aim(P1)), (!protected, true), "{}", def.name);
        assert_eq!(crate::ops::protection_prevents(&cx(&mut g), spell, Target::Player(P0), false).is_some(), protected, "{}", def.name);
    }
    // Where the card is, nothing is said of the spell it would be: the offer judges that on the stack.
    let red = *hand.iter().find(|&&c| g.state.obj(c).card == g.cards.id_of(&RED_INSTANT)).expect("in the opening hand");
    assert!(crate::layers::can_target(g.cards, &g.state, &g.log, &Asker::spell(red, P1), Target::Player(P0)));
    assert!(crate::layers::targeting_readers(g.cards, &g.state, &g.log).is_some_and(|r| r.read_by(Target::Player(P0)) && !r.read_by(Target::Player(P1))));
}
