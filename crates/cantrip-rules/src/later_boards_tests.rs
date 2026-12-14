//! What a player has to pay with (`available`, advice for CR 601.2g-h) where a mana ability takes a permanent off the battlefield
//! and its leaving lets more mana be made (`actions::later`): a ban ends, a permanent it had exiled is back (CR 610.3), its card in
//! the graveyard lends something; and the mana of a card in the hand. Over test cards, each case by name and then every small
//! board of them held to the game itself: every order of every activation, played.

use crate::actions::{attack_total_payable, available, can_afford, priority_options, x_bound};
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
static ARTIFACT_ALTAR: CardDef = CardDef { name: "Later Artifact Altar", types: ARTIFACT, ..ALTAR };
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
/// The same of an enchantment.
static STILL_OOZE: CardDef = CardDef { name: "Later Still Ooze", types: ENCHANTMENT, power: None, toughness: None, ..OOZE };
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
/// Gemstone Mine, on the battlefield with its last mining counter (`put`); Crime Novelist's second ability, for a land; and an
/// ability that sacrifices a Bear of its controller's as it resolves, as none printed does.
static MINE: CardDef = card(
    "Later Mine",
    LAND,
    &[mana_ability(
        TAP.and(remove_counters(CounterKind::Mining, 1)),
        add_any_color(1).by(|g, asker, color| {
            g.add_mana(asker.controller, color.unwrap_or(Color::White).mana(), 1);
            if g.obj(asker.source).counters(CounterKind::Mining) == 0 {
                g.sacrifice(asker.controller, &[asker.source]);
            }
            Ok(())
        }),
        "{T}, Remove a mining counter from this land: Add one mana of any color. If there are no mining counters on this land, sacrifice it.",
    )],
);
static NOVELIST: CardDef = card(
    "Later Novelist",
    ENCHANTMENT,
    &[triggered(
        when_asked(EventMask::ZONE_CHANGE, |q, me, event| match *event {
            Event::ZoneChange { old, reason: ZoneReason::Sacrifice, .. } if q.controller(old) == me.controller && q.chars(old).is(CardType::Land) => Fired::about(Target::Object(old)),
            _ => None,
        }),
        |g, item| {
            g.add_mana(item.controller, Mana::R, 1);
            Ok(())
        },
        "Whenever you sacrifice a land, add {R}.",
    )
    .mana_ability(TriggeredMana::One(Mana::R))],
);
/// Rampaging Ferocidon; Dauthi Voidwalker, but for whose graveyard; and Control Magic, an artifact as under Mycosynth Lattice.
static UNGAINING: CardDef = CardDef { cant_gain_life: &[|_, _, _| true], ..creature("Later Ungaining", &[]) };
static VOIDING: CardDef = CardDef { replacements: RESTING.replacements, ..creature("Later Voiding", &[]) };
static STEALING: CardDef = CardDef {
    statics: &[control_changing(|q, source, id, _| q.state().obj(source).attached_to == Some(id), "You control enchanted permanent.")],
    ..card("Later Stealing", ARTIFACT, &[])
};
static FEEDING: CardDef = card(
    "Later Feeding",
    LAND,
    &[mana_ability(
        TAP,
        add(Mana::B).by(|g, asker, _| {
            g.add_mana(asker.controller, Mana::B, 1);
            let bears: Vec<ObjectId> = g.state().battlefield().iter().copied().filter(|&id| g.chars(id).name == "Later Bear").collect();
            g.sacrifice(asker.controller, &bears);
            Ok(())
        }),
        "{T}: Add {B}. Then sacrifice each Later Bear.",
    )],
);
const SORCERY: TypeSet = TypeSet::of(&[CardType::Sorcery]);
static CONVOKING: CardDef = CardDef { cost: mana("{2}{W}"), pay_with: PayWith { convoke: true, ..PayWith::NONE }, ..card("Later Convoking", SORCERY, &[]) };
static ASSISTED: CardDef = CardDef { cost: mana("{3}"), pay_with: PayWith { assist: true, ..PayWith::NONE }, ..card("Later Assisted", SORCERY, &[]) };
/// One of {7}, and one of {7} with delve.
static GREAT: CardDef = CardDef { cost: mana("{7}"), ..card("Later Great", SORCERY, &[]) };
static DELVING: CardDef = CardDef { pay_with: PayWith { delve: true, ..PayWith::NONE }, name: "Later Delving", ..GREAT };
static ASSISTED_FIVE: CardDef = CardDef { name: "Later Assisted Five", cost: mana("{5}"), ..ASSISTED };
static ASSISTED_SIX: CardDef = CardDef { name: "Later Assisted Six", cost: mana("{6}"), ..ASSISTED };
static ASSISTED_EIGHT: CardDef = CardDef { name: "Later Assisted Eight", cost: mana("{8}"), ..ASSISTED };
/// Those the caster pays for with more than mana: creatures tapped, cards exiled from their graveyard, artifacts tapped.
const CONVOKED: PayWith = PayWith { assist: true, convoke: true, ..PayWith::NONE };
const DELVED: PayWith = PayWith { assist: true, delve: true, ..PayWith::NONE };
static CONVOKED_FIVE: CardDef = CardDef { name: "Later Convoked Five", pay_with: CONVOKED, ..ASSISTED_FIVE };
static CONVOKED_SEVEN: CardDef = CardDef { name: "Later Convoked Seven", cost: mana("{7}"), ..CONVOKED_FIVE };
static CONVOKED_NINE: CardDef = CardDef { name: "Later Convoked Nine", cost: mana("{9}"), ..CONVOKED_FIVE };
static DELVED_SIX: CardDef = CardDef { name: "Later Delved Six", pay_with: DELVED, ..ASSISTED_SIX };
static DELVED_EIGHT: CardDef = CardDef { name: "Later Delved Eight", cost: mana("{8}"), ..DELVED_SIX };
static DELVED_TEN: CardDef = CardDef { name: "Later Delved Ten", cost: mana("{10}"), ..DELVED_SIX };
static IMPROVISED_SEVEN: CardDef = CardDef { name: "Later Improvised Seven", pay_with: PayWith { assist: true, improvise: true, ..PayWith::NONE }, ..CONVOKED_SEVEN };
static ASSISTED_RED: CardDef = CardDef { name: "Later Assisted Red", cost: mana("{2}{R}"), ..ASSISTED };
static ASSISTED_X: CardDef = CardDef { name: "Later Assisted X", cost: mana("{X}{R}"), ..ASSISTED };
/// "Add {R}. Spend this mana only to cast spells with mana value 5 or greater", of an artifact; and a ban on those of 14 or less.
/// A creature spell of {2}{R}; Pillar of Origins with Spirit named; and Arcane Adaptation, of spells.
static ASSISTED_CREATURE: CardDef = CardDef { name: "Later Assisted Creature", types: CREATURE, power: Some(1), toughness: Some(1), ..ASSISTED_RED };
static PILLAR: CardDef = card("Later Pillar", ARTIFACT, &[mana_ability(TAP, add(Mana::R).only_for(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Spirit))), "{T}: Add {R}. Spend this mana only to cast a Spirit spell.")]);
static ADAPTING: CardDef = CardDef {
    statics: &[static_ability(Layer::Type, |q, _, id, _| q.state().obj(id).zone.is(ZoneKind::Stack), |_, _, chars| chars.subtypes = chars.subtypes.with(Subtype::Spirit), "Spells are Spirits.").everywhere()],
    ..card("Later Adapting", ENCHANTMENT, &[])
};
static GRAND: CardDef = card("Later Grand", ARTIFACT, &[mana_ability(TAP, add(Mana::R).only_for(ManaRestriction::mana_value_at_least(5)), "{T}: Add {R}. Spend this mana only to cast spells with mana value 5 or greater.")]);
static GREAT_ONLY: CardDef = CardDef { spell_rules: &[|q, _, _, spell| q.mana_value(spell) >= 15], ..card("Later Great Only", ENCHANTMENT, &[]) };
static WHITE_OUPHE: CardDef = CardDef { name: "Later White Ouphe", cost: mana("{W}"), ..OUPHE };
static STUDYING: CardDef = creature("Later Studying", &[ability(cost("{3}, {T}"), nothing, "{3}, {T}: Do nothing.")]);
static KNIGHT: CardDef = CardDef { cost: mana("{W}"), ..creature("Later Knight", &[]) };

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &FILLER, &FOREST, &RING, &PETAL, &ELVES, &BEAR, &ALTAR, &IRONWORKS, &TOWER, &EXILING, &TAKING, &RETURNING, &PAIR, &DRUM, &OUPHE, &TAXING, &CHEAPER, &SILENCING, &GIVING,
        &DIGNITARY, &OOZE, &STILL_OOZE, &CAGE, &GUIDE, &COSTLY_GUIDE, &SIMIAN, &ENTERING_TAPPED, &RESTING, &PRIEST, &HENGE, &CONFLUENCE, &EATING, &WORKING,
        &JOINING, &DIGGING, &CONVOKING, &ASSISTED, &KNIGHT, &WHITE_OUPHE, &STUDYING, &ENCHANTING, &HASTENING, &WEAKENING, &MIGHTY, &TENDER,
        &WEAVING, &GROWING, &COLLECTING, &FORAGING, &MINE, &NOVELIST, &FEEDING, &UNGAINING, &VOIDING, &STEALING,
        &ASSISTED_FIVE, &ASSISTED_SIX, &ASSISTED_EIGHT, &ASSISTED_RED, &ASSISTED_X, &GRAND, &GREAT_ONLY, &DELVING, &GREAT, &ARTIFACT_ALTAR,
        &CONVOKED_FIVE, &CONVOKED_SEVEN, &CONVOKED_NINE, &DELVED_SIX, &DELVED_EIGHT, &DELVED_TEN, &IMPROVISED_SEVEN, &ASSISTED_CREATURE, &PILLAR, &ADAPTING,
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
    put_for(g, def, YOU)
}

