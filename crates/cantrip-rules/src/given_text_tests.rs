//! The words every part of an ability an effect gave its object is read in (CR 612.1, 612.3): its costs, its targets, "activate only
//! if", what makes it cheaper, its modes, what it does as it resolves, the mana it adds, what that mana may be spent on and what
//! spending it triggers, what pays its X, and what a static ability affects and does. One test card for each, whose one ability
//! says "Goblin", taken up from the menu of actions to its end, with the object having the ability every way an object has one
//! (`Had`), the text it is of changed or not, and the text of the object that has it changed or not.

use crate::given_words_tests::*;
use crate::{layers, Game};
use cantrip_api::*;
use cantrip_mechanics::{lands, mana as mana_rules};

fn word(q: &dyn Query, asker: &Asker) -> Subtype {
    q.words(asker.source).subtype(Subtype::Goblin)
}

/// "Goblin": one other than the object itself, whose types are no part of the test.
fn a_goblin(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    id != asker.source && q.chars(id).has_subtype(word(q, asker))
}

fn target_goblin(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.state().obj(id).zone.is(ZoneKind::Battlefield) && a_goblin(q, asker, id))
}

fn you_control_a_goblin(q: &dyn Query, asker: &Asker) -> bool {
    q.permanents_of(asker.controller).into_iter().any(|id| a_goblin(q, asker, id))
}

fn whoever_controls_a_goblin(q: &dyn Query, asker: &Asker, player: PlayerId) -> bool {
    you_control_a_goblin(q, &Asker { controller: player, ..*asker })
}

fn less_for_a_goblin(q: &dyn Query, asker: &Asker, _: Costed, _: &[Target]) -> CostDelta {
    if you_control_a_goblin(q, asker) { CostDelta { less: generic(3), ..CostDelta::NONE } } else { CostDelta::NONE }
}

fn add_for_goblin_spells(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let restriction = ManaRestriction::Subtypes(SubtypeSpells::of(word(g, asker)));
    g.add_restricted_mana(asker.controller, Mana::G, 1, restriction);
    Ok(())
}

fn a_goblin_spell(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    matches!(event, Event::SpellCast { spell, .. } if q.chars(*spell).has_subtype(word(q, me))).then_some(Fired::default())
}

fn a_goblin_is_tapped(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    matches!(event, Event::TappedForMana { permanent, .. } if a_goblin(q, me, *permanent)).then_some(Fired::default())
}

fn another_dies(_: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    matches!(event, Event::ZoneChange { old, from, to, .. } if *old != me.source && from.is(ZoneKind::Battlefield) && to.is(ZoneKind::Graveyard)).then_some(Fired::default())
}

fn add_if_you_control_a_goblin(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if you_control_a_goblin(g, &Asker::new(item.object, item.controller)) {
        g.add_mana(item.controller, Mana::G, 1);
    }
    Ok(())
}

/// The colors among Goblins its controller controls, other than the object itself.
fn colors_among_goblins(q: &dyn Query, asker: &Asker) -> ColorSet {
    let goblins = q.permanents_of(asker.controller).into_iter().filter(|&id| a_goblin(q, asker, id));
    ColorSet(goblins.fold(0, |colors, id| colors | q.chars(id).colors.0))
}

fn a_goblin_with_power_four(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    a_goblin(q, asker, id) && q.chars(id).power >= Some(4)
}

fn watch_this_turn(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    cantrip_mechanics::delayed::this_turn(g, item, item.object);
    Ok(())
}

const TEXT: CardDef = CardDef { types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1), ..CardDef::BLANK };

static SACRIFICE: CardDef =
    CardDef { name: "Given Text Sacrifice", abilities: &[ability(sacrifice(1, a_goblin), tell_word, "Sacrifice a Goblin: Gain Goblin life.")], ..TEXT };
static TARGETED: CardDef = CardDef {
    name: "Given Text Target",
    abilities: &[ability(Cost::NONE, tell_word, "{0}: Gain Goblin life for target Goblin.").targets(&[target(target_goblin)])],
    ..TEXT
};
static ONLY_IF: CardDef = CardDef {
    name: "Given Text Only If",
    abilities: &[ability(Cost::NONE, tell_word, "{0}: Gain Goblin life. Activate only if you control a Goblin.").condition(you_control_a_goblin)],
    ..TEXT
};
static CHEAPER: CardDef = CardDef {
    name: "Given Text Cheaper",
    abilities: &[ability(cost("{3}"), tell_word, "{3}: Gain Goblin life. This costs {3} less if you control a Goblin.").cost_change(less_for_a_goblin)],
    ..TEXT
};
static MODES: ModalDef = modes(&[mode(tell_word, "Gain Goblin life."), mode(nothing, "Nothing.")]);
static MODAL: CardDef = CardDef { name: "Given Text Modal", abilities: &[modal_ability(Cost::NONE, &MODES, "{0}: Choose one.")], ..TEXT };
static FOR_EACH: CardDef = CardDef {
    name: "Given Text For Each",
    abilities: &[mana_ability(
        TAP,
        add_by(mana_rules::add_for_each_subtype_you_control::<{ Mana::G as u8 }, { lands::sub(Subtype::Goblin) }>),
        "{T}: Add {G} for each Goblin you control.",
    )],
    ..TEXT
};
static ALTAR: CardDef = CardDef { name: "Given Text Altar", abilities: &[mana_ability(sacrifice(1, a_goblin), add(Mana::G), "Sacrifice a Goblin: Add {G}.")], ..TEXT };
static TAPPER: CardDef =
    CardDef { name: "Given Text Tapper", abilities: &[mana_ability(tap_untapped(1, a_goblin), add(Mana::G), "Tap an untapped Goblin you control: Add {G}.")], ..TEXT };
static MOX: CardDef = CardDef {
    name: "Given Text Mox",
    abilities: &[mana_ability(TAP, add_n(Mana::G, 3), "{T}: Add {G}{G}{G}. Activate only if you control a Goblin.").condition(you_control_a_goblin)],
    ..TEXT
};
static CAVERN: CardDef = CardDef {
    name: "Given Text Cavern",
    abilities: &[mana_ability(
        TAP,
        add(Mana::G).by(add_for_goblin_spells).only_for(ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Goblin))),
        "{T}: Add {G}. Spend this mana only to cast Goblin spells.",
    )],
    ..TEXT
};
static PATH: CardDef = CardDef {
    name: "Given Text Path",
    abilities: &[mana_ability(TAP, add(Mana::G).when_spent(0), "{T}: Add {G}. When that mana is spent to cast a Goblin spell, gain Goblin life.")],
    delayed: &[triggered(when_asked(EventMask::SPELL_CAST, a_goblin_spell), tell_word, "When that mana is spent to cast a Goblin spell, gain Goblin life.")],
    ..TEXT
};
static FLARE: CardDef = CardDef {
    name: "Given Text Flare",
    abilities: &[triggered(
        when_asked(EventMask::TAPPED, a_goblin_is_tapped),
        add_if_you_control_a_goblin,
        "Whenever you tap a Goblin for mana, if you control a Goblin, add {G}.",
    )
    .mana_ability(TriggeredMana::One(Mana::G))
    .condition(you_control_a_goblin)],
    ..TEXT
};
static RATS: CardDef = CardDef {
    name: "Given Text Rats",
    abilities: &[ability(of_mana(mana("{X}")), nothing, "{X}: Nothing. Spend only black mana on X.").x_mana(XMana::only(Mana::B))],
    ..TEXT
};
static ANYONE: CardDef = CardDef {
    name: "Given Text Anyone",
    abilities: &[ability(Cost::NONE, tell_word, "{0}: Gain Goblin life. Any player who controls a Goblin may activate this ability.").activated_by(whoever_controls_a_goblin)],
    ..TEXT
};

static COLORS: CardDef = CardDef {
    name: "Given Text Colors",
    abilities: &[mana_ability(TAP, add_any_color(1), "{T}: Add one mana of any color among other Goblins you control.").colors_from(colors_among_goblins)],
    ..TEXT
};
static CHEAPER_X: CardDef = CardDef {
    name: "Given Text Cheaper X",
    abilities: &[ability(cost("{X}{3}"), nothing, "{X}{3}: Nothing. This costs {3} less if you control a Goblin.").cost_change(less_for_a_goblin)],
    ..TEXT
};
/// What High Tide's spell does, as an ability, with an "if" as well.
static TIDE: CardDef = CardDef {
    name: "Given Text Tide",
    abilities: &[ability(Cost::NONE, watch_this_turn, "{0}: Until end of turn, whenever you tap a Goblin for mana, if you control a Goblin, add {G}.")],
    delayed: FLARE.abilities,
    ..TEXT
};
/// A cost with mana of which a mana ability may take a permanent first; and one whose life may change what its other part takes.
static EATER: CardDef = CardDef {
    name: "Given Text Eater",
    abilities: &[ability(sacrifice(1, a_goblin).and(cost("{1}")), tell_word, "{1}, Sacrifice a Goblin: Gain Goblin life.")],
    ..TEXT
};
static PAINED: CardDef = CardDef {
    name: "Given Text Pained",
    abilities: &[ability(
        sacrifice(1, a_goblin_with_power_four).and(life(1)),
        tell_word,
        "Pay 1 life, Sacrifice a Goblin with power 4 or greater: Gain Goblin life.",
    )],
    ..TEXT
};

static JOINER: CardDef = CardDef {
    name: "Given Text Joiner",
    abilities: &[ability(tap_untapped(1, a_goblin).and(cost("{1}")), tell_word, "{1}, Tap an untapped Goblin you control: Gain Goblin life.")],
    ..TEXT
};

