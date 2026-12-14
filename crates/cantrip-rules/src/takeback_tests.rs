//! A cast taken back (CR 734.1) with the mana abilities activated while paying for it, over test cards: each is reversed
//! but one that may not be - one that moved a card out of a library or a hand, or made any other hidden card known (the
//! owner's ruling) - and one whose mana paid for that one (CR 734.1). What stays keeps its costs paid and its mana in the
//! pool; the spell goes back where it was.

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

#[path = "takeback_differential_tests.rs"]
mod differential;

const YOU: PlayerId = PlayerId(0);

static FILLER: CardDef = CardDef { name: "Takeback Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// "{T}: Add {R}."
static MOUNTAIN: CardDef = CardDef {
    name: "Takeback Test Mountain",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    supertypes: Supertypes { basic: true, legendary: false, snow: false, world: false },
    subtypes: SubtypeSet::of(&[Subtype::Mountain]),
    basic_land_types: &[Mana::R],
    ..CardDef::BLANK
};

/// "{T}: Add {G}."
static FOREST: CardDef = CardDef {
    name: "Takeback Test Forest",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    supertypes: Supertypes { basic: true, legendary: false, snow: false, world: false },
    subtypes: SubtypeSet::of(&[Subtype::Forest]),
    basic_land_types: &[Mana::G],
    ..CardDef::BLANK
};

/// A 2/2 for {R}{R}.
static OGRE: CardDef = CardDef {
    name: "Takeback Test Ogre",
    cost: mana("{R}{R}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

static COSTED_OGRE: CardDef = CardDef {
    name: "Takeback Test Costed Ogre", cost: mana("{R}{R}"), types: TypeSet::of(&[CardType::Creature]),
    power: Some(2), toughness: Some(2),
    additional_cost: Some(Cost { life: 3, exile_from_graveyard: 1, ..Cost::NONE }), ..CardDef::BLANK
};

static CONVOKE_OGRE: CardDef = CardDef {
    name: "Takeback Test Convoke Ogre", cost: mana("{1}{R}"), types: TypeSet::of(&[CardType::Creature]),
    power: Some(2), toughness: Some(2), pay_with: PayWith { convoke: true, ..PayWith::NONE },
    additional_cost: Some(Cost { life: 3, exile_from_graveyard: 1, ..Cost::NONE }), ..CardDef::BLANK
};

fn red_and_draw(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.draw(asker.controller, 1);
    Ok(())
}

/// "{T}, Sacrifice this artifact: Add {R}. Draw a card." (Chromatic Sphere's shape.)
static SPHERE: CardDef = CardDef {
    name: "Takeback Test Sphere",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP.and(SACRIFICE_THIS), add(Mana::R).by(red_and_draw), "{T}, Sacrifice this artifact: Add {R}. Draw a card.")],
    ..CardDef::BLANK
};

static LIFE_SPHERE: CardDef = CardDef {
    name: "Takeback Test Life Sphere", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP.and(SACRIFICE_THIS).and(life(3)), add(Mana::R), "{T}, sacrifice this, pay 3 life: Add {R}.")],
    ..CardDef::BLANK
};

/// "{1}, {T}, Sacrifice this artifact: Add {R}. Draw a card." (Chromatic Sphere, red only.)
static PAID_SPHERE: CardDef = CardDef {
    name: "Takeback Test Paid Sphere",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(cost("{1}, {T}").and(SACRIFICE_THIS), add(Mana::R).by(red_and_draw), "{1}, {T}, Sacrifice this artifact: Add {R}. Draw a card.")],
    ..CardDef::BLANK
};

/// "{2}, {T}, Sacrifice this artifact: Add {R}. Draw a card."
static DEAR_SPHERE: CardDef = CardDef {
    name: "Takeback Test Dear Sphere",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(cost("{2}, {T}").and(SACRIFICE_THIS), add(Mana::R).by(red_and_draw), "{2}, {T}, Sacrifice this artifact: Add {R}. Draw a card.")],
    ..CardDef::BLANK
};

/// "{1}, {T}: Add {R}{R}."
static FILTER: CardDef = CardDef {
    name: "Takeback Test Filter",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(cost("{1}, {T}"), add_n(Mana::R, 2), "{1}, {T}: Add {R}{R}.")],
    ..CardDef::BLANK
};

fn red_and_draw_or_mill(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    if g.state().stack.is_empty() {
        g.mill(asker.controller, 1);
    } else {
        g.draw(asker.controller, 1);
    }
    Ok(())
}

/// "{T}, Sacrifice this artifact: Add {R}. If a spell is on the stack, draw a card; otherwise mill a card." No printed mana
/// ability reads the stack: this one is made to, so that what it did isn't what it would do with the spell taken back.
static FICKLE_SPHERE: CardDef = CardDef {
    name: "Takeback Test Fickle Sphere",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(
        TAP.and(SACRIFICE_THIS),
        add(Mana::R).by(red_and_draw_or_mill),
        "{T}, Sacrifice this artifact: Add {R}. If a spell is on the stack, draw a card; otherwise mill a card.",
    )],
    ..CardDef::BLANK
};

/// A 5/5 for {R}{R}{R}{R}{R}.
static TITAN: CardDef = CardDef {
    name: "Takeback Test Titan",
    cost: mana("{R}{R}{R}{R}{R}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(5),
    toughness: Some(5),
    ..CardDef::BLANK
};

fn red_and_return(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.return_to_hand(&[asker.source]);
    Ok(())
}

/// "{T}: Add {R}. Return this artifact to its owner's hand.": a card moved into a hidden zone, which may be undone.
static BOUNCER: CardDef = CardDef {
    name: "Takeback Test Bouncer",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_return), "{T}: Add {R}. Return this artifact to its owner's hand.")],
    ..CardDef::BLANK
};

/// "Discard your hand, Sacrifice this artifact: Add {R}{R}{R}." (Lion's Eye Diamond's shape.)
static DIAMOND: CardDef = CardDef {
    name: "Takeback Test Diamond",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(DISCARD_HAND.and(SACRIFICE_THIS), add_n(Mana::R, 3), "Discard your hand, Sacrifice this artifact: Add {R}{R}{R}.")],
    ..CardDef::BLANK
};

/// "Exile this card from your hand: Add {R}." (Simian Spirit Guide's shape.)
static GUIDE: CardDef = CardDef {
    name: "Takeback Test Guide",
    types: TypeSet::of(&[CardType::Creature]),
    cost: mana("{2}{R}"),
    power: Some(2),
    toughness: Some(2),
    abilities: &[mana_ability(EXILE_THIS, add(Mana::R), "Exile this card from your hand: Add {R}.").from(ZoneKind::Hand)],
    ..CardDef::BLANK
};

fn any_spell(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
    true
}

/// "You may cast spells from the top of your library." (Future Sight's, for its spells.)
static SIGHT: CardDef = CardDef {
    name: "Takeback Test Sight",
    types: TypeSet::of(&[CardType::Enchantment]),
    play_rules: &[PlayRule::LibraryTopSpells(any_spell, None)],
    ..CardDef::BLANK
};

/// A 4/4 for {R}{R}{R}{R}.
static GIANT: CardDef = CardDef {
    name: "Takeback Test Giant",
    cost: mana("{R}{R}{R}{R}"),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    ..CardDef::BLANK
};

fn red_and_roll(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.roll_die(asker.controller, 20);
    Ok(())
}

/// "{T}: Add {R}. Roll a d20." (Vexing Puzzlebox's shape, red only.)
static DIE: CardDef = CardDef {
    name: "Takeback Test Die",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_roll), "{T}: Add {R}. Roll a d20.")],
    ..CardDef::BLANK
};

fn red_and_flip(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.flip_coin(asker.controller);
    Ok(())
}

