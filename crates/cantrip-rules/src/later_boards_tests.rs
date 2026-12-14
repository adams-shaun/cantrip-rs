//! What a player has to pay with (`available`, advice for CR 601.2g-h) where a mana ability takes a permanent off the battlefield
//! and its leaving lets more mana be made (`later_boards`): a ban ends, a permanent it had exiled is back (CR 610.3), its card in
//! the graveyard lends something; and the mana of a card in the hand. Over test cards, each case by name and then every small
//! board of them held to the game itself: every order of every activation, played.

use crate::actions::priority_options;
use crate::advice::{Advice, most_affordable_x};
use crate::cast::announce::x_bound;
use crate::mana::available::{attack_total_payable, available, can_afford};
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
    &[mana_ability(TAP.and(cantrip_mechanics::collect_evidence::cost(1)), add(Mana::U), "{T}, Collect evidence 1: Add {U}. (Exile cards with total mana value 1 or greater from your graveyard.)")],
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
static ASSISTED_SEVEN: CardDef = CardDef { name: "Later Assisted Seven", cost: mana("{9}"), ..ASSISTED };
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

// What costs of permanents are judged by once the mana abilities could have been activated (`later::by_then`).

/// Natural Order, of {2}; the same of two creatures, of X, and with "{1} less for each" of any number, of {4}; and emerge.
fn is_green_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    let chars = q.chars(id);
    chars.is(CardType::Creature) && chars.colors.has(Color::Green)
}
fn has_power_two(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    let chars = q.chars(id);
    chars.is(CardType::Creature) && chars.power >= Some(2)
}
fn has_counter(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.obj(id).counters(CounterKind::Charge) > 0
}
const fn costing(name: &'static str, additional_cost: Cost) -> CardDef {
    CardDef { cost: mana("{2}"), additional_cost: Some(additional_cost), ..card(name, SORCERY, &[]) }
}
static ORDER: CardDef = costing("Later Order", Cost::sacrifice(1, is_green_creature));
static X_CREATURES: [TargetSpec; 1] = [target(|q, asker, t| matches!(t, Target::Object(id) if q.obj(id).zone.is(ZoneKind::Battlefield) && is_creature(q, asker, id))).counted()];
/// Immoral Bargain, were it to cost {5} less if it targets a creature.
static BARGAIN: CardDef = CardDef {
    cost: mana("{8}"),
    own_cost_changes: &[|_, _, _, _, targets| if targets.iter().any(|t| matches!(t, Target::Object(_))) { CostDelta::less(5) } else { CostDelta::NONE }],
    spell: spell(&X_CREATURES, nothing),
    ..costing("Later Bargain", Cost { variable: Some(VariableCost::SacrificeX(is_creature)), ..Cost::NONE })
};
static ORDER_OF_ONE: CardDef = CardDef { name: "Later Order Of One", cost: mana("{1}"), ..ORDER };
static TWO_OF_THEM: CardDef = costing("Later Two Of Them", Cost::sacrifice(2, is_creature));
static MIGHT: CardDef = CardDef { cost: mana("{1}"), ..costing("Later Might", Cost::sacrifice(1, has_power_two)) };
static CHARGED: CardDef = CardDef { cost: mana("{1}"), ..costing("Later Charged", Cost::sacrifice(1, has_counter)) };
static ONE_OR_MORE: CardDef = costing("Later One Or More", Cost { variable: Some(VariableCost::SacrificeOneOrMore(is_creature)), ..Cost::NONE });
static FOR_LESS: CardDef = CardDef { cost: mana("{4}"), ..costing("Later For Less", Cost { variable: Some(VariableCost::SacrificeAnyNumber { filter: is_creature, less_each: 1 }), ..Cost::NONE }) };
static EMERGING: CardDef = CardDef {
    cost: mana("{15}"),
    ways: &[way(Cost { mana: mana("{2}"), emerge: true, ..Cost::sacrifice(1, is_creature) }, ZoneKind::Hand, "Emerge {2}")],
    ..creature("Later Emerging", &[])
};
/// A spell of {2}, and what makes spells cost a creature sacrificed besides (Drought's kind).
static PLAIN: CardDef = CardDef { cost: mana("{2}"), ..card("Later Plain", SORCERY, &[]) };
static ASKING: CardDef = CardDef {
    cost_additions: &[|_, _, _, costed| if matches!(costed, Costed::Spell(_)) { Cost::sacrifice(1, is_creature).permanents } else { None }],
    ..card("Later Asking", ENCHANTMENT, &[])
};
/// "Sacrifice a green creature: ..." of an artifact, whose abilities Later Taxing makes cost {1}; "{2}, Sacrifice a creature, and
/// sacrifice a creature or ...: ..."; and craft with a creature, of {2}.
static FREE: CardDef = card("Later Free", LAND, &[ability(Cost::sacrifice(1, is_green_creature), nothing, "Sacrifice a green creature: Do nothing.")]);
static TAXING_LANDS: CardDef = CardDef {
    cost_changes: &[|q, _, _, costed, _| match costed {
        Costed::Ability(source, ability, _) if q.chars(source).is(CardType::Land) && q.activated_ability(ability).is_some_and(|d| !d.is_mana_ability()) => {
            CostDelta { more: ManaCost { generic: 1, ..ManaCost::ZERO }, ..CostDelta::NONE }
        }
        _ => CostDelta::NONE,
    }],
    ..card("Later Taxing Lands", ENCHANTMENT, &[])
};
const ANOTHER: ExtraCost = ExtraCost { text: "Sacrifice a creature", cost: Cost::sacrifice(1, is_creature) };
static BOTH: CardDef = card(
    "Later Both",
    ENCHANTMENT,
    &[ability(cost("{2}").and(Cost::sacrifice(1, is_creature)), nothing, "{2}, Sacrifice a creature, Sacrifice a creature: Do nothing.").pay_one_of(&[ANOTHER])],
);
static CRAFTING: CardDef = card(
    "Later Crafting",
    ARTIFACT,
    &[ability(
        Cost { materials: Some(&Materials { count: 1, or_more: false, filter: is_green_creature, quality: "creature", parts: &[] }), ..cost("{2}") },
        nothing,
        "{2}, Exile a green creature: Do nothing.",
    )],
);
/// "{2}, {T}, Sacrifice a green creature: ..." of an artifact; "{2}, Tap X untapped creatures you control: ..."; and "{2}, Sacrifice
/// creatures with total mana value X: ...".
static ITSELF: CardDef = card("Later Itself", ARTIFACT, &[ability(cost("{2}, {T}").and(Cost::sacrifice(1, is_green_creature)), nothing, "{2}, {T}, Sacrifice a green creature: Do nothing.")]);
fn is_untapped_creature(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    !q.obj(id).tapped && is_creature(q, asker, id)
}
static SACRIFICING_X: CardDef = costing("Later Sacrificing X", Cost { variable: Some(VariableCost::SacrificeX(is_creature)), ..Cost::NONE });
static TAPPING_X: CardDef = card(
    "Later Tapping X",
    ENCHANTMENT,
    &[ability(Cost { variable: Some(VariableCost::TapX(is_untapped_creature)), ..cost("{2}") }, nothing, "{2}, Tap X untapped creatures you control: Do nothing.")],
);
static MEASURING: CardDef = card(
    "Later Measuring",
    ENCHANTMENT,
    &[ability(
        Cost { variable: Some(VariableCost::Measured(MeasuredCost { take: CostTake::Sacrifice, measure: CostMeasure::TotalManaValue, filter: is_creature })), ..cost("{2}") },
        nothing,
        "{2}, Sacrifice one or more creatures with total mana value X: Do nothing.",
    )],
);
static GREEN: CardDef = CardDef { cost: mana("{G}"), ..creature("Later Green", &[]) };
static STRONG: CardDef = CardDef { power: Some(2), ..creature("Later Strong", &[]) };
/// Foraging Wickermaw; a Runecarved Obelisk that is a creature; a creature with +1/+0 while tapped that taps for mana, one with it
/// while its controller has 21 or more life, and one while they control no other creature.
static TURNING: CardDef = creature(
    "Later Turning",
    &[mana_ability(
        cost("{1}"),
        add_any_color(1).by(|g, asker, color| {
            let color = color.unwrap_or(Color::White);
            g.add_mana(asker.controller, color.mana(), 1);
            g.add_effect(asker.source, asker.source, EffectKind::SetColors(ColorSet::of(color)), Duration::EndOfTurn);
            Ok(())
        }),
        "{1}: Add one mana of any color. This creature becomes that color until end of turn. Activate only once each turn.",
    )
    .once_each_turn()],
);
static CHARGING: CardDef = card(
    "Later Charging",
    ARTIFACT,
    &[mana_ability(
        TAP,
        add(Mana::C).by(|g, asker, _| {
            g.add_mana(asker.controller, Mana::C, 1);
            g.add_counters_by(asker.controller, asker.source, CounterKind::Charge, 2);
            Ok(())
        }),
        "{T}: Add {C}. Put two charge counters on this artifact.",
    )],
);
const fn stronger_itself(apply: StaticApply, text: &'static str) -> StaticDef {
    StaticDef { own: true, ..static_ability(Layer::PtModify, |_, source, id, _| source == id, apply, text) }
}
fn stronger(chars: &mut Chars, by: bool) {
    chars.power = chars.power.map(|p| p + i32::from(by));
}
static BASKING: CardDef = CardDef {
    statics: &[stronger_itself(|q, source, chars| stronger(chars, q.state().obj(source).tapped), "As long as this creature is tapped, it gets +1/+0.")],
    ..creature("Later Basking", &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")])
};
static HEALTHY: CardDef = CardDef {
    statics: &[stronger_itself(|q, source, chars| stronger(chars, q.state().player(q.state().obj(source).controller).life >= 21), "As long as you have 21 or more life, this creature gets +1/+0.")],
    ..creature("Later Healthy", &[])
};
static SOLITARY: CardDef = CardDef {
    statics: &[stronger_itself(
        |q, source, chars| {
            let s = q.state();
            let mine = s.battlefield().iter().filter(|&&id| s.obj(id).controller == s.obj(source).controller && q.chars(id).is(CardType::Creature));
            stronger(chars, mine.count() == 1);
        },
        "As long as you control no other creatures, this creature gets +1/+0.",
    )],
    ..creature("Later Solitary", &[])
};
/// Two that read the board in opposite directions: a creature with +1/+0 while its controller has two or more artifacts, and what gives
/// creatures +1/+0 while two or more cards are in their graveyard. Two that read what is tapped so: Juniper Order Advocate, and Spur
/// Grappler (+1/+0 each). And a spell that sacrifices a creature with power 3 or greater.
static COUNTING: CardDef = CardDef {
    statics: &[stronger_itself(
        |q, source, chars| {
            let s = q.state();
            stronger(chars, s.battlefield().iter().filter(|&&id| s.obj(id).controller == s.obj(source).controller && q.chars(id).is(CardType::Artifact)).count() >= 2);
        },
        "This creature gets +1/+0 as long as you control two or more artifacts.",
    )],
    ..creature("Later Counting", &[])
};
static BURYING: CardDef = CardDef {
    statics: &[static_ability(
        Layer::PtModify,
        |q, _, id, _| q.chars(id).is(CardType::Creature),
        |q, source, chars| stronger(chars, q.state().zone(Zone::graveyard(q.state().obj(source).controller)).len() >= 2),
        "Creatures get +1/+0 as long as two or more cards are in your graveyard.",
    )],
    ..card("Later Burying", ENCHANTMENT, &[])
};
static ADVOCATE: CardDef = CardDef {
    statics: &[static_ability(
        Layer::PtModify,
        |q, _, id, _| q.chars(id).is(CardType::Creature),
        |q, source, chars| stronger(chars, !q.state().obj(source).tapped),
        "As long as this creature is untapped, creatures get +1/+0.",
    )],
    ..creature("Later Advocate", &[])
};
static GRAPPLER: CardDef = CardDef {
    statics: &[stronger_itself(
        |q, source, chars| {
            let s = q.state();
            stronger(chars, !s.battlefield().iter().any(|&id| !s.obj(id).tapped && s.obj(id).controller == s.obj(source).controller && q.chars(id).name == "Later Forest"));
        },
        "This creature gets +1/+0 as long as you control no untapped Later Forests.",
    )],
    ..creature("Later Grappler", &[])
};
fn has_power_three(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    let chars = q.chars(id);
    chars.is(CardType::Creature) && chars.power >= Some(3)
}
static GREATER_MIGHT: CardDef = CardDef { cost: mana("{1}"), ..costing("Later Greater Might", Cost::sacrifice(1, has_power_three)) };
/// Channeler Initiate and Morselhoarder, each with a counter or two on it as a test puts it there; Skirge Familiar; Chromatic Sphere; and
/// Transmogrant Altar.
static INITIATE: CardDef = CardDef {
    power: Some(2),
    ..creature("Later Initiate", &[mana_ability(TAP.and(remove_counters(CounterKind::MinusOne, 1)), add(Mana::G), "{T}, Remove a -1/-1 counter from this creature: Add {G}.")])
};
static HOARDER: CardDef = CardDef {
    power: Some(3),
    ..creature("Later Hoarder", &[mana_ability(remove_counters(CounterKind::MinusOne, 1), add(Mana::G), "Remove a -1/-1 counter from this creature: Add {G}.")])
};
static SKIRGE: CardDef = card("Later Skirge", ENCHANTMENT, &[mana_ability(Cost { discard: Discards::one(1, None), ..Cost::NONE }, add(Mana::B), "Discard a card: Add {B}.")]);
/// Cadaverous Bloom, of {B}{B}; Titans' Nest, of {G}; Bog Witch; and Overeager Apprentice.
static BLOOM: CardDef =
    card("Later Bloom", ENCHANTMENT, &[mana_ability(Cost { exile_from_hand: Some((1, |_, _, _| true)), ..Cost::NONE }, add_n(Mana::B, 2), "Exile a card from your hand: Add {B}{B}.")]);
static NEST: CardDef =
    card("Later Nest", ENCHANTMENT, &[mana_ability(Cost { exile_from_graveyard: 1, ..Cost::NONE }, add(Mana::G), "Exile a card from your graveyard: Add {G}.")]);
static WITCH: CardDef = card(
    "Later Witch",
    ENCHANTMENT,
    &[mana_ability(cost("{B}, {T}").and(Cost { discard: Discards::one(1, None), ..Cost::NONE }), add_n(Mana::B, 3), "{B}, {T}, Discard a card: Add {B}{B}{B}.")],
);
static APPRENTICE: CardDef = creature(
    "Later Apprentice",
    &[mana_ability(Cost { sacrifice_self: true, discard: Discards::one(1, None), ..Cost::NONE }, add_n(Mana::B, 3), "Discard a card, Sacrifice this creature: Add {B}{B}{B}.")],
);
/// What exiles only a creature card from the hand; what discards two cards; Millikin, whose cost mills; a card
/// with cycling {2}, and one like it from the graveyard.
static FANG: CardDef = card(
    "Later Fang",
    ENCHANTMENT,
    &[mana_ability(Cost { exile_from_hand: Some((1, |q, _, id| q.chars(id).is(CardType::Creature))), ..Cost::NONE }, add(Mana::R), "Exile a creature card from your hand: Add {R}.")],
);
static TWO_CARDS: CardDef = card("Later Two Cards", ENCHANTMENT, &[mana_ability(Cost { discard: Discards::one(2, None), ..TAP }, add(Mana::R), "{T}, Discard two cards: Add {R}.")]);
static MILLING: CardDef = card("Later Milling", ENCHANTMENT, &[mana_ability(TAP, add(Mana::C), "{T}, Mill a card: Add {C}.")]);
static CYCLING: CardDef = card(
    "Later Cycling",
    ENCHANTMENT,
    &[
        ability(cost("{2}").and(Cost { discard_self: true, ..Cost::NONE }), |_, _| Ok(()), "{2}, Discard this card: Nothing.").from(ZoneKind::Hand),
        ability(cost("{2}").and(Cost { exile_self: true, ..Cost::NONE }), |_, _| Ok(()), "{2}, Exile this card from your graveyard: Nothing.").from(ZoneKind::Graveyard),
    ],
);
static TRANSMOGRANT: CardDef =
    card("Later Transmogrant", ENCHANTMENT, &[mana_ability(cost("{B}, {T}").and(Cost::sacrifice(1, is_creature)), add_n(Mana::C, 3), "{B}, {T}, Sacrifice a creature: Add {C}{C}{C}.")]);
/// What takes only a creature with power 2 or greater, or a green one; a creature with +1/+0 while its controller has 19 or less life,
/// and one while they have no cards in hand.
static PICKY: CardDef = card("Later Picky", ENCHANTMENT, &[mana_ability(Cost::sacrifice(1, has_power_two), add(Mana::C), "Sacrifice a creature with power 2 or greater: Add {C}.")]);
static GREEN_ALTAR: CardDef = card("Later Green Altar", ENCHANTMENT, &[mana_ability(Cost::sacrifice(1, is_green_creature), add(Mana::C), "Sacrifice a green creature: Add {C}.")]);
static WOUNDED: CardDef = CardDef {
    power: Some(2),
    statics: &[stronger_itself(|q, source, chars| stronger(chars, q.state().player(q.state().obj(source).controller).life <= 19), "As long as you have 19 or less life, this creature gets +1/+0.")],
    ..creature("Later Wounded", &[])
};
static HELLBENT: CardDef = CardDef {
    statics: &[stronger_itself(|q, source, chars| stronger(chars, q.state().zone(Zone::hand(q.state().obj(source).controller)).is_empty()), "As long as you have no cards in hand, this creature gets +1/+0.")],
    ..creature("Later Hellbent", &[])
};
/// Chromatic Sphere without the mana it costs, and Haruspex.
static LONELY: CardDef = CardDef { name: "Later Lonely", power: Some(2), ..SOLITARY };
/// Later Charging, only while its controller controls no creatures; "{1}: Add {G}. You gain 1 life", again and again; and a creature
/// with two abilities of {T}, one that gains life and one that puts a counter on it, with a spell that wants both.
static CHARGING_ALONE: CardDef = card(
    "Later Charging Alone",
    ENCHANTMENT,
    &[mana_ability(
        TAP,
        add(Mana::C).by(|g, asker, _| {
            g.add_mana(asker.controller, Mana::C, 1);
            g.add_counters_by(asker.controller, asker.source, CounterKind::Charge, 2);
            Ok(())
        }),
        "{T}: Add {C}. Put two charge counters on this enchantment. Activate only if you control no creatures.",
    )
    .condition(|q, asker| !q.state().battlefield().iter().any(|&id| q.state().obj(id).controller == asker.controller && q.chars(id).is(CardType::Creature)))],
);
const fn healing(cost: Cost, text: &'static str) -> AbilityDef {
    mana_ability(
        cost,
        add(Mana::G).by(|g, asker, _| {
            g.add_mana(asker.controller, Mana::G, 1);
            g.gain_life(asker.controller, 1);
            Ok(())
        }),
        text,
    )
}
static HEALING: CardDef = card("Later Healing", ENCHANTMENT, &[healing(cost("{1}"), "{1}: Add {G}. You gain 1 life.")]);
static TWO_WAYS: CardDef = CardDef {
    statics: &[stronger_itself(|q, source, chars| stronger(chars, q.state().player(q.state().obj(source).controller).life >= 21), "As long as you have 21 or more life, this creature gets +1/+0.")],
    ..creature(
        "Later Two Ways",
        &[
            healing(TAP, "{T}: Add {G}. You gain 1 life."),
            mana_ability(
                TAP,
                add(Mana::C).by(|g, asker, _| {
                    g.add_mana(asker.controller, Mana::C, 1);
                    g.add_counters_by(asker.controller, asker.source, CounterKind::Charge, 1);
                    Ok(())
                }),
                "{T}: Add {C}. Put a charge counter on this creature.",
            ),
        ],
    )
};
static TWO_WANTS: CardDef =
    CardDef { cost: mana("{1}"), ..costing("Later Two Wants", Cost::sacrifice(1, |q, asker, id| has_counter(q, asker, id) && has_power_two(q, asker, id))) };
static SPHERE: CardDef = card(
    "Later Sphere",
    ARTIFACT,
    &[mana_ability(
        TAP,
        add(Mana::C).by(|g, asker, _| {
            g.add_mana(asker.controller, Mana::C, 1);
            g.draw(asker.controller, 1);
            Ok(())
        }),
        "{T}: Add {C}. Draw a card.",
    )],
);
static HARUSPEX: CardDef = creature(
    "Later Haruspex",
    &[mana_ability(Cost { variable: Some(VariableCost::RemoveAnyNumberOfCounters(CounterKind::PlusOne)), ..TAP }, add(Mana::B), "{T}, Remove any number of +1/+1 counters from this creature: Add {B}.")],
);
/// What makes the mana abilities of lands cost a creature sacrificed besides, and a Signet that is a land.
static ASKING_MANA: CardDef = CardDef {
    cost_additions: &[|q, _, _, costed| match costed {
        Costed::Ability(source, ..) if q.chars(source).is(CardType::Land) => Cost::sacrifice(1, is_creature).permanents,
        _ => None,
    }],
    ..card("Later Asking Mana", ENCHANTMENT, &[])
};
static STAINED: CardDef = card("Later Stained", LAND, &[mana_ability(cost("{1}, {T}"), add_n(Mana::W, 2), "{1}, {T}: Add {W}{W}.")]);
static SWAMP: CardDef = card("Later Swamp", LAND, &[mana_ability(TAP, add(Mana::B), "{T}: Add {B}.")]);

/// Agatha's Soul Cauldron: "You may spend mana as though it were mana of any color to activate abilities of creatures you control."
/// What lets any spell be paid so, what gives your creature spells convoke, and K'rrik's "pay 2 life rather than pay that mana".
static SPENDING: CardDef = CardDef {
    spend_any_mana: &[|q, asker, spending| {
        let creature = matches!(spending.purpose, SpendingFor::Activating(ManaPayment::Ability { source, .. }, _) if source.has(CardType::Creature));
        if creature && spending.source.is_some_and(|id| q.controller(id) == asker.controller) { AnyMana::Color } else { AnyMana::No }
    }],
    ..card("Later Spending", ENCHANTMENT, &[])
};
static SPENDING_SPELLS: CardDef = CardDef {
    spend_any_mana: &[|_, asker, spending| if spending.purpose == SpendingFor::Casting && spending.player == asker.controller { AnyMana::Color } else { AnyMana::No }],
    ..card("Later Spending Spells", ARTIFACT, &[])
};
static CONVENING: CardDef = CardDef {
    grants_pay_with: &[|q, _, _, spell| PayWith { convoke: q.chars(spell).is(CardType::Creature), ..PayWith::NONE }],
    ..card("Later Convening", ENCHANTMENT, &[])
};
static CONVENING_ARTIFACT: CardDef = CardDef { grants_pay_with: CONVENING.grants_pay_with, ..card("Later Convening Artifact", ARTIFACT, &[]) };
static BLEEDING_ENCHANTMENT: CardDef = CardDef { life_for_symbols: BLEEDING.life_for_symbols, ..card("Later Bleeding Enchantment", ENCHANTMENT, &[]) };
static BLEEDING: CardDef = CardDef { life_for_symbols: &[LifeForSymbol { color: Color::Black, life: 2, payer: |_, asker, payer| payer == asker.controller }], ..card("Later Bleeding", ARTIFACT, &[]) };
/// Painter's Servant naming blue, and Eldrazi Temple's mana for colorless Eldrazi spells.
static PAINTING_CREATURE: CardDef = CardDef { statics: PAINTING.statics, ..creature("Later Painting Creature", &[]) };
static PAINTING: CardDef = CardDef {
    statics: &[static_ability(Layer::Color, |_, _, _, _| true, |_, _, chars| chars.colors = chars.colors.with(Color::Blue), "Everything is blue.").everywhere()],
    ..card("Later Painting", ARTIFACT, &[])
};
static TEMPLE: CardDef = card(
    "Later Temple",
    LAND,
    &[mana_ability(TAP, add_n(Mana::C, 2).only_for(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi).colorless().or_abilities_of_permanents())), "{T}: Add {C}{C}. Spend this mana only to cast colorless Eldrazi spells or activate abilities of colorless Eldrazi.")],
);
/// What takes a creature each time, however many there are: by returning it, and Food Chain, of any spell and as printed.
static RETURNING_EACH: CardDef = card(
    "Later Returning Each",
    ENCHANTMENT,
    &[mana_ability(Cost { permanents: Some(PermanentCost { action: PermanentAction::ReturnToHand, ..ONE }), ..Cost::NONE }, add(Mana::W), "Return a creature you control to its owner's hand: Add {W}.")],
);
const fn by_mana_value() -> Adds {
    Adds {
        capability: Some(ManaCapability::TakenManaValue(1)),
        ..add_by(|g, asker, color| {
            let taken = g.mana_ability_cost_objects(0, CostPart::Permanents);
            let n = taken.into_iter().map(|id| g.mana_value(id)).sum::<u32>();
            g.add_mana(asker.controller, color.unwrap_or(Color::White).mana(), 1 + n);
            Ok(())
        })
        .choose_color()
    }
}
/// A creature that is a land (Dryad Arbor); one with "Sacrifice this creature: Add {C}"; and what taps for {W}{W} while no creature card
/// is in your graveyard.
static ARBOR: CardDef = CardDef { types: TypeSet::of(&[CardType::Land, CardType::Creature]), ..creature("Later Arbor", &[]) };
static SPAWN: CardDef = creature("Later Spawn", &[mana_ability(SACRIFICE_THIS, add(Mana::C), "Sacrifice this creature: Add {C}.")]);
static QUIET: CardDef = card(
    "Later Quiet",
    ENCHANTMENT,
    &[mana_ability(TAP, add_n(Mana::W, 2), "{T}: Add {W}{W}. Activate only if there is no creature card in your graveyard.").condition(|q, asker| !creature_card_in_your_graveyard(q, asker))],
);
static CHAINING: CardDef = card(
    "Later Chaining",
    ENCHANTMENT,
    &[mana_ability(Cost { permanents: Some(PermanentCost { action: PermanentAction::Exile, ..ONE }), ..Cost::NONE }, by_mana_value(), "Exile a creature you control: Add X mana of any one color, where X is 1 plus the exiled creature's mana value.")],
);
static FOOD: CardDef = card(
    "Later Food",
    ENCHANTMENT,
    &[mana_ability(Cost { permanents: Some(PermanentCost { action: PermanentAction::Exile, ..ONE }), ..Cost::NONE }, by_mana_value().only_for(ManaRestriction::Spells(CREATURE)), "Exile a creature you control: Add X mana of any one color, where X is 1 plus the exiled creature's mana value. Spend this mana only to cast creature spells.")],
);
/// A creature with "{R}: Do nothing", one with "{X}{R}", and one whose mana ability costs {R}.
static WHELP: CardDef = creature("Later Whelp", &[ability(cost("{R}"), nothing, "{R}: Do nothing.")]);
static X_WHELP: CardDef = creature("Later X Whelp", &[ability(cost("{X}{R}"), nothing, "{X}{R}: Do nothing.")]);
static SIGNET: CardDef = creature("Later Signet", &[mana_ability(cost("{R}, {T}"), add_n(Mana::W, 3), "{R}, {T}: Add {W}{W}{W}.")]);
/// An Eldrazi of {4}, a creature and a sorcery of {5}, a creature of {3}{U}, a sorcery of {1}{R}, a creature of {2}{R}, and a sorcery of {B}{B}.
static ELDRAZI: CardDef = CardDef { cost: mana("{4}"), subtypes: SubtypeSet::of(&[Subtype::Eldrazi]), ..creature("Later Eldrazi", &[]) };
static FIVE: CardDef = CardDef { cost: mana("{5}"), ..creature("Later Five", &[]) };
static FIVE_SORCERY: CardDef = CardDef { cost: mana("{5}"), ..card("Later Five Sorcery", SORCERY, &[]) };
static BLUE: CardDef = CardDef { cost: mana("{3}{U}"), ..creature("Later Blue", &[]) };
static RED: CardDef = CardDef { cost: mana("{1}{R}"), ..card("Later Red", SORCERY, &[]) };
static RED_CREATURE: CardDef = CardDef { cost: mana("{2}{R}"), ..creature("Later Red Creature", &[]) };
static BLACK: CardDef = CardDef { cost: mana("{B}{B}"), ..card("Later Black", SORCERY, &[]) };
/// Hogaak, Arisen Necropolis: "You can't spend mana to cast this spell", {4} with convoke, and with delve besides.
static MANALESS: CardDef = CardDef { cost: mana("{4}"), keywords: Keywords::of(&[Keyword::CantSpendManaToCast]), pay_with: PayWith { convoke: true, ..PayWith::NONE }, ..creature("Later Manaless", &[]) };
static MANALESS_DELVED: CardDef = CardDef { name: "Later Manaless Delved", pay_with: PayWith { convoke: true, delve: true, ..PayWith::NONE }, ..MANALESS };

fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &ORDER, &BARGAIN, &ORDER_OF_ONE, &TWO_OF_THEM, &MIGHT, &CHARGED, &ONE_OR_MORE, &FOR_LESS, &EMERGING, &PLAIN, &ASKING, &FREE, &TAXING_LANDS, &BOTH, &CRAFTING, &ITSELF, &SACRIFICING_X, &TAPPING_X, &MEASURING, &GREEN, &STRONG, &TURNING,
        &CHARGING, &BASKING, &HEALTHY, &SOLITARY, &COUNTING, &BURYING, &ADVOCATE, &GRAPPLER, &GREATER_MIGHT, &INITIATE, &HOARDER, &SKIRGE, &TRANSMOGRANT, &ASKING_MANA, &STAINED, &SWAMP, &PICKY, &GREEN_ALTAR, &WOUNDED, &HELLBENT, &SPHERE, &HARUSPEX, &BLOOM, &NEST, &WITCH, &APPRENTICE, &FANG, &TWO_CARDS, &MILLING, &CYCLING, &LONELY, &CHARGING_ALONE, &HEALING, &TWO_WAYS, &TWO_WANTS,
        &FILLER, &FOREST, &RING, &PETAL, &ELVES, &BEAR, &ALTAR, &IRONWORKS, &TOWER, &EXILING, &TAKING, &RETURNING, &PAIR, &DRUM, &OUPHE, &TAXING, &CHEAPER, &SILENCING, &GIVING,
        &DIGNITARY, &OOZE, &STILL_OOZE, &CAGE, &GUIDE, &COSTLY_GUIDE, &SIMIAN, &ENTERING_TAPPED, &RESTING, &PRIEST, &HENGE, &CONFLUENCE, &EATING, &WORKING,
        &JOINING, &DIGGING, &CONVOKING, &ASSISTED, &KNIGHT, &WHITE_OUPHE, &STUDYING, &ENCHANTING, &HASTENING, &WEAKENING, &MIGHTY, &TENDER,
        &WEAVING, &GROWING, &COLLECTING, &FORAGING, &MINE, &NOVELIST, &FEEDING, &UNGAINING, &VOIDING, &STEALING,
        &ASSISTED_FIVE, &ASSISTED_SIX, &ASSISTED_SEVEN, &ASSISTED_EIGHT, &ASSISTED_RED, &ASSISTED_X, &GRAND, &GREAT_ONLY, &DELVING, &GREAT, &ARTIFACT_ALTAR,
        &CONVOKED_FIVE, &CONVOKED_SEVEN, &CONVOKED_NINE, &DELVED_SIX, &DELVED_EIGHT, &DELVED_TEN, &IMPROVISED_SEVEN, &ASSISTED_CREATURE, &PILLAR, &ADAPTING,
        &SPENDING, &SPENDING_SPELLS, &CONVENING, &CONVENING_ARTIFACT, &BLEEDING, &BLEEDING_ENCHANTMENT, &PAINTING, &PAINTING_CREATURE, &TEMPLE, &WHELP, &X_WHELP, &SIGNET, &ELDRAZI, &FIVE, &FIVE_SORCERY, &BLUE, &RED, &RED_CREATURE, &BLACK, &MANALESS, &COMMANDING, &MANALESS_DELVED,
        &RETURNING_EACH, &CHAINING, &FOOD, &ARBOR, &SPAWN, &QUIET,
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
    // Nor does what a card they could discard for mana would let be made from the graveyard.
    for def in [&BEAR, &FILLER] {
        let (mut g, _) = board(&[], &[]);
        let spell = put_in(&mut g, &ASSISTED, Zone::hand(YOU));
        put_for(&mut g, &SKIRGE, THEM);
        put_for(&mut g, &DIGNITARY, THEM);
        put_in(&mut g, def, Zone::hand(THEM));
        assert!(priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell), "{}", def.name);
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