static HERALD_MODES: ModalDef = modes(&[mode(tell_word, "Gain Goblin life for target Goblin.").targets(&[target(target_goblin)]), mode(nothing, "Nothing.")]);
static HERALD: CardDef = CardDef {
    name: "Given Text Herald",
    abilities: &[modal_triggered(when_asked(EventMask::ZONE_CHANGE, another_dies), &HERALD_MODES, "Whenever another creature dies, choose one.")],
    ..TEXT
};

static DISCARDING: CardDef = CardDef {
    name: "Given Text Discarding",
    abilities: &[mana_ability(Cost { discard: Discards::one(1, Some(a_goblin)), ..Cost::NONE }, add(Mana::G), "Discard a Goblin card: Add {G}.")],
    ..TEXT
};

const KINDS: usize = 22;
static CARDS: [&CardDef; KINDS] = [&SACRIFICE, &TARGETED, &ONLY_IF, &CHEAPER, &MODAL, &FOR_EACH, &ALTAR, &TAPPER, &MOX, &CAVERN, &PATH, &FLARE, &RATS, &ANYONE, &COLORS, &CHEAPER_X, &TIDE, &EATER, &PAINED, &JOINER, &HERALD, &DISCARDING];
/// Where each is in `CARDS`.
const SACRIFICE_: usize = 0;
const TARGETED_: usize = 1;
const ONLY_IF_: usize = 2;
const CHEAPER_: usize = 3;
const MODAL_: usize = 4;
const FOR_EACH_: usize = 5;
const ALTAR_: usize = 6;
const TAPPER_: usize = 7;
const MOX_: usize = 8;
const CAVERN_: usize = 9;
const PATH_: usize = 10;
const FLARE_: usize = 11;
const RATS_: usize = 12;
const ANYONE_: usize = 13;
const COLORS_: usize = 14;
const CHEAPER_X_: usize = 15;
const TIDE_: usize = 16;
const EATER_: usize = 17;
const PAINED_: usize = 18;
const JOINER_: usize = 19;
const HERALD_: usize = 20;
const DISCARDING_: usize = 21;

fn bears(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, chars: &Chars) -> bool {
    chars.name == BEAR.name
}

fn give<const N: usize>(view: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.grant_ability_from(AbilityRef { card: view.cards().id_of(CARDS[N]), index: 0 }, ObjectId::NONE);
}

const fn giver(name: &'static str, statics: &'static [StaticDef]) -> CardDef {
    CardDef { name, types: TypeSet::of(&[CardType::Enchantment]), statics, ..CardDef::BLANK }
}

/// "Bears have '[the ability of `CARDS[n]`]'", for each.
macro_rules! givers {
    ($($n:literal)*) => { [$(giver(concat!("Given Text Giver ", $n), &[static_ability(Layer::Ability, bears, give::<$n>, "Bears have the ability.")])),*] };
}
static GIVERS: [CardDef; KINDS] = givers!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21);

/// A creature of the type, a creature spell that costs {G} too; and the same with "{T}: Add {G}".
const fn creature(name: &'static str, subtypes: SubtypeSet, cost: ManaCost) -> CardDef {
    CardDef { name, cost, subtypes, ..TEXT }
}
static MAKES_MANA: [AbilityDef; 1] = [mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")];
const fn dork(name: &'static str, subtypes: SubtypeSet) -> CardDef {
    CardDef { abilities: &MAKES_MANA, ..creature(name, subtypes, mana("{G}")) }
}
static GOBLIN: CardDef = creature("Given Text Goblin", SubtypeSet::of(&[Subtype::Goblin]), mana("{G}"));
static ELF: CardDef = creature("Given Text Elf", SubtypeSet::of(&[Subtype::Elf]), mana("{G}"));
static ORC: CardDef = creature("Given Text Orc", SubtypeSet::of(&[Subtype::Orc]), mana("{G}"));
static GOBLIN_DORK: CardDef = dork("Given Text Goblin Dork", SubtypeSet::of(&[Subtype::Goblin]));
static ELF_DORK: CardDef = dork("Given Text Elf Dork", SubtypeSet::of(&[Subtype::Elf]));
static ORC_DORK: CardDef = dork("Given Text Orc Dork", SubtypeSet::of(&[Subtype::Orc]));
static BIG: CardDef = creature("Given Text Big", SubtypeSet::NONE, mana("{G}{G}{G}"));
static TWO: CardDef = creature("Given Text Two", SubtypeSet::NONE, mana("{G}{G}"));

fn any_goblin_is_tapped(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    matches!(event, Event::TappedForMana { permanent, .. } if q.chars(*permanent).has_subtype(word(q, me))).then_some(Fired::default())
}

fn add_green(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_mana(item.controller, Mana::G, 1);
    Ok(())
}

/// An Elf with "Whenever a Goblin is tapped for mana, add {G}."
static ECHO: CardDef = CardDef {
    subtypes: SubtypeSet::of(&[Subtype::Elf]),
    abilities: &[triggered(when_asked(EventMask::TAPPED, any_goblin_is_tapped), add_green, "Whenever a Goblin is tapped for mana, add {G}.").mana_ability(TriggeredMana::One(Mana::G))],
    name: "Given Text Echo",
    ..TEXT
};

fn a_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}

fn three_more_below_twenty(view: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    if view.state().player(YOU).life < 20 {
        chars.power = chars.power.map(|p| p + 3);
    }
}

fn a_tap_for_mana(_: &dyn Query, _: &Asker, p: &Proposal) -> bool {
    matches!(p, Proposal::ManaProduction(_))
}

fn twice_as_much(_: &dyn Query, _: &Asker, p: &mut Proposal) {
    if let Proposal::ManaProduction(m) = p {
        m.mana = ManaPool(m.mana.0.map(|n| n * 2));
    }
}

fn this_costs_a_goblin(_: &dyn Query, source: ObjectId, _: PlayerId, costed: Costed) -> Option<PermanentCost> {
    matches!(costed, Costed::Ability(id, ..) if id == source).then(|| sacrifice(1, a_goblin).permanents).flatten()
}

fn this_costs_less_for_a_goblin(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    let its_own = matches!(costed, Costed::Ability(id, ..) if id == source);
    if its_own && you_control_a_goblin(q, &Asker::new(source, player)) { CostDelta { less: generic(3), ..CostDelta::NONE } } else { CostDelta::NONE }
}

/// Ashnod's Altar; "Creatures get +3/+0 as long as you have less than 20 life"; Mana Reflection; an additional cost of its own
/// abilities' (Drought's way); and a land that makes two.
static ALTAR_OF_CREATURES: CardDef = CardDef {
    name: "Given Text Altar Of Creatures",
    types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[mana_ability(sacrifice(1, a_creature), add_n(Mana::C, 2), "Sacrifice a creature: Add {C}{C}.")],
    ..CardDef::BLANK
};
static FEWER: CardDef = CardDef {
    name: "Given Text Fewer",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::PtModify, a_spell, three_more_below_twenty, "Creatures get +3/+0 as long as you have less than 20 life.")],
    ..CardDef::BLANK
};
static DOUBLER: CardDef = CardDef {
    name: "Given Text Doubler",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ManaProduction, a_tap_for_mana, twice_as_much, "produces twice as much instead")],
    ..CardDef::BLANK
};
static LEVY: CardDef = CardDef { name: "Given Text Levy", cost_additions: &[this_costs_a_goblin], ..TEXT };
/// An ability of {3}, and "Activated abilities of this creature cost {3} less to activate if you control a Goblin."
static PRICED: CardDef = CardDef { name: "Given Text Priced", abilities: &[ability(cost("{3}"), tell_word, "{3}: Gain Goblin life.")], ..TEXT };
static REBATE: CardDef = CardDef { name: "Given Text Rebate", cost_changes: &[this_costs_less_for_a_goblin], ..TEXT };
static PLENTY: CardDef = CardDef {
    name: "Given Text Plenty",
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add_n(Mana::G, 2), "{T}: Add {G}{G}.")],
    ..CardDef::BLANK
};

const fn outlet(name: &'static str, abilities: &'static [AbilityDef]) -> CardDef {
    CardDef { name, types: TypeSet::of(&[CardType::Enchantment]), abilities, ..CardDef::BLANK }
}
/// Mana abilities that take other creatures: Springleaf Drum's and Ashnod's Altar's.
static OUTLETS: [CardDef; 2] = [
    outlet("Given Text Drum", &[mana_ability(TAP.and(tap_untapped(1, a_creature)), add(Mana::C), "{T}, Tap an untapped creature you control: Add {C}.")]),
    outlet("Given Text Altar Of One", &[mana_ability(sacrifice(1, a_creature), add(Mana::C), "Sacrifice a creature: Add {C}.")]),
];

/// `def` of yours, exiled until `by` leaves the battlefield (CR 610.3).
fn held(g: &mut Game, by: ObjectId, def: &'static CardDef) {
    let id = put_in(g, def, Zone::exile(YOU));
    let linked = Linked { object: by, text: g.state.obj(by).card, acquired: Default::default() };
    g.state.update_obj(id, |o| o.exiled = Some(ExileLink::new(linked, Zone::BATTLEFIELD, true)));
}

static TRIBES: [(Subtype, &CardDef, &CardDef); 3] = [(Subtype::Goblin, &GOBLIN, &GOBLIN_DORK), (Subtype::Elf, &ELF, &ELF_DORK), (Subtype::Orc, &ORC, &ORC_DORK)];

fn table() -> Vec<&'static CardDef> {
    let mut all: Vec<&'static CardDef> = CARDS.to_vec();
    all.extend(GIVERS.iter().chain(&OUTLETS));
    all.extend([&GOBLIN, &ELF, &ORC, &GOBLIN_DORK, &ELF_DORK, &ORC_DORK, &BIG, &TWO, &LORD, &PATRON, &GUARD, &ALTAR_OF_CREATURES, &FEWER, &DOUBLER, &LEVY, &REBATE, &PRICED, &PLENTY, &ECHO]);
    all
}

