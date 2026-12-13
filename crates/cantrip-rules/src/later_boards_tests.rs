//! What a player has to pay with (`available`, advice for CR 601.2g-h) where a mana ability takes a permanent off the battlefield
//! and its leaving lets more mana be made (`actions::later`): a ban ends, a permanent it had exiled is back (CR 610.3), its card in
//! the graveyard lends something; and the mana of a card in the hand. Over test cards, each case by name and then every small
//! board of them held to the game itself: every order of every activation, played.

use crate::actions::{attack_total_payable, available, can_afford, priority_options};
use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind, Linked};
use std::collections::{BTreeSet, HashSet};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);
const CREATURE: TypeSet = TypeSet::of(&[CardType::Creature]);
const ARTIFACT: TypeSet = TypeSet::of(&[CardType::Artifact]);
const ENCHANTMENT: TypeSet = TypeSet::of(&[CardType::Enchantment]);
const LAND: TypeSet = TypeSet::of(&[CardType::Land]);

fn is_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}
fn is_artifact(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Artifact)
}
fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

const fn card(name: &'static str, types: TypeSet, abilities: &'static [AbilityDef]) -> CardDef {
    CardDef { name, types, abilities, ..CardDef::BLANK }
}

const fn creature(name: &'static str, abilities: &'static [AbilityDef]) -> CardDef {
    CardDef { power: Some(1), toughness: Some(1), ..card(name, CREATURE, abilities) }
}