fn put_for(g: &mut Game, def: &'static CardDef, player: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), player, Zone::BATTLEFIELD));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    g.state.see_statics();
    if def.name == MINE.name {
        mining_counter(g, id);
    }
    id
}

fn mining_counter(g: &mut Game, id: ObjectId) {
    cantrip_api::Game::add_counters_by(&mut cx(g), YOU, id, CounterKind::Mining, 1);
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

/// CR 605.3b, 701.21a: a mana ability's own effect may sacrifice its source, as Gemstone Mine's last one does: its card is in the
/// graveyard for the next one to be paid with, and what waits on a sacrifice adds its mana. One with counters left stays.
#[test]
fn a_permanent_sacrificed_by_its_own_effect_has_left_too() {
    judged(&[&MINE, &TENDER], &[], &["{W}{G}", "{G}{G}"], &["{W}{W}", "{W}{G}{1}"]);
    judged(&[&MINE, &TENDER, &RESTING], &[], &["{W}"], &["{W}{1}"]);
    judged(&[&MINE, &COLLECTING], &[], &["{W}"], &["{W}{1}"]);
    judged(&[&MINE, &NOVELIST], &[], &["{W}{R}"], &["{W}{W}", "{W}{R}{1}"]);
    judged(&[&MINE, &NOVELIST, &TENDER], &[], &["{W}{R}{G}"], &["{W}{R}{G}{1}"]);
    for def in [&TENDER, &COLLECTING, &NOVELIST] {
        let (mut g, source) = board(&[&MINE, def], &[]);
        let mine = g.state.battlefield().iter().copied().find(|&id| g.cards.get(g.state.obj(id).card).name == MINE.name).expect("the Mine");
        mining_counter(&mut g, mine);
        judge(&mut g, source, &["{W}"], &["{W}{1}"]);
    }
    // Beside one that takes it, or what something else took: the Bear pays for the Tender, or the Mine does.
    judged(&[&MINE, &TENDER, &BEAR, &ALTAR], &[], &["{W}{G}{2}"], &["{W}{G}{3}"]);
    judged(&[&MINE, &TENDER, &TENDER, &PETAL], &[], &["{W}{G}{G}{R}"], &["{W}{G}{G}{R}{1}"]);
    // What takes another permanent as it resolves is not worked out, wherever that could matter.
    let unknown = |defs: &[&'static CardDef]| {
        let a = available(&cx(&mut board(defs, &[]).0), YOU);
        a.covers(&mana("{20}"))
    };
    assert!(unknown(&[&FEEDING, &BEAR, &TENDER]));
    assert!(!unknown(&[&FEEDING, &ELVES, &TENDER]));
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

/// Whether `spell` is offered to you, with `yours` and `theirs` on the battlefield and, under a Cage of theirs, the cards `held`.
fn assisted(spell: &'static CardDef, yours: &[&'static CardDef], theirs: &[&'static CardDef], held: &[&'static CardDef]) -> bool {
    let (mut g, _) = board(yours, &[]);
    for &def in theirs {
        put_for(&mut g, def, THEM);
    }
    for &def in held {
        let cage = put_for(&mut g, &CAGE, THEM);
        hold(&mut g, cage, def, YOU);
    }
    let spell = put_in(&mut g, spell, Zone::hand(YOU));
    priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell)
}