/// How the object has the ability.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Had {
    /// Its own text's.
    Printed,
    /// Its own text's, and another of the same a resolved effect gave it, which is the one asked.
    PrintedAndGiven,
    /// A resolved effect's.
    ByAnEffect,
    /// Another object's static ability's.
    ByAStatic,
    /// Lent by a creature on the battlefield that prints it (Marvin, Murderous Mimic).
    Lent,
    /// Lent by a creature on the battlefield that was itself given it.
    LentOn,
    /// Lent by a card in exile (Koh, the Face Stealer), whose text nothing changes.
    LentFromExile,
    /// Its own since it became a copy of an object, whose text change isn't copied (CR 707.2).
    Copied,
}

const EVERY: [Had; 8] = [Had::Printed, Had::PrintedAndGiven, Had::ByAnEffect, Had::ByAStatic, Had::Lent, Had::LentOn, Had::LentFromExile, Had::Copied];

struct Case {
    g: Game,
    holder: ObjectId,
    /// The word the ability's text has where it is printed "Goblin".
    word: Subtype,
    /// The same of the other ability the object has, which it prints (`Had::PrintedAndGiven`).
    other: Option<Subtype>,
    /// Which of the object's abilities it is.
    index: usize,
    what: String,
}

/// An object that has the ability of `CARDS[n]` as `had` says, the text it is of changed from "Goblin" to "Elf" where `text`, and
/// the object's own from "Goblin" to "Orc" where `holder`. None where `had` leaves no such text to change, or can't give it such an
/// ability.
fn case(n: usize, had: Had, text: bool, holder: bool) -> Option<Case> {
    let def = CARDS[n];
    let mut g = game_with(&table());
    // Nothing put on the battlefield is summoning sick.
    g.state.update_player(YOU, |p| p.turn_began = 1);
    let given = AbilityRef { card: g.cards.id_of(def), index: 0 };
    let triggered = matches!(g.cards.ability(given), AbilityDef::Triggered(_));
    let elf = |g: &mut Game, id: ObjectId| {
        if text {
            change(g, id, Subtype::Goblin, Subtype::Elf);
        }
    };
    let by_effect = |g: &mut Game, on: ObjectId| {
        let giver = put(g, &FILLER);
        elf(g, giver);
        cantrip_api::Game::add_effect(&mut cx(g), giver, on, EffectKind::AddAbility(given), Duration::Indefinite);
    };
    // What lends it has it too: tapped, so that only the object asked makes mana with it.
    let donor = |g: &mut Game, def: &'static CardDef| {
        let donor = put(g, def);
        g.state.update_obj(donor, |o| o.tapped = true);
        donor
    };
    let id = match had {
        Had::Printed | Had::Copied if holder => return None,
        Had::LentFromExile if text => return None,
        Had::Lent | Had::LentOn if triggered => return None,
        Had::Printed => {
            let id = put(&mut g, def);
            elf(&mut g, id);
            id
        }
        Had::PrintedAndGiven | Had::ByAnEffect => {
            let id = put(&mut g, if had == Had::ByAnEffect { &BEAR } else { def });
            by_effect(&mut g, id);
            id
        }
        Had::ByAStatic => {
            let id = put(&mut g, &BEAR);
            let giver = put(&mut g, &GIVERS[n]);
            elf(&mut g, giver);
            id
        }
        Had::Lent => {
            let marvin = real(&g, "Marvin, Murderous Mimic");
            let marvin = put(&mut g, marvin);
            let donor = donor(&mut g, def);
            elf(&mut g, donor);
            marvin
        }
        Had::LentOn => {
            let marvin = real(&g, "Marvin, Murderous Mimic");
            let marvin = put(&mut g, marvin);
            let donor = donor(&mut g, &BEAR);
            by_effect(&mut g, donor);
            change(&mut g, donor, Subtype::Goblin, Subtype::Orc);
            marvin
        }
        Had::LentFromExile => koh_with(&mut g, def).0,
        Had::Copied => {
            let id = put(&mut g, &BEAR);
            let original = put(&mut g, def);
            elf(&mut g, original);
            let mut cx = cx(&mut g);
            let values = cx.copiable_values(original);
            cantrip_api::Game::become_copy(&mut cx, original, id, values, Duration::Indefinite);
            cantrip_api::Game::return_to_hand(&mut cx, &[original]);
            id
        }
    };
    if holder {
        change(&mut g, id, Subtype::Goblin, Subtype::Orc);
    }
    let word = if text && had != Had::Copied { Subtype::Elf } else { Subtype::Goblin };
    let other = (had == Had::PrintedAndGiven).then_some(if holder { Subtype::Orc } else { Subtype::Goblin });
    // The last of two the same: the given one.
    let index = g.chars(id).abilities().enumerate().filter(|(_, a)| *a == given).last().expect("the ability").0;
    let what = format!("{}, {had:?}, its text changed: {text}, its object's: {holder}", def.name);
    Some(Case { g, holder: id, word, other, index, what })
}

/// Every way an object has the ability of `CARDS[n]`, each with the text it is of changed or not and its object's own changed or
/// not.
fn each_case(n: usize, mut check: impl FnMut(Case)) {
    let mut seen = 0;
    for had in EVERY {
        for text in [false, true] {
            for holder in [false, true] {
                if let Some(case) = case(n, had, text, holder) {
                    seen += 1;
                    check(case);
                }
            }
        }
    }
    assert_eq!(seen, if n == FLARE_ || n == HERALD_ { 18 } else { 26 });
}

fn options(g: &Game) -> Vec<ActionOption> {
    match &g.pending().expect("a question").kind {
        RequestKind::Priority { options } => options.iter().filter(|o| o.looks.worth_trying()).cloned().collect(),
        other => panic!("expected priority, got {other:?}"),
    }
}

/// Answers what is asked until a player has priority: the first that may pay a cost or be a target, the first mode.
fn settle(g: &mut Game) {
    loop {
        g.run();
        let r = g.pending().cloned().expect("a question");
        let answer = match &r.kind {
            RequestKind::Priority { .. } => return,
            RequestKind::ChooseCards { cards, .. } => Answer::Cards(cards[..1].to_vec()),
            RequestKind::ChooseTarget { candidates, .. } => Answer::Targets(candidates[..1].to_vec()),
            RequestKind::ChooseModes { .. } => Answer::Modes(vec![0]),
            // Koh's, to exile what was sacrificed.
            RequestKind::May { .. } => Answer::No,
            RequestKind::PayCosts { options, .. } => {
                let pay = [ActionKind::AssignMana, ActionKind::ConfirmCasting].iter().find_map(|&kind| options.iter().find(|o| o.kind == kind));
                Answer::Act(Action::of(pay.expect("a way to pay")))
            }
            RequestKind::ChooseCostPayment { .. } => Answer::CostPayment(0),
            RequestKind::OrderTriggers { sources, .. } => Answer::Order((0..sources.len() as u32).collect()),
            other => panic!("unexpected {other:?}"),
        };
        g.answer(r.id, r.player, answer).expect("a legal answer");
    }
}

/// Both players pass until the stack is empty.
fn resolve(g: &mut Game) {
    while !g.state.stack.is_empty() {
        let r = g.pending().cloned().expect("a question");
        g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
        settle(g);
    }
}

impl Case {
    /// The menu's row of the ability, if it is offered.
    fn row(&mut self) -> Option<ActionOption> {
        to_priority(&mut self.g);
        options(&self.g).into_iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(self.holder) && usize::from(o.index) == self.index)
    }

    /// The guess of the ability's offer (`ActionOption::looks`), offered whatever it costs.
    fn looks(&mut self) -> Looks {
        to_priority(&mut self.g);
        let RequestKind::Priority { options } = &self.g.pending().expect("a question").kind else { panic!("expected priority") };
        options.iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(self.holder) && usize::from(o.index) == self.index)
            .expect("offered whatever it costs").looks
    }

    fn cast_row(&self, card: ObjectId) -> Option<ActionOption> {
        options(&self.g).into_iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card))
    }

    /// Does what `option` says, with its first candidates for targets, and answers what that asks.
    fn act(&mut self, option: &ActionOption) {
        let mut action = Action::of(option);
        if option.targets_required > 0 && action.targets.is_empty() {
            action.targets = option.target_candidates[..option.targets_required as usize].to_vec();
        }
        let r = self.g.pending().cloned().expect("a question");
        self.g.answer(r.id, r.player, Answer::Act(action)).expect("a legal action");
        settle(&mut self.g);
    }

    /// Whether either ability of the kind the object has says `tribe`.
    fn any_says(&self, tribe: Subtype) -> bool {
        self.word == tribe || self.other == Some(tribe)
    }
}

/// What `tell_word` gains.
fn told(word: Subtype) -> i32 {
    if word == Subtype::Elf { 100 } else { 1 }
}

/// An ability that asks for a Goblin as it is activated is offered only with one its own text calls so: a cost paid with it, a target,
/// "activate only if", what makes it cost less. It resolves in the same words.
#[test]
fn an_activated_ability_is_offered_paid_for_and_resolved_in_its_own_text() {
    for n in [SACRIFICE_, TARGETED_, ONLY_IF_, CHEAPER_, ANYONE_] {
        for &(tribe, member, _) in &TRIBES {
            each_case(n, |mut case| {
                let what = format!("{}, {tribe:?}", case.what);
                let creature = put(&mut case.g, member);
                let row = case.row();
                assert_eq!(row.is_some(), case.word == tribe, "{what}");
                if n == CHEAPER_ {
                    // What its row says it costs.
                    let advice = crate::advice::Advice::new(&case.g);
                    let total = (if case.word == tribe { ManaCost::ZERO } else { mana("{3}") }, 0);
                    let option = ActionOption::on(ActionKind::ActivateAbility, case.holder, case.index as u8);
                    assert_eq!(crate::advice::option_costs(&advice, YOU, &option).total, Some(total), "{what}");
                    assert_eq!(crate::advice::activation_costs(&advice, YOU, case.holder, case.index as u8, &[], None), [total], "{what}");
                }
                let Some(row) = row else { return };
                if n == TARGETED_ {
                    assert_eq!(row.target_candidates, [Target::Object(creature)], "{what}");
                }
                case.act(&row);
                assert_eq!(case.g.state.battlefield().contains(&creature), n != SACRIFICE_, "{what}");
                resolve(&mut case.g);
                assert_eq!(life_gained(&case.g), told(case.word), "{what}");
            });
        }
    }
}