/// "{T}: Add {R}. Flip a coin."
static COIN: CardDef = CardDef {
    name: "Takeback Test Coin",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_flip), "{T}: Add {R}. Flip a coin.")],
    ..CardDef::BLANK
};

fn red_and_pick(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.choose_at_random(3);
    Ok(())
}

/// "{T}: Add {R}. Choose one of three at random."
static LOT: CardDef = CardDef {
    name: "Takeback Test Lot",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_pick), "{T}: Add {R}. Choose one of three at random.")],
    ..CardDef::BLANK
};

fn this_to_a_graveyard(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Graveyard) && z.object == asker.source)
}

fn shuffled_into_library(q: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.to = Zone::library(q.obj(z.object).owner);
        z.shuffle = true;
    }
}

/// "{T}, Sacrifice this artifact: Add {R}." and "If this would be put into a graveyard from anywhere, shuffle it into its
/// owner's library instead." (Blightsteel Colossus's replacement, sacrificed for mana as Phyrexian Altar does.)
static SHUFFLING_SPHERE: CardDef = CardDef {
    name: "Takeback Test Shuffling Sphere",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP.and(SACRIFICE_THIS), add(Mana::R), "{T}, Sacrifice this artifact: Add {R}.")],
    replacements: &[replacement(ReplacementKind::ZoneChange, this_to_a_graveyard, shuffled_into_library, "shuffles it into its owner's library")
        .own_everywhere()],
    ..CardDef::BLANK
};

fn any_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool { q.chars(id).is(CardType::Creature) }
fn giant_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool { q.chars(id).name == "Takeback Test Giant" }
static OVERLAP_OGRE: CardDef = CardDef {
    name: "Takeback Test Overlap Ogre", cost: mana("{R}"), types: TypeSet::of(&[CardType::Creature]),
    power: Some(2), toughness: Some(2), additional_cost: Some(Cost::sacrifice(1, any_creature)),
    optional_cost: Some(OptionalCost::new(Cost::sacrifice(1, giant_creature))),
    labels: &["Without optional cost", "Sacrifice a giant"], ..CardDef::BLANK
};

/// The Overlap Ogre with a card to discard as well, of its additional cost: the discard is a part of the payment that would
/// make hidden information known, which waits for the commit unless it can't (`pay::executor::Later`).
static DISCARDING_OGRE: CardDef = CardDef {
    name: "Takeback Test Discarding Ogre", cost: mana("{R}"), types: TypeSet::of(&[CardType::Creature]),
    power: Some(2), toughness: Some(2), additional_cost: Some(Cost { discard: Discards::one(1, None), ..Cost::sacrifice(1, any_creature) }),
    optional_cost: Some(OptionalCost::new(Cost::sacrifice(1, giant_creature))),
    labels: &["Without optional cost", "Sacrifice a giant"], ..CardDef::BLANK
};

/// "Sacrifice a creature: Add {C}." (Ashnod's Altar's shape, for one mana.)
static ALTAR: CardDef = CardDef {
    name: "Takeback Test Altar",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, any_creature), add(Mana::C), "Sacrifice a creature: Add {C}.")],
    ..CardDef::BLANK
};

/// A creature that is only its abilities: one to sacrifice.
const BODY: CardDef = CardDef { types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

fn an_artifact_tapped_for_mana(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    matches!(*event, Event::TappedForMana { permanent, .. } if q.chars(permanent).is(CardType::Artifact)).then(Fired::default)
}

fn green(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_mana(item.controller, Mana::G, 1);
    Ok(())
}

/// "Whenever you tap an artifact for mana, add an additional {G}." (Kinnan, Bonder Prodigy's shape, of one color.)
static KIN: CardDef = CardDef {
    name: "Takeback Test Kin",
    abilities: &[triggered(when(EventMask::TAPPED, an_artifact_tapped_for_mana), green, "Whenever you tap an artifact for mana, add an additional {G}.")
        .mana_ability(TriggeredMana::One(Mana::G))],
    ..BODY
};

fn you_tap_for_mana(_: &dyn Query, asker: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ManaProduction(m) if m.player == asker.controller)
}

fn three_times_as_much(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ManaProduction(m) = p {
        m.mana = ManaPool(m.mana.0.map(|n| n * 3));
    }
}

/// "If you tap a permanent for mana, it produces three times as much of that mana instead." (Nyxbloom Ancient's.)
static ANCIENT: CardDef = CardDef {
    name: "Takeback Test Ancient",
    replacements: &[replacement(ReplacementKind::ManaProduction, you_tap_for_mana, three_times_as_much, "produces three times as much instead")],
    ..BODY
};

fn a_die_rolled(_: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    matches!(*event, Event::DieRolled { .. }).then(Fired::default)
}

fn gain_one(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 1);
    Ok(())
}

/// "Whenever you roll a die, you gain 1 life.", and, as a delayed ability, "When you next roll a die this turn, you gain 1
/// life."
static GAMBLER: CardDef = CardDef {
    name: "Takeback Test Gambler",
    abilities: &[triggered(when(EventMask::DIE_ROLLED, a_die_rolled), gain_one, "Whenever you roll a die, you gain 1 life.")],
    delayed: &[triggered(when(EventMask::DIE_ROLLED, a_die_rolled), gain_one, "When you next roll a die this turn, you gain 1 life.")],
    ..BODY
};

/// "Whenever you tap an artifact for mana, you gain 1 life. This ability triggers only once each turn."
static MISER: CardDef = CardDef {
    name: "Takeback Test Miser",
    abilities: &[triggered(
        when(EventMask::TAPPED_FOR_MANA, an_artifact_tapped_for_mana),
        gain_one,
        "Whenever you tap an artifact for mana, you gain 1 life. This ability triggers only once each turn.",
    )
    .triggers_each_turn(1)],
    ..BODY
};

/// "{T}: Add {R}.", an artifact's.
static ROCK: CardDef = CardDef {
    name: "Takeback Test Rock",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::R), "{T}: Add {R}.")],
    ..CardDef::BLANK
};

fn red_for_each_tapped_land_and_roll(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let lands = g.state().battlefield().iter().filter(|&&id| g.chars(id).is(CardType::Land) && g.obj(id).tapped).count();
    g.add_mana(asker.controller, Mana::R, lands as u32);
    g.roll_die(asker.controller, 20);
    Ok(())
}

fn you_have_a_tapped_land(q: &dyn Query, _: &Asker) -> bool {
    q.state().battlefield().iter().any(|&id| q.chars(id).is(CardType::Land) && q.obj(id).tapped)
}

/// "{T}: Add {R} for each tapped land you control. Roll a d20. Activate only if you control a tapped land."
static TALLY: CardDef = CardDef {
    name: "Takeback Test Tally",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(
        TAP,
        add(Mana::R).by(red_for_each_tapped_land_and_roll),
        "{T}: Add {R} for each tapped land you control. Roll a d20. Activate only if you control a tapped land.",
    )
    .condition(you_have_a_tapped_land)],
    ..CardDef::BLANK
};

/// "Whenever you tap an artifact for mana, if you control a tapped land, add an additional {G}."
static WARDEN: CardDef = CardDef {
    name: "Takeback Test Warden",
    abilities: &[triggered(
        when(EventMask::TAPPED, an_artifact_tapped_for_mana),
        green,
        "Whenever you tap an artifact for mana, if you control a tapped land, add an additional {G}.",
    )
    .condition(you_have_a_tapped_land)
    .mana_ability(TriggeredMana::One(Mana::G))],
    ..BODY
};

fn one_colorless_instead(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ManaProduction(m) = p {
        m.mana = ManaPool::default();
        m.mana.0[Mana::C as usize] = 1;
    }
}

fn you_tap_an_artifact_for_mana(q: &dyn Query, asker: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ManaProduction(m) if m.player == asker.controller && q.chars(m.permanent).is(CardType::Artifact))
}