static FILLER: CardDef = card("Later Filler", LAND, &[]);
static FOREST: CardDef = card("Later Forest", LAND, &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")]);
/// Sol Ring.
static RING: CardDef = card("Later Ring", ARTIFACT, &[mana_ability(TAP, add_n(Mana::C, 2), "{T}: Add {C}{C}.")]);
/// Lotus Petal, of {R}.
static PETAL: CardDef = card("Later Petal", ARTIFACT, &[mana_ability(TAP.and(SACRIFICE_THIS), add(Mana::R), "{T}, Sacrifice this artifact: Add {R}.")]);
/// Llanowar Elves, and a creature with none.
static ELVES: CardDef = creature("Later Elves", &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")]);
static BEAR: CardDef = creature("Later Bear", &[]);
/// Ashnod's Altar, an enchantment so that Collector Ouphe leaves it be; Krark-Clan Ironworks; Phyrexian Tower.
static ALTAR: CardDef = card("Later Altar", ENCHANTMENT, &[mana_ability(Cost::sacrifice(1, is_creature), add_n(Mana::C, 2), "Sacrifice a creature: Add {C}{C}.")]);
static IRONWORKS: CardDef = card("Later Ironworks", ENCHANTMENT, &[mana_ability(Cost::sacrifice(1, is_artifact), add_n(Mana::C, 2), "Sacrifice an artifact: Add {C}{C}.")]);
static TOWER: CardDef = card(
    "Later Tower",
    LAND,
    &[mana_ability(TAP, add(Mana::C), "{T}: Add {C}."), mana_ability(TAP.and(Cost::sacrifice(1, is_creature)), add_n(Mana::B, 2), "{T}, Sacrifice a creature: Add {B}{B}.")],
);
const ONE: PermanentCost = PermanentCost { excluded: None, count: 1, filter: is_creature, action: PermanentAction::Sacrifice, tapped: false, together: None };
/// "Exile a creature you control", the same with {T}, and "{T}, Return a creature you control to its owner's hand", for mana.
static EXILING: CardDef = card(
    "Later Exiling",
    ENCHANTMENT,
    &[mana_ability(Cost { permanents: Some(PermanentCost { action: PermanentAction::Exile, ..ONE }), ..Cost::NONE }, add(Mana::U), "Exile a creature you control: Add {U}.")],
);
static TAKING: CardDef = card(
    "Later Taking",
    ENCHANTMENT,
    &[mana_ability(Cost { permanents: Some(PermanentCost { action: PermanentAction::Exile, ..ONE }), ..TAP }, add(Mana::U), "{T}, Exile a creature you control: Add {U}.")],
);
static RETURNING: CardDef = card(
    "Later Returning",
    ENCHANTMENT,
    &[mana_ability(Cost { permanents: Some(PermanentCost { action: PermanentAction::ReturnToHand, ..ONE }), ..TAP }, add(Mana::U), "{T}, Return a creature you control to its owner's hand: Add {U}.")],
);
/// "Sacrifice two creatures", which is not worked out.
static PAIR: CardDef = card("Later Pair", ENCHANTMENT, &[mana_ability(Cost::sacrifice(2, is_creature), add_n(Mana::B, 3), "Sacrifice two creatures: Add {B}{B}{B}.")]);
/// Springleaf Drum, an enchantment.
static DRUM: CardDef = card("Later Drum", ENCHANTMENT, &[mana_ability(TAP.and(Cost::tap_untapped(1, is_creature)), add(Mana::W), "{T}, Tap an untapped creature you control: Add {W}.")]);
/// Collector Ouphe.
static OUPHE: CardDef = CardDef {
    activation_rules: &[|q, _, _, source, _| !q.chars(source).is(CardType::Artifact)],
    ..creature("Later Ouphe", &[])
};
/// A creature that makes the mana abilities of artifacts cost {1} more; and one that makes spells cost {1} less.
static TAXING: CardDef = CardDef {
    cost_changes: &[|q, _, _, costed, _| match costed {
        Costed::Ability(source, ..) if q.chars(source).is(CardType::Artifact) => CostDelta { more: ManaCost { generic: 1, ..ManaCost::ZERO }, ..CostDelta::NONE },
        _ => CostDelta::NONE,
    }],
    ..creature("Later Taxing", &[])
};
static CHEAPER: CardDef = CardDef {
    cost_changes: &[|_, _, _, costed, _| if matches!(costed, Costed::Spell(_)) { CostDelta::less(1) } else { CostDelta::NONE }],
    ..card("Later Cheaper", ARTIFACT, &[])
};
/// A creature under which artifacts have no abilities (Magus of the Moon's kind), and one that gives every other creature
/// "{T}: Add {W}", which is gone with it.
static SILENCING: CardDef = CardDef {
    statics: &[loses_all_abilities(|q, _, id, _| q.chars(id).is(CardType::Artifact), "Artifacts lose all abilities.")],
    ..creature("Later Silencing", &[])
};
fn give_white(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let card = view.state().obj(source).card;
    if let Some(slot) = chars.abilities.iter_mut().find(|a| a.is_none()) {
        *slot = Some(AbilityRef::delayed(card, 0));
    }
}
static GIVING: CardDef = CardDef {
    statics: &[static_ability(Layer::Ability, |q, source, id, _| source != id && q.chars(id).is(CardType::Creature), give_white, "Other creatures have \"{T}: Add {W}.\"")],
    delayed: &[mana_ability(TAP, add(Mana::W), "{T}: Add {W}.")],
    ..creature("Later Giving", &[])
};
fn creature_card_in_your_graveyard(q: &dyn Query, asker: &Asker) -> bool {
    q.state().zone(Zone::graveyard(asker.controller)).iter().any(|&id| q.chars(id).is(CardType::Creature))
}
/// Lys Alana Dignitary, an enchantment.
static DIGNITARY: CardDef = card(
    "Later Dignitary",
    ENCHANTMENT,
    &[mana_ability(TAP, add_n(Mana::G, 2), "{T}: Add {G}{G}. Activate only if there is a creature card in your graveyard.").condition(creature_card_in_your_graveyard)],
);
/// Necrotic Ooze, of Later Elves alone: "{T}: Add {W}" while one is in a graveyard.
static OOZE: CardDef = CardDef {
    statics: &[static_ability(
        Layer::Ability,
        |_, source, id, _| source == id,
        |view, source, chars| {
            let s = view.state();
            if (0..2).any(|p| s.zone(Zone::graveyard(PlayerId(p))).iter().any(|&id| !view.chars(id).abilities[0].is_none() && view.chars(id).is(CardType::Creature))) {
                give_white(view, source, chars);
            }
        },
        "This creature has the abilities of all creature cards in all graveyards.",
    )],
    delayed: &[mana_ability(TAP, add(Mana::W), "{T}: Add {W}.")],
    ..creature("Later Ooze", &[])
};
/// Pinnacle Starcage, a creature too, and an artifact that holds nothing: what they hold is put in exile by the test (`hold`).
static CAGE: CardDef = CardDef { types: TypeSet::of(&[CardType::Artifact, CardType::Creature]), ..creature("Later Cage", &[]) };
/// Elvish Spirit Guide, and Simian Spirit Guide.
static GUIDE: CardDef = creature("Later Guide", &[mana_ability(EXILE_THIS, add(Mana::G), "Exile this card from your hand: Add {G}.").from(ZoneKind::Hand)]);
static COSTLY_GUIDE: CardDef = CardDef { name: "Later Costly Guide", cost: mana("{G}"), ..GUIDE };
static SIMIAN: CardDef = creature("Later Simian", &[mana_ability(EXILE_THIS, add(Mana::R), "Exile this card from your hand: Add {R}.").from(ZoneKind::Hand)]);
/// Under which what enters the battlefield does so tapped; Rest in Peace's second ability; and Containment Priest.
fn enters(_: &dyn Query, _: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield))
}
static ENTERING_TAPPED: CardDef = CardDef {
    replacements: &[replacement(ReplacementKind::ZoneChange, enters, |_, _, p| if let Proposal::ZoneChange(z) = p { z.tapped = true }, "Permanents enter tapped.")],
    ..card("Later Entering Tapped", LAND, &[])
};
static RESTING: CardDef = CardDef {
    replacements: &[replacement(
        ReplacementKind::ZoneChange,
        |_, _, p| matches!(p, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Graveyard)),
        |q, _, p| if let Proposal::ZoneChange(z) = p { z.to = Zone::exile(q.obj(z.object).owner) },
        "If a card or token would be put into a graveyard from anywhere, exile it instead.",
    )],
    ..card("Later Resting", LAND, &[])
};
static PRIEST: CardDef = CardDef {
    replacements: &[replacement(
        ReplacementKind::ZoneChange,
        |q, asker, p| enters(q, asker, p) && matches!(p, Proposal::ZoneChange(z) if z.reason != ZoneReason::Resolve && q.chars(z.object).is(CardType::Creature)),
        |q, _, p| if let Proposal::ZoneChange(z) = p { z.to = Zone::exile(q.obj(z.object).owner) },
        "If a nontoken creature would enter and it wasn't cast, exile it instead.",
    )],
    ..creature("Later Priest", &[])
};
/// The Great Henge, of one {G}, and Mana Confluence of {B} and 2 life.
static HENGE: CardDef = card(
    "Later Henge",
    ARTIFACT,
    &[mana_ability(
        TAP,
        add(Mana::G).by(|g, asker, _| {
            g.add_mana(asker.controller, Mana::G, 1);
            g.gain_life(asker.controller, 2);
            Ok(())
        }),
        "{T}: Add {G}. You gain 2 life.",
    )],
);
static CONFLUENCE: CardDef = card("Later Confluence", LAND, &[mana_ability(TAP.and(life(2)), add(Mana::B), "{T}, Pay 2 life: Add {B}.")]);
/// "{1}, Sacrifice a creature: ...", and "{4}, {T}: ..." of a permanent that could be tapped for mana.
static EATING: CardDef = card("Later Eating", ENCHANTMENT, &[ability(cost("{1}").and(Cost::sacrifice(1, is_creature)), nothing, "{1}, Sacrifice a creature: Do nothing.")]);
static WORKING: CardDef = card("Later Working", ENCHANTMENT, &[mana_ability(TAP, add_n(Mana::C, 2), "{T}: Add {C}{C}."), ability(cost("{4}, {T}"), nothing, "{4}, {T}: Do nothing.")]);
/// "{2}, Tap an untapped creature you control: ...", and "{2}, Exile two cards from your graveyard: ...".
static JOINING: CardDef = card("Later Joining", ENCHANTMENT, &[ability(cost("{2}").and(Cost::tap_untapped(1, is_creature)), nothing, "{2}, Tap an untapped creature you control: Do nothing.")]);
static DIGGING: CardDef = card("Later Digging", ENCHANTMENT, &[ability(Cost { exile_from_graveyard: 2, ..cost("{2}") }, nothing, "{2}, Exile two cards from your graveyard: Do nothing.")]);
/// A spell of {2}{W} with convoke, one of {3} with assist, and a white creature.
/// An Aura that gives the creature it enchants "{T}: Add {W}"; Anger's kind, wherever its Mountain; a creature that gives the others
/// -1/-1, and one that taps for {G}{G} with power 2 or greater; and Molt Tender's second ability, of {G}.
static ENCHANTING: CardDef = CardDef {
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(target(|q, _, t| matches!(t, Target::Object(id) if q.state().obj(id).zone.is(ZoneKind::Battlefield) && q.chars(id).is(CardType::Creature)))),
    statics: &[static_ability(Layer::Ability, |q, source, id, _| q.state().obj(source).attached_to == Some(id), give_white, "Enchanted creature has \"{T}: Add {W}.\"")],
    delayed: &[mana_ability(TAP, add(Mana::W), "{T}: Add {W}.")],
    ..card("Later Enchanting", ENCHANTMENT, &[])
};
static HASTENING: CardDef = CardDef {
    statics: &[static_ability(
        Layer::Ability,
        |q, source, id, _| q.state().obj(id).controller == q.state().obj(source).owner && q.chars(id).is(CardType::Creature),
        |_, _, chars| chars.keywords = chars.keywords.with(Keyword::Haste),
        "As long as this card is in your graveyard, creatures you control have haste.",
    )
    .from(ZoneKind::Graveyard)],
    ..creature("Later Hastening", &[])
};
static WEAKENING: CardDef = CardDef {
    statics: &[static_ability(Layer::PtModify, |q, source, id, _| source != id && q.chars(id).is(CardType::Creature), |_, _, chars| chars.power = chars.power.map(|p| p - 1), "Other creatures get -1/-0.")],
    ..creature("Later Weakening", &[])
};
static MIGHTY: CardDef = CardDef {
    power: Some(2),
    ..creature(
        "Later Mighty",
        &[mana_ability(TAP, add_n(Mana::G, 2), "{T}: Add {G}{G}. Activate only if this creature's power is 2 or greater.").condition(|q, asker| q.chars(asker.source).power >= Some(2))],
    )
};
static TENDER: CardDef = card("Later Tender", ENCHANTMENT, &[mana_ability(Cost { exile_from_graveyard: 1, ..TAP }, add(Mana::G), "{T}, Exile a card from your graveyard: Add {G}.")]);
/// Woodland Weavemaster, of power 2; Avatar Destiny's first effect, for every creature; Cryptex; and Thornvault
/// Forager's second ability, of {W}{W}.
static WEAVING: CardDef = CardDef {
    power: Some(2),
    ..creature(
        "Later Weaving",
        &[mana_ability(
            TAP,
            Adds {
                capability: Some(ManaCapability::CurrentPowerOneColor),
                ..add_by(|g, asker, color| {
                    let n = g.chars(asker.source).power.unwrap_or(0).max(0) as u32;
                    g.add_mana(asker.controller, color.unwrap_or(Color::White).mana(), n);
                    Ok(())
                })
                .choose_color()
            },
            "{T}: Add X mana of any one color, where X is this creature's power.",
        )],
    )
};
static GROWING: CardDef = CardDef {
    statics: &[static_ability(
        Layer::PtModify,
        |q, _, id, _| q.chars(id).is(CardType::Creature),
        |view, source, chars| {
            let cards = view.state().zone(Zone::graveyard(view.state().obj(source).controller)).len() as i32;
            chars.power = chars.power.map(|p| p + cards);
        },
        "Creatures get +1/+0 for each card in your graveyard.",
    )],
    ..card("Later Growing", ENCHANTMENT, &[])
};
static COLLECTING: CardDef = card(
    "Later Collecting",
    ENCHANTMENT,
    &[mana_ability(Cost { collect_evidence: 1, ..TAP }, add(Mana::U), "{T}, Collect evidence 1: Add {U}. (Exile cards with total mana value 1 or greater from your graveyard.)")],
);
static FORAGING: CardDef = card(
    "Later Foraging",
    ENCHANTMENT,
    &[mana_ability(TAP, add_n(Mana::W, 2), "{T}, Exile two cards from your graveyard or sacrifice an artifact: Add {W}{W}.").pay_one_of(&[EXILE_TWO, EAT])],
);
const EXILE_TWO: ExtraCost = ExtraCost { text: "Exile two cards from your graveyard", cost: exile_from_graveyard(2) };
const EAT: ExtraCost = ExtraCost { text: "Sacrifice an artifact", cost: Cost::sacrifice(1, is_artifact) };
const SORCERY: TypeSet = TypeSet::of(&[CardType::Sorcery]);
static CONVOKING: CardDef = CardDef { cost: mana("{2}{W}"), pay_with: PayWith { convoke: true, ..PayWith::NONE }, ..card("Later Convoking", SORCERY, &[]) };
static ASSISTED: CardDef = CardDef { cost: mana("{3}"), pay_with: PayWith { assist: true, ..PayWith::NONE }, ..card("Later Assisted", SORCERY, &[]) };
static WHITE_OUPHE: CardDef = CardDef { name: "Later White Ouphe", cost: mana("{W}"), ..OUPHE };
static STUDYING: CardDef = creature("Later Studying", &[ability(cost("{3}, {T}"), nothing, "{3}, {T}: Do nothing.")]);
static KNIGHT: CardDef = CardDef { cost: mana("{W}"), ..creature("Later Knight", &[]) };

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &FILLER, &FOREST, &RING, &PETAL, &ELVES, &BEAR, &ALTAR, &IRONWORKS, &TOWER, &EXILING, &TAKING, &RETURNING, &PAIR, &DRUM, &OUPHE, &TAXING, &CHEAPER, &SILENCING, &GIVING,
        &DIGNITARY, &OOZE, &CAGE, &GUIDE, &COSTLY_GUIDE, &SIMIAN, &ENTERING_TAPPED, &RESTING, &PRIEST, &HENGE, &CONFLUENCE, &EATING, &WORKING,
        &JOINING, &DIGGING, &CONVOKING, &ASSISTED, &KNIGHT, &WHITE_OUPHE, &STUDYING, &ENCHANTING, &HASTENING, &WEAKENING, &MIGHTY, &TENDER,
        &WEAVING, &GROWING, &COLLECTING, &FORAGING,
    ])));
    let deck = || vec![table.id_of(&FILLER); 10];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    // Their hands are what a test puts there.
    for hand in [Zone::hand(YOU), Zone::hand(THEM)] {
        for id in g.state.zone(hand).to_vec() {
            g.state.zone_remove(hand, id);
        }
    }
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.number = 1;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