/// Which modes of a given triggered ability may be chosen, and their targets, is said by its own text (CR 603.3c-d, 700.2a): the
/// first mode of `HERALD` only with what that text calls a Goblin.
#[test]
fn the_modes_and_targets_of_a_triggered_ability_are_chosen_in_its_own_text() {
    for &(tribe, member, _) in &TRIBES {
        each_case(HERALD_, |mut case| {
            put(&mut case.g, member);
            let dies = put(&mut case.g, &BIG);
            cantrip_api::Game::destroy_all(&mut cx(&mut case.g), &[dies]);
            settle(&mut case.g);
            resolve(&mut case.g);
            let gained = [Some(case.word), case.other].into_iter().flatten().filter(|&word| word == tribe).map(told).sum::<i32>();
            assert_eq!(life_gained(&case.g), gained, "{}, {tribe:?}", case.what);
        });
    }
}

/// What has been announced keeps its words, whatever becomes of its source or of any text meanwhile (CR 113.7a, 608.2b).
#[test]
fn an_ability_on_the_stack_keeps_its_text() {
    for leaves in [false, true] {
        each_case(TARGETED_, |mut case| {
            let member = TRIBES.iter().find(|t| t.0 == case.word).expect("a tribe").1;
            put(&mut case.g, member);
            let row = case.row().expect("the ability");
            case.act(&row);
            for id in case.g.state.battlefield().to_vec() {
                change(&mut case.g, id, Subtype::Goblin, Subtype::Merfolk);
                change(&mut case.g, id, Subtype::Elf, Subtype::Merfolk);
            }
            // The target is an Elf or a Goblin still: what changed is the word of its type line as well.
            let target = case.g.state.targets(case.g.state.stack.last().expect("the ability"))[0];
            let Target::Object(target) = target else { panic!("a creature") };
            cantrip_api::Game::add_effect(&mut cx(&mut case.g), target, target, EffectKind::AddSubtype(case.word), Duration::Indefinite);
            if leaves {
                let holder = case.holder;
                cantrip_api::Game::return_to_hand(&mut cx(&mut case.g), &[holder]);
            }
            resolve(&mut case.g);
            assert_eq!(life_gained(&case.g), told(case.word), "{}, its source gone: {leaves}", case.what);
        });
    }
}

/// The modes of an ability are asked in the words of its text (`Request::words`).
#[test]
fn the_modes_of_an_ability_are_asked_in_its_own_text() {
    each_case(MODAL_, |mut case| {
        let row = case.row().expect("the ability");
        let r = case.g.pending().cloned().expect("a question");
        case.g.answer(r.id, r.player, Answer::Act(Action::of(&row))).expect("a legal action");
        case.g.run();
        let r = case.g.pending().cloned().expect("a question");
        assert!(matches!(r.kind, RequestKind::ChooseModes { .. }), "{:?}", r.kind);
        assert_eq!(r.words.as_ref().map_or(Words::NONE, |w| **w).subtype(Subtype::Goblin), case.word, "{}", case.what);
        settle(&mut case.g);
        resolve(&mut case.g);
        assert_eq!(life_gained(&case.g), told(case.word), "{}", case.what);
    });
}

/// A mana ability's condition, its cost and what it adds are its text's: as what it could pay for is judged, as it is offered, and as
/// it is activated (CR 602.5b, 605.3).
#[test]
fn a_mana_ability_is_counted_offered_and_activated_in_its_own_text() {
    for n in [FOR_EACH_, ALTAR_, TAPPER_, MOX_] {
        for &(tribe, member, _) in &TRIBES {
            each_case(n, |mut case| {
                let what = format!("{}, {tribe:?}", case.what);
                let creatures: Vec<ObjectId> = (0..3).map(|_| put(&mut case.g, member)).collect();
                let big = put_in(&mut case.g, &BIG, Zone::hand(YOU));
                let row = case.row();
                let reads = case.word == tribe;
                if n == FOR_EACH_ {
                    // How much it would add is worked out only where it is asked (KI-108).
                    let yields = crate::advice::worked_out_mana_yields(&case.g, YOU, case.holder, case.index as u8);
                    assert_eq!(yields, Some(vec![ManaPool([0, 0, 0, 0, if reads { 3 } else { 0 }, 0])]), "{what}");
                } else {
                    assert_eq!(case.cast_row(big).is_some(), case.any_says(tribe), "{what}");
                }
                // One that adds mana for each may be activated for none.
                assert_eq!(row.is_some(), reads || n == FOR_EACH_, "{what}");
                let Some(row) = row else { return };
                case.act(&row);
                let made = if n == ALTAR_ || n == TAPPER_ { 1 } else if reads { 3 } else { 0 };
                assert_eq!(case.g.state.player(YOU).pool.get(Mana::G), made, "{what}");
                let gone = creatures.iter().filter(|&&id| !case.g.state.battlefield().contains(&id)).count();
                assert_eq!(gone, usize::from(n == ALTAR_), "{what}");
                let tapped = creatures.iter().filter(|&&id| case.g.state.battlefield().contains(&id) && case.g.state.obj(id).tapped).count();
                assert_eq!(tapped, usize::from(n == TAPPER_), "{what}");
            });
        }
    }
}

/// "Spend this mana only to cast Goblin spells" (CR 106.6): as what it could pay for is judged, on the menu, and on the mana made.
#[test]
fn what_the_mana_may_be_spent_on_is_said_by_the_abilitys_own_text() {
    for &(tribe, member, _) in &TRIBES {
        each_case(CAVERN_, |mut case| {
            let what = format!("{}, {tribe:?}", case.what);
            let spell = put_in(&mut case.g, member, Zone::hand(YOU));
            let row = case.row().expect("the ability");
            assert_eq!(case.cast_row(spell).is_some(), case.any_says(tribe), "{what}");
            assert_eq!(row.restriction, Some(ManaRestriction::Subtypes(SubtypeSpells::of(case.word))), "{what}");
            case.act(&row);
            assert_eq!(case.cast_row(spell).is_some(), case.word == tribe, "{what}, with the mana made");
        });
    }
}

/// "When that mana is spent to cast a Goblin spell" (CR 603.7a, 106.3) is said by the ability that made the mana, whose words go with
/// it.
#[test]
fn what_spending_the_mana_triggers_is_said_by_the_abilitys_own_text() {
    for &(tribe, member, _) in &TRIBES {
        each_case(PATH_, |mut case| {
            let what = format!("{}, {tribe:?}", case.what);
            let spell = put_in(&mut case.g, member, Zone::hand(YOU));
            let row = case.row().expect("the ability");
            case.act(&row);
            let cast = case.cast_row(spell).expect("the spell");
            case.act(&cast);
            let triggers = case.word == tribe;
            assert_eq!(case.g.state.stack.len(), if triggers { 2 } else { 1 }, "{what}");
            resolve(&mut case.g);
            assert_eq!(life_gained(&case.g), if triggers { told(case.word) } else { 0 }, "{what}");
        });
    }
}

/// A triggered mana ability (CR 605.1b): what it would add is counted in what can be paid, and whether it triggers, its "if" and what
/// it adds as it resolves are its text's.
#[test]
fn a_triggered_mana_ability_is_counted_and_resolved_in_its_own_text() {
    for &(tribe, _, member) in &TRIBES {
        each_case(FLARE_, |mut case| {
            let what = format!("{}, {tribe:?}", case.what);
            let tapped = put(&mut case.g, member);
            let two = put_in(&mut case.g, &TWO, Zone::hand(YOU));
            to_priority(&mut case.g);
            assert_eq!(case.cast_row(two).is_some(), case.any_says(tribe), "{what}");
            let tap = options(&case.g).into_iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(tapped)).expect("its mana ability");
            case.act(&tap);
            let made = 1 + u32::from(case.word == tribe) + u32::from(case.other == Some(tribe));
            assert_eq!(u32::from(case.g.state.player(YOU).pool.get(Mana::G)), made, "{what}");
        });
    }
}

/// "Spend only black mana on X" (CR 107.3, 602.2b): as the most X could be is advised, and as X is paid.
#[test]
fn what_pays_x_is_said_by_the_abilitys_own_text() {
    for had in EVERY {
        let mut case = case(RATS_, had, false, false).expect("an object that has it");
        let holder = case.holder;
        // The object's own text says "red" now; a given one says "black" still.
        let words = (Word::Color(Color::Black), Word::Color(Color::Red));
        cantrip_mechanics::text_change::change(&mut cx(&mut case.g), holder, holder, words, Duration::Indefinite);
        let given = !matches!(had, Had::Printed | Had::Copied);
        for mana in [Mana::B, Mana::B, Mana::R] {
            cantrip_api::Game::add_mana(&mut cx(&mut case.g), YOU, mana, 1);
        }
        let row = case.row().expect("the ability");
        let r = case.g.pending().cloned().expect("a question");
        case.g.answer(r.id, r.player, Answer::Act(Action::of(&row))).expect("a legal action");
        case.g.run();
        let r = case.g.pending().cloned().expect("a question");
        let RequestKind::PayCosts { source, least, most, announcing: true, x_cost, .. } = &r.kind else { panic!("expected X, got {:?}", r.kind) };
        let most = crate::advice::most_affordable_x(&crate::advice::Advice::new(&case.g), YOU, *source, x_cost.as_deref().expect("paid in mana"), *least, *most);
        assert_eq!(most, Some(if given { 2 } else { 1 }), "{had:?}");
        case.g.answer(r.id, r.player, Answer::Announce(1)).expect("a legal answer");
        settle(&mut case.g);
        let pool = case.g.state.player(YOU).pool;
        assert_eq!((pool.get(Mana::B), pool.get(Mana::R)), if given { (1, 1) } else { (2, 0) }, "{had:?}");
    }
}