/// "If you tap an artifact for mana, it produces {C} instead of any other type and amount."
static BLANKET: CardDef = CardDef {
    name: "Takeback Test Blanket",
    replacements: &[replacement(ReplacementKind::ManaProduction, you_tap_an_artifact_for_mana, one_colorless_instead, "produces {C} instead")],
    ..BODY
};

/// "You control each Takeback Test Giant."
static USURPER: CardDef = CardDef {
    name: "Takeback Test Usurper",
    statics: &[control_changing(|_, _, _, chars| chars.name == "Takeback Test Giant", "You control each Takeback Test Giant.")],
    ..BODY
};

fn you_would_draw(_: &dyn Query, asker: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::Draw(d) if d.player == asker.controller)
}

/// "If you would draw a card, draw two cards instead." (Alhammarret's Archive's.)
static ARCHIVE: CardDef = CardDef {
    name: "Takeback Test Archive",
    replacements: &[replacement(ReplacementKind::Draw, you_would_draw, |_, _, _| {}, "draws two cards instead").draws(2)],
    ..BODY
};

fn game() -> Game {
    let table: &'static CardTable =
        Box::leak(Box::new(CardTable::new([&WARDEN, &BLANKET, &USURPER, &ARCHIVE,&ALTAR, &KIN,&ANCIENT, &GAMBLER, &MISER, &ROCK, &TALLY, &FILLER,&MOUNTAIN, &FOREST, &OGRE, &COSTED_OGRE, &CONVOKE_OGRE, &OVERLAP_OGRE, &SPHERE, &LIFE_SPHERE, &PAID_SPHERE, &BOUNCER, &DIAMOND, &GUIDE, &SIGHT, &GIANT, &DEAR_SPHERE, &FILTER, &TITAN, &FICKLE_SPHERE, &DISCARDING_OGRE, &DIE, &COIN, &LOT, &SHUFFLING_SPHERE, &DRUM])));
    game_of(table, 2)
}

fn game_of(table: &'static CardTable, players: usize) -> Game {
    let mut g = Game::new(table, &Setup { decks: vec![vec![table.id_of(&FILLER); 20]; players], ..Default::default() });
    g.verify = true;
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    // The opening hands go back to the libraries' bottoms: each test deals its own.
    for p in (0..players as u8).map(PlayerId) {
        for id in g.state.zone(Zone::hand(p)).to_vec() {
            g.state.zone_remove(Zone::hand(p), id);
            g.state.update_obj(id, |o| o.zone = Zone::library(p));
            g.state.zone_push(Zone::library(p), id);
        }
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

/// A card put on top of a library.
fn put_on_top(g: &mut Game, def: &'static CardDef) -> ObjectId {
    let zone = Zone::library(YOU);
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_insert(zone, 0, id);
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

fn choose(g: &mut Game, pick: impl Fn(&ActionOption) -> bool, what: &str) {
    loop {
        let r = next(g);
        if let RequestKind::ChooseCostPayment { choices, .. } = &r.kind {
            let chosen = choices.iter().position(|c| c.kind == CostPaymentKind::Tap)
                .or_else(|| choices.iter().position(|c| c.kind == CostPaymentKind::Mana))
                .or_else(|| choices.iter().position(|c| c.kind != CostPaymentKind::Sacrifice)).unwrap_or(0);
            g.answer(r.id, r.player, Answer::CostPayment(chosen)).expect("a legal cost order");
            continue;
        }
        let offered = options(&r);
        if let Some(o) = offered.iter().find(|o| pick(o)) {
            g.answer(r.id, r.player, Answer::Act(Action::of(o))).expect("a legal answer");
            return;
        }
        if matches!(r.kind, RequestKind::PayCosts { mana_abilities: true, .. })
            && let Some(confirm) = offered.iter().find(|o| o.kind == ActionKind::ConfirmCasting)
        {
            g.answer(r.id, r.player, Answer::Act(Action::of(confirm))).expect("close the mana window");
            continue;
        }
        panic!("{what} offered in {:?}", r.kind);
    }
}

fn cast(g: &mut Game, card: ObjectId) {
    choose(g, |o| o.kind == ActionKind::CastSpell && o.source == Some(card), "the cast");
}

/// Activates `source`'s mana ability while paying.
fn tap(g: &mut Game, source: ObjectId) {
    choose(g, |o| o.kind == ActionKind::ActivateAbility && o.source == Some(source), "the mana ability");
    loop {
        let r = next(g);
        let RequestKind::ChooseCostPayment { source: paying, choices } = &r.kind else { break };
        if *paying != source { break; }
        let chosen = choices.iter().position(|c| c.kind == CostPaymentKind::Tap)
            .or_else(|| choices.iter().position(|c| c.kind == CostPaymentKind::Mana))
            .or_else(|| choices.iter().position(|c| c.kind != CostPaymentKind::Sacrifice))
            .unwrap_or(0);
        g.answer(r.id, r.player, Answer::CostPayment(chosen)).unwrap();
    }
}

/// Closes the mana ability window where it can be closed with mana still owed (some other way to pay the rest); without
/// one, it stays open until the mana covers the cost or the cast is taken back.
fn close_mana_window(g: &mut Game) {
    let r = next(g);
    if options(&r).iter().any(|o| o.kind == ActionKind::ConfirmCasting) {
        choose(g, |o| o.kind == ActionKind::ConfirmCasting, "closing the mana ability window");
    }
}

fn cancel(g: &mut Game) {
    choose(g, |o| o.kind == ActionKind::CancelCasting, "taking the cast back");
    // Priority again: the cast is gone.
    assert!(matches!(next(g).kind, RequestKind::Priority { .. }), "priority again once the cast is taken back");
}

fn pool(g: &Game, mana: Mana) -> u32 {
    g.state.player(YOU).pool.get(mana)
}

fn in_zone(g: &Game, card: &'static CardDef, zone: Zone) -> usize {
    g.state.zone(zone).iter().filter(|&&id| g.cards.get(g.state.obj(id).card).name == card.name).count()
}




#[test]
fn a_mana_ability_that_drew_is_not_taken_back_with_the_cast() {
    let mut g = game();
    let ogre = put(&mut g, &OGRE, Zone::hand(YOU));
    let sphere = put(&mut g, &SPHERE, Zone::BATTLEFIELD);
    let mountain = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let top = g.state.zone(Zone::library(YOU))[0];
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, ogre);
    tap(&mut g, sphere);
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)).len(), 2, "the Ogre is back, and the card drawn stays");
    assert!(g.state.zone(Zone::hand(YOU)).contains(&ogre), "the Ogre goes back to the hand as the object it was");
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library - 1, "the draw is not undone");
    assert!(!g.state.zone(Zone::library(YOU)).contains(&top), "the card drawn is not put back on top");
    assert_eq!(in_zone(&g, &SPHERE, Zone::graveyard(YOU)), 1, "the Sphere stays sacrificed");
    assert_eq!(in_zone(&g, &SPHERE, Zone::BATTLEFIELD), 0);
    assert_eq!(pool(&g, Mana::R), 1, "its mana stays in the pool");
    assert!(!g.state.obj(mountain).tapped, "the Mountain was never tapped");
    assert!(g.log.iter().any(|r| matches!(r.event, Event::Drew { player: YOU, .. })), "the history keeps the draw");
    assert!(g.state.stack.is_empty(), "nothing is cast");
}