/// CR 702.132a: the player who assists activates their mana abilities before the caster does: what they sacrifice holds the caster's
/// mana back no more. What the caster sacrifices comes too late for them.
#[test]
fn what_the_assisting_player_sacrifices_frees_the_casters_mana() {
    assert!(assisted(&ASSISTED, &[&RING], &[&OUPHE, &ALTAR], &[]));
    assert!(!assisted(&ASSISTED, &[&RING], &[&OUPHE], &[]));
    assert!(!assisted(&ASSISTED, &[&RING], &[&BEAR, &TAXING, &TAXING], &[]));
    assert!(!assisted(&ASSISTED_FIVE, &[&RING], &[&OUPHE, &ALTAR], &[]), "two each");
    assert!(assisted(&ASSISTED_RED, &[&PETAL], &[&OUPHE, &ALTAR], &[]), "their {{C}}{{C}}, your {{R}}");
    assert!(!assisted(&ASSISTED_RED, &[&RING], &[&OUPHE, &ALTAR, &PETAL], &[]), "generic mana is all they pay");
    // A card of yours is back, or in a graveyard of yours: an ability is there.
    assert!(assisted(&ASSISTED, &[], &[&ALTAR], &[&RING]));
    assert!(!assisted(&ASSISTED_FIVE, &[], &[&ALTAR], &[&RING]));
    assert!(assisted(&ASSISTED_FIVE, &[&OOZE, &FOREST, &FOREST], &[&ELVES, &TOWER], &[]), "the Ooze's {{W}}");
    assert!(!assisted(&ASSISTED_SIX, &[&OOZE, &FOREST, &FOREST], &[&ELVES, &TOWER], &[]), "a Tower taps once, the Elves before it");
    // A condition of yours that theirs held unmet.
    assert!(assisted(&ASSISTED, &[&MIGHTY], &[&WEAKENING, &TOWER], &[]));
    assert!(!assisted(&ASSISTED, &[&MIGHTY], &[&WEAKENING, &FOREST], &[]));
    // Two bans, one of each player's: theirs goes first, yours after.
    assert!(assisted(&ASSISTED_SIX, &[&OUPHE, &RING, &ALTAR], &[&OUPHE, &ALTAR], &[]));
    assert!(!assisted(&ASSISTED_SIX, &[&OUPHE, &RING, &ALTAR], &[&OUPHE, &FOREST], &[]));
    // What reads the card they leave in their graveyard is yours only once your Cage has gone after.
    for (left, payable) in [(&ELVES, true), (&BEAR, false)] {
        let (mut g, _) = board(&[&ALTAR], &[&STILL_OOZE]);
        for def in [left, &TOWER] {
            put_for(&mut g, def, THEM);
        }
        let spell = put_in(&mut g, &ASSISTED_FIVE, Zone::hand(YOU));
        let offered = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell);
        assert_eq!(offered, payable, "{}: two of theirs, the Altar's two and the Ooze's {{W}}", left.name);
    }
    // What you could take after is not told: a card face down that nobody has looked at comes back.
    for (theirs, payable) in [(&TOWER, true), (&FOREST, false)] {
        let (mut g, _) = board(&[&ARTIFACT_ALTAR], &[]);
        for def in [&OUPHE, theirs] {
            put_for(&mut g, def, THEM);
        }
        let cage = put_for(&mut g, &CAGE, YOU);
        let id = hold(&mut g, cage, &RING, YOU);
        g.state.update_obj(id, |o| o.face_down = true);
        let spell = put_in(&mut g, &ASSISTED_EIGHT, Zone::hand(YOU));
        let offered = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell);
        assert_eq!(offered, payable, "{}", theirs.name);
    }
    // Yours alone: their window is over.
    assert!(!assisted(&ASSISTED, &[&OUPHE, &ALTAR], &[&RING], &[]));
    assert!(assisted(&ASSISTED, &[&OUPHE, &ALTAR, &RING], &[], &[]));
}