fn put_in(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), zone.player, zone));
    g.state.zone_push(zone, id);
    id
}

fn put(g: &mut Game, def: &'static CardDef) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, Zone::BATTLEFIELD));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    g.state.see_statics();
    id
}

/// `def` of `owner`'s, exiled until `by` leaves the battlefield (CR 610.3).
fn hold(g: &mut Game, by: ObjectId, def: &'static CardDef, owner: PlayerId) -> ObjectId {
    let id = put_in(g, def, Zone::exile(owner));
    let linked = Linked { object: by, text: g.state.obj(by).card, acquired: Default::default() };
    g.state.update_obj(id, |o| o.exiled = Some(ExileLink::new(linked, Zone::BATTLEFIELD, true)));
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// A board of `defs`, each `(holder, held)` pair a Cage with a card of yours in exile under it, and something to pay for.
fn board(defs: &[&'static CardDef], held: &[&'static CardDef]) -> (Game, ObjectId) {
    let mut g = game();
    let source = put(&mut g, &FILLER);
    for &def in defs {
        put(&mut g, def);
    }
    for &def in held {
        let cage = put(&mut g, &CAGE);
        hold(&mut g, cage, def, YOU);
    }
    (g, source)
}

/// Whether `yes` can each be paid on the board and `no` can't: none of them a guess.
#[track_caller]
fn judge(g: &mut Game, source: ObjectId, yes: &[&str], no: &[&str]) {
    for (costs, payable) in [(yes, true), (no, false)] {
        for cost in costs {
            assert_eq!(can_afford(&cx(g), YOU, source, &mana(cost)), payable, "{cost}");
            let a = available(&cx(g), YOU);
            assert_eq!(attack_total_payable(&cx(g), &a, YOU, &mana(cost), false), Some(payable), "{cost}: judged");
        }
    }
}

#[track_caller]
fn judged(defs: &[&'static CardDef], held: &[&'static CardDef], yes: &[&str], no: &[&str]) {
    let (mut g, source) = board(defs, held);
    judge(&mut g, source, yes, no);
}

/// CR 602.5, 611.3a: a ban ends as the permanent that imposes it is sacrificed for mana, and the mana of what it forbade pays
/// beside the sacrifice's - Phyrexian Tower's {T} spent on it, Ashnod's Altar's not.
#[test]
fn a_ban_ends_as_its_permanent_is_sacrificed_for_mana() {
    judged(&[&OUPHE, &RING, &TOWER], &[], &["{2}{B}{B}", "{C}{C}", "{B}{B}"], &["{5}", "{3}{B}{B}", "{B}{B}{B}"]);
    judged(&[&OUPHE, &RING, &ALTAR], &[], &["{4}"], &["{5}"]);
    judged(&[&OUPHE, &RING, &EXILING], &[], &["{U}{2}"], &["{U}{3}", "{U}{U}"]);
    judged(&[&OUPHE, &RING, &RETURNING], &[], &["{U}{2}"], &["{U}{3}", "{U}{U}"]);
    // With nothing that could take it, or nothing it forbids, as before.
    judged(&[&OUPHE, &RING], &[], &[], &["{1}"]);
    judged(&[&OUPHE, &FOREST, &TOWER], &[], &["{G}{B}{B}"], &["{G}{B}{B}{1}"]);
    // Two bans: both must go, the Tower taking one only and the Altar either.
    judged(&[&OUPHE, &OUPHE, &RING, &TOWER], &[], &["{B}{B}"], &["{B}{B}{1}"]);
    judged(&[&OUPHE, &OUPHE, &RING, &ALTAR], &[], &["{6}"], &["{7}"]);
    judged(&[&OUPHE, &OUPHE, &RING, &ALTAR, &TOWER], &[], &["{4}{B}{B}", "{7}"], &["{5}{B}{B}", "{8}"]);
}

/// CR 601.2f, 613.1f: so does a tax on mana abilities, and the loss of abilities; a cheaper spell holds nothing back.
#[test]
fn a_cost_increase_and_a_loss_of_abilities_end_with_their_permanent() {
    judged(&[&TAXING, &RING, &ALTAR], &[], &["{4}"], &["{5}"]);
    judged(&[&TAXING, &RING, &FOREST], &[], &["{2}"], &["{3}"]);
    judged(&[&SILENCING, &RING, &ALTAR], &[], &["{4}"], &["{5}"]);
    judged(&[&CHEAPER, &RING, &IRONWORKS], &[], &["{6}"], &["{7}"]);
    // A power that a condition asks for.
    judged(&[&WEAKENING, &MIGHTY, &TOWER], &[], &["{G}{G}{B}{B}"], &["{G}{G}{B}{B}{1}"]);
    judged(&[&WEAKENING, &MIGHTY, &FOREST], &[], &["{G}"], &["{G}{G}"]);
}

/// What the permanent gave is there before it leaves, and not after: "{T}: Add {W}" of the other creatures, its own {T}.
#[test]
fn what_could_be_done_before_it_leaves_still_is() {
    judged(&[&GIVING, &BEAR, &ALTAR], &[], &["{W}{4}"], &["{W}{W}", "{5}{W}"]);
    judged(&[&GIVING, &OUPHE, &RING, &ALTAR], &[], &["{W}{6}"], &["{W}{7}"]);
    // An untapped creature is tapped for Springleaf Drum, and then sacrificed.
    judged(&[&OUPHE, &RING, &DRUM, &ALTAR], &[], &["{W}{4}"], &["{W}{5}"]);
    // Phyrexian Tower taps for one of its abilities only, whichever board it is used on.
    judged(&[&OUPHE, &RING, &TOWER, &ALTAR], &[], &["{5}", "{2}{B}{B}"], &["{6}", "{3}{B}{B}"]);
}

/// CR 610.3, 610.3c: what it had exiled returns at once, a new object under its owner's control: untapped, and a creature summoning
/// sick, which {T} asks about and a sacrifice doesn't (CR 302.6).
#[test]
fn what_it_had_exiled_is_back_to_make_mana() {
    judged(&[&ALTAR], &[&RING], &["{4}"], &["{5}"]);
    judged(&[&IRONWORKS], &[&RING], &["{6}"], &["{7}"]);
    judged(&[&IRONWORKS], &[&PETAL], &["{R}{2}", "{4}"], &["{R}{3}", "{5}"]);
    judged(&[&ALTAR], &[&ELVES], &["{4}"], &["{G}", "{5}"]);
    judged(&[&ALTAR], &[&IRONWORKS], &["{2}"], &["{3}"]);
    judged(&[&ALTAR, &RING], &[&IRONWORKS], &["{6}"], &["{7}"]);
    // Held by one that is itself held back: each is taken in turn.
    judged(&[&ALTAR], &[&RING, &RING], &["{8}"], &["{9}"]);
    let (mut g, source) = board(&[&ALTAR], &[]);
    let cage = put(&mut g, &CAGE);
    hold(&mut g, cage, &RING, THEM);
    judge(&mut g, source, &["{2}"], &["{3}"]);
}

/// CR 303.4f: an Aura returns attached to the creature its controller chooses: each way is judged, the summoning sick one's too.
#[test]
fn a_choice_made_as_it_returns_is_judged_each_way() {
    for which in [1, 2] {
        // Whichever of the two Bears is the sick one.
        let (mut g, source) = board(&[&ALTAR], &[&ENCHANTING]);
        let bears = [put(&mut g, &BEAR), put(&mut g, &BEAR)];
        g.state.update_obj(bears[which - 1], |o| o.controlled_since = 1);
        judge(&mut g, source, &["{W}{6}"], &["{W}{7}", "{W}{W}"]);
    }
    let (mut g, source) = board(&[&ALTAR], &[&ENCHANTING]);
    let sick = put(&mut g, &BEAR);
    g.state.update_obj(sick, |o| o.controlled_since = 1);
    judge(&mut g, source, &["{4}"], &["{W}", "{5}"]);
}

/// CR 611.2b, 610.4: an effect that lasts while its source is on the battlefield ends with it, and what phased out until it leaves
/// phases in.
#[test]
fn what_lasts_until_it_leaves_ends() {
    let (mut g, source) = board(&[&ALTAR], &[]);
    let (bear, ring) = (put(&mut g, &BEAR), put(&mut g, &RING));
    let timestamp = g.state.timestamp();
    let kind = EffectKind::CantActivateAbilities;
    g.state.effect_push(ContinuousEffect { source: bear, controller: THEM, timestamp, affected: ring, kind, duration: Duration::WhileSourceOnBattlefield, words: Words::NONE });
    judge(&mut g, source, &["{4}"], &["{5}"]);
    let (mut g, source) = board(&[&ALTAR], &[]);
    let (bear, ring) = (put(&mut g, &BEAR), put(&mut g, &RING));
    crate::phasing::phase_out(&mut cx(&mut g), &[ring], Some(bear), false);
    judge(&mut g, source, &["{4}"], &["{5}"]);
}

/// CR 614.1c, 614.12: it enters as anything does: tapped, where something says so.
#[test]
fn what_returns_enters_as_the_rules_on_the_battlefield_say() {
    judged(&[&ALTAR, &ENTERING_TAPPED], &[&RING], &["{2}"], &["{3}"]);
    judged(&[&IRONWORKS, &ENTERING_TAPPED], &[&RING], &["{4}"], &["{5}"]);
    // A creature that wasn't cast doesn't enter while the Priest is there: sacrificed before the Cage, it is there no more.
    judged(&[&IRONWORKS, &ALTAR, &PRIEST], &[&BEAR], &["{6}"], &["{7}"]);
    judged(&[&IRONWORKS, &PRIEST], &[&BEAR], &["{2}"], &["{3}"]);
}

/// CR 119.4, 605.3b: the life a permanent that returns gains pays for what costs life (The Great Henge under a Hostage Taker).
#[test]
fn life_gained_by_what_returns_pays_for_mana() {
    for (held, payable) in [(&HENGE, true), (&RING, false)] {
        let (mut g, source) = board(&[&ALTAR, &CONFLUENCE], &[held]);
        g.state.update_player(YOU, |p| p.life = 1);
        assert_eq!(can_afford(&cx(&mut g), YOU, source, &mana("{B}{1}")), payable, "{}", held.name);
    }
}

/// CR 602.5b, 611.3a: its card in the graveyard meets a condition, or lends its ability - a token's, which is no card, doesn't -
/// while it makes the mana it was sacrificed for.
#[test]
fn its_card_in_the_graveyard_lets_more_mana_be_made() {
    judged(&[&DIGNITARY, &BEAR, &ALTAR], &[], &["{G}{G}{2}"], &["{G}{G}{3}"]);
    judged(&[&DIGNITARY, &RING, &IRONWORKS], &[], &["{4}"], &["{G}", "{5}"]);
    judged(&[&OOZE, &ELVES, &ALTAR], &[], &["{W}{G}{4}"], &["{W}{W}", "{W}{G}{5}"]);
    judged(&[&OOZE, &ELVES, &TOWER], &[], &["{W}{G}{B}{B}"], &["{W}{G}{B}{B}{1}"]);
    judged(&[&OOZE, &BEAR, &ALTAR], &[], &["{4}"], &["{W}", "{5}"]);
    let (mut g, source) = board(&[&DIGNITARY, &ALTAR], &[]);
    let token = put(&mut g, &BEAR);
    g.state.update_obj(token, |o| o.token = true);
    judge(&mut g, source, &["{2}"], &["{G}", "{3}"]);
    // A card exiled from the graveyard for mana is the one just sacrificed; and the static ability of one functions there.
    judged(&[&TENDER, &BEAR, &ALTAR], &[], &["{G}{2}"], &["{G}{3}"]);
    for (def, payable) in [(&HASTENING, true), (&BEAR, false)] {
        let (mut g, source) = board(&[&ALTAR, def], &[]);
        let sick = put(&mut g, &ELVES);
        g.state.update_obj(sick, |o| o.controlled_since = 1);
        judge(&mut g, source, if payable { &["{G}{4}"] } else { &["{4}"] }, if payable { &["{G}{5}"] } else { &["{G}", "{5}"] });
    }
    // Two creatures alike face down are two cards there.
    let (mut g, source) = board(&[&DIGNITARY, &TOWER], &[]);
    let as_card = g.cards.face_down;
    for def in [&RING, &BEAR] {
        let id = put(&mut g, def);
        g.state.update_obj(id, |o| {
            o.face_down = true;
            o.marks.face_down_as = Some(as_card);
        });
    }
    judge(&mut g, source, &["{G}{G}{B}{B}"], &["{G}{G}{B}{B}{1}"]);
    // Exiled for it, it is in no graveyard, however many there are to exile; nor where what is sacrificed is exiled instead.
    judged(&[&DIGNITARY, &BEAR, &EXILING], &[], &["{U}"], &["{G}"]);
    judged(&[&DIGNITARY, &BEAR, &ELVES, &EXILING], &[], &["{U}{G}"], &["{G}{G}"]);
    judged(&[&DIGNITARY, &BEAR, &ALTAR, &RESTING], &[], &["{2}"], &["{G}", "{3}"]);
}

/// CR 208.2, 613.4c, 605.3b: mana equal to a power is more where what lowered the power has left, or where the card in the graveyard
/// raises it.
#[test]
fn mana_equal_to_a_power_is_more_as_the_power_is() {
    // The Weaving itself is sacrificed too, its mana made.
    judged(&[&WEAVING, &WEAKENING, &ALTAR], &[], &["{W}{W}{4}"], &["{W}{W}{W}", "{W}{W}{5}"]);
    judged(&[&WEAVING, &WEAKENING, &TOWER], &[], &["{W}{W}{B}{B}"], &["{W}{W}{B}{B}{1}"]);
    judged(&[&WEAVING, &GROWING, &BEAR, &ALTAR], &[], &["{W}{W}{W}{4}"], &["{W}{W}{W}{W}", "{W}{W}{W}{5}"]);
    judged(&[&WEAVING, &BEAR, &ALTAR], &[], &["{W}{W}{4}"], &["{W}{W}{W}", "{W}{W}{5}"]);
}

/// CR 118.3, 605.3a: a mana ability paid for with cards of the graveyard is paid with the one just sacrificed, whatever words the cost
/// has (CR 701.59a, 701.61a).
#[test]
fn a_card_sacrificed_pays_for_a_mana_ability_from_the_graveyard() {
    judged(&[&COLLECTING, &KNIGHT, &ALTAR], &[], &["{U}{2}"], &["{U}{3}"]);
    judged(&[&COLLECTING, &BEAR, &ALTAR], &[], &["{2}"], &["{U}", "{3}"]);
    for (in_graveyard, yes, no) in [(0, "{2}", "{W}"), (1, "{W}{W}{2}", "{W}{W}{3}")] {
        let (mut g, source) = board(&[&FORAGING, &BEAR, &ALTAR], &[]);
        for _ in 0..in_graveyard {
            put_in(&mut g, &FILLER, Zone::graveyard(YOU));
        }
        judge(&mut g, source, &[yes], &[no]);
    }
}

/// More boards than are worth making, a cost that takes several at once, and a card its controller can't see (CR 400.2) leave it
/// open: anything may be payable, whatever the card is.
#[test]
fn what_is_not_worked_out_is_offered_and_tells_nothing() {
    judged(&[&ALTAR], &[&RING, &RING, &RING], &["{12}"], &["{13}"]);
    let unknown = |g: &mut Game| {
        let a = available(&cx(g), YOU);
        attack_total_payable(&cx(g), &a, YOU, &mana("{20}"), false).is_none() && a.covers(&mana("{20}"))
    };
    assert!(unknown(&mut board(&[&ALTAR], &[&RING, &ELVES, &PETAL, &HENGE, &BEAR]).0));
    assert!(unknown(&mut board(&[&PAIR, &BEAR], &[&RING]).0));
    for held in [&RING, &BEAR] {
        let (mut g, _) = board(&[&ALTAR], &[]);
        let cage = put(&mut g, &CAGE);
        let id = hold(&mut g, cage, held, YOU);
        g.state.update_obj(id, |o| o.face_down = true);
        assert!(unknown(&mut g), "{}", held.name);
    }
}

/// CR 605.1a, 113.6: the mana abilities of cards in the hand pay for anything but the card itself, each once.
#[test]
fn a_mana_ability_of_a_card_in_the_hand_pays() {
    let (mut g, source) = board(&[&FOREST], &[]);
    put_in(&mut g, &GUIDE, Zone::hand(YOU));
    put_in(&mut g, &SIMIAN, Zone::hand(YOU));
    put_in(&mut g, &GUIDE, Zone::hand(THEM));
    judge(&mut g, source, &["{G}{G}{R}", "{3}"], &["{G}{G}{G}", "{4}", "{R}{R}"]);
    // Being cast, it has left the hand (CR 601.2a): the other Guide's mana pays for it, its own doesn't.
    for (guides, payable) in [(1, false), (2, true)] {
        let (mut g, _) = board(&[], &[]);
        let cast = put_in(&mut g, &COSTLY_GUIDE, Zone::hand(YOU));
        for _ in 1..guides {
            put_in(&mut g, &GUIDE, Zone::hand(YOU));
        }
        let offered = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(cast) && o.kind == ActionKind::CastSpell);
        assert_eq!(offered, payable, "{guides} Guides");
    }
    // Beside a board reached by taking a permanent.
    let (mut g, source) = board(&[&OUPHE, &RING, &ALTAR], &[]);
    put_in(&mut g, &GUIDE, Zone::hand(YOU));
    judge(&mut g, source, &["{G}{4}"], &["{G}{5}"]);
}