/// The control: a mana ability that only moved a card into a hidden zone (its own source, returned to the hand) is reversed
/// with the cast, as any other.
#[test]
fn a_mana_ability_that_only_returned_a_card_to_the_hand_is_taken_back() {
    let mut g = game();
    let ogre = put(&mut g, &OGRE, Zone::hand(YOU));
    let bouncer = put(&mut g, &BOUNCER, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    cast(&mut g, ogre);
    tap(&mut g, bouncer);
    assert_eq!(in_zone(&g, &BOUNCER, Zone::hand(YOU)), 1, "returned as its ability resolved");
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[ogre], "only the Ogre is in the hand");
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&bouncer), "the Bouncer is back on the battlefield, the object it was");
    assert!(!g.state.obj(bouncer).tapped, "and untapped");
    assert_eq!(pool(&g, Mana::R), 0, "its mana is gone with it");
}

/// CR 734.1: a mana ability whose mana paid for one that is not reversed is not reversed either; one whose mana only
/// waited in the pool is. The Mountain's {R} paid the Sphere's {1}: it stays tapped. The Forest's {G} paid nothing: it
/// is untapped and its mana gone. The Sphere's own {1} was asked for (two kinds in the pool) and is paid again without
/// asking.
#[test]
fn the_mana_ability_that_paid_for_a_kept_one_is_kept_and_the_rest_reversed() {
    let mut g = game();
    let ogre = put(&mut g, &OGRE, Zone::hand(YOU));
    let sphere = put(&mut g, &PAID_SPHERE, Zone::BATTLEFIELD);
    let mountain = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let forest = put(&mut g, &FOREST, Zone::BATTLEFIELD);
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, ogre);
    tap(&mut g, forest);
    tap(&mut g, mountain);
    tap(&mut g, sphere);
    // The Sphere's {1}: the Mountain's {R}, not the Forest's {G}.
    choose(&mut g, |o| o.kind == ActionKind::AssignMana && o.mana == Some(Mana::R), "the {R} for the Sphere's {1}");
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library - 1, "the draw stays");
    assert_eq!(in_zone(&g, &PAID_SPHERE, Zone::graveyard(YOU)), 1, "the Sphere stays sacrificed");
    assert!(g.state.obj(mountain).tapped, "the Mountain's mana paid for the Sphere: it is not reversed");
    assert!(!g.state.obj(forest).tapped, "the Forest's mana paid for nothing kept: it is reversed");
    assert_eq!(pool(&g, Mana::G), 0, "the Forest's {{G}} is gone");
    assert_eq!(pool(&g, Mana::R), 1, "the Sphere's {{R}} is left, the Mountain's spent on the Sphere");
    assert!(g.state.zone(Zone::hand(YOU)).contains(&ogre));
}

/// A mana ability that discarded the hand stays (the cards left a hidden zone), and discarded the hand it discarded then:
/// not the spell, which was on the stack, and is back in the hand. The Diamond's {R}{R}{R} leaves the Giant one short.
#[test]
fn a_discarded_hand_stays_discarded_and_the_spell_goes_back_to_the_hand() {
    let mut g = game();
    let first = put(&mut g, &FILLER, Zone::hand(YOU));
    let giant = put(&mut g, &GIANT, Zone::hand(YOU));
    let last = put(&mut g, &FILLER, Zone::hand(YOU));
    let diamond = put(&mut g, &DIAMOND, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    cast(&mut g, giant);
    tap(&mut g, diamond);
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[giant], "the Giant is back in the hand, the rest discarded");
    assert!(!g.state.zone(Zone::graveyard(YOU)).contains(&first) && !g.state.zone(Zone::graveyard(YOU)).contains(&last), "they are new objects there");
    assert_eq!(in_zone(&g, &FILLER, Zone::graveyard(YOU)), 2, "both cards discarded stay discarded");
    assert_eq!(in_zone(&g, &DIAMOND, Zone::graveyard(YOU)), 1, "the Diamond stays sacrificed");
    assert_eq!(pool(&g, Mana::R), 3, "its {{R}}{{R}}{{R}} stays in the pool");
    assert_eq!(g.log.iter().filter(|r| matches!(r.event, Event::Discarded { player: YOU, .. })).count(), 2);
}

/// A card exiled from the hand for its mana stays exiled: it left a hidden zone.
#[test]
fn a_card_exiled_from_the_hand_for_mana_stays_exiled() {
    let mut g = game();
    let ogre = put(&mut g, &OGRE, Zone::hand(YOU));
    let guide = put(&mut g, &GUIDE, Zone::hand(YOU));
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    cast(&mut g, ogre);
    tap(&mut g, guide);
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[ogre]);
    assert_eq!(in_zone(&g, &GUIDE, Zone::exile(YOU)), 1, "the Guide stays exiled");
    assert_eq!(pool(&g, Mana::R), 1, "its {{R}} stays in the pool");
}

/// A spell cast from the top of a library goes back there, and the card the mana ability drew from under it stays drawn:
/// the draw took the card it took, though the spell lies over it again.
#[test]
fn a_spell_cast_from_the_library_goes_back_on_top_of_it_and_the_card_drawn_from_under_it_stays_drawn() {
    let mut g = game();
    put(&mut g, &SIGHT, Zone::BATTLEFIELD);
    let sphere = put(&mut g, &SPHERE, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let under = g.state.zone(Zone::library(YOU))[0];
    let ogre = put_on_top(&mut g, &OGRE);
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, ogre);
    tap(&mut g, sphere);
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::library(YOU))[0], ogre, "the Ogre is back on top");
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library - 1, "one card fewer: the one drawn");
    assert!(!g.state.zone(Zone::library(YOU)).contains(&under), "the card under the Ogre is the one drawn");
    let hand = g.state.zone(Zone::hand(YOU));
    assert_eq!(hand.len(), 1);
    assert_eq!(g.cards.get(g.state.obj(hand[0]).card).name, FILLER.name, "the card drawn is in the hand, not the Ogre");
    assert_eq!(pool(&g, Mana::R), 1);
}

/// The mana ability activated to pay for one that stays is part of it: the Mountain tapped while the Sphere's {1} was paid
/// stays tapped, its mana spent on the Sphere.
#[test]
fn a_mana_ability_activated_within_a_kept_one_is_kept_with_it() {
    let mut g = game();
    let ogre = put(&mut g, &OGRE, Zone::hand(YOU));
    let sphere = put(&mut g, &PAID_SPHERE, Zone::BATTLEFIELD);
    let mountain = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let forest = put(&mut g, &FOREST, Zone::BATTLEFIELD);
    cast(&mut g, ogre);
    tap(&mut g, sphere);
    // The Sphere's {1}, from the Mountain activated for it.
    tap(&mut g, mountain);
    close_mana_window(&mut g);
    cancel(&mut g);
    assert_eq!(in_zone(&g, &PAID_SPHERE, Zone::graveyard(YOU)), 1, "the Sphere stays sacrificed");
    assert!(g.state.obj(mountain).tapped, "the Mountain paid for it: it stays tapped");
    assert!(!g.state.obj(forest).tapped);
    assert_eq!(pool(&g, Mana::R), 1, "the Sphere's {{R}} is in the pool, the Mountain's spent");
    assert_eq!(g.state.zone(Zone::hand(YOU)).len(), 2, "the Ogre and the card drawn");
}

/// A mana ability given up part way is part of the action given up, and reversed; one that stays, activated to pay for it,
/// stays alone. The Guide's {R} went towards the Dear Sphere's {2}, then the cast was taken back from inside
/// that payment: the Sphere is back, untapped, nothing drawn; the Guide stays exiled, its {R} in the pool.
#[test]
fn a_kept_mana_ability_inside_one_given_up_stays_alone() {
    let mut g = game();
    let ogre = put(&mut g, &OGRE, Zone::hand(YOU));
    let guide = put(&mut g, &GUIDE, Zone::hand(YOU));
    let sphere = put(&mut g, &DEAR_SPHERE, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, ogre);
    tap(&mut g, sphere);
    tap(&mut g, guide);
    cancel(&mut g);
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&sphere), "the Sphere's activation is reversed");
    assert!(!g.state.obj(sphere).tapped);
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library, "nothing drawn");
    assert_eq!(in_zone(&g, &GUIDE, Zone::exile(YOU)), 1, "the Guide stays exiled");
    assert_eq!(pool(&g, Mana::R), 1, "its {{R}} stays in the pool");
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[ogre]);
}