/// `defs` on the battlefield with an artifact that holds `held` in exile (none where there is nothing to hold).
fn holding(defs: &[&'static CardDef], held: &[&'static CardDef]) -> Game {
    let (mut g, _) = board(defs, &[]);
    if !held.is_empty() {
        let holder = put(&mut g, &CHEAPER);
        for &def in held {
            hold(&mut g, holder, def, YOU);
        }
    }
    g
}

/// The way `spell` is offered to be cast where `holding(defs, held)`, first of them.
fn cast(defs: &[&'static CardDef], held: &[&'static CardDef], spell: &'static CardDef) -> Option<u8> {
    let mut g = holding(defs, held);
    let id = put_in(&mut g, spell, Zone::hand(YOU));
    priority_options(&mut cx(&mut g), YOU).into_iter().find(|o| o.source == Some(id) && o.kind == ActionKind::CastSpell).map(|o| o.index)
}

/// Whether the ability of `of`, put on the battlefield where `holding(defs, held)`, is offered.
fn activated(defs: &[&'static CardDef], held: &[&'static CardDef], of: &'static CardDef) -> bool {
    let mut g = holding(defs, held);
    let id = put(&mut g, of);
    priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.kind == ActionKind::ActivateAbility)
}

/// CR 601.2g-h: what a spell's cost sacrifices is chosen once its mana abilities have been activated, so from what has come back by
/// then (CR 610.3): Natural Order's green creature, as many as X, one "or more" at all, each "for {1} less". The holder makes
/// spells cost {1} less while it is there, which the total was determined with (CR 601.2f).
#[test]
fn what_came_back_is_sacrificed_for_a_spell() {
    assert!(cast(&[&IRONWORKS], &[&GREEN], &ORDER).is_some());
    assert!(cast(&[&IRONWORKS], &[&BEAR], &ORDER).is_none());
    // Nothing to take the holder with, though the mana is there.
    assert!(cast(&[&FOREST, &FOREST], &[&GREEN], &ORDER).is_none());
    assert!(cast(&[&IRONWORKS], &[&BEAR, &BEAR], &TWO_OF_THEM).is_some());
    assert!(cast(&[&IRONWORKS], &[&BEAR], &TWO_OF_THEM).is_none());
    assert!(cast(&[&IRONWORKS], &[&BEAR], &ONE_OR_MORE).is_some());
    assert!(cast(&[&IRONWORKS], &[&FOREST], &ONE_OR_MORE).is_none());
    // {4}, {1} less for the holder, and {1} less for each: the {C}{C} pays with one that comes back, and not with none.
    assert!(cast(&[&IRONWORKS], &[&BEAR], &FOR_LESS).is_some());
    assert!(cast(&[&IRONWORKS], &[&FILLER], &FOR_LESS).is_none());
}