/// The other parts of an activated ability's cost are chosen once its mana is paid (CR 601.2g-h by way of 602.2b): the creature
/// that came back is sacrificed for it. A permanent whose own {T} the cost has makes none of its mana, on any board.
#[test]
fn the_rest_of_an_activation_cost_is_paid_with_what_came_back() {
    let offered = |defs: &[&'static CardDef], held: &[&'static CardDef], index: u8, of: &'static CardDef| {
        let (mut g, _) = board(defs, held);
        let id = put(&mut g, of);
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.index == index)
    };
    assert!(offered(&[&FOREST, &ALTAR], &[&BEAR], 0, &EATING));
    assert!(!offered(&[&FOREST, &IRONWORKS], &[], 0, &EATING));
    for (held, payable) in [(&BEAR, true), (&RING, false)] {
        let (mut g, _) = board(&[&IRONWORKS], &[]);
        let cage = put(&mut g, &CAGE);
        let eating = put(&mut g, &EATING);
        // The Cage no creature: only what returns is one.
        let id = g.state.push_obj(Obj::new(g.cards.id_of(&RING), YOU, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, id);
        g.state.zone_remove(Zone::BATTLEFIELD, cage);
        hold(&mut g, id, held, YOU);
        let found = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(eating));
        assert_eq!(found, payable, "{}", held.name);
    }
    assert!(offered(&[&OUPHE, &ALTAR, &RING], &[], 1, &WORKING));
    assert!(!offered(&[&OUPHE, &ALTAR], &[], 1, &WORKING));
    // Nor mana it could make only there, by the {T} the Aura that returns gives it.
    assert!(!offered(&[&IRONWORKS], &[&ENCHANTING], 0, &STUDYING));
    assert!(offered(&[&IRONWORKS, &FOREST], &[&ENCHANTING], 0, &STUDYING));
}