/// A mana ability whose doing a kept one went on to undo is kept too: the Bouncer returned itself to the hand, and the
/// Diamond discarded that hand, the Bouncer with it. Both stay: the Bouncer card in the graveyard, its {R} and the Diamond's
/// {R}{R}{R} in the pool, the Titan back in the hand.
#[test]
fn a_mana_ability_whose_card_a_kept_one_moved_is_kept() {
    let mut g = game();
    let titan = put(&mut g, &TITAN, Zone::hand(YOU));
    let bouncer = put(&mut g, &BOUNCER, Zone::BATTLEFIELD);
    let diamond = put(&mut g, &DIAMOND, Zone::BATTLEFIELD);
    let mountain = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    tap(&mut g, bouncer);
    tap(&mut g, diamond);
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[titan]);
    assert_eq!(in_zone(&g, &BOUNCER, Zone::graveyard(YOU)), 1, "the Bouncer, returned then discarded, stays discarded");
    assert_eq!(in_zone(&g, &DIAMOND, Zone::graveyard(YOU)), 1);
    assert_eq!(pool(&g, Mana::R), 4, "the Bouncer's {{R}} and the Diamond's {{R}}{{R}}{{R}}");
    assert!(!g.state.obj(mountain).tapped);
}

/// An object a kept mana ability made is the object a later one names: the Sphere drew the Guide, and the Guide was exiled
/// from the hand for its {R}. Both stay, the Guide exiled, their {R}{R} in the pool.
#[test]
fn a_card_drawn_by_a_kept_mana_ability_then_exiled_for_mana_stays_exiled() {
    let mut g = game();
    let giant = put(&mut g, &GIANT, Zone::hand(YOU));
    let sphere = put(&mut g, &SPHERE, Zone::BATTLEFIELD);
    for _ in 0..3 {
        put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    }
    put_on_top(&mut g, &GUIDE);
    cast(&mut g, giant);
    tap(&mut g, sphere);
    let drawn = *g.state.zone(Zone::hand(YOU)).last().expect("the Guide, drawn");
    tap(&mut g, drawn);
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[giant]);
    assert_eq!(in_zone(&g, &GUIDE, Zone::exile(YOU)), 1, "the Guide, drawn and exiled, stays exiled");
    assert_eq!(in_zone(&g, &SPHERE, Zone::graveyard(YOU)), 1);
    assert_eq!(pool(&g, Mana::R), 2, "the Sphere's {{R}} and the Guide's");
    assert!(g.state.zone(Zone::BATTLEFIELD).iter().all(|&id| !g.state.obj(id).tapped), "no Mountain tapped");
}


/// What a kept mana ability did is not judged again: one that reads the stack drew a card while the spell was there, and would
/// have milled one without it. The card it drew stays drawn, and nothing is milled.
#[test]
fn what_a_kept_mana_ability_did_stands_though_the_spell_it_read_is_taken_back() {
    let mut g = game();
    let ogre = put(&mut g, &OGRE, Zone::hand(YOU));
    let sphere = put(&mut g, &FICKLE_SPHERE, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, ogre);
    tap(&mut g, sphere);
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library - 1);
    assert_eq!(g.state.zone(Zone::hand(YOU)).len(), 2, "the Ogre and the card drawn");
    assert_eq!(in_zone(&g, &FILLER, Zone::graveyard(YOU)), 0, "nothing milled");
    assert_eq!(pool(&g, Mana::R), 1);
}


#[test]
fn mandatory_source_tap_precedes_its_own_sacrifice_without_an_order_question() {
    let mut g = game();
    let source = put(&mut g, &SPHERE, Zone::BATTLEFIELD);
    let library = g.state.zone(Zone::library(YOU)).len();
    let r = next(&mut g);
    let ability = options(&r).into_iter().find(|o| o.source == Some(source) && o.kind == ActionKind::ActivateAbility).unwrap();
    g.answer(r.id, r.player, Answer::Act(Action::of(&ability))).unwrap();
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "only tap then sacrifice can finish: {:?}", r.kind);
    assert!(g.state.obj(source).tapped);
    assert!(g.state.obj(source).became.is_some_and(|id| g.state.obj(id).zone == Zone::graveyard(YOU)));
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library - 1);
    assert_eq!(pool(&g, Mana::R), 1);
}

#[test]
fn source_tap_dependency_keeps_independent_life_payment_available() {
    let mut g = game();
    let source = put(&mut g, &LIFE_SPHERE, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = options(&r).into_iter().find(|o| o.source == Some(source) && o.kind == ActionKind::ActivateAbility).unwrap();
    g.answer(r.id, r.player, Answer::Act(Action::of(&ability))).unwrap();
    // The source is tapped first, then the life paid and the source sacrificed: no order of them could pay otherwise.
    assert!(matches!(next(&mut g).kind, RequestKind::Priority { .. }));
    assert_eq!(g.state.player(YOU).life, 17);
    assert_eq!(pool(&g, Mana::R), 1);
    assert!(g.state.obj(source).tapped);
    assert!(g.state.obj(source).became.is_some_and(|id| g.state.obj(id).zone == Zone::graveyard(YOU)));
}

/// Answers the question of which cost to pay next with the one `pick` finds, where the payment asks it (CR 601.2h); where
/// the order cannot matter it is not asked, and `r` is the next question already.
fn pay_first(g: &mut Game, r: Request, pick: impl Fn(&[CostPaymentChoice]) -> Option<usize>) -> Request {
    match &r.kind {
        RequestKind::ChooseCostPayment { choices, .. } => {
            let at = pick(choices).unwrap_or(0);
            g.answer(r.id, r.player, Answer::CostPayment(at)).unwrap();
            next(g)
        }
        _ => r,
    }
}


#[test]
fn committed_convoke_is_reversed_while_an_irreversible_mana_ability_remains() {
    let mut g = game();
    let spell = put(&mut g, &CONVOKE_OGRE, Zone::hand(YOU));
    let grave_card = put(&mut g, &FILLER, Zone::graveyard(YOU));
    let sphere = put(&mut g, &SPHERE, Zone::BATTLEFIELD);
    let giant = put(&mut g, &GIANT, Zone::BATTLEFIELD);
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, spell);
    tap(&mut g, sphere);
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Mana));
    let tap = match &r.kind { RequestKind::PayCosts { options, .. } => options.iter().find(|o| o.kind == ActionKind::TapToPay && o.source == Some(giant)).unwrap().clone(), other => panic!("{other:?}") };
    g.answer(r.id, r.player, Answer::Act(Action::of(&tap))).unwrap();
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::CommitHelpers));
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Life));
    g.answer(r.id, r.player, Answer::Cancel).unwrap();
    assert!(matches!(next(&mut g).kind, RequestKind::Priority { .. }));
    assert_eq!(g.state.player(YOU).life, 20);
    assert!(!g.state.obj(giant).tapped);
    assert!(g.state.zone(Zone::hand(YOU)).contains(&spell));
    assert!(g.state.zone(Zone::graveyard(YOU)).contains(&grave_card));
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library - 1, "the draw remains");
    assert_eq!(in_zone(&g, &SPHERE, Zone::graveyard(YOU)), 1);
    assert_eq!(pool(&g, Mana::R), 1);
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { receipt, .. } if g.state.cost_receipts[receipt as usize].origin == Some(CostOrigin::ManaTotal))));
}