/// CR 702.119c, 601.2b: what emerge sacrifices is chosen with the decision to cast the spell for it, before the mana abilities:
/// nothing that only comes back then.
#[test]
fn what_emerge_sacrifices_is_there_before_the_mana() {
    assert!(cast(&[&IRONWORKS], &[&BEAR], &EMERGING).is_none());
    assert!(cast(&[&IRONWORKS, &BEAR], &[&BEAR], &EMERGING).is_some());
}

/// CR 118.8, 601.2h: the same of a cost a static ability adds, of two parts of one cost that each take a creature, of an ability
/// whose own cost has no mana but comes to some (CR 601.2f), and of craft's materials (CR 702.167a).
#[test]
fn what_came_back_pays_each_cost_of_permanents() {
    assert!(cast(&[&IRONWORKS, &ASKING], &[&BEAR], &PLAIN).is_some());
    assert!(cast(&[&IRONWORKS, &ASKING], &[&FOREST], &PLAIN).is_none());
    assert!(activated(&[&IRONWORKS], &[&BEAR, &BEAR], &BOTH));
    assert!(!activated(&[&IRONWORKS], &[&BEAR], &BOTH));
    assert!(activated(&[&IRONWORKS, &TAXING_LANDS], &[&GREEN], &FREE));
    let mut g = holding(&[&IRONWORKS], &[]);
    let holder = put(&mut g, &CAGE);
    hold(&mut g, holder, &GREEN, YOU);
    let id = put(&mut g, &FREE);
    assert!(!priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.kind == ActionKind::ActivateAbility));
    assert!(activated(&[&IRONWORKS], &[&GREEN], &CRAFTING));
    assert!(!activated(&[&IRONWORKS], &[&BEAR], &CRAFTING));
    // Not where the permanent that leaves is the one whose {T} the cost has.
    let mut g = holding(&[&IRONWORKS, &FOREST, &FOREST], &[]);
    let id = put(&mut g, &ITSELF);
    hold(&mut g, id, &GREEN, YOU);
    assert!(!priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id)));
    assert!(activated(&[&IRONWORKS], &[&GREEN], &ITSELF));
}

/// CR 601.2b by way of 602.2b: an X that counts what is tapped or sacrificed is announced before the mana is made, up to what could be
/// there by then.
#[test]
fn what_came_back_counts_for_the_x_announced() {
    let most = |held: &[&'static CardDef], of: &'static CardDef| {
        let mut g = holding(&[&IRONWORKS], held);
        let id = if of.types.has(CardType::Sorcery) { put_in(&mut g, of, Zone::hand(YOU)) } else { put(&mut g, of) };
        g.run();
        let option = match &g.pending().expect("priority").kind {
            RequestKind::Priority { options } => options.iter().find(|o| o.source == Some(id)).cloned(),
            other => panic!("unexpected {other:?}"),
        };
        let r = g.pending().cloned().expect("priority");
        g.answer(r.id, r.player, Answer::Act(Action::of(&option.expect("offered")))).expect("activated");
        let mut x = 0;
        loop {
            g.run();
            let r = g.pending().cloned().expect("X");
            let RequestKind::PayCosts { options, announcing: true, .. } = &r.kind else { panic!("unexpected {:?}", r.kind) };
            let Some(more) = options.iter().find(|o| o.kind == ActionKind::IncreaseX) else { return x };
            g.answer(r.id, r.player, Answer::Act(Action::of(more))).expect("one more");
            x += 1;
        }
    };
    assert_eq!(most(&[&BEAR, &BEAR], &TAPPING_X), 2);
    assert_eq!(most(&[&FOREST], &TAPPING_X), 0);
    // X of a spell: the creatures that came back.
    assert_eq!(most(&[&BEAR, &BEAR, &BEAR], &SACRIFICING_X), 3);
    assert_eq!(most(&[&FOREST], &SACRIFICING_X), 0);
    assert_eq!(most(&[&GREEN, &KNIGHT, &BEAR], &MEASURING), 2);
    // The targets X allows, and what they make the spell cost (CR 601.2c, 601.2f).
    let bargained = |held: &'static CardDef| {
        let mut g = holding(&[&IRONWORKS], &[held]);
        put_for(&mut g, &BEAR, THEM);
        let id = put_in(&mut g, &BARGAIN, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.kind == ActionKind::CastSpell)
    };
    assert!(bargained(&BEAR) && !bargained(&FOREST));
}

/// What can't be told is offered, for the payment to judge: a cost that takes two permanents at once, one of them the holder.
#[test]
fn a_sacrifice_that_can_not_be_told_is_offered() {
    assert!(cast(&[&PAIR, &CAGE, &FOREST], &[], &ORDER).is_none());
    let (mut g, _) = board(&[&PAIR, &BEAR], &[&FOREST]);
    let id = put_in(&mut g, &ORDER, Zone::hand(YOU));
    assert!(priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.kind == ActionKind::CastSpell));
}

/// CR 605.1a, 105.3, 122.1, 119.3: what a mana ability does beside adding mana: a creature that has become green is sacrificed for
/// Natural Order, one with a counter for what asks for one, and one that is larger for the life gained.
#[test]
fn what_a_mana_ability_makes_of_a_permanent_pays() {
    assert!(cast(&[&FOREST, &TURNING], &[], &ORDER_OF_ONE).is_some());
    // Nor with the {1} it would take.
    assert!(cast(&[&TURNING], &[], &ORDER_OF_ONE).is_none());
    assert!(cast(&[&CHARGING], &[], &CHARGED).is_some());
    assert!(cast(&[&RING], &[], &CHARGED).is_none());
    assert!(cast(&[&HENGE, &HEALTHY], &[], &MIGHT).is_some());
    assert!(cast(&[&RING, &HEALTHY], &[], &MIGHT).is_none());
    // Two in turn: the life of both.
    let two = |of: &'static CardDef| {
        let mut g = holding(&[&HENGE, of, &HEALTHY], &[]);
        g.state.update_player(YOU, |p| p.life = 17);
        let id = put_in(&mut g, &MIGHT, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.kind == ActionKind::CastSpell)
    };
    assert!(two(&HENGE) && !two(&RING));
}

/// CR 604.1, 613.1: what a permanent is, where that hangs on what is there: one tapped for mana, a -1/-0 that ends, cards a
/// sacrifice puts into the graveyard, its own effect's among them, and no other creature left.
#[test]
fn what_a_permanent_is_by_then_pays() {
    assert!(cast(&[&BASKING], &[], &MIGHT).is_some());
    assert!(cast(&[&FOREST, &HEALTHY], &[], &MIGHT).is_none());
    assert!(cast(&[&ALTAR, &WEAKENING, &MIGHTY], &[], &MIGHT).is_some());
    assert!(cast(&[&FOREST, &WEAKENING, &MIGHTY], &[], &MIGHT).is_none());
    assert!(cast(&[&GROWING, &IRONWORKS, &RING, &BEAR], &[], &MIGHT).is_some());
    assert!(cast(&[&GROWING, &IRONWORKS, &FOREST, &BEAR], &[], &MIGHT).is_none());
    assert!(cast(&[&GROWING, &MINE, &BEAR], &[], &MIGHT).is_some());
    assert!(cast(&[&ALTAR, &SOLITARY, &BEAR, &GREEN], &[], &MIGHT).is_some());
    assert!(cast(&[&IRONWORKS, &RING, &SOLITARY, &BEAR], &[], &MIGHT).is_none());
    // Only the one of them gone, though every one could be; and after the life that is gained.
    assert!(cast(&[&GROWING, &ALTAR, &WEAKENING, &STRONG], &[], &MIGHT).is_some());
    assert!(cast(&[&HENGE, &ALTAR, &WEAKENING, &HEALTHY], &[], &MIGHT).is_some());
    assert!(cast(&[&HENGE, &WEAKENING, &HEALTHY], &[], &MIGHT).is_none());
}

/// CR 601.2g-h: of two permanents that read the board, one may want more of the others gone, or tapped, and the other fewer: what
/// pays is neither all of them nor any alone.
#[test]
fn some_of_the_permanents_gone_or_tapped_pay() {
    // Two of the four artifacts sacrificed leave two, and two cards in the graveyard.
    assert!(cast(&[&IRONWORKS, &COUNTING, &BURYING, &RING, &PETAL, &HENGE, &CHARGING], &[], &GREATER_MIGHT).is_some());
    // Of three, no number does.
    assert!(cast(&[&IRONWORKS, &COUNTING, &BURYING, &RING, &HENGE, &CHARGING], &[], &GREATER_MIGHT).is_none());
    // What takes one permanent takes no second.
    assert!(cast(&[&TOWER, &BURYING, &STRONG, &BEAR, &ELVES], &[], &GREATER_MIGHT).is_none());
    assert!(cast(&[&TOWER, &TOWER, &BURYING, &STRONG, &BEAR, &ELVES], &[], &GREATER_MIGHT).is_some());
    // The land tapped, and not the Advocate, which the Drum could tap too.
    assert!(cast(&[&FOREST, &DRUM, &ADVOCATE, &GRAPPLER], &[], &GREATER_MIGHT).is_some());
    assert!(cast(&[&RING, &DRUM, &FOREST, &GRAPPLER], &[], &GREATER_MIGHT).is_none());
    // What can be taken only once another has left, or once it has become green.
    assert!(cast(&[&TOWER, &PICKY, &LONELY, &WEAKENING, &STRONG], &[], &GREATER_MIGHT).is_some());
    assert!(cast(&[&TOWER, &PICKY, &LONELY, &WEAKENING, &BEAR], &[], &GREATER_MIGHT).is_none());
    assert!(cast(&[&GREEN_ALTAR, &FOREST, &SOLITARY, &TURNING], &[], &MIGHT).is_some());
    assert!(cast(&[&GREEN_ALTAR, &FOREST, &SOLITARY, &BEAR], &[], &MIGHT).is_none());
    // One gone, and the life paid for the mana.
    assert!(cast(&[&CONFLUENCE, &TOWER, &WEAKENING, &WOUNDED], &[], &GREATER_MIGHT).is_some());
    assert!(cast(&[&FOREST, &TOWER, &WEAKENING, &WOUNDED], &[], &GREATER_MIGHT).is_none());
    // Eight that could each be gone or not are more boards than are made: left to the payment.
    let many = [&RING, &PETAL, &HENGE, &CHARGING, &CHEAPER, &ITSELF, &CRAFTING, &ARTIFACT_ALTAR];
    let defs: Vec<&'static CardDef> = [&IRONWORKS, &BURYING].into_iter().chain(many).collect();
    let before = crate::advice_copies();
    assert!(cast(&defs, &[], &GREATER_MIGHT).is_some());
    assert!(crate::advice_copies() - before < 10);
}