/// CR 601.2h, 602.2b: what came back is tapped for the cost, or sacrificed for mana into the graveyard the cost exiles from.
#[test]
fn what_came_back_pays_the_other_parts_of_a_cost() {
    let offered = |outlet: &'static CardDef, held: &'static CardDef, of: &'static CardDef| {
        let (mut g, _) = board(&[outlet], &[held]);
        let id = put(&mut g, of);
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.kind == ActionKind::ActivateAbility)
    };
    // The Cage is sacrificed for the {2}: only what it held is left to tap.
    assert!(offered(&ALTAR, &BEAR, &JOINING));
    assert!(!offered(&ALTAR, &FOREST, &JOINING));
    assert!(offered(&TOWER, &BEAR, &JOINING));
    // The Cage and the Petal are the two cards.
    assert!(offered(&IRONWORKS, &PETAL, &DIGGING));
    assert!(!offered(&IRONWORKS, &BEAR, &DIGGING));
}

/// CR 702.51a: a creature that came back is tapped to convoke, summoning sick or not.
#[test]
fn what_came_back_convokes() {
    let offered = |defs: &[&'static CardDef], held: &[&'static CardDef]| {
        let (mut g, _) = board(defs, held);
        let spell = put_in(&mut g, &CONVOKING, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell)
    };
    for outlet in [&ALTAR, &TOWER] {
        assert!(offered(&[outlet], &[&KNIGHT]), "{}", outlet.name);
        assert!(!offered(&[outlet], &[&BEAR]), "{}", outlet.name);
    }
    // One sacrificed to free the Ring is not there to be tapped: the same beside a white creature that stays.
    assert!(!offered(&[&WHITE_OUPHE, &RING, &ALTAR], &[]));
    assert!(offered(&[&WHITE_OUPHE, &RING, &ALTAR, &KNIGHT], &[]));
}