/// "Add one mana of any color among other Goblins you control" (CR 106.5): as what it could pay for is judged, as what it would
/// make through a replacement of its mana is said, and as what the permanent could produce is asked (CR 106.7).
#[test]
fn the_colors_of_its_mana_are_said_by_the_abilitys_own_text() {
    for &(tribe, member, _) in &TRIBES {
        each_case(COLORS_, |mut case| {
            let what = format!("{}, {tribe:?}", case.what);
            put(&mut case.g, member);
            let spell = put_in(&mut case.g, &TWO, Zone::hand(YOU));
            put(&mut case.g, &DOUBLER);
            to_priority(&mut case.g);
            assert_eq!(case.cast_row(spell).is_some(), case.any_says(tribe), "{what}");
            let green = if case.any_says(tribe) { ColorSet::of(Color::Green) } else { ColorSet::NONE };
            assert_eq!(case.g.producible_types(case.holder), (green, false), "{what}");
            let yields = crate::advice::replaced_mana_yields(&crate::advice::Advice::new(&case.g), YOU, case.holder, case.index as u8);
            assert_eq!(yields, (case.word == tribe).then(|| vec![(Some(Mana::G), vec![ManaPool([0, 0, 0, 0, 2, 0])])]), "{what}");
        });
    }
}

/// The most X could be is advised at what the ability's own text makes it cost (CR 601.2f by way of 602.2b).
#[test]
fn the_most_x_is_advised_at_what_the_abilitys_own_text_makes_it_cost() {
    for &(tribe, member, _) in &TRIBES {
        each_case(CHEAPER_X_, |mut case| {
            let what = format!("{}, {tribe:?}", case.what);
            put(&mut case.g, member);
            for _ in 0..4 {
                cantrip_api::Game::add_mana(&mut cx(&mut case.g), YOU, Mana::G, 1);
            }
            let row = case.row().expect("the ability");
            let r = case.g.pending().cloned().expect("a question");
            case.g.answer(r.id, r.player, Answer::Act(Action::of(&row))).expect("a legal action");
            case.g.run();
            let r = case.g.pending().cloned().expect("a question");
            let RequestKind::PayCosts { source, least, most, announcing: true, x_cost, .. } = &r.kind else { panic!("expected X, got {:?}", r.kind) };
            let most = crate::advice::most_affordable_x(&crate::advice::Advice::new(&case.g), YOU, *source, x_cost.as_deref().expect("paid in mana"), *least, *most);
            assert_eq!(most, Some(if case.word == tribe { 4 } else { 1 }), "{what}");
        });
    }
}

/// A triggered mana ability made for the turn (CR 603.7, 605.1b, 605.4a) is asked, and resolves, in the words of the text that made
/// it, whatever its source says since.
#[test]
fn a_delayed_mana_ability_resolves_in_the_words_it_was_made_in() {
    for &(tribe, _, member) in &TRIBES {
        each_case(TIDE_, |mut case| {
            let what = format!("{}, {tribe:?}", case.what);
            let texts = case.g.state.battlefield().to_vec();
            let tapped = put(&mut case.g, member);
            let row = case.row().expect("the ability");
            case.act(&row);
            resolve(&mut case.g);
            for id in texts {
                for (from, _, _) in TRIBES {
                    change(&mut case.g, id, from, Subtype::Merfolk);
                }
            }
            let tap = options(&case.g).into_iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(tapped)).expect("its mana ability");
            case.act(&tap);
            assert_eq!(case.g.state.player(YOU).pool.get(Mana::G), if case.word == tribe { 2 } else { 1 }, "{what}");
        });
    }
}

/// The cards a mana ability could discard, each for another activation, are those its own text names (CR 602.2b, 601.2h).
#[test]
fn the_cards_a_mana_ability_discards_are_found_in_its_own_text() {
    for &(tribe, member, _) in &TRIBES {
        each_case(DISCARDING_, |mut case| {
            let none = case.g.clone();
            // With one of each besides, so that each of two abilities on one object has something to discard.
            for mixed in [false, true] {
                case.g = none.clone();
                for _ in 0..3 {
                    put_in(&mut case.g, member, Zone::hand(YOU));
                }
                for (_, card, _) in TRIBES.iter().filter(|(other, ..)| mixed && *other != tribe) {
                    put_in(&mut case.g, card, Zone::hand(YOU));
                }
                let big = put_in(&mut case.g, &BIG, Zone::hand(YOU));
                assert_eq!(case.row().is_some(), mixed || case.word == tribe, "{}, {tribe:?}, {mixed}", case.what);
                assert_eq!(case.cast_row(big).is_some(), case.any_says(tribe), "{}, {tribe:?}, {mixed}", case.what);
            }
        });
    }
}

/// What could be paid for an ability once its life is paid, or once a mana ability has taken a permanent that held another in exile,
/// is read in the ability's own text (CR 601.2g-h by way of 602.2b, 610.3). No board after the mana ability is made for the offer's
/// guess: where only the permanent's leaving could pay, it says it can't tell, and never that it looks payable.
#[test]
fn a_cost_judged_on_another_board_is_read_in_the_abilitys_own_text() {
    for &(tribe, member, _) in &TRIBES {
        each_case(EATER_, |mut case| {
            put(&mut case.g, &ALTAR_OF_CREATURES);
            let cage = put(&mut case.g, &BIG);
            held(&mut case.g, cage, member);
            let looks = case.looks();
            assert!(looks.worth_trying(), "{}, {tribe:?}: {looks:?}", case.what);
            if case.word != tribe {
                assert_ne!(looks, Looks::Payable, "{}, {tribe:?}", case.what);
            }
        });
        each_case(PAINED_, |mut case| {
            put(&mut case.g, &FEWER);
            put(&mut case.g, member);
            assert_eq!(case.row().is_some(), case.word == tribe, "{}, {tribe:?}", case.what);
        });
    }
}

/// What is tapped for an ability's cost is kept from the mana abilities that could take it (CR 601.2g-h by way of 602.2b), found in
/// the ability's own text, whichever mana abilities are judged with it.
#[test]
fn what_is_tapped_for_a_cost_is_found_in_the_abilitys_own_text() {
    for outlet in &OUTLETS {
        for &(tribe, member, _) in &TRIBES {
            each_case(JOINER_, |mut case| {
                put(&mut case.g, outlet);
                put(&mut case.g, member);
                put(&mut case.g, &BIG);
                let looks = case.looks();
                if case.word == tribe {
                    assert!(looks.worth_trying(), "{}, {tribe:?}, {}: {looks:?}", case.what, outlet.name);
                } else {
                    assert_ne!(looks, Looks::Payable, "{}, {tribe:?}, {}", case.what, outlet.name);
                }
            });
        }
    }
}

/// What a static ability of the same object adds to the cost of a given ability (CR 118.8, 602.2b), or takes off it (CR 601.2f), is
/// the object's own text: as it is judged, as it is paid, and as what its payment frees is judged.
#[test]
fn what_a_static_ability_does_to_the_cost_is_read_in_its_own_text() {
    // The ability given says Elf, the object's own text Orc.
    let changed = |own: &'static CardDef, of: &'static CardDef, beside: &[&'static CardDef]| {
        let mut g = game_with(&table());
        g.state.update_player(YOU, |p| p.turn_began = 1);
        let id = put(&mut g, own);
        let giver = put(&mut g, &FILLER);
        change(&mut g, giver, Subtype::Goblin, Subtype::Elf);
        change(&mut g, id, Subtype::Goblin, Subtype::Orc);
        let given = AbilityRef { card: g.cards.id_of(of), index: 0 };
        cantrip_api::Game::add_effect(&mut cx(&mut g), giver, id, EffectKind::AddAbility(given), Duration::Indefinite);
        let beside: Vec<ObjectId> = beside.iter().map(|&def| put(&mut g, def)).collect();
        (g, id, beside)
    };
    let offered = |g: &mut Game, id: ObjectId| {
        to_priority(g);
        options(g).into_iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(id))
    };
    // With a condition of the ability's own that an Elf meets, and with none.
    for (of, others) in [(&ONLY_IF, &[&GOBLIN, &ELF] as &[&'static CardDef]), (&TIDE, &[&GOBLIN])] {
        let (mut g, levy, _) = changed(&LEVY, of, others);
        assert!(offered(&mut g, levy).is_none(), "{}: no Orc to sacrifice", of.name);
        let (mut g, levy, beside) = changed(&LEVY, of, &[others, &[&ORC]].concat());
        let row = offered(&mut g, levy).expect("an Orc for the cost");
        let r = g.pending().cloned().expect("a question");
        g.answer(r.id, r.player, Answer::Act(Action::of(&row))).expect("a legal action");
        settle(&mut g);
        let left: Vec<bool> = beside.iter().map(|id| g.state.battlefield().contains(id)).collect();
        assert_eq!(left, beside.iter().map(|id| Some(id) != beside.last()).collect::<Vec<_>>(), "{}: the Orc alone", of.name);
        assert_eq!(g.state.stack.len(), 1, "{}", of.name);
    }
    // A cost change of the object's own, for an Orc; the ability's, for an Elf.
    for (member, free) in [(&ORC, true), (&ELF, false)] {
        let (mut g, rebate, _) = changed(&REBATE, &PRICED, &[member]);
        assert_eq!(offered(&mut g, rebate).is_some(), free, "{}", member.name);
    }
    // Its {G}, which takes the Orc, and the land the Orc held.
    for (cage, paid) in [(&ORC, true), (&ELF, false)] {
        let (mut g, _, beside) = changed(&LEVY, &GOBLIN_DORK, &[&ELF, cage]);
        held(&mut g, beside[1], &PLENTY);
        let big = put_in(&mut g, &BIG, Zone::hand(YOU));
        to_priority(&mut g);
        assert_eq!(options(&g).iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(big)), paid, "an Orc holds the land: {paid}");
    }
}