#[test]
fn irreversible_mana_is_kept_after_an_involuntary_failed_cast() {
    let mut g = game();
    let spell = put(&mut g, &OVERLAP_OGRE, Zone::hand(YOU));
    let giant = put(&mut g, &GIANT, Zone::BATTLEFIELD);
    let ogre = put(&mut g, &OGRE, Zone::BATTLEFIELD);
    let sphere = put(&mut g, &SPHERE, Zone::BATTLEFIELD);
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, spell);
    let r = next(&mut g);
    g.answer(r.id, r.player, Answer::Modes(vec![1])).unwrap();
    tap(&mut g, sphere);
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.contains("additional cost of")));
    g.answer(r.id, r.player, Answer::Cards(vec![giant])).unwrap();
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "the missing optional sacrifice reverses the cast: {:?}", r.kind);
    assert!(g.state.zone(Zone::hand(YOU)).contains(&spell));
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&giant));
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&ogre));
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library - 1);
    assert_eq!(in_zone(&g, &SPHERE, Zone::graveyard(YOU)), 1);
    assert_eq!(pool(&g, Mana::R), 1);
    assert!(g.state.stack.is_empty());
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { .. })));
}



/// What paid for a mana ability activated within a kept one is kept too: the Forest's {G} paid the Filter's {1}, whose
/// {R}{R} paid the Dear Sphere's {2}. The Forest stays tapped, the Filter tapped, the Sphere sacrificed.
#[test]
fn what_paid_for_a_mana_ability_within_a_kept_one_is_kept() {
    let mut g = game();
    let ogre = put(&mut g, &OGRE, Zone::hand(YOU));
    let sphere = put(&mut g, &DEAR_SPHERE, Zone::BATTLEFIELD);
    let filter = put(&mut g, &FILTER, Zone::BATTLEFIELD);
    let forest = put(&mut g, &FOREST, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    cast(&mut g, ogre);
    tap(&mut g, forest);
    tap(&mut g, sphere);
    tap(&mut g, filter);
    close_mana_window(&mut g);
    close_mana_window(&mut g);
    cancel(&mut g);
    assert_eq!(in_zone(&g, &DEAR_SPHERE, Zone::graveyard(YOU)), 1, "the Sphere stays sacrificed");
    assert!(g.state.obj(filter).tapped, "the Filter paid for it");
    assert!(g.state.obj(forest).tapped, "the Forest paid for the Filter");
    assert_eq!(pool(&g, Mana::R), 1, "the Sphere's {{R}}");
    assert_eq!(pool(&g, Mana::G), 0);
}

/// A discard the payer chooses to pay before sacrifices still to pay (CR 601.2h) is not left for the commit: the
/// sacrifices put cards into the graveyard too, and the cards arrive in the order the payer chose (CR 404.2). So it is
/// discarded at once, and the cast is past giving up from then on (the owner's ruling of 2026-11-21): the questions after
/// it offer no cancel. The discarded card is the first in the graveyard, under the creatures sacrificed after it.
#[test]
fn a_discard_the_payer_pays_before_sacrifices_is_discarded_at_once_and_the_cast_is_past_cancelling() {
    let mut g = game();
    let spell = put(&mut g, &DISCARDING_OGRE, Zone::hand(YOU));
    let card = put(&mut g, &FILLER, Zone::hand(YOU));
    let giant = put(&mut g, &GIANT, Zone::BATTLEFIELD);
    let ogre = put(&mut g, &OGRE, Zone::BATTLEFIELD);
    let mountain = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    cast(&mut g, spell);
    let r = next(&mut g);
    g.answer(r.id, r.player, Answer::Modes(vec![1])).unwrap();
    tap(&mut g, mountain);
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCostPayment { .. }), "the overlapping sacrifices ask the order: {:?}", r.kind);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Discard));
    g.answer(r.id, r.player, Answer::Cards(vec![card])).unwrap();
    let r = next(&mut g);
    assert!(!g.state.zone(Zone::hand(YOU)).contains(&card), "the card is discarded at once");
    assert!(!r.may_cancel, "no cancel once the discard is done: {:?}", r.kind);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.contains("optional cost of")));
    assert!(!r.may_cancel);
    g.answer(r.id, r.player, Answer::Cards(vec![giant])).unwrap();
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.contains("additional cost of")));
    assert!(!r.may_cancel);
    g.answer(r.id, r.player, Answer::Cards(vec![ogre])).unwrap();
    let mut r = next(&mut g);
    while let RequestKind::ChooseCostPayment { .. } = r.kind {
        r = pay_first(&mut g, r, |_| Some(0));
    }
    assert_eq!(g.state.stack.len(), 1, "the Ogre is cast");
    let graveyard = g.state.zone(Zone::graveyard(YOU));
    assert_eq!(graveyard.len(), 3);
    assert_eq!(g.state.obj(graveyard[0]).card, g.cards.id_of(&FILLER), "the discarded card arrived first");
}

fn random_results(g: &Game) -> Vec<Event> {
    g.log.iter().map(|r| r.event).filter(|e| matches!(e, Event::DieRolled { .. } | Event::CoinFlipped { .. } | Event::ChosenAtRandom { .. })).collect()
}

/// CR 734.1: a player "may" reverse the mana abilities activated during an action taken back. Reversing one is the same game
/// as activating it again only where it would do the same again; a die rolled for mana would roll anew. So it stays, as one
/// that showed hidden information does: the d20 stays rolled, its mana in the pool and its source tapped, and the Mountains
/// tapped before and after it are reversed.
#[test]
fn a_mana_ability_that_rolled_a_die_is_not_taken_back_with_the_cast() {
    let mut g = game();
    let titan = put(&mut g, &TITAN, Zone::hand(YOU));
    let before = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let die = put(&mut g, &DIE, Zone::BATTLEFIELD);
    let after = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    // Enough for the Titan, so that it may be cast; left untapped.
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    g.state.force_rolls(&[17]);
    cast(&mut g, titan);
    tap(&mut g, before);
    tap(&mut g, die);
    tap(&mut g, after);
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[titan], "the Titan is back in the hand");
    assert!(g.state.stack.is_empty(), "nothing is cast");
    assert!(g.state.obj(die).tapped, "the Die is not reversed: it stays tapped and can't roll again");
    assert!(!g.state.obj(before).tapped && !g.state.obj(after).tapped, "the Mountains are reversed");
    assert_eq!(pool(&g, Mana::R), 1, "the Die's {{R}} stays in the pool");
    assert_eq!(random_results(&g), vec![Event::DieRolled { player: YOU, sides: 20, natural: 17, result: 17 }], "the roll stays, once");
}

/// A mana ability whose sacrifice a replacement turns into a shuffle into the library (Blightsteel Colossus sacrificed to
/// Phyrexian Altar) shuffled a library, a random draw: it stays through the take-back with the events it made - the shuffle
/// names the move it happened with relative to itself, so it says the same wherever in the history it comes to stand. The
/// Mountains tapped before and after it are reversed.
#[test]
fn a_mana_ability_whose_move_shuffled_a_library_is_not_taken_back_with_the_cast() {
    let mut g = game();
    let titan = put(&mut g, &TITAN, Zone::hand(YOU));
    let before = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let sphere = put(&mut g, &SHUFFLING_SPHERE, Zone::BATTLEFIELD);
    let after = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let library = g.state.zone(Zone::library(YOU)).len();
    cast(&mut g, titan);
    tap(&mut g, before);
    tap(&mut g, sphere);
    tap(&mut g, after);
    let shuffles = |g: &Game| g.log.iter().filter(|r| matches!(r.event, Event::Shuffled { player: YOU, with_move: Some(_) })).count();
    assert_eq!(shuffles(&g), 1, "the Sphere's move shuffled the library");
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[titan], "the Titan is back in the hand");
    assert!(g.state.stack.is_empty(), "nothing is cast");
    assert_eq!(in_zone(&g, &SHUFFLING_SPHERE, Zone::BATTLEFIELD), 0, "the Sphere is not reversed");
    assert_eq!(in_zone(&g, &SHUFFLING_SPHERE, Zone::library(YOU)), 1, "it stays shuffled into the library");
    assert_eq!(g.state.zone(Zone::library(YOU)).len(), library + 1);
    assert!(!g.state.obj(before).tapped && !g.state.obj(after).tapped, "the Mountains are reversed");
    assert_eq!(pool(&g, Mana::R), 1, "the Sphere's {{R}} stays in the pool");
    assert_eq!(shuffles(&g), 1, "the shuffle stays, once");
}