/// CR 702.132a, 400.2: another player may pay with a card of their hand, which the caster doesn't see: what is offered is the
/// same whatever their cards are, by how many there are.
#[test]
fn what_another_player_could_assist_with_tells_nothing_of_their_hand() {
    for (cards, payable) in [(2, true), (1, false)] {
        for def in [&GUIDE, &FILLER] {
            let (mut g, _) = board(&[&FOREST], &[]);
            let spell = put_in(&mut g, &ASSISTED, Zone::hand(YOU));
            for _ in 0..cards {
                put_in(&mut g, def, Zone::hand(THEM));
            }
            let offered = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell);
            assert_eq!(offered, payable, "{cards} of {}", def.name);
        }
    }
}

/// Every small board held to the game itself: every order of every mana ability offered, each permanent it could take, played
/// out on copies of the game, and what each leaves in the pool.
mod played {
    use super::*;

    /// What tells one position of the search from another: the pool, and each object in the zones that matter.
    fn key(g: &Game) -> (ManaPool, Vec<(u32, bool, u8)>) {
        let s = &g.state;
        let mut objects: Vec<(u32, bool, u8)> = s.battlefield().iter().map(|&id| (s.obj(id).card.0.into(), s.obj(id).tapped, u8::from(s.obj(id).controlled_since > 0))).collect();
        for (n, zone) in [Zone::graveyard(YOU), Zone::exile(YOU), Zone::hand(YOU)].into_iter().enumerate() {
            objects.extend(s.zone(zone).iter().map(|&id| (s.obj(id).card.0.into(), false, 2 + n as u8)));
        }
        objects.sort_unstable();
        (s.player(YOU).pool, objects)
    }