/// CR 601.2g-h, 613.4c: the -1/-1 counters that a mana ability's cost removes are gone by then, and the cards that one discards.
#[test]
fn what_a_mana_abilitys_cost_changes_pays() {
    let with = |def: &'static CardDef, counters: i32, more: &[&'static CardDef], spell: &'static CardDef| {
        let mut g = holding(more, &[]);
        let id = put(&mut g, def);
        cantrip_api::Game::add_counters_by(&mut cx(&mut g), YOU, id, CounterKind::MinusOne, counters);
        let spell = put_in(&mut g, spell, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell)
    };
    assert!(with(&INITIATE, 1, &[], &MIGHT));
    assert!(!with(&INITIATE, 2, &[], &MIGHT));
    assert!(!with(&INITIATE, 1, &[&FOREST], &GREATER_MIGHT));
    assert!(with(&HOARDER, 2, &[], &GREATER_MIGHT));
    let discarding = |reads: &'static CardDef| {
        let mut g = holding(&[&SKIRGE, reads, &BEAR], &[]);
        let spell = put_in(&mut g, &MIGHT, Zone::hand(YOU));
        put_in(&mut g, &FILLER, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell)
    };
    assert!(discarding(&GROWING) && !discarding(&WEAKENING));
    // Cards drawn, or exiled from the hand, and as many counters as their controller chooses: left to the payment.
    assert!(cast(&[&SPHERE, &HELLBENT], &[], &MIGHT).is_some());
    assert!(cast(&[&SPHERE, &BEAR], &[], &MIGHT).is_none());
    let mut g = holding(&[&HELLBENT], &[]);
    put_in(&mut g, &GUIDE, Zone::hand(YOU));
    let spell = put_in(&mut g, &MIGHT, Zone::hand(YOU));
    assert!(priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell));
    assert!(cast(&[&HARUSPEX], &[], &MIGHT).is_some());
}

/// CR 605.3a, 602.2b: a mana ability whose cost has both mana and a creature to sacrifice (Transmogrant Altar) is judged as any other
/// ability, and what is paid with its mana too: the creature may be one that only comes back for the mana of its {B}.
#[test]
fn what_came_back_is_sacrificed_for_a_mana_ability() {
    assert!(activated(&[&IRONWORKS, &SWAMP], &[&BEAR], &TRANSMOGRANT));
    assert!(!activated(&[&IRONWORKS, &SWAMP], &[&FOREST], &TRANSMOGRANT));
    assert!(!activated(&[&IRONWORKS, &FOREST], &[&BEAR], &TRANSMOGRANT));
    // The same of the creature a static ability adds to what it costs, where it has mana to pay (CR 118.8).
    assert!(activated(&[&IRONWORKS, &ASKING_MANA], &[&BEAR], &STAINED) && !activated(&[&IRONWORKS, &ASKING_MANA], &[&BEAR], &SWAMP));
    assert!(!activated(&[&IRONWORKS, &ASKING_MANA], &[&FOREST], &STAINED));
    // {C}{C} for the holder and {C}{C}{C} for the creature.
    let five = |held: &'static CardDef| cast(&[&IRONWORKS, &SWAMP, &TRANSMOGRANT, &CHEAPER], &[held], &ASSISTED_SEVEN).is_some();
    assert!(five(&BEAR) && !five(&FOREST));
}

/// CR 601.2g: what a mana ability changes itself, where it could be activated only once a creature had left, where it is its source that
/// something lasts for, as often as it could be, and one of two that tap the same permanent.
#[test]
fn what_a_mana_ability_could_do_by_then_pays() {
    assert!(cast(&[&ALTAR, &BEAR, &CHARGING_ALONE], &[], &CHARGED).is_some());
    assert!(cast(&[&FOREST, &BEAR, &CHARGING_ALONE], &[], &CHARGED).is_none());
    let mut g = holding(&[&IRONWORKS], &[]);
    let henge = put(&mut g, &HENGE);
    hold(&mut g, henge, &HEALTHY, YOU);
    let spell = put_in(&mut g, &MIGHT, Zone::hand(YOU));
    assert!(priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell));
    let mut g = holding(&[&HEALING, &FOREST, &HEALTHY], &[]);
    g.state.update_player(YOU, |p| p.life = 18);
    let spell = put_in(&mut g, &MIGHT, Zone::hand(YOU));
    assert!(priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell));
    assert!(cast(&[&TWO_WAYS, &FOREST], &[], &TWO_WANTS).is_none());
    assert!(cast(&[&TWO_WAYS, &FOREST], &[], &MIGHT).is_some() && cast(&[&TWO_WAYS, &FOREST], &[], &CHARGED).is_some());
}

/// Nothing is copied for a cost refused on a board where no mana ability could change what is there.
#[test]
fn a_board_with_nothing_to_change_costs_no_copy() {
    let copies = |defs: &[&'static CardDef]| {
        let mut g = holding(defs, &[]);
        put_in(&mut g, &ORDER, Zone::hand(YOU));
        let before = crate::advice_copies();
        assert!(!priority_options(&mut cx(&mut g), YOU).iter().any(|o| o.kind == ActionKind::CastSpell));
        crate::advice_copies() - before
    };
    assert_eq!(copies(&[&FOREST, &RING, &PETAL, &BEAR, &ALTAR, &IRONWORKS, &HENGE]), 0);
    // Where something is read of what is tapped, one for each set of what could be for mana: of two Forests, one or both.
    assert_eq!(copies(&[&FOREST, &SOLITARY, &HEALTHY, &BASKING, &RING]), 1 + 7);
    assert_eq!(copies(&[&FOREST, &SOLITARY, &HEALTHY, &BASKING, &FOREST]), 1 + 5);
}