/// Sacrifices `creature` to `altar` for mana while paying.
fn sacrifice(g: &mut Game, altar: ObjectId, creature: ObjectId) {
    let r = next(g);
    let option = options(&r).into_iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(altar)).expect("the Altar's ability");
    g.answer(r.id, r.player, Answer::Act(Action { targets: vec![Target::Object(creature)], ..Action::of(&option) })).expect("a creature to sacrifice");
    next(g);
    assert!(!g.state.zone(Zone::BATTLEFIELD).contains(&creature), "it is sacrificed");
}

/// The table for a cast taken back: a Titan to cast and the Mountains that pay for it.
fn casting() -> (Game, ObjectId) {
    let mut g = game();
    let titan = put(&mut g, &TITAN, Zone::hand(YOU));
    for _ in 0..5 {
        put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    }
    (g, titan)
}

/// CR 734.1: the mana ability kept did what it did, with the triggered mana abilities that resolved with it then and
/// no others (CR 605.4a): the Kin sacrificed for mana that is reversed was gone as the Die was tapped, and adds nothing to it
/// though it is back; the Kin that was there adds its {G}, once.
#[test]
fn a_kept_mana_ability_triggers_no_mana_ability_of_a_permanent_that_had_gone() {
    let (mut g, titan) = casting();
    let altar = put(&mut g, &ALTAR, Zone::BATTLEFIELD);
    let gone = put(&mut g, &KIN, Zone::BATTLEFIELD);
    let stays = put(&mut g, &KIN, Zone::BATTLEFIELD);
    let die = put(&mut g, &DIE, Zone::BATTLEFIELD);
    let battlefield = g.state.battlefield().to_vec();
    cast(&mut g, titan);
    sacrifice(&mut g, altar, gone);
    tap(&mut g, die);
    cancel(&mut g);
    assert_eq!(g.state.battlefield(), battlefield, "the sacrifice is reversed, the Kin where it was");
    assert!(g.state.obj(die).tapped, "the Die is not");
    assert_eq!((pool(&g, Mana::R), pool(&g, Mana::G), pool(&g, Mana::C)), (1, 1, 0), "the Die's {{R}} and the one Kin's {{G}}");
    let sources: Vec<ObjectId> = g.state.mana_from.iter().filter(|e| e.pool.get(Mana::G) > 0).map(|e| e.source).collect();
    assert_eq!(sources, [stays]);
}