/// CR 702.132a: the same of what holds the caster's mana back by what it does to a card that moves, to life or to control.
#[test]
fn what_the_assisting_player_sacrifices_held_back_by_other_rules() {
    let offered = |g: &mut Game, spell: &'static CardDef| {
        let spell = put_in(g, spell, Zone::hand(YOU));
        priority_options(&mut cx(g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell)
    };
    // The Mine is exiled as it goes, and the Tender has no card to exile, while the Voiding is there - a token, as the Altar is.
    for (outlet, payable) in [(&ALTAR, true), (&RING, false)] {
        let (mut g, _) = board(&[&MINE, &TENDER, &FOREST], &[]);
        for def in [&VOIDING, outlet] {
            let id = put_for(&mut g, def, THEM);
            g.state.update_obj(id, |o| o.token = true);
        }
        assert_eq!(offered(&mut g, &ASSISTED_FIVE), payable, "{}", outlet.name);
    }
    // The Henge's 2 life pay for the Confluence, once they can be gained (CR 119.7).
    for (outlet, payable) in [(&ALTAR, true), (&RING, false)] {
        let (mut g, _) = board(&[&HENGE, &CONFLUENCE, &FOREST], &[]);
        g.state.update_player(YOU, |p| p.life = 1);
        for def in [&UNGAINING, outlet] {
            put_for(&mut g, def, THEM);
        }
        assert_eq!(offered(&mut g, &ASSISTED_FIVE), payable, "{}", outlet.name);
    }
    // The Petal is its owner's again as the Stealing goes (CR 611.3a, 613.1b): theirs could make no red mana for the spell.
    for (outlet, payable) in [(&IRONWORKS, true), (&RING, false)] {
        let (mut g, _) = board(&[&FOREST], &[]);
        put_for(&mut g, outlet, THEM);
        let petal = put(&mut g, &PETAL);
        let by = put_for(&mut g, &STEALING, THEM);
        g.state.update_obj(by, |o| o.attached_to = Some(petal));
        assert!(crate::ops::settle_control(&mut cx(&mut g)));
        assert_eq!(offered(&mut g, &ASSISTED_RED), payable, "{}", outlet.name);
    }
}