/// A triggered mana ability of the very permanent whose given mana ability is judged is its own text (CR 605.1b).
#[test]
fn a_triggered_mana_ability_of_the_tapped_permanent_is_its_own_text() {
    for (to, pays) in [(Subtype::Elf, true), (Subtype::Orc, false)] {
        let mut g = game_with(&table());
        g.state.update_player(YOU, |p| p.turn_began = 1);
        let echo = put(&mut g, &ECHO);
        let given = AbilityRef { card: g.cards.id_of(&GOBLIN_DORK), index: 0 };
        let giver = put(&mut g, &FILLER);
        change(&mut g, giver, Subtype::Goblin, Subtype::Merfolk);
        cantrip_api::Game::add_effect(&mut cx(&mut g), giver, echo, EffectKind::AddAbility(given), Duration::Indefinite);
        change(&mut g, echo, Subtype::Goblin, to);
        let two = put_in(&mut g, &TWO, Zone::hand(YOU));
        to_priority(&mut g);
        assert_eq!(options(&g).iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(two)), pays, "{to:?}");
    }
}

// --- Static abilities ------------------------------------------------------------------------------------------------------

fn goblins(view: &dyn LayerQuery, source: ObjectId, _: ObjectId, chars: &Chars) -> bool {
    chars.has_subtype(view.words(source).subtype(Subtype::Goblin))
}

fn plus_one(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    // What it does is read in its text as whom it affects is.
    if chars.has_subtype(view.words(source).subtype(Subtype::Goblin)) {
        chars.power = chars.power.map(|p| p + 1);
    }
}

fn plus_ten_if_changed(view: &dyn LayerQuery, id: ObjectId, chars: &mut Chars) {
    if view.words(id).subtype(Subtype::Goblin) == Subtype::Elf {
        chars.power = chars.power.map(|p| p + 10);
    }
}

fn give_sacrifice(view: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.grant_ability_from(AbilityRef { card: view.cards().id_of(&SACRIFICE), index: 0 }, ObjectId::NONE);
}

fn give_lord<const N: u8>(view: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.grant_ability_from(AbilityRef::delayed(view.cards().id_of(&LORD), N), ObjectId::NONE);
}

/// Gives Bears static abilities: one that affects others, one that affects its object alone, and one that gives others an ability it
/// quotes.
static LORD: CardDef = CardDef {
    name: "Given Text Lord",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[
        static_ability(Layer::Ability, bears, give_lord::<0>, "Bears have \"Goblins get +1/+0.\""),
        static_ability(Layer::Ability, bears, give_lord::<1>, "Bears have \"This creature gets +10/+0 as long as this says Elf.\""),
        static_ability(Layer::Ability, bears, give_lord::<2>, "Bears have \"Goblins have 'Sacrifice a Goblin: Gain Goblin life.'\""),
    ],
    delayed: &[
        granted_static_ability(Layer::PtModify, goblins, plus_one, "Goblins get +1/+0."),
        granted_static(Layer::PtModify, plus_ten_if_changed, "This creature gets +10/+0 as long as this says Elf."),
        granted_static_ability(Layer::Ability, goblins, give_sacrifice, "Goblins have \"Sacrifice a Goblin: Gain Goblin life.\""),
    ],
    ..CardDef::BLANK
};

/// What a given static ability affects and does is said by the text that gave it, as is the ability it quotes (CR 613.1f, 612.3).
#[test]
fn a_given_static_ability_is_asked_in_the_giving_text() {
    for resolved in [false, true] {
        for text in [false, true] {
            for holder in [false, true] {
                let what = format!("by a resolved effect: {resolved}, its text changed: {text}, its object's: {holder}");
                let mut g = game_with(&table());
                let bear = put(&mut g, &BEAR);
                let giver = put(&mut g, if resolved { &FILLER } else { &LORD });
                if text {
                    change(&mut g, giver, Subtype::Goblin, Subtype::Elf);
                }
                if resolved {
                    for n in 0..3 {
                        let ability = AbilityRef::delayed(g.cards.id_of(&LORD), n);
                        cantrip_api::Game::add_effect(&mut cx(&mut g), giver, bear, EffectKind::AddAbility(ability), Duration::Indefinite);
                    }
                }
                if holder {
                    change(&mut g, bear, Subtype::Goblin, Subtype::Orc);
                }
                let word = if text { Subtype::Elf } else { Subtype::Goblin };
                assert_eq!(g.chars(bear).power, Some(if text { 12 } else { 2 }), "{what}");
                let sacrifice = AbilityRef { card: g.cards.id_of(&SACRIFICE), index: 0 };
                for &(tribe, member, _) in &TRIBES {
                    let what = format!("{what}, {tribe:?}");
                    let id = put(&mut g, member);
                    let chars = g.chars(id);
                    assert_eq!(chars.power, Some(if tribe == word { 2 } else { 1 }), "{what}");
                    let slot = chars.abilities.iter().position(|a| *a == Some(sacrifice));
                    assert_eq!(slot.is_some(), tribe == word, "{what}");
                    if let Some(slot) = slot {
                        let words = layers::granted_words_at(g.cards, &g.state, &g.log, id, &chars, slot).expect("a given ability");
                        assert_eq!(words.subtype(Subtype::Goblin), word, "{what}");
                    }
                }
            }
        }
    }
}

// --- On the stack ----------------------------------------------------------------------------------------------------------

fn a_spell(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, chars: &Chars) -> bool {
    chars.is(CardType::Creature)
}

fn give_patron(view: &dyn LayerQuery, _: ObjectId, chars: &mut Chars) {
    chars.grant_ability_from(AbilityRef::delayed(view.cards().id_of(&PATRON), 0), ObjectId::NONE);
}

fn this_goblin_spell(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    matches!(event, Event::SpellCast { spell, .. } if *spell == source && q.chars(source).has_subtype(q.words(source).subtype(Subtype::Goblin)))
        .then_some(Fired::default())
}

/// "Creature spells have 'When you cast this spell, if it's a Goblin, gain Goblin life.'" (Thrumming Stone's way of giving ripple.)
static PATRON: CardDef = CardDef {
    name: "Given Text Patron",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, a_spell, give_patron, "Creature spells have \"When you cast this spell, if it's a Goblin, gain Goblin life.\"").everywhere()],
    delayed: &[triggered(when_this_spell_is_cast(this_goblin_spell), tell_word, "When you cast this spell, if it's a Goblin, gain Goblin life.")],
    ..CardDef::BLANK
};

/// A triggered ability given to a spell is asked, and resolves, in the giving text (CR 612.3, 113.6k).
#[test]
fn a_triggered_ability_given_to_a_spell_reads_the_giving_text() {
    for text in [false, true] {
        for &(tribe, member, _) in &TRIBES {
            let mut g = game_with(&table());
            let patron = put(&mut g, &PATRON);
            if text {
                change(&mut g, patron, Subtype::Goblin, Subtype::Elf);
            }
            let spell = put_in(&mut g, member, Zone::hand(YOU));
            cantrip_api::Game::add_mana(&mut cx(&mut g), YOU, Mana::G, 1);
            to_priority(&mut g);
            let cast = options(&g).into_iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(spell)).expect("the spell");
            let r = g.pending().cloned().expect("a question");
            g.answer(r.id, r.player, Answer::Act(Action::of(&cast))).expect("a legal action");
            settle(&mut g);
            let word = if text { Subtype::Elf } else { Subtype::Goblin };
            assert_eq!(g.state.stack.len(), if tribe == word { 2 } else { 1 }, "its text changed: {text}, {tribe:?}");
            resolve(&mut g);
            assert_eq!(life_gained(&g), if tribe == word { told(word) } else { 0 }, "its text changed: {text}, {tribe:?}");
        }
    }
}

// --- Beside an ability ---------------------------------------------------------------------------------------------------

fn one_more_for_goblins(q: &dyn Query, source: ObjectId, blocker: ObjectId) -> u32 {
    u32::from(q.chars(blocker).has_subtype(q.words(source).subtype(Subtype::Goblin)))
}

fn goblins_affected(q: &dyn Query, asker: &Asker, _: Target, id: ObjectId) -> bool {
    q.chars(id).has_subtype(word(q, asker))
}

/// "Goblins can block an additional creature", as a static ability and as the rule a resolved ability makes.
static GUARD: CardDef = CardDef {
    name: "Given Text Guard",
    types: TypeSet::of(&[CardType::Enchantment]),
    additional_blocks: &[one_more_for_goblins],
    lasting_rules: &[LastingRule { text: "Goblins can block an additional creature this turn.", rule: LastingRuleKind::AdditionalBlocks(1), applies: goblins_affected }],
    ..CardDef::BLANK
};

/// A static ability of the object whose ability is being read is its own text (CR 612.3, 113.7a), not that ability's.
#[test]
fn a_static_ability_asked_while_an_ability_of_its_object_is_read_is_its_own_text() {
    let mut g = game_with(&table());
    let guard = put(&mut g, &GUARD);
    let members = TRIBES.map(|(tribe, member, _)| (tribe, put(&mut g, member)));
    change(&mut g, guard, Subtype::Goblin, Subtype::Elf);
    let printed = Words::NONE;
    cx(&mut g).as_ability(guard, printed, |cx| {
        assert_eq!(cx.words(guard).subtype(Subtype::Goblin), Subtype::Goblin, "the ability's own");
        for (tribe, id) in members {
            assert_eq!(crate::turn::block_capacity(cx, id, &[guard]), if tribe == Subtype::Elf { 2 } else { 1 }, "{tribe:?}");
        }
        assert_eq!(cx.words(guard).subtype(Subtype::Goblin), Subtype::Goblin, "and again after");
    });
}