/// A card in the hand holds nothing back there, whatever it would do on the battlefield.
#[test]
fn a_card_in_the_hand_is_no_board_to_look_at() {
    let copies = |held: &'static CardDef| {
        let (mut g, _) = with_cards(&[&SKIRGE, &OUPHE, &RING, &ALTAR], &[held], &[]);
        let before = crate::advice_copies();
        available(&cx(&mut g), YOU);
        crate::advice_copies() - before
    };
    assert!(copies(&FOREST) > 0);
    assert_eq!(copies(&OUPHE), copies(&FOREST));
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

    /// What tells one position of the search from another: the pool, the life, and each object in the zones that matter, with what an
    /// effect has made of one on the battlefield.
    type Key = (ManaPool, i32, Vec<(u32, bool, u8, (u32, i32))>);
    fn key(g: &Game, player: PlayerId) -> Key {
        let s = &g.state;
        let made = |id: ObjectId| (g.chars(id).colors.iter().map(|c| 1 << c as u32).sum(), s.obj(id).counters(CounterKind::Charge));
        let mut objects: Vec<_> = s
            .battlefield()
            .iter()
            .map(|&id| (s.obj(id).card.0.into(), s.obj(id).tapped, u8::from(s.obj(id).controlled_since > 0) + 2 * s.obj(id).controller.0, made(id)))
            .collect();
        for (n, zone) in [Zone::graveyard(YOU), Zone::exile(YOU), Zone::hand(YOU), Zone::graveyard(THEM), Zone::exile(THEM)].into_iter().enumerate() {
            objects.extend(s.zone(zone).iter().map(|&id| (s.obj(id).card.0.into(), false, 4 + n as u8, (0, 0))));
        }
        objects.sort_unstable();
        (s.player(player).pool, s.player(player).life, objects)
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
    let outlets: [&'static CardDef; 8] = [&ALTAR, &IRONWORKS, &TOWER, &TAKING, &RETURNING, &EXILING, &RETURNING_EACH, &CHAINING];
    let others: [&'static CardDef; 18] =
        [&RING, &PETAL, &ELVES, &BEAR, &DRUM, &OUPHE, &TAXING, &SILENCING, &GIVING, &DIGNITARY, &OOZE, &TOWER, &ALTAR, &MINE, &TENDER, &NOVELIST, &ELDRAZI, &EXILING];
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
                    // A third of those with what exiles or returns a creature each time.
                    if o >= 5 && (i + 2 * j + o + h) % 3 != 0 {
                        continue;
                    }
                    // What KI-108 says of a board as it is: a permanent two abilities could take is told apart only where taking it is
                    // all either costs, and one tapped for a cost's mana and then sacrificed may pay that cost with the sacrifice's.
                    let are = |of: &[&CardDef]| defs.iter().filter(|d| of.iter().any(|o| o.name == d.name)).count();
                    let shared = are(&[&TOWER, &TAKING, &RETURNING]) > 0 && are(&[&ALTAR, &IRONWORKS, &TOWER, &TAKING, &RETURNING, &EXILING, &RETURNING_EACH, &CHAINING]) > 1
                        || are(&[&TAXING]) > 0 && are(&[&IRONWORKS]) > 0
                        // And two abilities paid for from a graveyard may share a card (KI-108).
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

/// The same of what a spell's cost sacrifices beside its mana: wherever some order of the activations leaves both the mana and the
/// creatures, the spell is offered. (Offered besides may be one whose creature is sacrificed for the mana too, KI-108.)
#[test]
fn every_small_board_is_judged_as_it_plays_for_a_sacrifice() {
    let outlets: [&'static CardDef; 4] = [&ALTAR, &IRONWORKS, &TOWER, &RETURNING];
    let others: [&'static CardDef; 14] =
        [&RING, &FOREST, &BEAR, &GREEN, &MIGHTY, &WEAKENING, &TURNING, &CHARGING, &HENGE, &HEALTHY, &BASKING, &SOLITARY, &GROWING, &MINE];
    let held: [&[&'static CardDef]; 4] = [&[], &[&GREEN], &[&MIGHTY], &[&TURNING]];
    let spells: [(&'static CardDef, ObjectFilter, usize); 6] = [
        (&ORDER, is_green_creature, 1),
        (&ORDER_OF_ONE, is_green_creature, 1),
        (&TWO_OF_THEM, is_creature, 2),
        (&MIGHT, has_power_two, 1),
        (&CHARGED, has_counter, 1),
        (&ONE_OR_MORE, is_creature, 1),
    ];
    let (mut payable, mut later, mut boards, mut over) = (0, 0, 0, Vec::new());
    for (o, &outlet) in outlets.iter().enumerate() {
        for i in 0..others.len() {
            for j in i..others.len() {
                for (h, held) in held.iter().enumerate() {
                    // A quarter of the boards.
                    if (i + j + o + h) % 4 != 0 {
                        continue;
                    }
                    let defs = [outlet, others[i], others[j]];
                    let (g, source) = board(&defs, held);
                    let there = |g: &Game, filter: ObjectFilter| {
                        let mut g = g.clone();
                        let cx = cx(&mut g);
                        let asker = Asker { instance: None, source, controller: YOU, by: None, spell: false };
                        cx.permanents_of(YOU).into_iter().filter(|&id| filter(&cx, &asker, id)).count()
                    };
                    let positions = played::positions(g.clone(), YOU);
                    boards += 1;
                    for (spell, filter, count) in spells {
                        let pays = positions.iter().any(|g| played::pays(&g.state.player(YOU).pool.0, &spell.cost) && there(g, filter) >= count);
                        let mut g = g.clone();
                        let now = there(&g, filter) >= count;
                        let cast = put_in(&mut g, spell, Zone::hand(YOU));
                        let offered = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(cast) && o.kind == ActionKind::CastSpell);
                        let names = || defs.iter().chain(held.iter()).map(|d| d.name).collect::<Vec<_>>();
                        assert!(offered || !pays, "{:?}: {} can be paid, and is refused", names(), spell.name);
                        payable += usize::from(pays);
                        later += usize::from(pays && !now);
                        if offered && !pays && !now {
                            over.push(format!("{:?}: {}", names(), spell.name));
                        }
                    }
                }
            }
        }
    }
    assert!(over.len() < later / 20, "{} offered that can't be paid, of {later} payable only by then: {over:#?}", over.len());
    assert!(boards > 400 && payable > 1_000 && later > 500, "{boards} boards, {payable} payable, {later} only by then");
}

/// The same of boards on which two permanents read what is there in opposite directions, of every set of two others, or of three where
/// one ability takes or taps them (of more, the orders to play are too many for what they show).
#[test]
fn every_board_read_two_ways_is_judged_as_it_plays() {
    let readers: [(&[&'static CardDef], &[&'static CardDef]); 4] = [
        (&[&COUNTING, &BURYING], &[&IRONWORKS]),
        (&[&GRAPPLER, &ADVOCATE], &[&DRUM]),
        (&[&GRAPPLER, &ADVOCATE], &[&ALTAR, &FOREST]),
        (&[&COUNTING, &GROWING, &WEAKENING], &[&ALTAR, &IRONWORKS]),
    ];
    let others: [&'static CardDef; 8] = [&RING, &PETAL, &FOREST, &BEAR, &HENGE, &CHARGING, &BASKING, &MINE];
    let (mut payable, mut later, mut over) = (0, 0, Vec::new());
    for (both, outlets) in readers {
        let most = if outlets.len() == 1 { 3 } else { 2 };
        for picked in (0..1usize << others.len()).filter(|picked| (2..=most).contains(&picked.count_ones())) {
            let defs: Vec<&'static CardDef> = both.iter().chain(outlets).copied().chain(others.iter().enumerate().filter(|(i, _)| picked >> i & 1 == 1).map(|(_, &d)| d)).collect();
            let (g, source) = board(&defs, &[]);
            let there = |g: &Game, filter: ObjectFilter| {
                let mut g = g.clone();
                let cx = cx(&mut g);
                let asker = Asker { instance: None, source, controller: YOU, by: None, spell: false };
                cx.permanents_of(YOU).into_iter().any(|id| filter(&cx, &asker, id))
            };
            let positions = played::positions(g.clone(), YOU);
            for (spell, filter) in [(&MIGHT, has_power_two as ObjectFilter), (&GREATER_MIGHT, has_power_three)] {
                let pays = positions.iter().any(|g| played::pays(&g.state.player(YOU).pool.0, &spell.cost) && there(g, filter));
                let mut g = g.clone();
                let now = there(&g, filter);
                let cast = put_in(&mut g, spell, Zone::hand(YOU));
                let offered = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(cast) && o.kind == ActionKind::CastSpell);
                let names = || defs.iter().map(|d| d.name).collect::<Vec<_>>();
                assert!(offered || !pays, "{:?}: {} can be paid, and is refused", names(), spell.name);
                payable += usize::from(pays);
                later += usize::from(pays && !now);
                if offered && !pays && !now {
                    over.push(format!("{:?}: {}", names(), spell.name));
                }
            }
        }
    }
    assert!(over.is_empty(), "{} offered that can't be paid: {over:#?}", over.len());
    assert!(payable > 300 && later > 140, "{payable} payable, {later} only by then");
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

/// `board`, with cards in the player's hand and graveyard.
fn with_cards(defs: &[&'static CardDef], hand: &[&'static CardDef], graveyard: &[&'static CardDef]) -> (Game, ObjectId) {
    let (mut g, source) = board(defs, &[]);
    for (cards, zone) in [(hand, Zone::hand(YOU)), (graveyard, Zone::graveyard(YOU))] {
        for &def in cards {
            put_in(&mut g, def, zone);
        }
    }
    (g, source)
}

#[track_caller]
fn judged_with(defs: &[&'static CardDef], hand: &[&'static CardDef], graveyard: &[&'static CardDef], yes: &[&str], no: &[&str]) {
    let (mut g, source) = with_cards(defs, hand, graveyard);
    judge(&mut g, source, yes, no);
}

/// CR 602.2, 601.2g: a mana ability without {T} that takes a card is activated once for each card there is (Skirge Familiar,
/// Cadaverous Bloom, Titans' Nest), and each card is taken once, whichever of them takes it.
#[test]
fn each_card_is_one_activation_of_what_takes_it() {
    judged_with(&[&SKIRGE], &[&BEAR, &FOREST, &BEAR], &[], &["{B}{B}{B}"], &["{B}{B}{B}{1}"]);
    judged_with(&[&SKIRGE], &[], &[&BEAR], &[], &["{1}"]);
    judged_with(&[&BLOOM], &[&BEAR, &FOREST], &[], &["{B}{B}{B}{B}"], &["{5}"]);
    judged_with(&[&NEST], &[&BEAR], &[&BEAR, &FOREST], &["{G}{G}"], &["{3}"]);
    judged_with(&[&SKIRGE, &SKIRGE], &[&BEAR, &FOREST], &[], &["{B}{B}"], &["{3}"]);
    judged_with(&[&SKIRGE, &BLOOM], &[&BEAR, &FOREST], &[], &["{4}"], &["{5}"]);
    judged_with(&[&FANG], &[&BEAR, &FOREST, &ELVES], &[], &["{R}{R}"], &["{3}"]);
    // A card with a mana ability of its own is taken for that or for another's.
    judged_with(&[&SKIRGE], &[&GUIDE], &[], &["{G}", "{B}"], &["{2}"]);
    judged_with(&[&SKIRGE, &TENDER], &[&GUIDE], &[], &["{G}", "{B}{G}"], &["{3}", "{G}{G}"]);
}

/// CR 400.2: which card a mana ability mills or draws nobody knows, so what it could be taken for is left to the payment.
#[test]
fn a_card_milled_for_mana_may_be_taken_for_the_next() {
    let unknown = |defs: &[&'static CardDef], hand: &[&'static CardDef]| {
        let (mut g, source) = with_cards(defs, hand, &[]);
        can_afford(&cx(&mut g), YOU, source, &mana("{9}{W}{W}"))
    };
    assert!(unknown(&[&MILLING, &TENDER], &[]));
    assert!(!unknown(&[&MILLING, &FOREST, &ALTAR], &[&BEAR]));
    // What discards several cards at once is not worked out either.
    assert!(unknown(&[&TWO_CARDS, &TENDER], &[&BEAR, &FOREST]));
    assert!(!unknown(&[&TWO_CARDS, &FOREST], &[&BEAR, &FOREST]));
    judged_with(&[&TWO_CARDS], &[&BEAR, &FOREST], &[], &["{R}"], &["{2}"]);
}

/// CR 601.2a, 602.2a: the card being cast is in no hand to be discarded, and no more is one whose own ability is activated.
#[test]
fn the_card_being_cast_is_not_taken_for_its_mana() {
    let offered = |defs: &[&'static CardDef], beside: &[&'static CardDef]| {
        let (mut g, _) = with_cards(defs, beside, &[]);
        let spell = put_in(&mut g, &PLAIN, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(spell) && o.kind == ActionKind::CastSpell)
    };
    assert!(offered(&[&SKIRGE], &[&FOREST, &FOREST]));
    assert!(!offered(&[&SKIRGE], &[&FOREST]));
    assert!(offered(&[&BLOOM], &[&FOREST]));
    assert!(!offered(&[&BLOOM], &[]));
    assert!(!offered(&[&SKIRGE, &NEST], &[]));
    assert!(offered(&[&SKIRGE, &NEST], &[&FOREST]));
    assert!(offered(&[&WITCH, &SWAMP], &[&FOREST]));
    assert!(!offered(&[&WITCH, &SWAMP], &[]));
    let activated = |defs: &[&'static CardDef], hand: &[&'static CardDef], graveyard: &[&'static CardDef]| {
        let (mut g, _) = with_cards(defs, hand, graveyard);
        let cards: Vec<ObjectId> = [Zone::hand(YOU), Zone::graveyard(YOU)].iter().flat_map(|&zone| g.state.zone(zone).to_vec()).collect();
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source.is_some_and(|id| cards.contains(&id)) && o.kind == ActionKind::ActivateAbility)
    };
    assert!(activated(&[&SKIRGE], &[&CYCLING, &FOREST, &FOREST], &[]));
    assert!(!activated(&[&SKIRGE], &[&CYCLING, &FOREST], &[]));
    assert!(activated(&[&NEST], &[], &[&CYCLING, &FOREST, &FOREST]));
    assert!(!activated(&[&NEST], &[], &[&CYCLING, &FOREST]));
}

/// CR 601.2g: a card discarded for mana is in the graveyard for what exiles one, meets a condition there, or lends its abilities.
#[test]
fn a_card_discarded_for_mana_is_in_the_graveyard_for_the_next() {
    judged_with(&[&SKIRGE, &TENDER], &[&BEAR], &[], &["{B}{G}"], &["{3}"]);
    judged_with(&[&SKIRGE, &NEST], &[&BEAR, &FOREST], &[], &["{B}{B}{G}{G}"], &["{5}"]);
    judged_with(&[&SKIRGE, &NEST], &[&BEAR, &BEAR], &[&FOREST], &["{B}{B}{G}{G}{G}"], &["{6}"]);
    judged_with(&[&WITCH, &SWAMP, &TENDER], &[&BEAR], &[], &["{B}{B}{B}{G}"], &["{5}"]);
    judged_with(&[&WITCH, &NEST], &[&BEAR], &[], &[], &["{B}", "{2}"]);
    // The Apprentice and the card it discards: one for each.
    judged_with(&[&APPRENTICE, &NEST], &[&FOREST], &[], &["{B}{B}{B}{G}{G}"], &["{6}"]);
    // Exiled, it is not.
    judged_with(&[&BLOOM, &TENDER], &[&BEAR], &[], &["{B}{B}"], &["{3}"]);
    judged_with(&[&SKIRGE, &BLOOM, &TENDER], &[&BEAR], &[], &["{B}{G}", "{B}{B}"], &["{3}"]);
    judged_with(&[&SKIRGE, &TENDER, &RESTING], &[&BEAR], &[], &["{B}"], &["{2}"]);
    judged_with(&[&ALTAR, &NEST, &BEAR], &[], &[], &["{2}{G}"], &["{4}"]);
}

/// Each board of two of these that take cards and one other permanent, with up to three cards in the hand and two in the graveyard:
/// what some order of the activations pays is judged payable, and nothing more but for what KI-108 tells.
#[test]
fn every_small_hand_is_judged_as_it_plays() {
    let takers: [&'static CardDef; 6] = [&SKIRGE, &BLOOM, &NEST, &WITCH, &APPRENTICE, &TENDER];
    let others: [&'static CardDef; 7] = [&SWAMP, &DIGNITARY, &OOZE, &ALTAR, &PETAL, &RESTING, &BEAR];
    let hands: [&[&'static CardDef]; 5] = [&[], &[&BEAR], &[&FOREST, &BEAR], &[&ELVES, &BEAR], &[&BEAR, &BEAR, &FOREST]];
    let graveyards: [&[&'static CardDef]; 3] = [&[], &[&FOREST], &[&BEAR, &FOREST]];
    let costs: Vec<ManaCost> = ["", "{B}", "{G}", "{B}{G}", "{B}{B}", "{G}{G}", "{B}{B}{G}{G}", "{C}{C}"]
        .iter()
        .flat_map(|colored| (0..=9).map(move |generic| if generic == 0 { colored.to_string() } else { format!("{colored}{{{generic}}}") }))
        .filter(|text| !text.is_empty())
        .map(|text| mana(Box::leak(text.into_boxed_str())))
        .collect();
    let (mut payable, mut over) = (0, Vec::new());
    for (i, &one) in takers.iter().enumerate() {
        for (j, &two) in takers.iter().enumerate().skip(i) {
            for (o, &other) in others.iter().enumerate() {
                for (h, hand) in hands.into_iter().enumerate() {
                    for (y, graveyard) in graveyards.into_iter().enumerate() {
                        // Half of the boards.
                        if (i + j + o + h + y) % 2 != 0 {
                            continue;
                        }
                        let defs = [one, two, other];
                        let (mut g, source) = with_cards(&defs, hand, graveyard);
                        let pools = played::pools(g.clone());
                        let names: Vec<Vec<&str>> = [&defs[..], hand, graveyard].iter().map(|cards| cards.iter().map(|d| d.name).collect()).collect();
                        // What KI-108 says: a card is shared with an ability that asks more for its mana than that card, what its discard
                        // lets be made is judged though that mana could not be paid, and a few cards of which none lets anything be
                        // made alone are judged as in both zones.
                        let are = |of: &[&CardDef]| defs.iter().filter(|d| of.iter().any(|o| o.name == d.name)).count();
                        let shared = are(&[&WITCH, &APPRENTICE]) > 0 && are(&[&SKIRGE, &BLOOM, &WITCH, &APPRENTICE]) > 1
                            || are(&[&TENDER]) > 0 && are(&[&TENDER, &NEST]) > 1
                            || are(&[&WITCH]) > 0 && are(&[&SWAMP]) == 0
                            || are(&[&RESTING]) > 0
                            // And more than 40 boards are not looked at.
                            || are(&[&NEST]) > 0 && are(&[&PETAL]) > 0 && (are(&[&APPRENTICE]) > 0 || hand.len() > 2);
                        for cost in &costs {
                            let pays = pools.iter().any(|pool| played::pays(pool, cost));
                            let judged = can_afford(&cx(&mut g), YOU, source, cost);
                            assert!(judged || !pays, "{names:?}: {cost:?} can be paid, and is refused");
                            payable += usize::from(pays);
                            if judged && !pays && !shared {
                                over.push(format!("{names:?}: {:?} and {}", cost.symbols, cost.generic));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(over.is_empty(), "{} offered that can't be paid, the first {:#?}", over.len(), &over[..over.len().min(40)]);
    assert!(payable > 10_000, "{payable} payable");
}

/// CR 609.4b, 611.3a, 601.2g: what lets mana be spent as though it were of any color may be back by the time it is spent - for an
/// activation, for one with an X, for a mana ability with a cost of its own, and for a spell.
#[test]
fn what_came_back_lets_mana_be_spent_as_any() {
    assert!(activated(&[&IRONWORKS], &[&SPENDING], &WHELP));
    assert!(!activated(&[&IRONWORKS], &[&RING], &WHELP));
    assert!(!activated(&[&ALTAR, &FOREST], &[&SPENDING], &WHELP), "nothing to sacrifice but the Whelp");
    assert!(!activated(&[&IRONWORKS], &[&SPENDING], &FREE));
    // {C}{C} of the holder, spent by what came back: {R} and one for X.
    let most = |defs: &[&'static CardDef], held: &[&'static CardDef]| {
        let mut g = holding(defs, held);
        let id = put(&mut g, &X_WHELP);
        g.run();
        let r = g.pending().cloned().expect("a question");
        let RequestKind::Priority { options } = &r.kind else { panic!("{:?}", r.kind) };
        let option = options.iter().find(|o| o.source == Some(id) && o.kind == ActionKind::ActivateAbility)?;
        g.answer(r.id, r.player, Answer::Act(Action::of(option))).expect("a legal answer");
        g.run();
        let RequestKind::PayCosts { source, announcing: true, x_cost, least, most, .. } = &g.pending().expect("a question").kind else { panic!("{:?}", g.pending()) };
        most_affordable_x(&Advice::new(&g), YOU, *source, x_cost.as_deref().expect("an X paid in mana"), *least, *most)
    };
    assert_eq!(most(&[&IRONWORKS], &[&SPENDING]), Some(1));
    assert_eq!(most(&[&IRONWORKS, &FOREST], &[&SPENDING]), Some(2));
    assert_eq!(most(&[&IRONWORKS, &FOREST], &[&FOREST]), None);
    // The {R} of the Signet's own cost.
    assert!(cast(&[&IRONWORKS, &SIGNET], &[&SPENDING], &RED).is_none());
    assert!(activated(&[&IRONWORKS], &[&SPENDING], &SIGNET));
    assert!(!activated(&[&IRONWORKS], &[&RING], &SIGNET));
    assert!(cast(&[&IRONWORKS], &[&SPENDING_SPELLS], &RED).is_some());
    assert!(cast(&[&IRONWORKS], &[&SPENDING], &RED).is_none());
}

/// "Cast a card from your hand if able", of one that is all of it.
static COMMANDING: CardDef = card(
    "Later Commanding",
    ENCHANTMENT,
    &[ability(Cost::NONE, |g, item| {
        let card = g.state().zone(Zone::hand(item.controller)).first().copied();
        card.map_or(Ok(()), |card| g.cast_during_resolution_as(card, CastTerms { if_able: true, ..CastTerms::default() }).map(|_| ()))
    }, "Cast a card from your hand if able.")],
);

/// The same of a cast that has to be made if able (CR 608.2g): it is not given up before the mana abilities that bring what lets its
/// mana be spent so are activated.
#[test]
fn what_came_back_pays_for_a_cast_that_must_be_made() {
    for (held, pays) in [(&SPENDING_SPELLS, true), (&SPENDING, false)] {
        let (mut g, _) = board(&[&IRONWORKS], &[held]);
        let command = put(&mut g, &COMMANDING);
        let spell = put_in(&mut g, &RED, Zone::hand(YOU));
        let mut activated = false;
        for _ in 0..30 {
            g.run();
            let r = g.pending().cloned().expect("a question");
            let answer = match &r.kind {
                RequestKind::Priority { options } if !activated => {
                    activated = true;
                    Answer::Act(Action::of(options.iter().find(|o| o.source == Some(command)).expect("a free ability")))
                }
                RequestKind::Priority { .. } if g.state.stack.is_empty() || !g.state.obj(spell).zone.is(ZoneKind::Hand) => break,
                RequestKind::Priority { .. } => Answer::Pass,
                RequestKind::PayCosts { options, .. } => {
                    let way = [ActionKind::AssignMana, ActionKind::ConfirmCasting, ActionKind::ActivateAbility].into_iter().find_map(|kind| options.iter().find(|o| o.kind == kind));
                    let way = way.expect("a way to pay");
                    Answer::Act(Action { targets: way.target_candidates.iter().take(1).copied().collect(), ..Action::of(way) })
                }
                other => panic!("unexpected {other:?}"),
            };
            g.answer(r.id, r.player, answer).expect("a legal answer");
        }
        assert_eq!(!g.state.zone(Zone::hand(YOU)).contains(&spell), pays, "{}", held.name);
    }
}

/// CR 601.2h, 107.4f: life pays for a symbol by what is there as the cost is paid.
#[test]
fn what_came_back_lets_life_be_paid() {
    assert!(cast(&[&IRONWORKS], &[&BLEEDING], &BLACK).is_some());
    assert!(cast(&[&IRONWORKS], &[&BLEEDING_ENCHANTMENT], &BLACK).is_some());
    assert!(cast(&[&IRONWORKS], &[&SPENDING], &BLACK).is_none());
}

/// CR 106.6, 105.2: mana for colorless spells pays for one that is no other color once what paints it has been sacrificed; and
/// what makes a spell a Spirit may be back by then.
#[test]
fn a_spell_is_judged_as_what_it_is_by_then() {
    assert!(cast(&[&IRONWORKS, &PAINTING, &TEMPLE], &[], &ELDRAZI).is_some());
    assert!(cast(&[&ALTAR, &PAINTING, &TEMPLE, &BEAR], &[], &ELDRAZI).is_none(), "the Altar takes no artifact");
    assert!(cast(&[&IRONWORKS, &PAINTING, &TEMPLE], &[], &GREAT).is_none());
    assert!(cast(&[&IRONWORKS, &PILLAR], &[&ADAPTING], &ASSISTED_CREATURE).is_some());
    assert!(cast(&[&IRONWORKS, &PILLAR], &[&RING], &ASSISTED_CREATURE).is_none());
    assert!(cast(&[&IRONWORKS, &PILLAR], &[&ADAPTING], &ASSISTED_RED).is_none(), "a sorcery is no Spirit (CR 205.3d)");
    // What paints it exiled, in no graveyard either.
    assert!(cast(&[&EXILING, &PAINTING_CREATURE, &TEMPLE, &FOREST], &[], &ELDRAZI).is_some());
    assert!(cast(&[&EXILING, &PAINTING_CREATURE, &TEMPLE], &[], &ELDRAZI).is_none());
    // The total of {3}{U} has {U} in it however the spell is painted.
    assert!(cast(&[&IRONWORKS, &PAINTING, &TEMPLE], &[], &BLUE).is_none());
}

/// CR 702.51a, 601.2h, 611.3a: a spell is convoked by what gives it convoke as its cost is paid.
#[test]
fn what_came_back_gives_a_spell_convoke() {
    // {4} with the holder's discount: its {C}{C}, the Elves' {G} - or the two creatures, tapped.
    assert!(cast(&[&IRONWORKS, &BEAR, &ELVES], &[&CONVENING], &FIVE).is_some());
    assert!(cast(&[&IRONWORKS, &BEAR, &ELVES], &[&CONVENING], &FIVE_SORCERY).is_none(), "it is no creature");
    assert!(cast(&[&IRONWORKS, &BEAR, &ELVES], &[&FOREST], &FIVE_SORCERY).is_some());
    assert!(cast(&[&IRONWORKS, &BEAR], &[&CONVENING], &FIVE).is_none());
    assert!(cast(&[&IRONWORKS, &BEAR, &ELVES], &[&CONVENING], &BLUE).is_none(), "no creature is blue");
    // A creature that came back beside it is tapped too.
    assert!(cast(&[&IRONWORKS, &BEAR], &[&CONVENING, &ELVES], &FIVE).is_some());
}

/// What gives a spell convoke gives it none once it was sacrificed for what it had exiled; and what lets mana be spent as any to cast
/// a spell already on the stack may be back by then (CR 601.2h, 609.4b, 611.3a).
#[test]
fn a_spell_is_paid_for_by_the_rules_there_are_by_then() {
    let offered = |others: &[&'static CardDef]| {
        let (mut g, _) = board(&[&IRONWORKS, &BEAR], &[]);
        let convening = put(&mut g, &CONVENING_ARTIFACT);
        hold(&mut g, convening, &ELVES, YOU);
        others.iter().for_each(|def| { put(&mut g, def); });
        let id = put_in(&mut g, &ELDRAZI, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.kind == ActionKind::CastSpell)
    };
    assert!(!offered(&[]), "two of the Ironworks, and one of the Elves or the Bear tapped");
    assert!(offered(&[&FOREST]));
    let on_the_stack = |held: &'static CardDef| {
        let mut g = holding(&[&IRONWORKS], &[held]);
        let id = put_in(&mut g, &RED, Zone::STACK);
        can_afford(&cx(&mut g), YOU, id, &mana("{1}{R}"))
    };
    assert!(on_the_stack(&SPENDING_SPELLS));
    assert!(!on_the_stack(&SPENDING));
    // Nor is it painted once the Servant is gone (CR 106.6).
    let painted = |outlet: &'static CardDef| {
        let (mut g, _) = board(&[outlet, &PAINTING, &TEMPLE, &BEAR], &[]);
        let id = put_in(&mut g, &ELDRAZI, Zone::STACK);
        can_afford(&cx(&mut g), YOU, id, &mana("{4}"))
    };
    assert!(painted(&IRONWORKS) && !painted(&ALTAR));
}

/// CR 601.2f-h, 702.51a: where no mana may be spent to cast a spell, mana abilities may still be activated for what they bring back
/// to be tapped, or put into the graveyard.
#[test]
fn what_came_back_is_tapped_for_a_spell_no_mana_pays() {
    assert!(cast(&[&IRONWORKS, &BEAR, &ELVES], &[&GREEN], &MANALESS).is_some());
    assert!(cast(&[&IRONWORKS, &BEAR, &ELVES], &[&RING], &MANALESS).is_none());
    assert!(cast(&[&IRONWORKS, &BEAR], &[&GREEN], &MANALESS).is_none());
    assert!(cast(&[&IRONWORKS, &BEAR], &[&GREEN], &MANALESS_DELVED).is_some(), "the holder is a card in the graveyard");
    assert!(cast(&[&BEAR, &ELVES], &[&GREEN], &MANALESS).is_none());
}

/// Each board of something that takes permanents and two others, nothing or one or two cards held, of what lets mana be spent as
/// other mana, life or creatures pay, or changes what a spell is (CR 609.4b, 107.4f, 702.51a, 106.6): a spell or an ability is
/// offered wherever some order of the activations leaves what pays for it, by what is there then.
#[test]
fn every_small_board_is_judged_by_what_lets_it_pay() {
    let outlets: [&'static CardDef; 3] = [&ALTAR, &IRONWORKS, &TOWER];
    let lending: [&'static CardDef; 6] = [&SPENDING, &SPENDING_SPELLS, &CONVENING, &BLEEDING, &PAINTING, &ADAPTING];
    let others: [&'static CardDef; 7] = [&RING, &PETAL, &ELVES, &BEAR, &TEMPLE, &PILLAR, &FOREST];
    let spells: [&'static CardDef; 8] = [&ELDRAZI, &FIVE, &FIVE_SORCERY, &BLUE, &RED, &BLACK, &RED_CREATURE, &MANALESS];
    let (mut payable, mut later, mut boards, mut over) = (0, 0, 0, Vec::new());
    for (o, &outlet) in outlets.iter().enumerate() {
        for (l, &lends) in lending.iter().enumerate() {
            for (i, &other) in others.iter().enumerate() {
                for (j, &another) in others.iter().enumerate().skip(i) {
                    // What lends something is held, alone or with another card, or is on the battlefield.
                    let set: [(&[&'static CardDef], &[&'static CardDef]); 3] =
                        [(&[outlet, other, another], &[lends]), (&[outlet, other], &[lends, another]), (&[outlet, other, another, lends], &[])];
                    let (defs, held) = set[(o + l + i + j) % 3];
                    let mut g = holding(defs, held);
                    let whelp = put(&mut g, &WHELP);
                    let less = u32::from(!held.is_empty());
                    let positions = played::positions(g.clone(), YOU);
                    boards += 1;
                    // Whether `cost` can be paid in a position no mana ability is activated in any more, for a spell or the Whelp's ability.
                    let pays_in = |g: &Game, spell: Option<&CardDef>, cost: &ManaCost| {
                        let s = &g.state;
                        let there = |def: &CardDef| s.battlefield().iter().any(|&id| g.cards.get(s.obj(id).card).name == def.name);
                        let is = |t: CardType| spell.is_some_and(|d| d.types.has(t));
                        // What each unit is there to pay: its type, and whether as any.
                        let any = there(if spell.is_some() { &SPENDING_SPELLS } else { &SPENDING });
                        let mut units: Vec<u8> = Vec::new();
                        let manaless = spell.is_some_and(|d| d.keywords.has(Keyword::CantSpendManaToCast));
                        let mut add = |pool: &[u32; 6]| (0..6).for_each(|m| units.extend((0..pool[m]).map(|_| if any { 0b11_1111 } else { 1 << m })));
                        if !manaless {
                            add(&s.player(YOU).pool.0);
                            for (restriction, pool) in s.restricted_of(YOU) {
                                let spirits = restriction == ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Spirit));
                                let eldrazi = spell.is_some_and(|d| d.subtypes.has(Subtype::Eldrazi));
                                if if spirits { is(CardType::Creature) && there(&ADAPTING) } else { eldrazi && !there(&PAINTING) } {
                                    add(&pool.0);
                                }
                            }
                        }
                        if spell.is_some_and(|d| d.pay_with.convoke) || is(CardType::Creature) && there(&CONVENING) {
                            for &id in s.battlefield() {
                                let chars = g.chars(id);
                                if s.obj(id).controller == YOU && !s.obj(id).tapped && chars.is(CardType::Creature) {
                                    units.push(chars.colors.iter().map(|c| 1 << c as u8).sum());
                                }
                            }
                        }
                        // Each cost here has symbols of one color at most.
                        let (symbol, n) = cost.symbols.iter().copied().enumerate().max_by_key(|&(_, n)| n).expect("six");
                        let life = symbol == Mana::B as usize && n > 0 && there(&BLEEDING);
                        if life { units.len() >= cost.generic as usize } else { units.iter().filter(|&&u| u >> symbol & 1 == 1).count() >= n as usize && units.len() >= (n + cost.generic) as usize }
                    };
                    let names = || defs.iter().chain(held.iter()).map(|d| d.name).collect::<Vec<_>>();
                    for spell in spells.iter().copied().map(Some).chain([None]) {
                        let cost = spell.map_or(mana("{R}"), |d| ManaCost { generic: d.cost.generic.saturating_sub(less), ..d.cost });
                        // The Whelp's ability is its own however it is paid for: what sacrifices it has no more of it to activate.
                        let there = |g: &&Game| spell.is_some() || g.state.battlefield().contains(&whelp);
                        let pays = positions.iter().filter(there).any(|g| pays_in(g, spell, &cost));
                        // What KI-108 says: an artifact that lets mana be spent so may be sacrificed for the mana it is asked of, the
                        // creature whose ability it is too, and one sacrificed to a Tower tapped for convoke.
                        let has = |def: &CardDef| defs.iter().chain(held.iter()).any(|d| d.name == def.name);
                        let shared = has(&IRONWORKS) && lends.types.has(CardType::Artifact) || spell.is_none() && !has(&IRONWORKS) || has(&TOWER) && has(&CONVENING);
                        let mut g = g.clone();
                        let asked = spell.map_or(whelp, |d| put_in(&mut g, d, Zone::hand(YOU)));
                        let kind = if spell.is_some() { ActionKind::CastSpell } else { ActionKind::ActivateAbility };
                        let offered = priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(asked) && o.kind == kind);
                        let name = spell.map_or("the Whelp's", |d| d.name);
                        assert!(offered || !pays, "{:?}: {name} can be paid, and is refused", names());
                        payable += usize::from(pays);
                        later += usize::from(pays && !held.is_empty());
                        if offered && !pays && !shared {
                            over.push(format!("{:?}: {name}", names()));
                        }
                    }
                }
            }
        }
    }
    assert!(over.is_empty(), "{} offered that can't be paid, the first {:#?}", over.len(), &over[..over.len().min(60)]);
    assert!(boards > 400 && payable > 1_000 && later > 500, "{boards} boards, {payable} payable, {later} of them with something held");
}

/// CR 609.4b, 611.3a: what lets mana be spent as any is not there any more once it is sacrificed for what it had exiled.
#[test]
fn what_is_sacrificed_lets_no_mana_be_spent_as_any() {
    let cast = |spell: &'static CardDef| {
        let (mut g, _) = board(&[&IRONWORKS], &[]);
        let spending = put(&mut g, &SPENDING_SPELLS);
        hold(&mut g, spending, &RING, YOU);
        let id = put_in(&mut g, spell, Zone::hand(YOU));
        priority_options(&mut cx(&mut g), YOU).into_iter().any(|o| o.source == Some(id) && o.kind == ActionKind::CastSpell)
    };
    assert!(cast(&ELDRAZI));
    assert!(!cast(&RED_CREATURE));
}

/// CR 602.2, 601.2g: a mana ability that exiles or returns a permanent, and no more, is activated once for each there is (Food Chain,
/// each for the mana value of what it exiles), and each is taken once, whichever of the abilities takes it.
#[test]
fn each_permanent_is_one_activation_of_what_exiles_it() {
    judged(&[&EXILING, &BEAR, &BEAR], &[], &["{U}{U}"], &["{3}", "{B}"]);
    judged(&[&EXILING, &FOREST], &[], &["{G}"], &["{2}", "{U}"]);
    judged(&[&RETURNING_EACH, &BEAR, &BEAR, &BEAR], &[], &["{W}{W}{W}"], &["{4}"]);
    // {G} of the Elves first.
    judged(&[&RETURNING_EACH, &ELVES], &[], &["{W}{G}"], &["{3}"]);
    judged(&[&EXILING, &ALTAR, &BEAR, &BEAR], &[], &["{U}{C}{C}", "{C}{C}{C}{C}", "{U}{U}"], &["{5}", "{U}{4}"]);
    // 1 and the mana value of each: 1 of a Bear, 5 of an Eldrazi of {4}, each of one color.
    judged(&[&CHAINING, &BEAR, &ELDRAZI], &[], &["{R}{R}{R}{R}{R}{G}", "{W}{B}{B}{B}{B}{B}"], &["{R}{R}{G}{G}", "{7}", "{C}"]);
    // Exiled, a creature is in no graveyard; sacrificed, it is.
    judged(&[&EXILING, &DIGNITARY, &BEAR], &[], &["{U}"], &["{G}"]);
    judged(&[&EXILING, &ALTAR, &DIGNITARY, &BEAR], &[], &["{U}", "{C}{C}{G}{G}"], &["{U}{G}", "{5}"]);
    // What it holds comes back, one more to exile or one that taps.
    judged(&[&EXILING, &OUPHE, &RING], &[], &["{U}{C}{C}"], &["{4}"]);
    // Food Chain's is for creature spells alone.
    assert!(cast(&[&FOOD, &ELDRAZI], &[], &FIVE).is_some());
    assert!(cast(&[&FOOD, &ELDRAZI], &[], &FIVE_SORCERY).is_none());
    assert!(cast(&[&FOOD, &BEAR, &BEAR], &[], &FIVE).is_none());
}

/// What triggers on a sacrifice does not on an exile, and a permanent exiled was not sacrificed for its own mana on the way.
#[test]
fn a_permanent_exiled_for_mana_is_not_sacrificed() {
    judged(&[&ALTAR, &NOVELIST, &ARBOR], &[], &["{C}{C}{R}"], &["{4}"]);
    judged(&[&EXILING, &NOVELIST, &ARBOR], &[], &["{U}"], &["{R}", "{2}"]);
    let (mut g, source) = board(&[&EXILING], &[]);
    let spawn = put(&mut g, &SPAWN);
    hold(&mut g, spawn, &QUIET, YOU);
    judge(&mut g, source, &["{U}{W}{W}", "{C}"], &["{C}{W}{W}", "{4}"]);
}