/// CR 702.51a, 702.66a, 702.126a, 702.132a: so where the caster pays with more than mana, and takes permanents of their own after: their
/// Ouphe goes to an Altar of theirs, and yours to your Tower.
#[test]
fn what_the_assisting_player_sacrifices_frees_a_spell_that_is_convoked_delved_or_improvised() {
    let yours: &[&'static CardDef] = &[&OUPHE, &TOWER, &RING, &BEAR];
    assert!(assisted(&CONVOKED_SEVEN, yours, &[&OUPHE, &ALTAR], &[]), "two each, the Ring's two, and the Bear tapped");
    assert!(!assisted(&CONVOKED_NINE, yours, &[&OUPHE, &ALTAR], &[]));
    assert!(!assisted(&CONVOKED_SEVEN, yours, &[&OUPHE, &FOREST], &[]), "the Ring is forbidden still");
    assert!(assisted(&IMPROVISED_SEVEN, &[&OUPHE, &TOWER, &RING, &CAGE], &[&OUPHE, &ALTAR], &[]), "two each, the Ring's two, and the Cage tapped");
    assert!(!assisted(&IMPROVISED_SEVEN, &[&OUPHE, &TOWER, &RING], &[&OUPHE, &ALTAR], &[]), "the Ring is tapped once");
    // With more to look at than is looked at, it is offered, whatever could be told comes to.
    assert!(assisted(&CONVOKED_NINE, &[&ALTAR, &TENDER], &[&ALTAR, &OUPHE, &WEAKENING], &[&ELVES]));
    // What your Cage held is back for mana, and it and the Cage in your graveyard.
    for (outlet, payable) in [(&ALTAR, true), (&BEAR, false)] {
        let (mut g, _) = board(&[&TOWER], &[&PETAL]);
        for def in [&OUPHE, outlet] {
            put_for(&mut g, def, THEM);
        }
        let [six, eight] = [&DELVED_SIX, &DELVED_EIGHT].map(|def| put_in(&mut g, def, Zone::hand(YOU)));
        let options = priority_options(&mut cx(&mut g), YOU);
        let offered = |card| options.iter().any(|o| o.source == Some(card) && o.kind == ActionKind::CastSpell);
        assert_eq!((offered(six), offered(eight)), (payable, false), "{}: two of theirs, three of yours and two cards", outlet.name);
    }
}

/// CR 106.6, 601.2a: the mana freed is judged as paying for the spell it would be, there as it is here: with what makes it a Spirit.
#[test]
fn mana_the_assisting_player_frees_pays_for_the_spell_the_card_would_be() {
    let theirs: &[&'static CardDef] = &[&OUPHE, &ALTAR];
    assert!(assisted(&ASSISTED_CREATURE, &[&PILLAR, &ADAPTING], theirs, &[]));
    assert!(!assisted(&ASSISTED_CREATURE, &[&PILLAR], theirs, &[]), "it is no Spirit");
    assert!(!assisted(&ASSISTED_CREATURE, &[&PILLAR, &ADAPTING], &[&OUPHE, &FOREST], &[]), "the Pillar is forbidden still");
    // It is judged as the spell it is by then: what makes it one is back as their Cage goes.
    assert!(assisted(&ASSISTED_CREATURE, &[&PILLAR], &[&ALTAR], &[&ADAPTING]));
    assert!(!assisted(&ASSISTED_CREATURE, &[&PILLAR], &[&FOREST], &[&ADAPTING]));
}

/// CR 107.3a, 202.3e, 702.132a: with an X to choose, the X that such mana could pay for is judged: one that a ban on lesser spells
/// allows (CR 601.3a), and one that mana for greater spells alone pays (CR 106.6).
#[test]
fn what_the_assisting_player_sacrifices_pays_for_x() {
    assert!(assisted(&ASSISTED_X, &[&PETAL], &[&OUPHE, &ALTAR], &[]), "X 1: with X 0 there is nothing to assist with");
    assert!(!assisted(&ASSISTED_X, &[&PETAL], &[&OUPHE], &[]));
    // Six Rings and the Altar's two: X 14, more than all that could be spent as the board is (`x_bound`).
    assert!(assisted(&ASSISTED_X, &[&GREAT_ONLY, &PETAL, &RING, &RING, &RING, &RING, &RING, &RING], &[&OUPHE, &ALTAR], &[]), "X 14");
    assert!(!assisted(&ASSISTED_X, &[&GREAT_ONLY, &PETAL, &RING, &RING, &RING, &RING, &RING, &RING], &[&OUPHE], &[]));
    // Where their boards are too many to look at, nothing bounds it.
    for (held, bounded) in [(&[&RING][..], true), (&[&RING, &ELVES, &PETAL, &HENGE, &BEAR], false)] {
        let (mut g, _) = board(&[&PETAL, &RING], &[]);
        put_for(&mut g, &ALTAR, THEM);
        for def in held {
            let cage = put_for(&mut g, &CAGE, THEM);
            hold(&mut g, cage, def, YOU);
        }
        let spell = put_in(&mut g, &ASSISTED_X, Zone::hand(YOU));
        assert_eq!(x_bound(&cx(&mut g), YOU, spell, mana("{R}"), 1, &[], 0).is_some(), bounded);
    }
    // The red of a spell of mana value 5: X 4, two of it theirs.
    assert!(assisted(&ASSISTED_X, &[&GRAND, &RING], &[&OUPHE, &ALTAR], &[]), "X 4");
    assert!(!assisted(&ASSISTED_X, &[&GRAND], &[&OUPHE, &ALTAR], &[]), "X 2 is mana value 3");
}

/// CR 400.2, 708.5: what another player could assist with tells nothing of a card of theirs that is face down: whatever it is, the
/// same is offered.
#[test]
fn what_another_player_could_assist_with_tells_nothing_of_their_face_down_cards() {
    let offered = |def: &'static CardDef, outlet: Option<&'static CardDef>| {
        let (mut g, _) = board(&[], &[]);
        for other in [&OOZE].into_iter().chain(outlet) {
            put_for(&mut g, other, THEM);
        }
        let id = put_for(&mut g, def, THEM);
        let as_card = g.cards.face_down;
        g.state.update_obj(id, |o| {
            o.face_down = true;
            o.marks.face_down_as = Some(as_card);
        });
        let spell = put_in(&mut g, &ASSISTED_FIVE, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell)
    };
    for def in [&ELVES, &BEAR, &HASTENING, &OUPHE] {
        assert!(offered(def, Some(&ALTAR)), "{}: {{2}} for each, and the Ooze's {{W}} where the card is the Elves", def.name);
        assert!(!offered(def, None), "{}", def.name);
    }
    // Nor of a card of theirs in exile face down, which returns as its Cage is sacrificed.
    let returned = |def: &'static CardDef, owner: PlayerId, spell: &'static CardDef| {
        let (mut g, _) = board(&[], &[]);
        put_for(&mut g, &ALTAR, THEM);
        let cage = put_for(&mut g, &CAGE, THEM);
        let id = hold(&mut g, cage, def, owner);
        g.state.update_obj(id, |o| {
            o.face_down = true;
            o.seen_by = 1 << THEM.0;
        });
        let spell = put_in(&mut g, spell, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell)
    };
    for def in [&RING, &ELVES, &FILLER] {
        assert!(returned(def, THEM, &ASSISTED), "{}", def.name);
    }
    // Nor of one of yours there that they alone have looked at: the red mana of a Petal, or of none.
    for def in [&PETAL, &ELVES, &FILLER] {
        assert!(returned(def, YOU, &ASSISTED_RED), "{}", def.name);
    }
}

/// The cards of a hand share what the boards reached came to, where they ask the same of them: each is offered as it is alone.
#[test]
fn the_cards_of_a_hand_are_offered_as_each_is_alone() {
    let offered = |defs: &[&'static CardDef], theirs: &[&'static CardDef], hand: &[&'static CardDef]| {
        let (mut g, _) = board(defs, &[]);
        for &def in theirs {
            put_for(&mut g, def, THEM);
        }
        let cards: Vec<ObjectId> = hand.iter().map(|&def| put_in(&mut g, def, Zone::hand(YOU))).collect();
        let options = priority_options(&mut cx(&mut g), YOU);
        cards.into_iter().map(|card| options.iter().any(|o| o.source == Some(card) && o.kind == ActionKind::CastSpell)).collect::<Vec<bool>>()
    };
    let hand: [&'static CardDef; 10] = [&GREAT, &CONVOKING, &DELVING, &ASSISTED, &ASSISTED_SIX, &ASSISTED_EIGHT, &CONVOKING, &ASSISTED_RED, &CONVOKED_SEVEN, &DELVED_EIGHT];
    let (mut yes, mut no) = (0, 0);
    for defs in [&[][..], &[&OUPHE, &RING, &ALTAR], &[&OUPHE, &RING, &ALTAR, &FOREST], &[&ALTAR, &WHITE_OUPHE, &RING, &KNIGHT], &[&OUPHE, &TAXING, &RING, &PETAL, &TOWER, &IRONWORKS]] {
        for theirs in [&[][..], &[&OUPHE, &ALTAR], &[&OUPHE, &RING, &TOWER]] {
            let together = offered(defs, theirs, &hand);
            for (i, &def) in hand.iter().enumerate() {
                assert_eq!(offered(defs, theirs, &[def]), [together[i]], "{}", def.name);
                if together[i] { yes += 1 } else { no += 1 }
            }
        }
    }
    assert!(yes > 10 && no > 10, "{yes} and {no}");
}

/// Every small board held to the game itself: every order of every mana ability offered, each permanent it could take, played
/// out on copies of the game, and what each leaves in the pool.
mod played {
    use super::*;

    /// What tells one position of the search from another: the pool, and each object in the zones that matter.
    fn key(g: &Game, player: PlayerId) -> (ManaPool, Vec<(u32, bool, u8)>) {
        let s = &g.state;
        let mut objects: Vec<(u32, bool, u8)> = s
            .battlefield()
            .iter()
            .map(|&id| (s.obj(id).card.0.into(), s.obj(id).tapped, u8::from(s.obj(id).controlled_since > 0) + 2 * s.obj(id).controller.0))
            .collect();
        for (n, zone) in [Zone::graveyard(YOU), Zone::exile(YOU), Zone::hand(YOU), Zone::graveyard(THEM), Zone::exile(THEM)].into_iter().enumerate() {
            objects.extend(s.zone(zone).iter().map(|&id| (s.obj(id).card.0.into(), false, 4 + n as u8)));
        }
        objects.sort_unstable();
        (s.player(player).pool, objects)
    }

    /// Every answer a question asked while a mana ability is activated may be given, its nested activations apart: those are made
    /// before it.
    pub fn answers(r: &Request) -> Vec<Answer> {
        match &r.kind {
            RequestKind::Priority { options } => options
                .iter()
                .filter(|o| o.kind == ActionKind::ActivateAbility)
                .flat_map(|o| {
                    let colors: Vec<Option<Color>> = if o.color_choices.is_empty() { vec![None] } else { Color::ALL.into_iter().filter(|&c| o.color_choices.has(c)).map(Some).collect() };
                    let targets: Vec<Vec<Target>> =
                        if o.target_candidates.is_empty() { vec![Vec::new()] } else { o.target_candidates.iter().map(|&t| vec![t]).collect() };
                    targets.into_iter().flat_map(move |targets| colors.clone().into_iter().map(move |color| Answer::Act(Action { targets: targets.clone(), color, ..Action::of(o) })))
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

    /// Every pool you could have, by any mana abilities in any order.
    pub fn pools(g: Game) -> BTreeSet<[u32; 6]> {
        positions(g, YOU).iter().map(|g| g.state.player(YOU).pool.0).collect()
    }

    /// Every position `player` could leave by their mana abilities, in any order, from one in which neither has been asked anything.
    pub fn positions(mut g: Game, player: PlayerId) -> Vec<Game> {
        while !g.state.agenda.is_empty() {
            g.state.frame_remove(0);
        }
        g.state.update_turn(|t| t.priority = player);
        g.state.frame_push(Frame::new(FrameKind::Priority));
        let (mut seen, mut found, mut waiting) = (HashSet::new(), Vec::new(), vec![g]);
        while let Some(mut g) = waiting.pop() {
            g.run();
            let r = g.pending().cloned().expect("a question");
            if matches!(r.kind, RequestKind::Priority { .. }) {
                if !seen.insert(key(&g, player)) {
                    continue;
                }
                found.push(g.clone());
                assert!(found.len() < 5_000, "a board this small has fewer orders");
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
    let others: [&'static CardDef; 16] =
        [&RING, &PETAL, &ELVES, &BEAR, &DRUM, &OUPHE, &TAXING, &SILENCING, &GIVING, &DIGNITARY, &OOZE, &TOWER, &ALTAR, &MINE, &TENDER, &NOVELIST];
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
                        || are(&[&TAXING]) > 0 && are(&[&IRONWORKS]) > 0
                        // And two abilities paid for from a graveyard may share a card (#4128).
                        || are(&[&TENDER]) > 1;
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

/// The same of a spell with assist (CR 702.132a): every order of the other player's mana abilities, and then every order of yours.
#[test]
fn every_small_board_of_two_players_is_judged_as_it_plays() {
    let outlets: [&'static CardDef; 4] = [&ALTAR, &IRONWORKS, &TOWER, &TAKING];
    let theirs: [&'static CardDef; 8] = [&OUPHE, &SILENCING, &TAXING, &RING, &PETAL, &ELVES, &MINE, &TENDER];
    let yours: [&[&'static CardDef]; 12] = [
        &[&RING],
        &[&PETAL],
        &[&RING, &PETAL],
        &[&OOZE],
        &[&DIGNITARY, &PETAL],
        &[&OUPHE, &ALTAR],
        &[&OUPHE, &ALTAR, &RING],
        &[&OUPHE, &RING],
        &[&SILENCING, &TOWER, &PETAL],
        &[&MINE, &TENDER],
        &[&RING, &IRONWORKS],
        &[&FOREST],
    ];
    let spells: [&'static CardDef; 11] = [
        &ASSISTED, &ASSISTED_RED, &ASSISTED_FIVE, &ASSISTED_SIX, &ASSISTED_EIGHT, &CONVOKED_FIVE, &CONVOKED_SEVEN, &CONVOKED_NINE, &DELVED_SIX, &DELVED_EIGHT, &DELVED_TEN,
    ];
    let (mut payable, mut boards, mut over) = (0, 0, Vec::new());
    for (o, &outlet) in outlets.iter().enumerate() {
        for (i, &their) in theirs.iter().enumerate() {
            for (j, yours) in yours.iter().enumerate() {
                for held in [None, Some(&RING), Some(&PETAL)] {
                    // A third of the boards with a card of yours under a Cage of theirs.
                    if held.is_some() && (o + i + j) % 3 != 0 {
                        continue;
                    }
                    let (mut g, _) = board(yours, &[]);
                    for def in [outlet, their] {
                        put_for(&mut g, def, THEM);
                    }
                    if let Some(def) = held {
                        let cage = put_for(&mut g, &CAGE, THEM);
                        hold(&mut g, cage, def, YOU);
                    }
                    // Their mana, yours, and the untapped creatures you would have by then and the cards in your graveyard.
                    let mut played: BTreeSet<(u32, [u32; 6], [u32; 2])> = BTreeSet::new();
                    for g in played::positions(g.clone(), THEM) {
                        let theirs = g.state.player(THEM).pool.0.iter().sum();
                        played.extend(played::positions(g, YOU).iter().map(|g| {
                            let creatures = g.state.battlefield().iter().filter(|&&id| g.state.obj(id).controller == YOU && !g.state.obj(id).tapped && g.chars(id).is(CardType::Creature)).count();
                            (theirs, g.state.player(YOU).pool.0, [creatures as u32, g.state.zone(Zone::graveyard(YOU)).len() as u32])
                        }));
                    }
                    boards += 1;
                    for spell in spells {
                        let mut g = g.clone();
                        let cast = put_in(&mut g, spell, Zone::hand(YOU));
                        let judged = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(cast) && o.kind == ActionKind::CastSpell);
                        let pays = played.iter().any(|&(theirs, ref pool, [creatures, cards])| {
                            let besides = u32::from(spell.pay_with.convoke) * creatures + u32::from(spell.pay_with.delve) * cards;
                            played::pays(pool, &ManaCost { generic: spell.cost.generic.saturating_sub(theirs + besides), ..spell.cost })
                        });
                        let names = || [outlet, their].iter().chain(yours.iter()).chain(held.iter()).map(|d| d.name).collect::<Vec<_>>();
                        assert!(judged || !pays, "{:?}: {} can be paid, and is refused", names(), spell.name);
                        payable += usize::from(pays);
                        // Tapped for a cost's mana and then sacrificed, a Ring may pay that cost (KI-108).
                        let taxed = their.name == TAXING.name && yours.iter().any(|d| d.name == IRONWORKS.name);
                        // So may a creature sacrificed to a Tower of yours and then tapped for convoke, and a Mine, whose effect is
                        // anything, pay for all that delve could (KI-108).
                        let has = |def: &CardDef| yours.iter().any(|d| d.name == def.name);
                        let shared = spell.pay_with.convoke && has(&TOWER) || spell.pay_with.delve && has(&MINE);
                        if judged && !pays && !taxed && !shared {
                            over.push(format!("{:?}: {}", names(), spell.name));
                        }
                    }
                }
            }
        }
    }
    assert!(over.is_empty(), "{} offered that can't be paid, the first {:#?}", over.len(), &over[..over.len().min(40)]);
    assert!(boards > 500 && payable > 500, "{boards} boards, {payable} payable");
}