/// A resolved "can block an additional creature" rule keeps the words it was made in (CR 611.2c), whatever its source says now.
#[test]
fn a_lasting_additional_block_keeps_the_words_it_was_made_in() {
    let mut g = game_with(&table());
    let source = put(&mut g, &FILLER);
    let members = TRIBES.map(|(tribe, member, _)| (tribe, put(&mut g, member)));
    let (card, timestamp) = (g.cards.id_of(&GUARD), g.state.timestamp());
    let kind = EffectKind::LastingRule { card, index: 0, about: Target::None };
    g.state.effect_push(ContinuousEffect { source, controller: YOU, timestamp, affected: source, kind, duration: Duration::EndOfTurn, words: Words::NONE });
    change(&mut g, source, Subtype::Goblin, Subtype::Elf);
    for (tribe, id) in members {
        assert_eq!(crate::turn::block_capacity(&cx(&mut g), id, &[]), if tribe == Subtype::Goblin { 2 } else { 1 }, "{tribe:?}");
    }
}

/// The printed cards (CR 602.5b, 605.3b): what Koh, the Face Stealer has of Elvish Archdruid, Lys Alana Dignitary and Bloodline
/// Keeper is offered as the card it chose says, whatever Koh's text was changed to say.
#[test]
fn kohs_activated_abilities_are_offered_in_the_chosen_cards_words() {
    static VAMPIRE: CardDef = CardDef { name: "Given Text Vampire", subtypes: SubtypeSet::of(&[Subtype::Vampire]), ..BEAR };
    static ELF_CARD: CardDef = CardDef { name: "Given Text Elf Card", subtypes: SubtypeSet::of(&[Subtype::Elf]), ..BEAR };
    for (name, from, changed) in [
        ("Elvish Archdruid", Subtype::Elf, false),
        ("Elvish Archdruid", Subtype::Elf, true),
        ("Lys Alana Dignitary", Subtype::Elf, false),
        ("Lys Alana Dignitary", Subtype::Elf, true),
        ("Bloodline Keeper", Subtype::Vampire, false),
        ("Bloodline Keeper", Subtype::Vampire, true),
    ] {
        let mut g = game_with(&[&VAMPIRE, &ELF_CARD]);
        g.state.update_player(YOU, |p| p.turn_began = 1);
        let lender = real(&g, name);
        let (koh, _) = koh_with(&mut g, lender);
        for _ in 0..5 {
            put(&mut g, if from == Subtype::Elf { &ELF_CARD } else { &VAMPIRE });
        }
        put_in(&mut g, &ELF_CARD, Zone::graveyard(YOU));
        cantrip_api::Game::add_mana(&mut cx(&mut g), YOU, Mana::B, 1);
        if changed {
            change(&mut g, koh, from, Subtype::Goblin);
        }
        to_priority(&mut g);
        let says = match name {
            "Elvish Archdruid" => "for each Elf",
            "Lys Alana Dignitary" => "Elf card",
            _ => "five or more Vampires",
        };
        let index = g.chars(koh).abilities().position(|a| g.cards.ability(a).text().contains(says)).expect("the lent ability");
        let offered = options(&g).iter().any(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(koh) && usize::from(o.index) == index);
        assert!(offered, "{name}, Koh's text changed: {changed}");
        if name == "Elvish Archdruid" {
            assert_eq!(crate::advice::worked_out_mana_yields(&g, YOU, koh, index as u8), Some(vec![ManaPool([0, 0, 0, 0, 5, 0])]), "Koh's text changed: {changed}");
        }
    }
}

// --- Static abilities asked in the middle of one ability ---------------------------------------------------------------------