/// The same of what would change what it does (CR 614.12, 734.1): the Ancient sacrificed first triples no mana of the Die's
/// as it stays tapped, and the Archive sacrificed first doubles no draw of the Sphere's.
#[test]
fn a_kept_mana_ability_is_not_replaced_by_a_permanent_that_had_gone() {
    let (mut g, titan) = casting();
    let altar = put(&mut g, &ALTAR, Zone::BATTLEFIELD);
    let ancient = put(&mut g, &ANCIENT, Zone::BATTLEFIELD);
    let archive = put(&mut g, &ARCHIVE, Zone::BATTLEFIELD);
    let die = put(&mut g, &DIE, Zone::BATTLEFIELD);
    let sphere = put(&mut g, &SPHERE, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    sacrifice(&mut g, altar, ancient);
    tap(&mut g, die);
    sacrifice(&mut g, altar, archive);
    tap(&mut g, sphere);
    cancel(&mut g);
    assert!([ancient, archive].iter().all(|id| g.state.battlefield().contains(id)), "the sacrifices are reversed");
    assert_eq!((pool(&g, Mana::R), pool(&g, Mana::C)), (2, 0), "one {{R}} from each");
    assert_eq!(g.state.zone(Zone::hand(YOU)).len(), 2, "the Titan, and the one card drawn");
}

/// The mana it adds is the mana it added, though its effect would count another board: a Mountain was tapped as the Tally was
/// and is untapped again. Nor could the Tally be activated now, and the Warden, which asks the same as it triggers and as it
/// resolves (CR 603.4), would add nothing.
#[test]
fn a_kept_mana_ability_adds_the_mana_it_added() {
    let (mut g, titan) = casting();
    let mountain = g.state.battlefield()[0];
    put(&mut g, &WARDEN, Zone::BATTLEFIELD);
    let tally = put(&mut g, &TALLY, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    tap(&mut g, mountain);
    tap(&mut g, tally);
    cancel(&mut g);
    assert!(!g.state.obj(mountain).tapped, "the Mountain is reversed");
    assert_eq!((pool(&g, Mana::R), pool(&g, Mana::G)), (1, 1));
}

/// The order its player applied the replacement effects in (CR 616.1) is not asked again: the Die's {R}, made {C} and then
/// three of it.
#[test]
fn a_kept_mana_ability_adds_what_the_replacement_effects_left() {
    let (mut g, titan) = casting();
    let blanket = put(&mut g, &BLANKET, Zone::BATTLEFIELD);
    put(&mut g, &ANCIENT, Zone::BATTLEFIELD);
    let die = put(&mut g, &DIE, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    tap(&mut g, die);
    let r = next(&mut g);
    let RequestKind::ChooseReplacement { sources, .. } = &r.kind else { panic!("the effects to order, not {:?}", r.kind) };
    let first = sources.iter().position(|&s| s == blanket).expect("the Blanket's effect");
    g.answer(r.id, r.player, Answer::Index(first as u8)).expect("a legal order");
    cancel(&mut g);
    assert_eq!((pool(&g, Mana::R), pool(&g, Mana::C)), (0, 3));
}

/// A permanent that gives control of another, sacrificed and back (CR 613.1b): what it controls stays as it is.
#[test]
fn control_a_reversed_sacrifice_had_ended_does_not_change() {
    let (mut g, titan) = casting();
    let altar = put(&mut g, &ALTAR, Zone::BATTLEFIELD);
    let usurper = put(&mut g, &USURPER, Zone::BATTLEFIELD);
    let giant = put(&mut g, &GIANT, Zone::BATTLEFIELD);
    g.state.update_obj(giant, |o| {
        o.owner = PlayerId(1);
        o.marks.control_base = Some(PlayerId(1));
    });
    let die = put(&mut g, &DIE, Zone::BATTLEFIELD);
    g.state.statics_seen = true;
    cast(&mut g, titan);
    let (yours, since) = (*g.state.obj(giant), g.log.len());
    sacrifice(&mut g, altar, usurper);
    assert_eq!((yours.controller, g.state.obj(giant).controller), (YOU, PlayerId(1)), "yours until the Usurper goes");
    tap(&mut g, die);
    cancel(&mut g);
    assert_eq!(*g.state.obj(giant), yours, "as if nothing had happened to it");
    assert!(!g.log[since..].iter().any(|r| matches!(r.event, Event::ControlChanged { .. })));
}

/// An ability its events triggered for the stack (CR 603.3) has triggered, and no other: the Gambler that saw the roll gains
/// the life, the one sacrificed before it doesn't; and an ability waiting for the next roll is used up (CR 603.7b).
#[test]
fn a_kept_mana_ability_leaves_waiting_what_it_triggered_and_nothing_else() {
    let (mut g, titan) = casting();
    let altar = put(&mut g, &ALTAR, Zone::BATTLEFIELD);
    let gone = put(&mut g, &GAMBLER, Zone::BATTLEFIELD);
    let stays = put(&mut g, &GAMBLER, Zone::BATTLEFIELD);
    let waiting = put(&mut g, &FILLER, Zone::graveyard(YOU));
    g.state.delayed_push(cantrip_state::Delayed {
        when: DelayedWhen::NextThisTurn,
        source: waiting,
        controller: YOU,
        ability: AbilityRef::delayed(g.cards.id_of(&GAMBLER), 0),
        subject: Target::None,
        members: Default::default(),
        since: g.log.len() as u32,
        acquired: Acquired::OWN,
        words: None,
        unless: None,
        chosen: None,
    });
    let die = put(&mut g, &DIE, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    sacrifice(&mut g, altar, gone);
    tap(&mut g, die);
    choose(&mut g, |o| o.kind == ActionKind::CancelCasting, "taking the cast back");
    // Their controller is asked what order they go on the stack in.
    let RequestKind::OrderTriggers { sources: mut triggered, .. } = next(&mut g).kind else { panic!("two triggered abilities to order") };
    triggered.sort();
    assert_eq!(triggered, [stays, waiting], "the Gambler that was there, and the ability waiting for the next roll");
    assert!(g.state.delayed.is_empty(), "which is used up");
}

/// "This ability triggers only once each turn": it had triggered on the Rock tapped first, so not on the Die. The Rock is
/// reversed, its triggering with it; the Die still triggered nothing, and the next artifact tapped does.
#[test]
fn a_limited_trigger_a_reversed_mana_ability_used_is_not_the_kept_ones() {
    let (mut g, titan) = casting();
    put(&mut g, &MISER, Zone::BATTLEFIELD);
    let rock = put(&mut g, &ROCK, Zone::BATTLEFIELD);
    let die = put(&mut g, &DIE, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    tap(&mut g, rock);
    tap(&mut g, die);
    cancel(&mut g);
    assert!(!g.state.obj(rock).tapped && g.state.obj(die).tapped);
    assert!(g.state.stack.is_empty() && g.state.triggers.is_empty(), "nothing the Die triggered");
    cast(&mut g, titan);
    tap(&mut g, rock);
    assert_eq!(g.state.triggers.len(), 1, "it has not triggered this turn");
}

/// And one the kept ability used is used: it triggered on the Die, which stays, and counts.
#[test]
fn a_limited_trigger_a_kept_mana_ability_used_stays_used() {
    let (mut g, titan) = casting();
    put(&mut g, &MISER, Zone::BATTLEFIELD);
    let die = put(&mut g, &DIE, Zone::BATTLEFIELD);
    let rock = put(&mut g, &ROCK, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    tap(&mut g, die);
    tap(&mut g, rock);
    cancel(&mut g);
    assert_eq!(g.state.stack.len(), 1, "what the Die triggered");
    assert_eq!(g.log.iter().filter(|r| matches!(r.event, Event::Triggered { .. })).count(), 1);
}

/// A coin flipped and a choice made at random for mana stay as they were: the same results, once each, and the generator past
/// them.
#[test]
fn mana_abilities_that_flipped_a_coin_or_chose_at_random_are_not_taken_back_with_the_cast() {
    let mut g = game();
    let titan = put(&mut g, &TITAN, Zone::hand(YOU));
    let coin = put(&mut g, &COIN, Zone::BATTLEFIELD);
    let mountain = put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    let lot = put(&mut g, &LOT, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    put(&mut g, &MOUNTAIN, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    tap(&mut g, coin);
    tap(&mut g, mountain);
    tap(&mut g, lot);
    let drawn = random_results(&g);
    assert!(matches!(drawn[..], [Event::CoinFlipped { .. }, Event::ChosenAtRandom { count: 3, .. }]), "{drawn:?}");
    cancel(&mut g);
    assert_eq!(g.state.zone(Zone::hand(YOU)), &[titan]);
    assert!(g.state.obj(coin).tapped && g.state.obj(lot).tapped, "the Coin and the Lot are not reversed");
    assert!(!g.state.obj(mountain).tapped, "the Mountain between them is");
    assert_eq!(pool(&g, Mana::R), 2, "their {{R}}{{R}} stays in the pool");
    assert_eq!(random_results(&g), drawn, "the flip and the choice stay what they were, once each");
}

/// CR 734.1 keeps the mana abilities whose mana was spent on one that stays, and no more of one source than were: of the two
/// creatures sacrificed to the Altar, one {C} paid the Sphere's {1}. The other comes back and its {C} goes.
#[test]
fn of_two_mana_abilities_of_one_source_only_the_one_whose_mana_was_spent_stays() {
    let (mut g, titan) = casting();
    let altar = put(&mut g, &ALTAR, Zone::BATTLEFIELD);
    let [first, second] = [&KIN, &GAMBLER].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
    let sphere = put(&mut g, &PAID_SPHERE, Zone::BATTLEFIELD);
    cast(&mut g, titan);
    sacrifice(&mut g, altar, first);
    sacrifice(&mut g, altar, second);
    tap(&mut g, sphere);
    cancel(&mut g);
    assert_eq!(in_zone(&g, &PAID_SPHERE, Zone::graveyard(YOU)), 1, "the Sphere drew a card");
    assert_eq!((in_zone(&g, &KIN, Zone::graveyard(YOU)), in_zone(&g, &GAMBLER, Zone::BATTLEFIELD)), (1, 1), "one creature is back");
    assert_eq!((pool(&g, Mana::C), pool(&g, Mana::R)), (0, 1), "the {{C}} spent, the other reversed, the Sphere's {{R}}");
}

/// "Tap an untapped creature you control: Add {R}. Roll a d20." (Springleaf Drum's cost.)
static DRUM: CardDef = CardDef {
    name: "Takeback Test Drum",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(cantrip_mechanics::TAP_AN_UNTAPPED_CREATURE, add(Mana::R).by(red_and_roll), "Tap an untapped creature you control: Add {R}. Roll a d20.")],
    ..CardDef::BLANK
};

/// CR 734.1: a mana ability that made an object a kept one changed stays with it, though the object only paid by being tapped: a
/// creature sacrificed had exiled another until it left, and the creature that came back was tapped for the Drum's mana.
#[test]
fn the_mana_ability_that_made_the_creature_tapped_for_a_kept_one_is_kept() {
    let (mut g, titan) = casting();
    let altar = put(&mut g, &ALTAR, Zone::BATTLEFIELD);
    let hunter = put(&mut g, &OGRE, Zone::BATTLEFIELD);
    let drum = put(&mut g, &DRUM, Zone::BATTLEFIELD);
    let exiled = put(&mut g, &KIN, Zone::exile(YOU));
    let text = g.state.obj(hunter).card;
    let link = cantrip_state::ExileLink::new(Linked { object: hunter, text, acquired: Acquired::OWN }, Zone::BATTLEFIELD, true);
    g.state.update_obj(exiled, |o| o.exiled = Some(link));
    cast(&mut g, titan);
    sacrifice(&mut g, altar, hunter);
    let back = *g.state.battlefield().last().expect("the Kin");
    let r = next(&mut g);
    let option = options(&r).into_iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(drum)).expect("the Drum's ability");
    g.answer(r.id, r.player, Answer::Act(Action { targets: vec![Target::Object(back)], ..Action::of(&option) })).expect("a creature to tap");
    next(&mut g);
    cancel(&mut g);
    assert!(g.state.battlefield().contains(&back) && g.state.obj(back).tapped, "the Kin that paid is there, tapped");
    assert_eq!((in_zone(&g, &OGRE, Zone::graveyard(YOU)), in_zone(&g, &KIN, Zone::exile(YOU))), (1, 0));
    assert_eq!((pool(&g, Mana::R), pool(&g, Mana::C)), (1, 1));
}