    /// Every answer a question asked while a mana ability is activated may be given, its nested activations apart: those are made
    /// before it.
    pub fn answers(r: &Request) -> Vec<Answer> {
        match &r.kind {
            RequestKind::Priority { options } => options
                .iter()
                .filter(|o| o.kind == ActionKind::ActivateAbility)
                .flat_map(|o| {
                    let targets: Vec<Vec<Target>> =
                        if o.target_candidates.is_empty() { vec![Vec::new()] } else { o.target_candidates.iter().map(|&t| vec![t]).collect() };
                    targets.into_iter().map(|targets| Answer::Act(Action { targets, ..Action::of(o) }))
                })
                .collect(),
            RequestKind::PayCosts { options, .. } => {
                let confirm: Vec<Answer> = options.iter().filter(|o| o.kind == ActionKind::ConfirmCasting).map(|o| Answer::Act(Action::of(o))).collect();
                if !confirm.is_empty() {
                    return confirm;
                }
                options.iter().filter(|o| o.kind == ActionKind::AssignMana).map(|o| Answer::Act(Action::of(o))).collect()
            }
            RequestKind::ChooseCards { cards, .. } => cards.iter().map(|&id| Answer::Cards(vec![id])).collect(),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// Every pool the player could have, by any mana abilities in any order.
    pub fn pools(g: Game) -> BTreeSet<[u32; 6]> {
        let (mut seen, mut found, mut waiting) = (HashSet::new(), BTreeSet::new(), vec![g]);
        while let Some(mut g) = waiting.pop() {
            g.run();
            let r = g.pending().cloned().expect("a question");
            if matches!(r.kind, RequestKind::Priority { .. }) {
                if !seen.insert(key(&g)) {
                    continue;
                }
                found.insert(g.state.player(YOU).pool.0);
            }
            for answer in answers(&r) {
                let mut next = g.clone();
                if next.answer(r.id, r.player, answer).is_ok() {
                    waiting.push(next);
                }
            }
        }
        found
    }

    pub fn pays(pool: &[u32; 6], cost: &ManaCost) -> bool {
        (0..6).all(|m| pool[m] >= cost.symbols[m]) && pool.iter().sum::<u32>() >= cost.mana_value()
    }
}

/// Each board of two or three of these with something that takes permanents, with nothing held or one of two cards: what is judged
/// payable is what some order of the activations pays, no less anywhere and, but for what KI-108 tells, no more.
#[test]
fn every_small_board_is_judged_as_it_plays() {
    let outlets: [&'static CardDef; 5] = [&ALTAR, &IRONWORKS, &TOWER, &TAKING, &RETURNING];
    let others: [&'static CardDef; 13] = [&RING, &PETAL, &ELVES, &BEAR, &DRUM, &OUPHE, &TAXING, &SILENCING, &GIVING, &DIGNITARY, &OOZE, &TOWER, &ALTAR];
    let costs: Vec<ManaCost> = {
        let mut costs = Vec::new();
        for colored in ["", "{W}", "{U}", "{B}", "{R}", "{G}", "{W}{W}", "{B}{B}", "{G}{G}", "{G}{W}", "{W}{B}{B}", "{G}{G}{W}", "{U}{G}", "{C}{C}"] {
            for generic in 0..=9 {
                let text = if generic == 0 { colored.to_string() } else { format!("{colored}{{{generic}}}") };
                if !text.is_empty() {
                    costs.push(mana(&text));
                }
            }
        }
        costs
    };
    let held: [&[&'static CardDef]; 4] = [&[], &[&RING], &[&ELVES], &[&OUPHE]];
    let (mut payable_costs, mut boards, mut over) = (0, 0, Vec::new());
    for (o, &outlet) in outlets.iter().enumerate() {
        for i in 0..others.len() {
            for j in i..others.len() {
                for (h, held) in held.iter().enumerate() {
                    // A third of the boards with each of the cards held.
                    let defs = [outlet, others[i], others[j]];
                    if h > 0 && (i + j + o) % 3 != h - 1 {
                        continue;
                    }
                    // What KI-108 says of a board as it is: a permanent two abilities could take is told apart only where taking it is
                    // all either costs, and one tapped for a cost's mana and then sacrificed may pay that cost with the sacrifice's.
                    let are = |of: &[&CardDef]| defs.iter().filter(|d| of.iter().any(|o| o.name == d.name)).count();
                    let shared = are(&[&TOWER, &TAKING, &RETURNING]) > 0 && are(&[&ALTAR, &IRONWORKS, &TOWER, &TAKING, &RETURNING]) > 1
                        || are(&[&TAXING]) > 0 && are(&[&IRONWORKS]) > 0;
                    let (mut g, source) = board(&defs, held);
                    let pools = played::pools(g.clone());
                    boards += 1;
                    for cost in &costs {
                        let pays = pools.iter().any(|pool| played::pays(pool, cost));
                        let judged = can_afford(&cx(&mut g), YOU, source, cost);
                        let names: Vec<&str> = defs.iter().chain(held.iter()).map(|d| d.name).collect();
                        assert!(judged || !pays, "{names:?}: {cost:?} can be paid, and is refused");
                        payable_costs += usize::from(pays);
                        if judged && !pays && !shared {
                            over.push(format!("{names:?}: {:?} and {}", cost.symbols, cost.generic));
                        }
                    }
                }
            }
        }
    }
    assert!(over.is_empty(), "{} offered that can't be paid, the first {:#?}", over.len(), &over[..over.len().min(40)]);
    assert!(boards > 500 && payable_costs > 10_000, "{boards} boards, {payable_costs} payable");
}