thread_local! {
    /// Each rule of `RULES` asked, with what it reads for "Goblin".
    static HEARD: std::cell::RefCell<Vec<(&'static str, Subtype)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Notes what the rule `name` of `source` reads for "Goblin", and answers `says` for it.
fn hear<T>(q: &dyn Query, source: ObjectId, name: &'static str, says: T) -> T {
    HEARD.with_borrow_mut(|heard| heard.push((name, q.words(source).subtype(Subtype::Goblin))));
    says
}

/// One object with a rule of every kind a static ability makes that the engine asks of a card as it is, each saying what changes
/// nothing. A new kind of rule is added here (`CardDef`).
static RULES: CardDef = CardDef {
    name: "Given Text Rules",
    types: TypeSet::of(&[CardType::Enchantment]),
    cast_rules: &[|q, me, _, _| hear(q, me.source, "cast", true)],
    spell_rules: &[|q, me, _, _| hear(q, me.source, "spell", true)],
    enter_rules: &[|q, me, _| hear(q, me.source, "enter", true)],
    permanent_enter_rules: &[|q, me, _| hear(q, me.source, "permanent enter", true)],
    land_play_rules: &[|q, me, _, _, _| hear(q, me.source, "land play", true)],
    activation_rules: &[|q, me, _, _, _| hear(q, me.source, "activation", true)],
    cost_changes: &[|q, source, _, _, _| hear(q, source, "cost change", CostDelta::NONE)],
    cost_additions: &[|q, source, _, _| hear(q, source, "cost addition", None)],
    grants_pay_with: &[|q, source, _, _| hear(q, source, "pay with", PayWith::NONE)],
    ability_alternatives: &[|q, me, _, _, _| hear(q, me.source, "ability alternative", None)],
    spend_any_mana: &[|q, me, _| hear(q, me.source, "spend any", AnyMana::No)],
    spend_as_though: &[|q, me, _, _, _| hear(q, me.source, "spend as though", false)],
    life_for_symbols: &[LifeForSymbol { color: Color::Black, life: 2, payer: |q, me, _| hear(q, me.source, "life for symbols", false) }],
    flash_rules: &[|q, me, _, _| hear(q, me.source, "flash", false)],
    activate_as_though_haste: &[|q, me, _| hear(q, me.source, "haste to activate", false)],
    instant_activation: &[|q, me, _, _, _| hear(q, me.source, "instant activation", false)],
    granted_ways: &[GrantedWay { text: "", cost: |q, me, _, _| hear(q, me.source, "way", None), ..GrantedWay::CAST }],
    spell_alternatives: &[SpellAlternative {
        text: "",
        applies: |q, me, _, _| hear(q, me.source, "spell alternative", false),
        cost: InsteadOfManaCost::WithoutPaying,
        flash: false,
        kind: WayKind::Other,
    }],
    exile_casts: &[ExileCast { allows: |q, me, _, _| hear(q, me.source, "exile cast", false), from: ZoneKind::Exile, lands: true, ..cantrip_mechanics::cast_from_your_graveyard::PERMISSION }],
    granted_miracles: &[GrantedMiracle { text: "", has: |q, me, _| hear(q, me.source, "miracle", false), cost: |_, _| None, less: 0 }],
    play_rules: &[
        PlayRule::LibraryTop,
        PlayRule::LibraryTopSpells(|q, me, _| hear(q, me.source, "library top", false), None),
        PlayRule::MaximumHandSizeOf(|q, me, _| hear(q, me.source, "hand size", false), |_, _| None),
    ],
    block_rules: &[|q, source, _, _| hear(q, source, "block", true)],
    landwalk_exceptions: &[|q, me, _, _| hear(q, me.source, "landwalk", Keywords::NONE)],
    additional_blocks: &[|q, source, _| hear(q, source, "additional blocks", 0)],
    block_capacities: &[|q, source, _| hear(q, source, "block capacity", None)],
    blocker_limits: &[|q, source, _| hear(q, source, "blocker limit", None)],
    block_requirements: &[|q, source, _, _| hear(q, source, "block requirement", false)],
    must_be_blocked: &[|q, source, _| hear(q, source, "must be blocked", false)],
    block_costs: &[|q, me, _, _| hear(q, me.source, "block cost", None)],
    attack_rules: &[|q, me, _, _| hear(q, me.source, "attack", true)],
    attack_costs: &[|q, me, _, _| hear(q, me.source, "attack cost", None)],
    attack_cost_rules: &[AttackPayment { applies: |q, me, _, _| hear(q, me.source, "attack sacrifice", false), cost: sacrifice(1, a_goblin), grouped: false, one: "", many: "" }],
    attack_limits: &[|q, me, _| hear(q, me.source, "attack limit", None)],
    attacks_despite_defender: &[|q, me, _, _| hear(q, me.source, "despite defender", false)],
    combat_groups: &[CombatGroupRule { role: CombatRole::Attacker, about: Some(|q, me, _| hear(q, me.source, "combat group", false)), at_least: 0, at_most: 9 }],
    goads: &[|q, me, _| hear(q, me.source, "goad", false)],
    unpreventable_damage: &[|q, me, _, _, _| hear(q, me.source, "unpreventable", false)],
    unredirectable_damage: &[|q, me, _, _, _| hear(q, me.source, "unredirectable", false)],
    uncounterable_abilities: &[|q, me, _| hear(q, me.source, "uncounterable", false)],
    mana_kept: &[|q, me, _, _| hear(q, me.source, "mana kept", false)],
    mana_lost_becomes: &[|q, me, _| hear(q, me.source, "mana becomes", None)],
    cant_gain_life: &[|q, me, _| hear(q, me.source, "gain life", false)],
    cant_lose_life: &[|q, me, _| hear(q, me.source, "lose life", false)],
    cant_draw: &[|q, me, _, _| hear(q, me.source, "draw", false)],
    sacrifice_bans: &[|q, me, _| hear(q, me.source, "sacrifice", false)],
    regeneration_bans: &[|q, me, _| hear(q, me.source, "regeneration", false)],
    damage_by_toughness: &[|q, me, _| hear(q, me.source, "damage by toughness", false)],
    tap_power: &[|q, me, power, _| hear(q, me.source, "tap power", power)],
    stations_by_toughness: &[|q, me, _| hear(q, me.source, "station", false)],
    damage_stays: &[|q, me, _| hear(q, me.source, "damage stays", false)],
    zero_loyalty_stays: &[|q, me, _| hear(q, me.source, "loyalty", false)],
    legend_rule_exempt: &[|q, me, _| hear(q, me.source, "legend", false)],
    skip_steps: &[SkipStep { applies: |q, me, _| hear(q, me.source, "skip step", false), step: Step::Draw }],
    trigger_rules: &[|q, me, _, _| hear(q, me.source, "trigger", false)],
    additional_triggers: &[|q, me, _, _| hear(q, me.source, "additional trigger", false)],
    replacements: &[replacement(ReplacementKind::Draw, |q, me, _| hear(q, me.source, "draw replaced", true), |q, me, _| hear(q, me.source, "drawn instead", ()), "draws")],
    ..CardDef::BLANK
};

/// "Enchant creature", which reads its words.
static MANTLE: CardDef = CardDef {
    name: "Given Text Mantle",
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(target(|q, me, _| hear(q, me.source, "enchant", true))),
    ..CardDef::BLANK
};

/// "Whenever a permanent is tapped for mana, add {G}", whoever the triggers of mana abilities are counted for.
static ANY_TAP: CardDef = CardDef {
    name: "Given Text Any Tap",
    types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[triggered(when_asked(EventMask::TAPPED, |_, _, event| matches!(event, Event::TappedForMana { .. }).then_some(Fired::default())), add_green, "Whenever a permanent is tapped for mana, add {G}.")
        .mana_ability(TriggeredMana::One(Mana::G))],
    ..CardDef::BLANK
};

/// Every static ability of an object is asked in the object's own text while one ability of that object is being read in another -
/// announced, paid for or resolved (CR 612.3, 113.7a): whichever kind of rule it is, and whatever asks it.
#[test]
fn every_static_rule_asked_while_an_ability_of_its_object_is_read_is_its_own_text() {
    use crate::static_rules as rules;
    let mut g = game_with(&[&RULES, &GOBLIN, &GOBLIN_DORK, &ANY_TAP, &PRICED, &BIG, &MANTLE]);
    g.state.update_player(YOU, |p| p.turn_began = 1);
    let source = put(&mut g, &RULES);
    // Given abilities of its own, in the giving text: a mana ability and another.
    let giver = put(&mut g, &FILLER);
    for def in [&GOBLIN_DORK, &PRICED] {
        let given = AbilityRef { card: g.cards.id_of(def), index: 0 };
        cantrip_api::Game::add_effect(&mut cx(&mut g), giver, source, EffectKind::AddAbility(given), Duration::Indefinite);
    }
    let creature = put(&mut g, &GOBLIN);
    put(&mut g, &ANY_TAP);
    let wraith = real(&g, "Bog Wraith");
    let walker = put(&mut g, wraith);
    let forest = real(&g, "Forest");
    let land = put_in(&mut g, forest, Zone::hand(YOU));
    let big = put_in(&mut g, &BIG, Zone::hand(YOU));
    let dead = put_in(&mut g, &BIG, Zone::graveyard(YOU));
    put_in(&mut g, &BIG, Zone::exile(YOU));
    // Judged as each of its faces too.
    let faces = real(&g, "Bonecrusher Giant");
    put_in(&mut g, faces, Zone::hand(YOU));
    let mantle = put(&mut g, &MANTLE);
    change(&mut g, mantle, Subtype::Goblin, Subtype::Elf);
    let (top, big_card) = (g.state.library_top(YOU).expect("a library"), g.cards.id_of(&BIG));
    g.state.update_obj(top, |o| o.card = big_card);
    change(&mut g, source, Subtype::Goblin, Subtype::Elf);
    let cards = g.cards;
    let forest = cards.id_of(forest);
    HEARD.take();

    // What a player may do, and what each would cost: with the object's own mana abilities taken up among them.
    crate::actions::payable_options(&mut cx(&mut g), YOU);
    cx(&mut g).as_ability(source, Words::NONE, |cx| {
        crate::actions::payable_options(cx, YOU);
        crate::permissions::maximum_hand_size(cx, YOU);
        crate::permissions::has_granted_way(cx, cards, dead);
        let opponent = Target::Player(PlayerId(1));
        let item = crate::actions::stack_item(StackKind::Triggered, source, AbilityRef { card: cards.id_of(&ANY_TAP), index: 0 }, YOU, &[]);
        rules::cast_barred(cx, YOU);
        let bans = rules::spell_bans(cx, YOU);
        rules::spell_forbidden(cx, &bans, YOU, big);
        rules::enter_banned(cx, &rules::enter_bans(cx), big);
        rules::permanent_enter_banned(cx, &rules::permanent_enter_bans(cx), big);
        rules::land_play_forbidden(cx, &rules::land_play_bans(cx), YOU, land, forest);
        let spending = Spending { player: YOU, source: Some(big), purpose: SpendingFor::Casting };
        rules::lets_spend_any_mana(cx, &rules::any_mana_spenders(cx), &spending);
        rules::spend_as_though(cx, &[(source, YOU, &RULES, None)], YOU);
        rules::symbol_life(cx, YOU);
        rules::symbol_life_sources(cx, YOU);
        rules::grants_flash(cx, &rules::flash_granters(cx), YOU, big);
        rules::activates_as_though_haste(cx, YOU, creature);
        rules::instant_activation(cx, YOU, source, 0);
        rules::miracles(cx, cards, big);
        crate::turn::can_block(cx, creature, walker, &[source]);
        crate::turn::maximum_blockers(cx, creature, &[source]);
        crate::turn::block_capacity(cx, creature, &[source]);
        rules::block_requirements(cx, &[(creature, creature)]);
        rules::block_costs(cx, &[(creature, creature)]);
        rules::attacks_barred(cx, cards, &[creature], &[opponent]);
        rules::attack_costs(cx, &[creature], &[opponent]);
        rules::attack_sacrifices(cx, &[creature], &[opponent]);
        rules::attack_limits(cx, &[opponent]);
        rules::may_attack_despite_defender(cx, cards, creature, opponent);
        rules::combat_groups(cx, CombatRole::Attacker, &[creature]);
        rules::goaders(cx, cards, creature);
        rules::damage_cant_be_prevented(cx, creature, opponent, false);
        rules::damage_cant_be_redirected(cx, creature, opponent, false);
        rules::ability_cant_be_countered(cx, &item);
        rules::mana_kept(cx);
        rules::mana_lost_becomes(cx);
        rules::cant_gain_life(cx, cards, YOU);
        rules::cant_lose_life(cx, cards, YOU);
        rules::cant_draw(cx, cards, YOU, 1);
        rules::cant_be_sacrificed(cx, cards, creature);
        rules::cant_be_regenerated(cx, cards, creature);
        rules::combat_damage_of(cx, creature);
        rules::tapped_power(cx, source, 1, creature);
        rules::stations_by_toughness(cx, creature);
        rules::damage_stays(cx, &[creature]);
        rules::zero_loyalty_stays(cx, creature);
        rules::legend_rule_exempt(cx, creature);
        rules::skips_step(cx, YOU, Step::Draw);
        while let Some(card) = cx.s().library_top(YOU) {
            cx.st().zone_remove(Zone::library(YOU), card);
        }
        crate::replace::draws_only_repeat_an_attempt_from_an_empty_library(cx, YOU);
        assert_eq!(cx.words(source).subtype(Subtype::Goblin), Subtype::Goblin, "and the ability's own after them all");
    });
    cx(&mut g).as_ability(mantle, Words::NONE, |cx| cx.can_attach_to(mantle, creature));
    let heard = HEARD.take();
    let wrong: Vec<_> = heard.iter().filter(|(_, says)| *says != Subtype::Elf).collect();
    assert!(wrong.is_empty(), "asked in the words of an ability of their object: {wrong:?}");
    let mut kinds: Vec<&str> = heard.iter().map(|(name, _)| *name).collect();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds.len(), 59, "every rule was asked: {kinds:?}");
}

/// "As this enters" and "you may have this enter as a copy" of the object itself, each telling what its text calls a Goblin.
static ENTERING: CardDef = CardDef {
    name: "Given Text Entering",
    enters_as_copy: Some(|g, entering| {
        hear(g, entering.object, "enters as a copy", Ok(()))
    }),
    enters: Some(|g, entering| {
        hear(g, entering.object, "enters", Ok(()))
    }),
    ..TEXT
};

/// What modifies how a permanent enters is of its own text, though an ability of the card that another text gave it is what puts it
/// onto the battlefield (CR 612.3, 614.12): the unearth Sedris, the Traitor King gives a Phantasmal Image has Sedris's words, not
/// the "Illusion" the Image is as a copy.
#[test]
fn a_permanent_put_onto_the_battlefield_by_an_ability_it_was_given_enters_by_its_own_text() {
    let mut g = game_with(&[&ENTERING]);
    let giver = put(&mut g, &FILLER);
    change(&mut g, giver, Subtype::Goblin, Subtype::Elf);
    let giving = cantrip_api::words(g.cards, &g.state, giver);
    let card = put_in(&mut g, &ENTERING, Zone::graveyard(YOU));
    HEARD.take();
    cx(&mut g).as_ability(card, giving, |cx| {
        assert_eq!(cx.words(card).subtype(Subtype::Goblin), Subtype::Elf, "the ability's own text");
        assert!(cantrip_api::Game::put_onto_battlefield(cx, card, YOU, false).is_ok());
    });
    assert_eq!(HEARD.take(), [("enters as a copy", Subtype::Goblin), ("enters", Subtype::Goblin)]);
}
