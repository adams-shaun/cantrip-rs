//! A cast is the card's own option (its face, its own cost) and what made it possible (`ActionOption::granted_by`, with
//! `paid_by` for an alternative cost another object gives): every permission that would let a card be cast is an option of
//! its own, and the cast is made by the one chosen, on its terms (CR 601.2b, 601.3, 118.9). The cards here are small
//! probes for the permission machinery, not card implementations. Taken, as rules, from the tests of pull request #147.

use std::sync::OnceLock;

use cantrip_api::*;
use cantrip_rules::{Game as RulesGame, Setup};
use cantrip_state::{Frame, FrameKind};

const ME: PlayerId = PlayerId(0);

static PROBE_SPELL: CardDef = CardDef {
    name: "Route Probe",
    oracle: true,
    cost: ManaCost { generic: 2, ..ManaCost::ZERO },
    has_cost: true,
    types: TypeSet::of(&[CardType::Instant]),
    spell: Some(SpellDef::MODAL),
    ..CardDef::BLANK
};

/// A spell with a waterbend cost of its own, "waterbend {1}" besides its mana cost of {2}.
static BENDER_SPELL: CardDef = CardDef { name: "Route Bender", additional_cost: Some(Cost::waterbend(1, 0)), ..PROBE_SPELL };

/// An alternative cost that names no zone (Force of Will's): open from wherever a permission has the card cast.
static HAND_WAY: WayDef = WayDef {
    text: "hand-named cost",
    cost: Cost::mana(ManaCost::ZERO),
    from: ZoneKind::Hand,
    only_from: false,
    exile_after: false,
    condition: None,
    instant_speed: true,
    enters_attacking: false,
    kind: WayKind::Other,
    turn_up: Cost::NONE,
    turn_up_change: None,
};

/// One that casts it from its owner's graveyard only.
static GRAVEYARD_WAY: WayDef = WayDef {
    text: "graveyard alternate way",
    cost: Cost::mana(ManaCost::ZERO),
    from: ZoneKind::Graveyard,
    only_from: true,
    exile_after: false,
    condition: None,
    instant_speed: true,
    enters_attacking: false,
    kind: WayKind::Other,
    turn_up: Cost::NONE,
    turn_up_change: None,
};

static WAY_SPELL: CardDef = CardDef { name: "Route Way Probe", ways: &[HAND_WAY, GRAVEYARD_WAY], ..PROBE_SPELL };

static INTRINSIC_GRAVEYARD_SPELL: CardDef =
    CardDef { name: "Route Intrinsic Graveyard Probe", keywords: Keywords::of(&[Keyword::CastFromYourGraveyard]), ..PROBE_SPELL };

/// "Cards in graveyards lose all abilities" (CR 613.1f, 604.2): Yixlid Jailer's effect.
fn in_a_graveyard(view: &dyn LayerQuery, _: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    view.state().obj(affected).zone.is(ZoneKind::Graveyard)
}

static GRAVEYARD_SILENCE: CardDef = CardDef {
    name: "Route Graveyard Silence",
    oracle: true,
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[loses_all_abilities(in_a_graveyard, "Cards in graveyards lose all abilities.").everywhere()],
    ..CardDef::BLANK
};

static ADVENTURE_FACE: CardDef = CardDef {
    name: "Route Adventure Probe Adventure",
    cost: ManaCost { generic: 1, ..ManaCost::ZERO },
    types: TypeSet::of(&[CardType::Sorcery]),
    ..PROBE_SPELL
};

static ADVENTURE_PROBE: CardDef = CardDef { name: "Route Adventure Probe", adventure: Some(&ADVENTURE_FACE), ..PROBE_SPELL };

fn cast_opponents_graveyard_card(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let opponent = PlayerId(1 - item.controller.0);
    if let Some(&card) = g.state().zone(Zone::graveyard(opponent)).first() {
        g.cast_during_resolution(card, None)?;
    }
    Ok(())
}

static RESOLUTION_PROBE: CardDef = CardDef {
    name: "Route Resolution Probe",
    cost: ManaCost::ZERO,
    spell: Some(SpellDef { targets: &[], effect: cast_opponents_graveyard_card }),
    ..PROBE_SPELL
};

static FLASHBACK_WAY: WayDef = WayDef { text: "Flashback {0}", exile_after: true, ..GRAVEYARD_WAY };

static FLASHBACK_SPELL: CardDef = CardDef { name: "Route Resolution Flashback Probe", ways: &[FLASHBACK_WAY], ..PROBE_SPELL };

fn cast_own_graveyard_card(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(&card) = g.state().zone(Zone::graveyard(item.controller)).first() {
        g.cast_during_resolution(card, None)?;
    }
    Ok(())
}

static FLASHBACK_INSTRUCTION: CardDef = CardDef {
    name: "Route Flashback Instruction Probe",
    cost: ManaCost::ZERO,
    spell: Some(SpellDef { targets: &[], effect: cast_own_graveyard_card }),
    ..PROBE_SPELL
};

fn play_own_exiled_land(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(&card) = g.state().zone(Zone::exile(item.controller)).first() {
        g.play_land_during_resolution(card)?;
    }
    Ok(())
}

static PLAY_LAND_INSTRUCTION: CardDef = CardDef {
    name: "Route Play Land Instruction Probe",
    cost: ManaCost::ZERO,
    spell: Some(SpellDef { targets: &[], effect: play_own_exiled_land }),
    ..PROBE_SPELL
};

static SPLIT_LEFT: CardDef = CardDef { name: "Route Split Left", ..PROBE_SPELL };
static SPLIT_RIGHT: CardDef = CardDef { name: "Route Split Right", cost: ManaCost { generic: 4, ..ManaCost::ZERO }, ..PROBE_SPELL };
static SPLIT: CardDef = CardDef { name: "Route Split Probe", oracle: true, split: Some((&SPLIT_LEFT, &SPLIT_RIGHT)), ..CardDef::BLANK };

fn any_top_spell(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
    true
}

static LIFE_TOP: CardDef = CardDef {
    name: "Route Library Life Source",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::LibraryTop],
    ..CardDef::BLANK
};

static MANA_TOP: CardDef = CardDef {
    name: "Route Library Mana Source",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::LibraryTopSpells(any_top_spell, None)],
    ..CardDef::BLANK
};

static PERMISSION_SOURCE: CardDef = CardDef { name: "Route Permission Source", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

fn one_life(_: &dyn Query, _: &Asker, _: ObjectId, _: PlayerId) -> Option<Cost> {
    Some(Cost { life: 1, ..Cost::NONE })
}

fn nothing(_: &dyn Query, _: &Asker, _: ObjectId, _: PlayerId) -> Option<Cost> {
    Some(Cost::NONE)
}

static ONE_LIFE_WAY: GrantedWay = GrantedWay { text: "one life", cost: one_life, ..GrantedWay::CAST };
static FREE_FLASHBACK_WAY: GrantedWay = GrantedWay { text: "free flashback", cost: nothing, flashback: true, ..GrantedWay::CAST };

macro_rules! grantor {
    ($name:literal, $way:ident) => {
        CardDef { name: $name, types: TypeSet::of(&[CardType::Artifact]), granted_ways: &[$way], ..CardDef::BLANK }
    };
}

static GRANTOR_0: CardDef = grantor!("Route Grantor 0", ONE_LIFE_WAY);
static GRANTOR_1: CardDef = grantor!("Route Grantor 1", ONE_LIFE_WAY);
static GRANTOR_2: CardDef = grantor!("Route Grantor 2", ONE_LIFE_WAY);
static GRANTOR_3: CardDef = grantor!("Route Grantor 3", ONE_LIFE_WAY);
static GRANTOR_4: CardDef = grantor!("Route Grantor 4", ONE_LIFE_WAY);
static GRANTOR_5: CardDef = grantor!("Route Grantor 5", ONE_LIFE_WAY);
static GRANTOR_6: CardDef = grantor!("Route Grantor 6", ONE_LIFE_WAY);
static GRANTOR_7: CardDef = grantor!("Route Grantor 7", ONE_LIFE_WAY);
static GRANTOR_8: CardDef = grantor!("Route Grantor 8", FREE_FLASHBACK_WAY);

fn any_card(_: &dyn Query, _: &Asker, _: ObjectId, _: PlayerId) -> bool {
    true
}

fn spells_you_cast(_: &dyn Query, asker: &Asker, _: ObjectId, player: PlayerId) -> bool {
    player == asker.controller
}

fn route_sacrifice_filter(q: &dyn Query, _: &Asker, id: ObjectId) -> bool { q.chars(id).name == "Route Sacrifice Material" }
fn route_return_filter(q: &dyn Query, _: &Asker, id: ObjectId) -> bool { q.chars(id).name == "Route Return Material" }
static ROUTE_SACRIFICE_MATERIAL: CardDef = CardDef { name: "Route Sacrifice Material", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
static ROUTE_RETURN_MATERIAL: CardDef = CardDef { name: "Route Return Material", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
static ROUTE_COMPOSED_WAY: WayDef = WayDef { text: "Sacrifice a material", cost: Cost::sacrifice(1, route_sacrifice_filter), ..HAND_WAY };
static ROUTE_COMPOSED_SPELL: CardDef = CardDef { name: "Route Composed Spell", ways: &[ROUTE_COMPOSED_WAY], ..PROBE_SPELL };
static ROUTE_DISCARD_WAY: WayDef = WayDef { text: "Discard a material", cost: Cost { discard: Discards::one(1, Some(route_sacrifice_filter)), ..Cost::NONE }, ..HAND_WAY };
static ROUTE_DISCARD_SPELL: CardDef = CardDef { name: "Route Discard Spell", ways: &[ROUTE_DISCARD_WAY], ..PROBE_SPELL };
static ROUTE_GRAVEYARD_PERMISSION: CardDef = CardDef {
    name: "Route Graveyard Permission", types: TypeSet::of(&[CardType::Artifact]),
    exile_casts: &[ExileCast { text: "Cast with graveyard exile", from: ZoneKind::Exile, allows: any_card, additional: Cost { exile_from_graveyard: 1, ..Cost::NONE }, any_type: false, any_color: false, lands: false, life_for_mana_value: false, instead: None, spell_replacement: None }], ..CardDef::BLANK
};
static ROUTE_COMPOSED_PERMISSION: CardDef = CardDef {
    name: "Route Composed Permission", types: TypeSet::of(&[CardType::Artifact]),
    exile_casts: &[ExileCast { text: "Cast with a return cost", from: ZoneKind::Exile, allows: any_card, additional: Cost::return_to_hand(1, route_return_filter), any_type: false, any_color: false, lands: false, life_for_mana_value: false, instead: None, spell_replacement: None }],
    ..CardDef::BLANK
};
static EXILE_PERMISSION: CardDef = CardDef {
    name: "Route Exile Permission",
    types: TypeSet::of(&[CardType::Artifact]),
    exile_casts: &[ExileCast { text: "Cast from exile", from: ZoneKind::Exile, allows: any_card, additional: Cost::NONE, any_type: false, any_color: false, lands: false, life_for_mana_value: false, instead: None, spell_replacement: None }],
    ..CardDef::BLANK
};

/// "You may cast this card from exile" (CR 113.6e): its own static ability, for itself alone.
fn this_card_only(_: &dyn Query, asker: &Asker, card: ObjectId, _: PlayerId) -> bool {
    card == asker.source
}

static SELF_EXILE_PROBE: CardDef = CardDef {
    name: "Route Self Exile Probe",
    cost: ManaCost { generic: 1, ..ManaCost::ZERO },
    exile_casts: &[ExileCast {
        text: "Cast from exile",
        from: ZoneKind::Exile,
        allows: this_card_only,
        additional: Cost::NONE,
        any_type: false,
        any_color: false,
        lands: false,
        life_for_mana_value: false,
        instead: None,
        spell_replacement: None,
    }],
    ..PROBE_SPELL
};

static FREE_ALTERNATIVE: CardDef = CardDef {
    name: "Route Free Alternative",
    types: TypeSet::of(&[CardType::Artifact]),
    spell_alternatives: &[SpellAlternative {
        text: "Pay {0} rather than its mana cost",
        applies: spells_you_cast,
        cost: InsteadOfManaCost::Mana(ManaCost::ZERO),
        flash: false,
        kind: WayKind::Other,
    }],
    ..CardDef::BLANK
};

/// An emblem (CR 114) that gives the spells its owner casts an alternative cost, as Tamiyo, Field Researcher's does.
static FREE_EMBLEM: CardDef = CardDef { name: "Route Free Emblem", types: TypeSet::NONE, ..FREE_ALTERNATIVE };

/// An emblem that gives cards in its owner's graveyard a way to be cast.
static GRANTOR_EMBLEM: CardDef = CardDef { name: "Route Grantor Emblem", types: TypeSet::NONE, ..GRANTOR_0 };

fn exile_it(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.exile(item.object);
    Ok(())
}

/// A suspend-like special action (CR 702.62a, 116.2): taken from the hand whenever the card could be cast.
static SUSPEND_ABILITY: [AbilityDef; 1] =
    [cantrip_api::ability(Cost::mana(ManaCost::ZERO), exile_it, "Suspend probe").timing(Timing::AsCast).from(ZoneKind::Hand).special_action()];

static SUSPEND_PROBE: CardDef = CardDef { name: "Route Suspend Probe", abilities: &SUSPEND_ABILITY, ..PROBE_SPELL };

fn never(_: &dyn Query, _: &Asker) -> bool {
    false
}

/// One that may be cast only when it can't ("cast this spell only ...", CR 601.3).
static SUSPEND_NEVER: CardDef = CardDef { name: "Route Suspend Never Probe", cast_only_if: Some(never), ..SUSPEND_PROBE };

fn no_suspend_probe(q: &dyn Query, _: &Asker, _: PlayerId, spell: ObjectId) -> bool {
    q.card(q.state().obj(spell).card).name != "Route Suspend Probe"
}

/// "Spells named Route Suspend Probe can't be cast" (CR 101.2, `CardDef::spell_rules`: Meddling Mage's kind).
static SUSPEND_FORBIDDER: CardDef =
    CardDef { name: "Route Suspend Forbidder", types: TypeSet::of(&[CardType::Artifact]), spell_rules: &[no_suspend_probe], ..CardDef::BLANK };

/// A spell with split second (CR 702.61a), for nothing.
static SPLIT_SECOND_PROBE: CardDef =
    CardDef { name: "Route Split Second Probe", cost: ManaCost::ZERO, keywords: Keywords::of(&[Keyword::SplitSecond]), ..PROBE_SPELL };

/// "{T}, Pay {E}: Add {C}" (Aether Hub's kind): a mana ability that costs energy.
static ENERGY_MANA_ABILITY: [AbilityDef; 1] = [mana_ability(Cost { tap: true, energy: 1, ..Cost::NONE }, add(Mana::C), "{T}, Pay {E}: Add {C}.")];

static ENERGY_SOURCE: CardDef =
    CardDef { name: "Route Energy Source", types: TypeSet::of(&[CardType::Artifact]), abilities: &ENERGY_MANA_ABILITY, ..CardDef::BLANK };

/// A {1} instant that also costs {E} (CR 107.14, 118.3).
static ENERGY_SPELL: CardDef = CardDef {
    name: "Route Energy Spell",
    cost: ManaCost { generic: 1, ..ManaCost::ZERO },
    additional_cost: Some(Cost { energy: 1, ..Cost::NONE }),
    ..PROBE_SPELL
};

fn nothing_happens(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// "{2}: nothing", an activated ability that isn't a mana ability.
static TWO_ABILITY: [AbilityDef; 1] = [cantrip_api::ability(Cost::mana(ManaCost { generic: 2, ..ManaCost::ZERO }), nothing_happens, "{2}: Nothing.")];

static ABILITY_PROBE: CardDef = CardDef { name: "Route Ability Probe", types: TypeSet::of(&[CardType::Artifact]), abilities: &TWO_ABILITY, ..CardDef::BLANK };

fn free_for_you(_: &dyn Query, asker: &Asker, activator: PlayerId, _: ObjectId, _: &ActivatedDef) -> Option<ManaCost> {
    (activator == asker.controller).then_some(ManaCost::ZERO)
}

/// "You may pay {0} rather than pay the mana cost of abilities you activate" (Forge Anew's and Kili's kind, CR 118.9).
static ABILITY_FREE: CardDef =
    CardDef { name: "Route Ability Free", types: TypeSet::of(&[CardType::Artifact]), ability_alternatives: &[free_for_you], ..CardDef::BLANK };

fn your_lands(view: &dyn LayerQuery, source: ObjectId, id: ObjectId, chars: &Chars) -> bool {
    chars.is(CardType::Land) && view.state().obj(id).zone.is(ZoneKind::Battlefield) && view.state().obj(id).controller == view.state().obj(source).controller
}

fn grant_first_delayed(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let card = view.state().obj(source).card;
    if let Some(slot) = chars.abilities.iter().position(|a| a.is_none()) {
        chars.abilities[slot] = Some(AbilityRef::delayed(card, 0));
    }
}

/// "Lands you control have '{0}: Nothing.'" (Chromatic Lantern's kind, CR 613.1f): the land is the ability's source, and the
/// permanent that gives it is what gave it (CR 113.2c: two of them, two abilities).
static GIVER: CardDef = CardDef {
    name: "Route Ability Giver",
    types: TypeSet::of(&[CardType::Artifact]),
    delayed: &[cantrip_api::ability(Cost::mana(ManaCost::ZERO), nothing_happens, "{0}: Nothing.")],
    statics: &[static_ability(Layer::Ability, your_lands, grant_first_delayed, "Lands you control have \"{0}: Nothing.\"")],
    ..CardDef::BLANK
};

fn gain_energy(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.change_energy(item.controller, 1);
    Ok(())
}

/// "You get {E}" for nothing, so a test has energy the way a game gives it (CR 107.14).
static ENERGY_GAIN: CardDef = CardDef {
    name: "Route Energy Gain",
    cost: ManaCost::ZERO,
    spell: Some(SpellDef { targets: &[], effect: gain_energy }),
    ..PROBE_SPELL
};

fn creature_tapped_for_mana(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match *event {
        Event::TappedForMana { permanent, player, .. } if player == q.controller(source) && q.chars(permanent).is(CardType::Creature) => {
            Fired::about(Target::Object(permanent))
        }
        _ => None,
    }
}

fn add_green(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_mana(item.controller, Mana::G, 1);
    Ok(())
}

/// "Whenever you tap a creature for mana, add an additional {G}" (Badgermole Cub's kind, CR 605.1b).
static CREATURE_TAP_EXTRA: CardDef = CardDef {
    name: "Route Creature Tap Extra",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[triggered(when(EventMask::TAPPED, creature_tapped_for_mana), add_green, "Whenever you tap a creature for mana, add an additional {G}.")
        .mana_ability(TriggeredMana::One(Mana::G))],
    ..CardDef::BLANK
};

/// A creature whose mana ability doesn't tap it ("Pay 1 life: Add {C}"): no tap for mana (CR 106.12).
/// A creature with power 2 and nothing else: what a harmonize cost taps (CR 702.180a).
/// A spell with a waterbend cost of its own, "waterbend {1}", besides its mana cost of {1}{R}.
static RED_BENDER_SPELL: CardDef = CardDef { name: "Route Red Bender", cost: ManaCost { generic: 1, symbols: [0, 0, 0, 1, 0, 0], ..ManaCost::ZERO }, ..BENDER_SPELL };

/// A red creature, {R}: what convoke would let tap for a red symbol.
static RED_BEAR: CardDef = CardDef { name: "Route Red Bear", cost: ManaCost { symbols: [0, 0, 0, 1, 0, 0], ..ManaCost::ZERO }, has_cost: true, ..BEAR };

static BEAR: CardDef = CardDef { name: "Route Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

static UNTAPPED_MANA_CREATURE: CardDef = CardDef {
    name: "Route Untapped Mana Creature",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(Cost { life: 1, ..Cost::NONE }, add(Mana::C), "Pay 1 life: Add {C}.")],
    ..CardDef::BLANK
};

/// One that taps: "{T}: Add {C}".
static TAPPED_MANA_CREATURE: CardDef = CardDef {
    name: "Route Tapped Mana Creature",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(TAP, add(Mana::C), "{T}: Add {C}.")],
    ..CardDef::BLANK
};

/// A {G} instant.
static GREEN_SPELL: CardDef = CardDef { name: "Route Green Spell", cost: ManaCost { symbols: [0, 0, 0, 0, 1, 0], ..ManaCost::ZERO }, ..PROBE_SPELL };

/// "Lands you control have 'Sacrifice [this]: Nothing.'" (Deconstruction Hammer's kind, CR 201.5a): each instance sacrifices
/// the permanent that gave it.
static SACRIFICING_GIVER: CardDef = CardDef {
    name: "Route Sacrificing Giver",
    types: TypeSet::of(&[CardType::Artifact]),
    delayed: &[cantrip_api::ability(Cost { sacrifice_granter: true, ..Cost::NONE }, nothing_happens, "Sacrifice Route Sacrificing Giver: Nothing.")],
    statics: &[static_ability(Layer::Ability, your_lands, grant_first_delayed, "Lands you control have \"Sacrifice Route Sacrificing Giver: Nothing.\"")],
    ..CardDef::BLANK
};

/// "Lands you control have 'Tap [this]: Nothing.'" (Fishing Pole's kind, CR 201.5a, 118.3): each instance taps the permanent
/// that gave it.
static TAPPING_GIVER: CardDef = CardDef {
    name: "Route Tapping Giver",
    types: TypeSet::of(&[CardType::Artifact]),
    delayed: &[cantrip_api::ability(Cost { tap_granter: true, ..Cost::NONE }, nothing_happens, "Tap Route Tapping Giver: Nothing.")],
    statics: &[static_ability(Layer::Ability, your_lands, grant_first_delayed, "Lands you control have \"Tap Route Tapping Giver: Nothing.\"")],
    ..CardDef::BLANK
};

/// The same that is a source of mana, "{T}: Add {C}", and gives "{1}, Tap [this]: Nothing": its mana is no mana for the cost
/// that taps it.
static TAPPING_MANA_GIVER: CardDef = CardDef {
    name: "Route Tapping Mana Giver",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::C), "{T}: Add {C}.")],
    delayed: &[cantrip_api::ability(
        Cost::mana(ManaCost { generic: 1, ..ManaCost::ZERO }).and(Cost { tap_granter: true, ..Cost::NONE }),
        nothing_happens,
        "{1}, Tap Route Tapping Mana Giver: Nothing.",
    )],
    statics: &[static_ability(Layer::Ability, your_lands, grant_first_delayed, "Lands you control have \"{1}, Tap Route Tapping Mana Giver: Nothing.\"")],
    ..CardDef::BLANK
};

/// An ability only a card in a graveyard has, written out to be given (Cursecloth Wrappings' embalm's kind): "{0}: Nothing."
static GRAVEYARD_GIFT: CardDef = CardDef {
    name: "Route Graveyard Gift",
    types: TypeSet::of(&[CardType::Artifact]),
    delayed: &[cantrip_api::ability(Cost::mana(ManaCost::ZERO), nothing_happens, "{0}: Nothing, from a graveyard.").from(ZoneKind::Graveyard)],
    ..CardDef::BLANK
};

fn your_artifact(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Artifact) && q.controller(id) == asker.controller
}

/// "As an additional cost to cast this spell, you may sacrifice any number of artifacts. This spell costs {1} less to cast
/// for each permanent sacrificed this way" (Rottenmouth Viper's kind, CR 601.2b, 601.2f), {5}.
static SACRIFICE_ANY_NUMBER: CardDef = CardDef {
    name: "Route Sacrifice Any Number",
    cost: ManaCost { generic: 5, ..ManaCost::ZERO },
    additional_cost: Some(Cost { variable: Some(VariableCost::SacrificeAnyNumber { filter: your_artifact, less_each: 1 }), ..Cost::NONE }),
    spell: Some(SpellDef { targets: &[], effect: nothing_happens }),
    ..PROBE_SPELL
};

static ROUTE_ARTIFACT: CardDef = CardDef { name: "Route Artifact", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };

fn choose_one_card_of_hand(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let hand = g.state().zone(Zone::hand(item.controller)).to_vec();
    let ask = RequestKind::choose_cards(item.object, Purpose::Discard, hand.clone(), hand, 1, false, "");
    let _ = g.ask(item.controller, ask)?;
    Ok(())
}

/// "Choose a card in your hand", for nothing: a question of one card among many.
static CHOOSE_ONE: CardDef = CardDef { name: "Route Choose One", cost: ManaCost::ZERO, spell: Some(SpellDef { targets: &[], effect: choose_one_card_of_hand }), ..PROBE_SPELL };

fn an_unmade_thing(_: &dyn Query, _: &Asker, _: Target) -> bool {
    false
}

/// A {2} instant with a target nothing is, and overload {1} (CR 702.96a): castable only overloaded.
static OVERLOADER: CardDef = CardDef {
    name: "Route Overloader",
    spell: Some(SpellDef { targets: &[target(an_unmade_thing)], effect: nothing_happens }),
    overload: Some(ManaCost { generic: 1, ..ManaCost::ZERO }),
    ..PROBE_SPELL
};

fn a_creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.obj(id).zone.is(ZoneKind::Battlefield) && q.chars(id).is(CardType::Creature))
}

/// A {4} enchantment creature with bestow {1} (CR 702.103a), and the Aura it is bestowed.
static BESTOWER: CardDef = CardDef {
    name: "Route Bestower",
    cost: ManaCost { generic: 4, ..ManaCost::ZERO },
    has_cost: true,
    types: TypeSet::of(&[CardType::Enchantment, CardType::Creature]),
    bestow: Some(&BESTOWED),
    bestow_cost: ManaCost { generic: 1, ..ManaCost::ZERO },
    ..BEAR
};
static BESTOWED: CardDef = CardDef {
    name: "Route Bestower",
    cost: ManaCost { generic: 4, ..ManaCost::ZERO },
    has_cost: true,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura]),
    enchant: Some(target(a_creature)),
    ..CardDef::BLANK
};

/// What the ways `WAYS_PROBE` asks of are cast by: the card's own costs, then each cost an effect may name instead (CR 118.9a).
fn ways_terms() -> [CastTerms; 6] {
    let own = CastTerms::default();
    [own, CastTerms { instead: Some(ManaCost::ZERO), ..own }, CastTerms { life: 1, ..own }, CastTerms { discard: 1, ..own }, CastTerms { flashback: true, ..own }, CastTerms { harmonize: true, ..own }]
}

/// Gains its controller life that says by which ways the first card of their graveyard could be cast by each of `ways_terms`:
/// four bits for each, 1 for the card itself and 2 for it bestowed, as nothing else the test reads would tell.
fn judge_ways(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(&card) = g.state().zone(Zone::graveyard(item.controller)).first() else { return Ok(()) };
    let mut bits = 0;
    for (n, terms) in ways_terms().into_iter().enumerate() {
        for way in g.cast_ways_during_resolution_as(card, terms) {
            // An alternative cost leaves the mana value what the mana cost makes it (CR 118.9c, 202.3).
            assert_eq!(way.mana_value, g.mana_value(card));
            bits |= match way.way {
                0 => 1,
                WAY_BESTOW => 2,
                _ => 4,
            } << (4 * n);
        }
    }
    g.gain_life(item.controller, bits);
    Ok(())
}

static WAYS_PROBE: CardDef = CardDef { name: "Route Ways Probe", cost: ManaCost::ZERO, spell: Some(SpellDef { targets: &[], effect: judge_ways }), ..PROBE_SPELL };

/// Ways that are costs paid as the spell is cast, from wherever it is cast (evoke's) and from the hand alone (warp's); one for
/// "any time you could cast an instant" (sneak's); and one that is a permission to cast the card from its owner's graveyard.
static ANYWHERE_COST: WayDef = WayDef { text: "evoke", cost: Cost::mana(ManaCost { generic: 1, ..ManaCost::ZERO }), instant_speed: false, ..HAND_WAY };
static HAND_COST: WayDef = WayDef { text: "warp", only_from: true, ..ANYWHERE_COST };
static TIMED_COST: WayDef = WayDef { text: "sneak", instant_speed: true, ..ANYWHERE_COST };
static ESCAPE_WAY: WayDef = WayDef { text: "escape", kind: WayKind::Escape, only_from: false, instant_speed: false, ..GRAVEYARD_WAY };
static COSTS_SPELL: CardDef = CardDef { name: "Route Costs Probe", ways: &[ANYWHERE_COST, HAND_COST, TIMED_COST, FLASHBACK_WAY, ESCAPE_WAY], ..PROBE_SPELL };
static X_SPELL: CardDef = CardDef { name: "Route X Not Zero Probe", cost: ManaCost { x: 1, ..ManaCost::ZERO }, x_cant_be_zero: true, ..PROBE_SPELL };
static NO_COST_SPELL: CardDef = CardDef { name: "Route No Cost Probe", cost: ManaCost::ZERO, has_cost: false, ..PROBE_SPELL };

/// A cost for the cards of its controller's that they cast: generic mana equal to the mana value of the face cast.
fn its_mana_value(q: &dyn Query, asker: &Asker, card: ObjectId, caster: PlayerId) -> Option<Cost> {
    (caster == asker.controller).then(|| Cost::mana(ManaCost { generic: q.mana_value(card), ..ManaCost::ZERO }))
}
fn fifty_life(_: &dyn Query, asker: &Asker, _: ObjectId, caster: PlayerId) -> Option<Cost> {
    (caster == asker.controller).then_some(Cost { life: 50, ..Cost::NONE })
}
static GIVEN_COST: GrantedWay = GrantedWay { text: "Warp", cost: its_mana_value, from: ZoneKind::Hand, ..GrantedWay::CAST };
static GIVEN_PERMISSION: GrantedWay = GrantedWay { text: "permission", permission: true, ..GIVEN_COST };
static GIVEN_TIMED_COST: GrantedWay = GrantedWay { text: "Sneak", instant_speed: true, ..GIVEN_COST };
static GIVEN_DEAR_COST: GrantedWay = GrantedWay { text: "Dear", cost: fifty_life, ..GIVEN_COST };
static GIVEN_ESCAPE: GrantedWay = GrantedWay { text: "Escape", from: ZoneKind::Graveyard, kind: WayKind::Escape, ..GIVEN_COST };
static HAND_GRANTOR: CardDef = CardDef {
    name: "Route Hand Grantor",
    types: TypeSet::of(&[CardType::Artifact]),
    granted_ways: &[GIVEN_PERMISSION, GIVEN_TIMED_COST, GIVEN_ESCAPE, GIVEN_COST, GIVEN_DEAR_COST],
    ..CardDef::BLANK
};

/// Has its controller cast the first card of their graveyard, or else of their hand, for its own costs; required, if able.
fn cast_first_card(g: &mut dyn cantrip_api::Game, item: &StackItem, if_able: bool) -> Result<(), Suspend> {
    let you = item.controller;
    if let Some(&card) = g.state().zone(Zone::graveyard(you)).first().or(g.state().zone(Zone::hand(you)).first()) {
        g.cast_during_resolution_as(card, CastTerms { if_able, ..CastTerms::default() })?;
    }
    Ok(())
}
static CAST_FIRST: CardDef = CardDef {
    name: "Route Cast First Probe",
    cost: ManaCost::ZERO,
    spell: Some(SpellDef { targets: &[], effect: |g, item| cast_first_card(g, item, false) }),
    ..PROBE_SPELL
};
static CAST_FIRST_IF_ABLE: CardDef = CardDef {
    name: "Route Cast First If Able Probe",
    spell: Some(SpellDef { targets: &[], effect: |g, item| cast_first_card(g, item, true) }),
    ..CAST_FIRST
};

/// A split card with fuse (CR 702.102a): its combined mana cost, {6}, is what it is cast fused for (CR 702.102c).
static FUSE_SPLIT: CardDef =
    CardDef { name: "Route Fuse Probe", fuse: true, cost: ManaCost { generic: 6, ..ManaCost::ZERO }, has_cost: true, types: TypeSet::of(&[CardType::Instant]), ..SPLIT };

/// A split card whose second half has aftermath (CR 702.127a).
static AFTERMATH_RIGHT: CardDef = CardDef { name: "Route Aftermath Right", aftermath: true, ..SPLIT_RIGHT };
static AFTERMATH_SPLIT: CardDef = CardDef { name: "Route Aftermath Probe", split: Some((&SPLIT_LEFT, &AFTERMATH_RIGHT)), ..SPLIT };

/// "You may cast Spirit spells as though they had flash" (Rattlechains), judged on the spell (CR 601.3e).
fn spirit_you_cast(q: &dyn Query, asker: &Asker, spell: ObjectId, caster: PlayerId) -> bool {
    caster == asker.controller && q.chars(spell).has_subtype(Subtype::Spirit)
}
static SPIRIT_FLASH: CardDef =
    CardDef { name: "Route Spirit Flash", types: TypeSet::of(&[CardType::Enchantment]), flash_rules: &[spirit_you_cast], ..CardDef::BLANK };
/// A way a permanent gives the cards in its controller's hand to be cast, by which the spell is a Spirit (CR 601.2a, 205.1b).
static SPIRIT_WAY: GrantedWay =
    GrantedWay { text: "Spirit way", cost: its_mana_value, from: ZoneKind::Hand, spell_effects: &[EffectKind::AddSubtype(Subtype::Spirit)], ..GrantedWay::CAST };
static SPIRIT_GRANTOR: CardDef =
    CardDef { name: "Route Spirit Grantor", types: TypeSet::of(&[CardType::Artifact]), granted_ways: &[SPIRIT_WAY], ..CardDef::BLANK };

static FILLER: CardDef = CardDef { name: "Route Filler", has_cost: false, ..CardDef::BLANK };

static LAND: CardDef = CardDef { name: "Route Land", oracle: true, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

fn table() -> &'static CardTable {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        CardTable::new([
            &PROBE_SPELL,
            &BENDER_SPELL,
            &RED_BEAR,
            &RED_BENDER_SPELL,
            &WAY_SPELL,
            &INTRINSIC_GRAVEYARD_SPELL,
            &GRAVEYARD_SILENCE,
            &ADVENTURE_PROBE,
            &ADVENTURE_FACE,
            &RESOLUTION_PROBE,
            &FLASHBACK_SPELL,
            &FLASHBACK_INSTRUCTION,
            &PLAY_LAND_INSTRUCTION,
            &SPLIT_LEFT,
            &SPLIT_RIGHT,
            &SPLIT,
            &LIFE_TOP,
            &MANA_TOP,
            &PERMISSION_SOURCE,
            &FILLER,
            &GRANTOR_0,
            &GRANTOR_1,
            &GRANTOR_2,
            &GRANTOR_3,
            &GRANTOR_4,
            &GRANTOR_5,
            &GRANTOR_6,
            &GRANTOR_7,
            &GRANTOR_8,
            &EXILE_PERMISSION,
            &ROUTE_COMPOSED_PERMISSION, &ROUTE_COMPOSED_SPELL, &ROUTE_DISCARD_SPELL, &ROUTE_GRAVEYARD_PERMISSION, &ROUTE_SACRIFICE_MATERIAL, &ROUTE_RETURN_MATERIAL,
            &SELF_EXILE_PROBE,
            &FREE_ALTERNATIVE,
            &FREE_EMBLEM,
            &SUSPEND_PROBE,
            &ABILITY_PROBE,
            &ABILITY_FREE,
            &GIVER,
            &SACRIFICE_ANY_NUMBER,
            &ROUTE_ARTIFACT,
            &CHOOSE_ONE,
            &SACRIFICING_GIVER,
            &TAPPING_GIVER,
            &TAPPING_MANA_GIVER,
            &GRAVEYARD_GIFT,
            &ENERGY_SOURCE,
            &ENERGY_SPELL,
            &ENERGY_GAIN,
            &CREATURE_TAP_EXTRA,
            &BEAR,
            &UNTAPPED_MANA_CREATURE,
            &TAPPED_MANA_CREATURE,
            &GREEN_SPELL,
            &SUSPEND_NEVER,
            &SUSPEND_FORBIDDER,
            &SPLIT_SECOND_PROBE,
            &GRANTOR_EMBLEM,
            &LAND,
            &OVERLOADER,
            &BESTOWER,
            &BESTOWED,
            &WAYS_PROBE,
            &COSTS_SPELL,
            &NO_COST_SPELL,
            &X_SPELL,
            &HAND_GRANTOR,
            &CAST_FIRST,
            &CAST_FIRST_IF_ABLE,
            &FUSE_SPLIT,
            &AFTERMATH_RIGHT,
            &AFTERMATH_SPLIT,
            &SPIRIT_FLASH,
            &SPIRIT_GRANTOR,
        ])
    })
}

/// A game in the first player's precombat main phase with priority, their first deck card where `to` says, `colorless`
/// mana in their pool, and the rest of both decks filler.
fn game_with(name: &str, to: fn(PlayerId) -> Zone, colorless: u8) -> (RulesGame, ObjectId) {
    let cards = table();
    let card = cards.find(name).unwrap();
    let filler = cards.find("Route Filler").unwrap();
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![card, filler, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let id = game.state.zone(Zone::hand(ME))[0];
    move_to(&mut game, id, to(ME));
    begin(&mut game, colorless);
    (game, id)
}

fn move_to(game: &mut RulesGame, id: ObjectId, zone: Zone) {
    let from = game.state.obj(id).zone;
    assert!(game.state.zone_remove(from, id));
    game.state.update_obj(id, |o| o.zone = zone);
    game.state.zone_push(zone, id);
}

fn begin(game: &mut RulesGame, colorless: u8) {
    game.state.update_turn(|t| {
        t.number = 1;
        t.active = ME;
        t.priority = ME;
        t.set_step(Step::PrecombatMain);
        t.began = true;
    });
    // Mana in the pool as a mana ability adds it, from a source (CR 106.4): what a payment spends.
    if colorless > 0 {
        game.state.add_mana(ME, Mana::C, u32::from(colorless), ObjectId::NONE, None, ManaLasts::Step, false);
    }
    game.state.frame_push(Frame::new(FrameKind::Priority));
}

fn put(game: &mut RulesGame, name: &str, player: PlayerId) -> ObjectId {
    let card = game.cards.find(name).unwrap();
    let id = game.state.push_obj(Obj::new(card, player, Zone::BATTLEFIELD));
    game.state.zone_push(Zone::BATTLEFIELD, id);
    id
}

fn permission(card: ObjectId, by: ObjectId, grant: PlayGrant) -> PlayPermission {
    PlayPermission { what: Playable::Card(card), player: ME, grant, by: Grant { object: by, ability: AbilityRef::spell(CardId(0)) }, turn: 1 }
}

fn casts_of(game: &RulesGame, card: ObjectId) -> Vec<ActionOption> {
    match &game.pending().expect("a priority request").kind {
        RequestKind::Priority { options } => options.iter().filter(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).cloned().collect(),
        other => panic!("expected priority, got {other:?}"),
    }
}

fn by(option: &ActionOption) -> Option<ObjectId> {
    option.granted_by.map(|g| g.object)
}

/// Whether `option` looks payable to the naive guess (`looks_payable`): every play the rules let be begun is offered whatever
/// it costs (docs/payment-design.md), and the guess reads each part of its cost on the board as it stands.
fn looks(game: &RulesGame, option: &ActionOption) -> bool {
    cantrip_rules::looks_payable(&cantrip_rules::Advice::new(game), ME, option)
}

/// Tries `option`, with its first targets: answers each question on the way with its first choice and each payment with the pool, and gives the cast
/// up where the payment can't be finished. Whether it was made: the game is back at its priority either way, the attempt that
/// was given up undone (CR 601.2h, 734.1).
fn pays(game: &mut RulesGame, option: &ActionOption) -> bool {
    let request = game.pending().unwrap().clone();
    let targets = option.target_candidates.iter().copied().take(option.targets_required as usize).collect();
    game.answer(request.id, request.player, Answer::Act(Action { targets, ..Action::of(option) })).unwrap();
    for _ in 0..12 {
        game.run();
        let request = game.pending().cloned().expect("asked");
        let answer = match &request.kind {
            RequestKind::Priority { .. } => return game.log.iter().any(|r| matches!(r.event, Event::SpellCast { player: ME, .. } | Event::AbilityActivated { .. })),
            RequestKind::ChooseModes { eligible, .. } => Answer::Modes(vec![eligible[0]]),
            RequestKind::PayCosts { options, .. } => {
                let pick = options
                    .iter()
                    .find(|o| o.kind == ActionKind::AssignMana)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting))
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::CancelCasting))
                    .unwrap_or_else(|| panic!("unexpected payment options: {options:?}"));
                Answer::Act(Action::of(pick))
            }
            other => panic!("unexpected request: {other:?}"),
        };
        game.answer(request.id, request.player, answer).unwrap();
    }
    panic!("the attempt never ended");
}

fn take(game: &mut RulesGame, option: &ActionOption) {
    let request = game.pending().unwrap().clone();
    game.answer(request.id, request.player, Answer::Act(Action::of(option))).unwrap();
}

/// Plays on until the stack is empty again after a cast: passes, takes a printed way or another object's alternative cost
/// where a cost is to be chosen, and confirms a payment.
fn resolve(game: &mut RulesGame) {
    for _ in 0..24 {
        game.run();
        let cast = game.log.iter().any(|r| matches!(r.event, Event::SpellCast { player: ME, .. }));
        if game.state.stack.is_empty() && cast {
            return;
        }
        let request = game.pending().cloned().expect("asked before the cast resolves");
        let answer = match request.kind {
            RequestKind::Priority { .. } => Answer::Pass,
            RequestKind::ChooseModes { modes, eligible, .. } => {
                let picked = eligible.iter().copied().find(|&i| matches!(modes[i as usize], Label::Way(..) | Label::AlternativeCost(..) | Label::LastingAlternativeCost(..)));
                Answer::Modes(vec![picked.or(eligible.first().copied()).expect("a mode")])
            }
            // The creature a harmonize cost taps (CR 702.180a, 601.2b): the first.
            RequestKind::TapToReduce { cards, .. } => Answer::Cards(vec![cards[0]]),
            RequestKind::PayCosts { options, .. } => {
                let confirm = options
                    .iter()
                    .find(|o| o.kind == ActionKind::AssignMana)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting))
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::CancelCasting))
                    .unwrap_or_else(|| panic!("unexpected payment options: {options:?}"));
                Answer::Act(Action::of(confirm))
            }
            other => panic!("unexpected request: {other:?}"),
        };
        game.answer(request.id, request.player, answer).unwrap();
    }
    panic!("the cast did not resolve");
}

fn in_zone(game: &RulesGame, zone: Zone, card: CardId) -> bool {
    game.state.zone(zone).iter().any(|&id| game.state.obj(id).card == card)
}

/// CR 608.2g, 601.3, 702.34a: a card an effect has cast from its owner's graveyard as it resolves is cast by that effect's
/// permission, not by the card's own: for its mana cost, unasked, and it is not exiled as it leaves the stack.
#[test]
fn a_cast_as_an_effect_resolves_is_never_for_the_cards_own_flashback() {
    let cards = table();
    let (instruction, flashback, filler) = (cards.find("Route Flashback Instruction Probe").unwrap(), cards.find("Route Resolution Flashback Probe").unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![instruction, flashback, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let (instruction_id, flashback_id) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
    move_to(&mut game, flashback_id, Zone::graveyard(ME));
    begin(&mut game, 0);
    game.state.add_mana(ME, Mana::C, 2, ObjectId::NONE, None, ManaLasts::Step, false);
    game.run();
    let option = casts_of(&game, instruction_id).into_iter().next().expect("the instruction is castable");
    take(&mut game, &option);
    resolve(&mut game);
    let cast = game.log.iter().find_map(|r| match r.event {
        Event::Cast(c) if c.from == ZoneKind::Graveyard => Some(c),
        _ => None,
    });
    assert_eq!(cast.expect("the graveyard card was cast").way, 0, "for its mana cost");
    assert!(in_zone(&game, Zone::graveyard(ME), flashback) && !in_zone(&game, Zone::exile(ME), flashback));
}

/// The costs asked about as `instruction` has the first card of yours, `name` in `zone`, cast with `mana` in the pool: none where
/// nothing is asked. `grantor` controls a permanent that gives cards ways to be cast. Of two faces, the second is cast.
fn costs_asked(instruction: &str, name: &str, zone: fn(PlayerId) -> Zone, mana: u32, grantor: Option<PlayerId>) -> Vec<Label> {
    costs_asked_beside(instruction, name, zone, mana, grantor.map(|player| ("Route Hand Grantor", player)).as_slice())
}

/// `costs_asked` with each of `permanents` on the battlefield, under the player beside it.
fn costs_asked_beside(instruction: &str, name: &str, zone: fn(PlayerId) -> Zone, mana: u32, permanents: &[(&str, PlayerId)]) -> Vec<Label> {
    let cards = table();
    let (probe, card, filler) = (cards.find(instruction).unwrap(), cards.find(name).unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![probe, card, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let (probe, card) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
    if zone(ME) != Zone::hand(ME) {
        move_to(&mut game, card, zone(ME));
    }
    for &(permanent, player) in permanents {
        put(&mut game, permanent, player);
    }
    begin(&mut game, 0);
    if mana > 0 {
        game.state.add_mana(ME, Mana::C, mana, ObjectId::NONE, None, ManaLasts::Step, false);
    }
    game.run();
    let option = casts_of(&game, probe).into_iter().find(|o| o.granted_by.is_none()).expect("the instruction is castable");
    take(&mut game, &option);
    for _ in 0..6 {
        game.run();
        let request = game.pending().cloned().expect("asked");
        let answer = match request.kind {
            RequestKind::ChooseModes { modes, .. } if matches!(modes[0], Label::Face(_)) => Answer::Modes(vec![1]),
            RequestKind::ChooseModes { modes, .. } => return modes,
            RequestKind::PayCosts { options, .. } if game.state.stack.len() == 1 => {
                Answer::Act(Action::of(options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("a free spell")))
            }
            RequestKind::Priority { .. } if !game.state.stack.is_empty() => Answer::Pass,
            _ => return Vec::new(),
        };
        game.answer(request.id, request.player, answer).unwrap();
    }
    Vec::new()
}

/// CR 608.2g, 601.3, 118.9, 113.6d: of a card's own ways, an effect that has it cast as it resolves is open to those that are
/// costs paid as the spell is cast: from the hand or from elsewhere where the way names no zone, from the hand alone where it
/// names that (warp, CR 702.185a). It is open to no permission of the card's own (flashback, CR 702.34a; escape, 702.138a), and to no
/// cost for "any time you could cast an instant" (sneak, CR 702.190a), as no player has priority then (CR 304.5).
#[test]
fn a_cast_as_an_effect_resolves_is_open_to_the_cards_costs_and_to_no_permission_of_its_own() {
    let card = table().find("Route Costs Probe").unwrap();
    for if_able in ["Route Cast First Probe", "Route Cast First If Able Probe"] {
        let asked = |zone| costs_asked(if_able, "Route Costs Probe", zone, 2, None);
        assert_eq!(asked(Zone::hand), [Label::ManaCost, Label::Way(card, 0), Label::Way(card, 1)], "{if_able}");
        assert_eq!(asked(Zone::graveyard), [Label::ManaCost, Label::Way(card, 0)], "{if_able}");
    }
}

/// CR 608.2g, 400.7g, 702.185a, 113.6d: the same of the ways a permanent gives the cards in its controller's hand: a cost is open to
/// an effect that has the card cast from there, the cost of the face cast (CR 709.3a), and to a card with no mana cost (CR 118.6a);
/// a permission is not, nor one for any time an instant could be cast, nor a way from the graveyard (Underworld Breach's escape);
/// and nothing is given to a card that is not in that hand. A cost that can't be paid (50 life, {2} with one mana) is open as
/// any other is, whether the cast is required or not: it is tried, and given up or made again for another (CR 601.2h, 734.1-2);
/// whether a required cast can be made at all is its effect's to judge (Word of Command, docs/rules-exceptions.md RX-13).
#[test]
fn a_cast_as_an_effect_resolves_is_open_to_a_cost_given_to_the_cards_in_hand() {
    let given = |generic| Label::GivenWay(AbilityRef::granted_way(table().find("Route Hand Grantor").unwrap(), 3), ManaCost { generic, ..ManaCost::ZERO });
    let dear = Label::GivenWay(AbilityRef::granted_way(table().find("Route Hand Grantor").unwrap(), 4), ManaCost::ZERO);
    let (may, must) = ("Route Cast First Probe", "Route Cast First If Able Probe");
    let them = PlayerId(1);
    for (instruction, name, zone, mana, grantor, expected) in [
        (may, "Route Probe", Zone::hand as fn(PlayerId) -> Zone, 2, ME, vec![Label::ManaCost, given(2), dear.clone()]),
        (must, "Route Probe", Zone::hand, 2, ME, vec![Label::ManaCost, given(2), dear.clone()]),
        (may, "Route Probe", Zone::hand, 2, them, vec![]),
        (may, "Route Probe", Zone::graveyard, 2, ME, vec![]),
        (may, "Route Split Probe", Zone::hand, 4, ME, vec![Label::ManaCost, given(4), dear.clone()]),
        (must, "Route No Cost Probe", Zone::hand, 0, ME, vec![given(0), dear.clone()]),
        (must, "Route No Cost Probe", Zone::hand, 0, them, vec![]),
        // A cost with no X in it leaves X 0 (CR 107.3b), which this card's can't be.
        (may, "Route X Not Zero Probe", Zone::hand, 2, ME, vec![]),
        // What can't be paid is open, required or not: the payment says so (CR 601.2f-h).
        (must, "Route Probe", Zone::hand, 1, ME, vec![Label::ManaCost, given(2), dear.clone()]),
        (may, "Route Probe", Zone::hand, 1, ME, vec![Label::ManaCost, given(2), dear.clone()]),
    ] {
        assert_eq!(costs_asked(instruction, name, zone, mana, Some(grantor)), expected, "{instruction}: {name} from {:?}, {mana} mana, {grantor:?}'s", zone(ME));
    }
}

/// CR 601.2c, 702.96b: a cost a permanent gives leaves a spell the target it needs, so with nothing to target a card with overload is
/// cast from the hand for its overload cost alone.
#[test]
fn a_given_cost_is_no_choice_as_an_effect_resolves_where_nothing_can_be_targeted() {
    let card = table().find("Route Overloader").unwrap();
    for instruction in ["Route Cast First Probe", "Route Cast First If Able Probe"] {
        assert_eq!(costs_asked(instruction, "Route Overloader", Zone::hand, 2, Some(ME)), [Label::Overload(card)], "{instruction}");
    }
}

/// CR 608.2g, 601.2, 734.1: a cast begun for a cost a permanent gives, {2}, that its caster's one mana can't pay is undone whole: the
/// card is in the hand it was cast from, nothing was cast, and the mana is still theirs.
#[test]
fn a_cast_for_a_given_cost_given_up_as_an_effect_resolves_is_undone() {
    let cards = table();
    let (probe, card, filler) = (cards.find("Route Cast First Probe").unwrap(), cards.find("Route Probe").unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![probe, card, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let (probe, card_id) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
    put(&mut game, "Route Hand Grantor", ME);
    begin(&mut game, 0);
    game.state.add_mana(ME, Mana::C, 1, ObjectId::NONE, None, ManaLasts::Step, false);
    game.run();
    let option = casts_of(&game, probe).into_iter().find(|o| o.granted_by.is_none()).expect("the instruction is castable");
    take(&mut game, &option);
    let mut given_up = false;
    for _ in 0..8 {
        game.run();
        let request = game.pending().cloned().expect("asked");
        let answer = match request.kind {
            RequestKind::ChooseModes { modes, .. } => {
                Answer::Modes(vec![modes.iter().position(|m| matches!(m, Label::GivenWay(..))).expect("the given cost") as u8])
            }
            RequestKind::PayCosts { options, .. } => {
                given_up = true;
                Answer::Act(Action::of(options.iter().find(|o| o.kind == ActionKind::CancelCasting).expect("a cast it may give up")))
            }
            RequestKind::Priority { .. } if !game.state.stack.is_empty() => Answer::Pass,
            RequestKind::Priority { .. } => break,
            other => panic!("unexpected request: {other:?}"),
        };
        game.answer(request.id, request.player, answer).unwrap();
    }
    assert!(given_up && game.state.stack.is_empty());
    assert_eq!(game.state.obj(card_id).zone, Zone::hand(ME));
    assert_eq!(game.state.player(ME).pool.0[Mana::C as usize], 1);
    assert_eq!(game.log.iter().filter(|r| matches!(r.event, Event::Cast(c) if c.from == ZoneKind::Hand)).count(), 1, "the instruction alone");
}

/// CR 601.3, 118.9, 709.3a: a split card on top of the library is offered by each permission for each half - for life
/// equal to that half's mana value by one, for that half's mana cost by the other - and the half chosen is cast.
#[test]
fn each_permission_for_the_top_of_the_library_offers_each_split_half_at_its_own_cost() {
    let (mut game, top) = game_with("Route Split Probe", Zone::library, 4);
    let library = game.state.zone(Zone::library(ME)).to_vec();
    game.state.zone_remove(Zone::library(ME), top);
    game.state.zone_insert(Zone::library(ME), 0, top);
    assert_eq!(game.state.zone(Zone::library(ME)).len(), library.len());
    let life = put(&mut game, "Route Library Life Source", ME);
    let mana = put(&mut game, "Route Library Mana Source", ME);
    game.run();
    let options = casts_of(&game, top);
    let of = |source| options.iter().filter(|o| by(o) == Some(source)).collect::<Vec<_>>();
    let mut lives: Vec<u8> = of(life).iter().map(|o| cantrip_rules::life_for_cast(&game, game.cards, ME, o).expect("for life")).collect();
    lives.sort_unstable();
    assert_eq!(lives, [2, 4], "life equal to each half's own mana value");
    let by_mana = of(mana);
    assert_eq!(by_mana.len(), 2, "each half for mana");
    assert!(by_mana.iter().all(|o| cantrip_rules::life_for_cast(&game, game.cards, ME, o).is_none()));
    let four = (*by_mana.iter().find(|o| o.index == WAY_SPLIT_RIGHT).expect("the four-mana half")).clone();
    take(&mut game, &four);
    resolve(&mut game);
    assert!(game.log.iter().any(|r| matches!(r.event, Event::Cast(c) if c.from == ZoneKind::Library && c.value(&game) == 4 && c.granted_by().is_some_and(|g| g.object == mana))));
    assert_eq!(game.state.player(ME).life, 20);
}

/// CR 118.9a: a permission that names its own alternative cost (life for the mana value) opens no other; one that casts for
/// the costs the card has opens its alternative cost that names no zone.
#[test]
fn a_printed_alternative_cost_is_open_by_the_permission_that_names_none_only() {
    let (mut game, top) = game_with("Route Way Probe", Zone::library, 0);
    game.state.zone_remove(Zone::library(ME), top);
    game.state.zone_insert(Zone::library(ME), 0, top);
    let life = put(&mut game, "Route Library Life Source", ME);
    let mana = put(&mut game, "Route Library Mana Source", ME);
    game.run();
    let options = casts_of(&game, top);
    assert!(!options.iter().any(|o| by(o) == Some(life) && o.index == 1));
    assert!(options.iter().any(|o| by(o) == Some(mana) && o.index == 1));
    // The way naming the graveyard is no way from the library.
    assert!(!options.iter().any(|o| o.index == 2));
}

/// CR 601.2b, 601.3: two permissions for one card are two casts, whichever was given first, and the one chosen is the one
/// the cast is made by: for nothing, not for life, and with no flashback.
#[test]
fn two_play_permissions_are_two_casts_and_the_chosen_one_is_made() {
    for free_first in [true, false] {
        let (mut game, spell) = game_with("Route Probe", Zone::graveyard, 0);
        let (life_source, free_source) = (put(&mut game, "Route Permission Source", ME), put(&mut game, "Route Permission Source", ME));
        let life = permission(spell, life_source, PlayGrant { life_for_mana_value: true, flashback: true, ..PlayGrant::CAST });
        let free = permission(spell, free_source, PlayGrant { instead: Some(ManaCost::ZERO), ..PlayGrant::CAST });
        for p in if free_first { [free, life] } else { [life, free] } {
            game.state.permission_push(p);
        }
        game.run();
        let options = casts_of(&game, spell);
        let free = options.iter().find(|o| by(o) == Some(free_source)).expect("the free permission's cast").clone();
        let life = options.iter().find(|o| by(o) == Some(life_source)).expect("the life permission's cast");
        assert_eq!(cantrip_rules::life_for_cast(&game, game.cards, ME, life), Some(2));
        assert_eq!(cantrip_rules::life_for_cast(&game, game.cards, ME, &free), None);
        take(&mut game, &free);
        resolve(&mut game);
        assert_eq!(game.state.player(ME).life, 20, "no life paid");
        assert!(in_zone(&game, Zone::graveyard(ME), table().find("Route Probe").unwrap()), "no flashback: back to the graveyard");
    }
}

/// CR 601.3: the card's own "you may cast this card from your graveyard", the effect of Yawgmoth's Will and the permission
/// a card exiled on an Adventure has each stay a cast of its own beside a permission that names a cost, and are made as
/// themselves: recorded so, and back to the graveyard rather than into the exile the other's flashback would send it to.
#[test]
fn a_rule_or_the_cards_own_permission_stays_beside_a_permission_that_names_a_cost() {
    let forced = PlayGrant { instead: Some(ManaCost::ZERO), flashback: true, ..PlayGrant::CAST };
    for case in 0..3 {
        let (name, zone): (&str, fn(PlayerId) -> Zone) = match case {
            0 => ("Route Intrinsic Graveyard Probe", Zone::graveyard),
            1 => ("Route Probe", Zone::graveyard),
            _ => ("Route Adventure Probe", Zone::exile),
        };
        let (mut game, spell) = game_with(name, zone, 2);
        let source = put(&mut game, "Route Permission Source", ME);
        if case == 1 {
            game.state.effect_push(ContinuousEffect {
                source,
                controller: ME,
                timestamp: 1,
                affected: source,
                kind: EffectKind::PlayFromGraveyard,
                duration: Duration::Indefinite,
                words: Words::NONE,
            });
        }
        if case == 2 {
            game.state.update_obj(spell, |o| o.on_adventure = Some(ME));
        }
        game.state.permission_push(permission(spell, source, forced));
        game.run();
        let options = casts_of(&game, spell);
        let forced_cast = options.iter().find(|o| o.index == 0 && game.state.permissions.iter().any(|p| Some(p.by) == o.granted_by));
        assert!(forced_cast.is_some(), "case {case}: the permission's own cast");
        let ordinary = options
            .iter()
            .find(|o| o.index == 0 && !game.state.permissions.iter().any(|p| Some(p.by) == o.granted_by))
            .unwrap_or_else(|| panic!("case {case}: the other permission's cast: {options:?}"))
            .clone();
        take(&mut game, &ordinary);
        resolve(&mut game);
        let card = game.state.obj(spell).card;
        assert!(in_zone(&game, Zone::graveyard(ME), card) && !in_zone(&game, Zone::exile(ME), card), "case {case}");
        assert!(game.log.iter().any(|r| matches!(r.event, Event::Cast(c) if c.granted_by() == ordinary.granted_by && c.way == 0)), "case {case}");
    }
}

/// CR 613.1f, 604.2: the card's own "you may cast this card from your graveyard" (Hogaak, Arisen Necropolis) is an ability of
/// the card in the graveyard, read from its characteristics there: a card that lost all its abilities there (Yixlid Jailer)
/// has no permission of its own to be cast from it.
#[test]
fn the_cards_own_graveyard_permission_is_gone_when_it_lost_its_abilities_there() {
    let (mut game, spell) = game_with("Route Intrinsic Graveyard Probe", Zone::graveyard, 2);
    game.run();
    assert_eq!(casts_of(&game, spell).len(), 1, "the card's own permission");
    let (mut game, spell) = game_with("Route Intrinsic Graveyard Probe", Zone::graveyard, 2);
    put(&mut game, "Route Graveyard Silence", ME);
    game.state.see_statics();
    game.run();
    assert!(casts_of(&game, spell).is_empty(), "no abilities, no permission");
}

/// An action naming a permission the question did not offer it by is refused, and the question stays.
#[test]
fn a_cast_by_a_permission_not_offered_is_refused() {
    let (mut game, spell) = game_with("Route Probe", Zone::graveyard, 0);
    let source = put(&mut game, "Route Permission Source", ME);
    game.state.permission_push(permission(spell, source, PlayGrant { instead: Some(ManaCost::ZERO), ..PlayGrant::CAST }));
    game.run();
    let option = casts_of(&game, spell).into_iter().next().unwrap();
    let request = game.pending().unwrap().clone();
    let mut forged = Action::of(&option);
    forged.granted_by = Some(Grant { object: source, ability: AbilityRef::spell(CardId(1)) });
    assert!(game.answer(request.id, request.player, Answer::Act(forged.clone())).is_err());
    forged.granted_by = None;
    assert!(game.answer(request.id, request.player, Answer::Act(forged)).is_err());
    assert!(game.pending().is_some());
}

/// An action naming an alternative cost the question did not offer it for is refused too: by a permanent that gives none,
/// or beside a permission that names its own cost (CR 118.9a).
#[test]
fn a_cast_for_an_alternative_cost_not_offered_is_refused() {
    let (mut game, spell) = game_with("Route Probe", Zone::graveyard, 1);
    let source = put(&mut game, "Route Permission Source", ME);
    let payer = put(&mut game, "Route Free Alternative", ME);
    game.state.permission_push(permission(spell, source, PlayGrant { instead: Some(ManaCost { generic: 1, ..ManaCost::ZERO }), ..PlayGrant::CAST }));
    game.run();
    let request = game.pending().unwrap().clone();
    let option = casts_of(&game, spell).into_iter().find(|o| by(o) == Some(source)).expect("the permission's cast");
    assert!(option.paid_by.is_none());
    for paid_by in [
        Grant { object: payer, ability: AbilityRef::spell_alternative(game.state.obj(payer).card, 0) },
        Grant { object: source, ability: AbilityRef::spell_alternative(game.state.obj(source).card, 0) },
    ] {
        let mut forged = Action::of(&option);
        forged.paid_by = Some(paid_by);
        assert!(game.answer(request.id, request.player, Answer::Act(forged)).is_err());
    }
    assert!(game.pending().is_some());
}

/// CR 305.1, 614.1c: a land two permissions would each let be played is two land plays; the one chosen is the one it is
/// played by, so it enters tapped only by the permission that says so, and the history records which it was.
#[test]
fn a_land_two_permissions_let_be_played_is_played_by_the_one_chosen() {
    for tapped in [true, false] {
        let (mut game, land) = game_with("Route Land", Zone::exile, 0);
        let (slow, fast) = (put(&mut game, "Route Permission Source", ME), put(&mut game, "Route Permission Source", ME));
        let lands = |enters_tapped| PlayGrant { lands: true, enters_tapped, ..PlayGrant::CAST };
        game.state.permission_push(permission(land, slow, lands(true)));
        game.state.permission_push(permission(land, fast, lands(false)));
        game.run();
        let request = game.pending().unwrap().clone();
        let RequestKind::Priority { options } = &request.kind else { panic!("priority") };
        let plays: Vec<ActionOption> = options.iter().filter(|o| o.kind == ActionKind::PlayLand && o.source == Some(land)).cloned().collect();
        assert_eq!(plays.len(), 2, "{plays:?}");
        let want = if tapped { slow } else { fast };
        let play = plays.iter().find(|o| by(o) == Some(want)).expect("each permission's play");
        game.answer(request.id, request.player, Answer::Act(Action::of(play))).unwrap();
        game.run();
        let card = table().find("Route Land").unwrap();
        let on = game.state.battlefield().iter().copied().find(|&id| game.state.obj(id).card == card).expect("on the battlefield");
        assert_eq!(game.state.obj(on).tapped, tapped);
        assert!(game.log.iter().any(|r| matches!(r.event, Event::LandPlayed { land, granted_by, .. } if land == on && granted_by.some().map(|g| g.object) == Some(want))));
    }
}

/// CR 305.1, 608.2g: a land a resolving effect plays is played by that effect, not "this way" by a permission that stands
/// on the card, so the permission's "each land played this way enters tapped" has no say (CR 614.1c); and the play is
/// recorded, with nothing beyond the effect named as what made it possible.
#[test]
fn a_land_a_resolving_effect_plays_ignores_a_permissions_enters_tapped_and_is_recorded() {
    let cards = table();
    let (instruction, land_card, filler) =
        (cards.find("Route Play Land Instruction Probe").unwrap(), cards.find("Route Land").unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![instruction, land_card, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let (instruction_id, land) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
    move_to(&mut game, land, Zone::exile(ME));
    begin(&mut game, 0);
    let source = put(&mut game, "Route Permission Source", ME);
    game.state.permission_push(permission(land, source, PlayGrant { lands: true, enters_tapped: true, ..PlayGrant::CAST }));
    game.run();
    let option = casts_of(&game, instruction_id).into_iter().next().expect("the instruction is castable");
    take(&mut game, &option);
    resolve(&mut game);
    let on = game.state.battlefield().iter().copied().find(|&id| game.state.obj(id).card == land_card).expect("the land was played");
    assert!(!game.state.obj(on).tapped, "not played by the permission, so not tapped by it");
    assert_eq!(game.state.player(ME).lands_played, 1);
    assert!(game.log.iter().any(|r| matches!(r.event, Event::LandPlayed { land, granted_by, .. } if land == on && granted_by.some().is_none())));
}

/// CR 118.9a: by a permission that names its own cost, the card's zone-free alternative cost is not offered; by one that
/// does not, it is; and the card's own way from its graveyard is a cast of its own either way.
#[test]
fn a_permission_naming_a_cost_borrows_no_alternative_cost() {
    let (mut game, spell) = game_with("Route Way Probe", Zone::graveyard, 0);
    let (imposed, ordinary) = (put(&mut game, "Route Permission Source", ME), put(&mut game, "Route Permission Source", ME));
    game.state.permission_push(permission(spell, imposed, PlayGrant { instead: Some(ManaCost::ZERO), ..PlayGrant::CAST }));
    game.state.permission_push(permission(spell, ordinary, PlayGrant::CAST));
    game.run();
    let options = casts_of(&game, spell);
    assert!(!options.iter().any(|o| by(o) == Some(imposed) && o.index == 1));
    assert!(options.iter().any(|o| by(o) == Some(ordinary) && o.index == 1));
    assert!(options.iter().any(|o| o.granted_by.is_none() && o.index == 2));
}

/// CR 608.2g, 601.3: an effect that has a card in another player's graveyard cast is the permission; a way a permanent
/// gives cards in its controller's own graveyard has nothing to do with it, so the card is cast for its mana cost or not
/// at all (here, with no mana, not).
#[test]
fn a_cast_as_an_effect_resolves_uses_no_way_a_permanent_gives() {
    let cards = table();
    let (resolver, spell, filler) = (cards.find("Route Resolution Probe").unwrap(), cards.find("Route Probe").unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![resolver, filler, filler, filler, filler, filler, filler], vec![spell, filler, filler, filler, filler, filler, filler]], seed: 1, ..Setup::default() });
    let resolver_id = game.state.zone(Zone::hand(ME))[0];
    let target = game.state.zone(Zone::hand(PlayerId(1)))[0];
    move_to(&mut game, target, Zone::graveyard(PlayerId(1)));
    begin(&mut game, 0);
    put(&mut game, "Route Grantor 8", ME);
    game.run();
    let option = casts_of(&game, resolver_id).into_iter().next().unwrap();
    take(&mut game, &option);
    resolve(&mut game);
    assert_eq!(game.state.obj(target).zone, Zone::graveyard(PlayerId(1)));
}

fn activations_of(game: &RulesGame, card: ObjectId) -> Vec<ActionOption> {
    match &game.pending().expect("a priority request").kind {
        RequestKind::Priority { options } => options.iter().filter(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(card)).cloned().collect(),
        other => panic!("expected priority, got {other:?}"),
    }
}

/// CR 702.62a: suspend is taken only when the card could begin to be cast - not when its own "cast this spell only" fails,
/// not when a static ability forbids casting it (the rulings: "any other effects that could stop you from casting it"), and
/// not while a spell with split second is on the stack (CR 702.61a), though split second lets special actions be taken.
#[test]
fn suspend_is_taken_only_when_the_card_could_be_cast() {
    let (mut game, card) = game_with("Route Suspend Probe", Zone::hand, 0);
    game.run();
    assert_eq!(activations_of(&game, card).len(), 1, "with nothing in the way, it is suspended");

    let (mut game, card) = game_with("Route Suspend Never Probe", Zone::hand, 0);
    game.run();
    assert!(activations_of(&game, card).is_empty(), "its own condition is not met");

    let (mut game, card) = game_with("Route Suspend Probe", Zone::hand, 0);
    put(&mut game, "Route Suspend Forbidder", PlayerId(1));
    game.run();
    assert!(activations_of(&game, card).is_empty(), "a ban on casting it");

    let cards = table();
    let (probe, split, filler) = (cards.find("Route Suspend Probe").unwrap(), cards.find("Route Split Second Probe").unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![probe, split, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let (card, split_id) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
    begin(&mut game, 0);
    game.run();
    let cast = casts_of(&game, split_id).into_iter().next().expect("the split-second spell is castable");
    take(&mut game, &cast);
    for _ in 0..8 {
        game.run();
        let request = game.pending().cloned().expect("asked");
        match request.kind {
            RequestKind::Priority { .. } => break,
            RequestKind::PayCosts { options, .. } => {
                let confirm = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("confirm");
                game.answer(request.id, request.player, Answer::Act(Action::of(confirm))).unwrap();
            }
            other => panic!("unexpected request: {other:?}"),
        }
    }
    assert!(game.state.stack.iter().any(|i| i.object != card), "the split-second spell is on the stack");
    assert!(activations_of(&game, card).is_empty(), "split second: the card could not be cast");
}

/// CR 601.2g-h, 107.14: an energy cost is paid with the rest of the cost, after the mana abilities activated to pay it.
/// One that spent the energy the spell needs leaves a cost that can't be paid, and the cast is taken back; with energy to
/// spare it is cast.
#[test]
fn an_energy_cost_is_judged_again_after_the_mana_abilities() {
    let cards = table();
    let (spell_card, gain, filler) = (cards.find("Route Energy Spell").unwrap(), cards.find("Route Energy Gain").unwrap(), cards.find("Route Filler").unwrap());
    for energy in [1usize, 2] {
        let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![spell_card, gain, gain, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
        let spell = game.state.zone(Zone::hand(ME))[0];
        let gains: Vec<ObjectId> = game.state.zone(Zone::hand(ME))[1..1 + energy].to_vec();
        begin(&mut game, 0);
        let source = put(&mut game, "Route Energy Source", ME);
        for g in gains {
            game.run();
            let cast = casts_of(&game, g).into_iter().next().expect("the energy for nothing");
            take(&mut game, &cast);
            resolve(&mut game);
        }
        assert_eq!(game.state.player(ME).energy() as usize, energy);
        game.run();
        let cast = casts_of(&game, spell).into_iter().next().expect("offered: the energy and the mana are each there");
        take(&mut game, &cast);
        for _ in 0..8 {
            game.run();
            let request = game.pending().cloned().expect("asked");
            if let RequestKind::ChooseCostPayment { choices, .. } = &request.kind {
                let pick = choices.iter().position(|c| c.kind == CostPaymentKind::Energy)
                    .or_else(|| choices.iter().position(|c| c.kind == CostPaymentKind::Mana)).expect("a payment operation");
                game.answer(request.id, request.player, Answer::CostPayment(pick)).unwrap();
                continue;
            }
            let RequestKind::PayCosts { options, .. } = &request.kind else { break };
            let pick = options
                .iter()
                .find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(source))
                .or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting))
                .or_else(|| options.iter().find(|o| o.kind == ActionKind::AssignMana))
                .unwrap_or_else(|| panic!("unexpected payment options: {options:?}"));
            game.answer(request.id, request.player, Answer::Act(Action::of(pick))).unwrap();
        }
        let cast_made = game.state.stack.iter().any(|i| game.state.obj(i.object).card == spell_card);
        if energy == 1 {
            assert!(!cast_made, "the mana ability spent the energy the spell needs");
            assert!(game.state.zone(Zone::hand(ME)).contains(&spell), "taken back to the hand");
            assert_eq!(game.state.player(ME).energy(), 1, "and the energy with it");
        } else {
            assert!(cast_made, "with energy to spare it is cast");
            assert_eq!(game.state.player(ME).energy(), 0);
        }
    }
}

/// CR 118.9, 602.2b: each cost a permanent lets a player pay rather than an ability's activation cost is an activation of its
/// own, made by that permanent (`paid_by`), beside the ability for its own cost, which is offered whatever it costs and looks
/// payable where it can be paid; the one chosen is paid.
#[test]
fn each_alternative_cost_of_an_ability_is_an_activation_of_its_own() {
    for pool in [0u8, 2] {
        let (mut game, _) = game_with("Route Filler", Zone::hand, pool);
        let ability = put(&mut game, "Route Ability Probe", ME);
        let (first, second) = (put(&mut game, "Route Ability Free", ME), put(&mut game, "Route Ability Free", ME));
        put(&mut game, "Route Ability Free", PlayerId(1));
        game.run();
        let options = activations_of(&game, ability);
        let payers: Vec<Option<ObjectId>> = options.iter().map(|o| o.paid_by.map(|g| g.object)).collect();
        assert_eq!(payers, [None, Some(first), Some(second)], "the opponent's gives nothing to this player");
        let looking: Vec<Option<ObjectId>> = options.iter().filter(|o| looks(&game, o)).map(|o| o.paid_by.map(|g| g.object)).collect();
        let own = if pool == 0 { vec![] } else { vec![None] };
        assert_eq!(looking, [own, vec![Some(first), Some(second)]].concat(), "its own cost looks payable with {pool} mana");
        let texts: Vec<String> = options.iter().map(|o| describe(&game, o)).collect();
        assert!(texts.iter().filter(|t| t.contains("paying {0} rather than its cost (Route Ability Free)")).count() == 2, "{texts:?}");
        let chosen = options.iter().find(|o| o.paid_by.is_some_and(|g| g.object == second)).unwrap().clone();
        let request = game.pending().unwrap().clone();
        game.answer(request.id, request.player, Answer::Act(Action::of(&chosen))).unwrap();
        game.run();
        assert!(game.state.stack.iter().any(|i| i.object == ability), "activated without being asked anything more");
        assert_eq!(game.state.player(ME).pool.0[Mana::C as usize], u32::from(pool), "for nothing");
    }
}

/// CR 113.2c, 613.1f: an ability another permanent gives is offered and recorded with that permanent (`granted_by`, the
/// history's `AbilityActivated::by`): two givers of one ability are two abilities, each its own. The land's own abilities
/// name nothing.
#[test]
fn an_ability_another_permanent_gives_is_activated_by_it() {
    let (mut game, _) = game_with("Route Filler", Zone::hand, 0);
    let land = put(&mut game, "Route Land", ME);
    let (first, second) = (put(&mut game, "Route Ability Giver", ME), put(&mut game, "Route Ability Giver", ME));
    game.state.see_statics();
    game.run();
    let options = activations_of(&game, land);
    let by: Vec<Option<ObjectId>> = options.iter().map(|o| o.granted_by.map(|g| g.object)).collect();
    assert_eq!(by, [Some(first), Some(second)], "{options:?}");
    let chosen = options[1].clone();
    let request = game.pending().unwrap().clone();
    game.answer(request.id, request.player, Answer::Act(Action::of(&chosen))).unwrap();
    game.run();
    let recorded: Vec<Option<ObjectId>> = game
        .log
        .iter()
        .filter_map(|r| match r.event {
            Event::AbilityActivated { source, by, .. } if source == land => Some(by.some().map(|g| g.object)),
            _ => None,
        })
        .collect();
    assert_eq!(recorded, [Some(second)]);
}

/// CR 201.5a, 113.2c: "Sacrifice [the card that gives this ability]" in an ability two permanents give is each instance's own
/// giver. Activating the second instance sacrifices the second giver, the first stays, and the history records the
/// sacrificed one as what gave it, read before the cost moved it.
#[test]
fn an_ability_that_sacrifices_what_gave_it_sacrifices_its_own_giver() {
    let (mut game, _) = game_with("Route Filler", Zone::hand, 0);
    let land = put(&mut game, "Route Land", ME);
    let (first, second) = (put(&mut game, "Route Sacrificing Giver", ME), put(&mut game, "Route Sacrificing Giver", ME));
    game.state.see_statics();
    game.run();
    let options = activations_of(&game, land);
    assert_eq!(options.iter().map(|o| o.granted_by.map(|g| g.object)).collect::<Vec<_>>(), [Some(first), Some(second)]);
    let chosen = options[1].clone();
    let request = game.pending().unwrap().clone();
    game.answer(request.id, request.player, Answer::Act(Action::of(&chosen))).unwrap();
    game.run();
    assert!(game.state.obj(first).zone.is(ZoneKind::Battlefield), "the other giver stays");
    assert!(!game.state.battlefield().contains(&second), "its own giver is sacrificed");
    let recorded: Vec<Option<ObjectId>> = game
        .log
        .iter()
        .filter_map(|r| match r.event {
            Event::AbilityActivated { source, by, .. } if source == land => Some(by.some().map(|g| g.object)),
            _ => None,
        })
        .collect();
    assert_eq!(recorded, [Some(second)]);
}

/// CR 201.5a, 118.3, 701.26a: "Tap [the card that gives this ability]" in an ability two permanents give is each instance's
/// own giver, which only an untapped giver pays. Activating the second instance taps the second giver and not the first,
/// and the history records the tapped one as what gave it.
#[test]
fn an_ability_that_taps_what_gave_it_taps_its_own_untapped_giver() {
    let (mut game, _) = game_with("Route Filler", Zone::hand, 0);
    let land = put(&mut game, "Route Land", ME);
    let (first, second) = (put(&mut game, "Route Tapping Giver", ME), put(&mut game, "Route Tapping Giver", ME));
    game.state.see_statics();
    game.run();
    let options = activations_of(&game, land);
    assert_eq!(options.iter().map(|o| o.granted_by.map(|g| g.object)).collect::<Vec<_>>(), [Some(first), Some(second)]);
    let chosen = options[1].clone();
    let request = game.pending().unwrap().clone();
    game.answer(request.id, request.player, Answer::Act(Action::of(&chosen))).unwrap();
    game.run();
    assert!(!game.state.obj(first).tapped, "the other giver stays untapped");
    assert!(game.state.obj(second).tapped, "its own giver is tapped");
    assert!(!game.state.obj(land).tapped, "and the land is not");
    assert!(game.state.battlefield().contains(&second), "tapped, not moved");
    let recorded: Vec<Option<ObjectId>> = game
        .log
        .iter()
        .filter_map(|r| match r.event {
            Event::AbilityActivated { source, by, .. } if source == land => Some(by.some().map(|g| g.object)),
            _ => None,
        })
        .collect();
    assert_eq!(recorded, [Some(second)]);
}

/// CR 701.26a, 118.3: only an untapped permanent can be tapped, so an instance whose giver is tapped can't be paid for and one
/// whose giver is untapped can - whoever controls the giver, the land that has the ability being no part of the cost. Each is
/// offered whatever it costs; the guess reads the giver's tap, and the payment refuses the tapped giver's.
#[test]
fn an_ability_that_taps_what_gave_it_is_paid_only_while_that_giver_is_untapped() {
    for second_tapped in [false, true] {
        let (mut game, _) = game_with("Route Filler", Zone::hand, 0);
        let land = put(&mut game, "Route Land", ME);
        let (first, second) = (put(&mut game, "Route Tapping Giver", ME), put(&mut game, "Route Tapping Giver", ME));
        game.state.see_statics();
        game.state.update_obj(first, |o| o.tapped = true);
        game.state.update_obj(second, |o| o.tapped = second_tapped);
        game.run();
        let options = activations_of(&game, land);
        let offered: Vec<Option<ObjectId>> = options.iter().map(|o| o.granted_by.map(|g| g.object)).collect();
        assert_eq!(offered, [Some(first), Some(second)], "each instance, whatever it costs");
        let looking: Vec<Option<ObjectId>> = options.iter().filter(|o| looks(&game, o)).map(|o| o.granted_by.map(|g| g.object)).collect();
        assert_eq!(looking, if second_tapped { vec![] } else { vec![Some(second)] });
        // The tapped giver's instance, tried, can't be paid: it is taken back, and the game is as it was (CR 601.2h, 734.1).
        let tried = options[0].clone();
        let request = game.pending().unwrap().clone();
        game.answer(request.id, request.player, Answer::Act(Action::of(&tried))).unwrap();
        game.run();
        if let Some(RequestKind::PayCosts { options, .. }) = game.pending().map(|r| r.kind.clone()) {
            assert!(!options.iter().any(|o| o.kind == ActionKind::ConfirmCasting), "the tapped giver can't be tapped: {options:?}");
            let cancel = options.iter().find(|o| o.kind == ActionKind::CancelCasting).expect("given up").clone();
            let request = game.pending().unwrap().clone();
            game.answer(request.id, request.player, Answer::Act(Action::of(&cancel))).unwrap();
            game.run();
        }
        assert!(game.state.stack.is_empty() && matches!(game.pending().map(|r| &r.kind), Some(RequestKind::Priority { .. })), "not activated");
        assert!(game.state.obj(first).tapped && game.state.obj(second).tapped == second_tapped, "nothing tapped or untapped");
    }
}

/// CR 601.2g-h, 118.3, 701.26a: the giver is tapped as a cost, so tapped for the mana of that cost it can no longer pay its tap:
/// the payment is taken back, the giver untapped again. Another source's mana pays the {1}, and the giver is tapped for the
/// cost alone.
#[test]
fn the_giver_tapped_for_the_mana_of_its_own_cost_cannot_be_tapped_as_that_cost() {
    for other_source in [false, true] {
        let (mut game, _) = game_with("Route Filler", Zone::hand, 0);
        let land = put(&mut game, "Route Land", ME);
        let giver = put(&mut game, "Route Tapping Mana Giver", ME);
        let other = other_source.then(|| put(&mut game, "Route Tapped Mana Creature", ME));
        // Under its controller's control since before their turn began: no summoning sickness (CR 302.6).
        game.state.update_player(ME, |p| p.turn_began = 1);
        if let Some(id) = other { game.state.update_obj(id, |o| o.controlled_since = 0); }
        game.state.see_statics();
        game.run();
        let chosen = activations_of(&game, land).remove(0);
        let request = game.pending().unwrap().clone();
        game.answer(request.id, request.player, Answer::Act(Action::of(&chosen))).unwrap();
        game.run();
        let request = game.pending().unwrap().clone();
        let RequestKind::PayCosts { options, .. } = &request.kind else { panic!("asked to pay") };
        let mana = options.iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source == Some(other.unwrap_or(giver))).expect("the mana ability");
        game.answer(request.id, request.player, Answer::Act(Action::of(mana))).unwrap();
        game.run();
        let on_stack = game.state.stack.iter().any(|i| i.object == land);
        assert_eq!(on_stack, other_source, "activated only where another source paid the {{1}}");
        assert!(game.state.obj(giver).tapped == other_source, "tapped as the cost, or untapped again by the take-back");
        assert_eq!(game.state.obj(other.unwrap_or(giver)).tapped, other_source);
    }
}

/// CR 601.2b, 601.2f: "sacrifice any number of" is any number, past 255: 300 artifacts announced and sacrificed take {300}
/// off a {5} spell, and every one is sacrificed.
#[test]
fn any_number_sacrificed_is_any_number_past_255() {
    let (mut game, spell) = game_with("Route Sacrifice Any Number", Zone::hand, 0);
    let artifacts: Vec<ObjectId> = (0..300).map(|_| put(&mut game, "Route Artifact", ME)).collect();
    game.run();
    let cast = casts_of(&game, spell).into_iter().next().expect("offered: 300 artifacts take all of {5} off");
    take(&mut game, &cast);
    let mut chose = 0;
    for _ in 0..2000 {
        game.run();
        let Some(request) = game.pending().cloned() else { break };
        let answer = match &request.kind {
            RequestKind::PayCosts { announcing: true, options, x, .. } => {
                let kind = if *x < 300 { ActionKind::IncreaseX } else { ActionKind::ConfirmCasting };
                Answer::Act(Action::of(options.iter().find(|o| o.kind == kind).unwrap_or_else(|| panic!("{kind:?} at {x}"))))
            }
            RequestKind::ChooseCards { rule, .. } => {
                chose = rule.count.most().unwrap_or(0);
                Answer::Cards(cantrip_rules::first_choices(&game, &request))
            }
            RequestKind::PayCosts { options, .. } => Answer::Act(Action::of(options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("nothing left to pay"))),
            RequestKind::Priority { .. } => break,
            other => panic!("unexpected request: {other:?}"),
        };
        game.answer(request.id, request.player, answer).unwrap();
    }
    assert_eq!(chose, 300);
    assert!(artifacts.iter().all(|&a| !game.state.battlefield().contains(&a)), "every one sacrificed");
    assert!(game.state.stack.iter().any(|i| i.object != spell), "cast, for nothing");
}

/// The core refuses an answer of the wrong number of cards however many it is: 257 cards answering "choose one" is 257,
/// never 1 (as a count narrowed to a byte would read it).
#[test]
fn an_answer_of_257_cards_to_choose_one_is_refused() {
    let cards = table();
    let (choose, filler) = (cards.find("Route Choose One").unwrap(), cards.find("Route Filler").unwrap());
    let mut deck = vec![choose];
    deck.extend(std::iter::repeat_n(filler, 299));
    let mut game = RulesGame::new(cards, &Setup { decks: vec![deck, vec![filler; 7]], seed: 1, ..Setup::default() });
    let spell = game.state.zone(Zone::hand(ME))[0];
    for id in game.state.zone(Zone::library(ME)).to_vec() {
        move_to(&mut game, id, Zone::hand(ME));
    }
    begin(&mut game, 0);
    game.run();
    let cast = casts_of(&game, spell).into_iter().next().expect("castable");
    take(&mut game, &cast);
    for _ in 0..8 {
        game.run();
        let request = game.pending().cloned().expect("asked");
        match &request.kind {
            RequestKind::ChooseCards { rule, .. } if rule.count == Count::Exactly(1) => {
                let eligible = cantrip_rules::first_choices(&game, &request);
                assert!(eligible.len() >= 257);
                let rejected = game.answer(request.id, request.player, Answer::Cards(eligible[..257].to_vec()));
                assert!(rejected.is_err(), "257 cards are not one");
                game.answer(request.id, request.player, Answer::Cards(vec![eligible[0]])).unwrap();
                return;
            }
            RequestKind::PayCosts { options, .. } => {
                let confirm = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).unwrap();
                game.answer(request.id, request.player, Answer::Act(Action::of(confirm))).unwrap();
            }
            _ => game.answer(request.id, request.player, Answer::Pass).unwrap(),
        }
    }
    panic!("never asked to choose");
}

fn describe(game: &RulesGame, option: &ActionOption) -> String {
    cantrip_rules::describe(game.cards, &game.state, &game.log, option).to_string()
}

/// CR 106.12, 605.1b: a triggered mana ability that waits on a tap counts towards what can be paid only for a mana ability
/// that taps its permanent. "Whenever you tap a creature for mana, add an additional {G}" makes a {G} spell look payable from a
/// creature's "{T}: Add {C}" (the {G} pays it), and not from its "Pay 1 life: Add {C}"; the spell is offered either way.
#[test]
fn a_tap_trigger_counts_only_for_a_mana_ability_that_taps() {
    for (creature, payable) in [("Route Untapped Mana Creature", false), ("Route Tapped Mana Creature", true)] {
        let (mut game, spell) = game_with("Route Green Spell", Zone::hand, 0);
        let id = put(&mut game, creature, ME);
        // Under its controller's control since before their turn began: no summoning sickness (CR 302.6).
        game.state.update_player(ME, |p| p.turn_began = 1);
        game.state.update_obj(id, |o| o.controlled_since = 0);
        put(&mut game, "Route Creature Tap Extra", ME);
        game.run();
        let casts = casts_of(&game, spell);
        assert!(!casts.is_empty(), "{creature}: offered whatever it costs");
        assert_eq!(casts.iter().any(|o| looks(&game, o)), payable, "{creature}");
    }
}

fn emblem(game: &mut RulesGame, name: &str, player: PlayerId) -> ObjectId {
    let card = game.cards.find(name).unwrap();
    let id = game.state.push_obj(Obj::new(card, player, Zone::COMMAND));
    game.state.zone_push(Zone::COMMAND, id);
    id
}

/// CR 114.4, 118.9: an emblem's static abilities function in the command zone, so one that gives spells an alternative
/// cost (Tamiyo, Field Researcher's "You may cast spells from your hand without paying their mana costs") or cards a way
/// to be cast (CR 604) offers that cast, made by the emblem; another player's emblem gives nothing to its owner's opponent,
/// and a card in the command zone (a commander) gives nothing.
#[test]
fn an_emblem_gives_an_alternative_cost_and_a_way() {
    // With no mana the card's own cast, for its mana cost, is offered and looks unpayable; nothing else casts it.
    let own_alone = |game: &RulesGame, spell| {
        let casts = casts_of(game, spell);
        casts.len() == 1 && casts[0].paid_by.is_none() && by(&casts[0]).is_none() && !looks(game, &casts[0])
    };
    let (mut game, spell) = game_with("Route Probe", Zone::hand, 0);
    assert!(own_alone(&{ game.run(); game.clone() }, spell), "with no mana and no emblem, nothing casts it");
    let (mut game, spell) = game_with("Route Probe", Zone::hand, 0);
    emblem(&mut game, "Route Free Emblem", PlayerId(1));
    game.run();
    assert!(own_alone(&game, spell), "the opponent's emblem gives its owner's spells alone");
    let (mut game, spell) = game_with("Route Probe", Zone::hand, 0);
    emblem(&mut game, "Route Free Alternative", ME);
    game.run();
    assert!(own_alone(&game, spell), "a card in the command zone, no emblem, gives nothing (CR 113.6)");
    let (mut game, spell) = game_with("Route Probe", Zone::hand, 0);
    let free = emblem(&mut game, "Route Free Emblem", ME);
    game.run();
    let option = casts_of(&game, spell).into_iter().find(|o| o.paid_by.is_some_and(|g| g.object == free)).expect("the emblem's free cast");
    take(&mut game, &option);
    resolve(&mut game);
    assert!(game.log.iter().any(|r| matches!(r.event, Event::SpellCast { player: ME, .. })));

    let (mut game, spell) = game_with("Route Probe", Zone::graveyard, 0);
    game.state.update_player(ME, |p| p.life = 20);
    let way = emblem(&mut game, "Route Grantor Emblem", ME);
    game.run();
    let option = casts_of(&game, spell).into_iter().find(|o| by(o) == Some(way)).expect("the emblem's way");
    take(&mut game, &option);
    resolve(&mut game);
    assert!(game.log.iter().any(|r| matches!(r.event, Event::Cast(c) if c.granted_by().is_some_and(|g| g.object == way))));
}

/// CR 118.9a: harmonize is an alternative cost, so a cast by a permission that gives it is not paid by another object's.
#[test]
fn a_harmonize_a_permission_gives_composes_with_no_other_alternative_cost() {
    let (mut game, spell) = game_with("Route Probe", Zone::graveyard, 0);
    let source = put(&mut game, "Route Permission Source", ME);
    put(&mut game, "Route Bear", ME);
    put(&mut game, "Route Free Alternative", ME);
    game.state.permission_push(permission(spell, source, PlayGrant { harmonize: true, ..PlayGrant::CAST }));
    game.run();
    let options = casts_of(&game, spell);
    assert!(options.iter().any(|o| by(o) == Some(source)), "the harmonize cast is offered");
    assert!(!options.iter().any(|o| by(o) == Some(source) && o.paid_by.is_some()));
}

/// CR 601.3, 118.9: a permanent's permission to cast from exile and another's alternative cost compose; a permission that
/// names its own cost composes with none (CR 118.9a). The cast is recorded as made by the permission.
#[test]
fn a_permission_and_another_objects_alternative_cost_compose() {
    let (mut game, spell) = game_with("Route Probe", Zone::exile, 0);
    let permitter = put(&mut game, "Route Exile Permission", ME);
    let payer = put(&mut game, "Route Free Alternative", ME);
    game.run();
    let options = casts_of(&game, spell);
    let combined = options.iter().find(|o| by(o) == Some(permitter) && o.paid_by.is_some_and(|g| g.object == payer)).expect("both").clone();
    assert!(!options.iter().any(|o| o.paid_by.is_some() && by(o) != Some(permitter)));
    take(&mut game, &combined);
    resolve(&mut game);
    assert!(game.log.iter().any(|r| matches!(r.event, Event::Cast(c) if c.granted_by().is_some_and(|g| g.object == permitter))));

    let (mut game, spell) = game_with("Route Probe", Zone::exile, 0);
    let source = put(&mut game, "Route Permission Source", ME);
    put(&mut game, "Route Free Alternative", ME);
    game.state.permission_push(permission(spell, source, PlayGrant { instead: Some(ManaCost { generic: 1, ..ManaCost::ZERO }), ..PlayGrant::CAST }));
    game.state.update_player(ME, |p| p.pool.0[Mana::C as usize] = 1);
    game.run();
    assert!(casts_of(&game, spell).iter().all(|o| o.paid_by.is_none()));
}

/// CR 113.6e, 601.3: a card's own "you may cast this card from exile" functions where the card is, so the card offers that
/// cast itself rather than a permanent offering it, it offers no other card in exile, and the cast is recorded as made by the
/// card. Its controller is "you" (CR 109.5).
#[test]
fn a_card_in_exile_offers_its_own_cast_there() {
    let (mut game, spell) = game_with("Route Self Exile Probe", Zone::exile, 1);
    let other = game.state.zone(Zone::hand(ME))[0];
    move_to(&mut game, other, Zone::exile(ME));
    game.run();
    let own = casts_of(&game, spell).into_iter().find(|o| by(o) == Some(spell)).expect("the card offers its own cast");
    assert!(casts_of(&game, other).is_empty(), "a card's permission is its own, not another card's in exile");
    take(&mut game, &own);
    resolve(&mut game);
    assert!(
        game.log
            .iter()
            .any(|r| matches!(r.event, Event::Cast(c) if c.from == ZoneKind::Exile && c.granted_by().is_some_and(|g| g.object == spell)))
    );
}

/// Nine permanents giving ways: each is a cast of its own (no slot limit), the last one's cast is for its own cost (nothing)
/// with its own flashback, and the history says which permanent it was made by.
#[test]
fn every_way_a_permanent_gives_is_a_cast_of_its_own_with_its_own_terms() {
    let (mut game, spell) = game_with("Route Probe", Zone::graveyard, 0);
    let grantors: Vec<ObjectId> = (0..9).map(|n| put(&mut game, &format!("Route Grantor {n}"), ME)).collect();
    game.run();
    let options = casts_of(&game, spell);
    for &g in &grantors {
        assert_eq!(options.iter().filter(|o| by(o) == Some(g)).count(), 1);
    }
    let first = options.iter().find(|o| by(o) == Some(grantors[0])).unwrap();
    assert_eq!(cantrip_rules::granted_cast_cost(&cantrip_rules::Advice::new(&game), ME, first).map(|c| c.life), Some(1));
    let last = options.iter().find(|o| by(o) == Some(grantors[8])).unwrap().clone();
    take(&mut game, &last);
    resolve(&mut game);
    assert_eq!(game.state.player(ME).life, 20);
    assert!(in_zone(&game, Zone::exile(ME), table().find("Route Probe").unwrap()), "the way's flashback exiles it");
    assert!(game.log.iter().any(|r| matches!(r.event, Event::Cast(c) if c.granted_by().is_some_and(|g| g.object == grantors[8]))));
}


static FUSED_PLAIN_HALF: CardDef = CardDef { name: "Route Fused Plain Half", ..PROBE_SPELL };
static FUSED_X_HALF: CardDef = CardDef { name: "Route Fused X Half", cost: ManaCost { x: 1, ..ManaCost::ZERO }, ..PROBE_SPELL };
static FUSED_MODAL_HALF: CardDef = CardDef { name: "Route Fused Modal Half", modal: Some(&FUSED_MODES), ..PROBE_SPELL };
static FUSED_MODES: ModalDef = ModalDef { modes: &[], min: 1, max: 1, escalate: None, repeat: false, allowed: None, when_paid: None, up_to_if: None, shared: None, pawprints: 0 };
static FUSE_WITH_X: CardDef =
    CardDef { name: "Route Fuse With X", oracle: true, split: Some((&FUSED_X_HALF, &FUSED_PLAIN_HALF)), fuse: true, ..CardDef::BLANK };
static FUSE_WITH_MODES: CardDef =
    CardDef { name: "Route Fuse With Modes", oracle: true, split: Some((&FUSED_PLAIN_HALF, &FUSED_MODAL_HALF)), fuse: true, ..CardDef::BLANK };

/// CR 702.102, 601.2b: a fused split spell is made from its halves' targets and instructions alone, so a fuse card whose half
/// has a choice of its own as it is cast (an {X}, modes) would be cast fused without it: the table refuses to be built.
#[test]
#[should_panic(expected = "Route Fuse With X: its half Route Fused X Half has an {X}")]
fn a_fuse_card_with_an_x_half_is_refused() {
    let _ = CardTable::new([&FUSE_WITH_X, &FUSED_X_HALF, &FUSED_PLAIN_HALF]);
}

#[test]
#[should_panic(expected = "Route Fuse With Modes: its half Route Fused Modal Half has modes")]
fn a_fuse_card_with_a_modal_half_is_refused() {
    let _ = CardTable::new([&FUSE_WITH_MODES, &FUSED_MODAL_HALF, &FUSED_PLAIN_HALF]);
}

#[test]
fn alternate_way_and_permission_keep_distinct_permanent_costs() {
    let (mut game, spell) = game_with("Route Composed Spell", Zone::exile, 0);
    let giver = put(&mut game, "Route Composed Permission", ME);
    let sacrifice = put(&mut game, "Route Sacrifice Material", ME);
    let returned = put(&mut game, "Route Return Material", ME);
    game.run();
    let option = casts_of(&game, spell).into_iter().find(|o| by(o) == Some(giver) && o.index == 1).expect("the composed way is offered");
    take(&mut game, &option);
    // The two costs choose from different permanents, so their order is not asked (CR 601.2h): each is chosen in turn.
    for _ in 0..2 {
        let request = { game.run(); game.pending().unwrap().clone() };
        let RequestKind::ChooseCards { cards, .. } = &request.kind else { panic!("expected a cost choice, got {:?}", request.kind) };
        let pick = if cards.contains(&returned) { returned } else { sacrifice };
        game.answer(request.id, request.player, Answer::Cards(vec![pick])).unwrap();
    }
    game.run();
    assert!(game.state.obj(returned).became.is_some_and(|id| game.state.obj(id).zone == Zone::hand(ME)));
    assert!(game.state.obj(sacrifice).became.is_some_and(|id| game.state.obj(id).zone == Zone::graveyard(ME)));
    let item = game.state.stack.last().expect("the spell was cast");
    assert_eq!(item.kind, StackKind::Spell);
    assert_eq!(game.history().spell_cost_objects(item.object, CostOrigin::CastingWay, 0, CostPart::Permanents).collect::<Vec<_>>(), vec![sacrifice]);
    assert_eq!(game.history().spell_cost_objects(item.object, CostOrigin::PermissionAdditional, 0, CostPart::Permanents).collect::<Vec<_>>(), vec![returned]);
}

#[test]
fn alternate_way_discard_can_feed_permission_graveyard_exile() {
    let (mut game, spell) = game_with("Route Discard Spell", Zone::exile, 0);
    let giver = put(&mut game, "Route Graveyard Permission", ME);
    let card = put(&mut game, "Route Sacrifice Material", ME);
    move_to(&mut game, card, Zone::hand(ME));
    game.run();
    let option = casts_of(&game, spell).into_iter().find(|o| by(o) == Some(giver) && o.index == 1).expect("discarding first makes the permission cost payable");
    take(&mut game, &option);
    let request = { game.run(); game.pending().unwrap().clone() };
    assert!(matches!(request.kind, RequestKind::ChooseCards { purpose: Purpose::Discard, .. }));
    game.answer(request.id, request.player, Answer::Cards(vec![card])).unwrap();
    let discarded = game.state.obj(card).became.expect("discard made a graveyard object");
    let request = { game.run(); game.pending().unwrap().clone() };
    game.answer(request.id, request.player, Answer::Cards(vec![discarded])).unwrap();
    game.run();
    let item = game.state.stack.last().expect("the spell was cast");
    assert_eq!(item.kind, StackKind::Spell);
    assert_eq!(game.history().spell_cost_objects(item.object, CostOrigin::CastingWay, 0, CostPart::Discard(0)).collect::<Vec<_>>(), vec![card]);
    assert_eq!(game.history().spell_cost_objects(item.object, CostOrigin::PermissionAdditional, 0, CostPart::GraveyardExile).collect::<Vec<_>>(), vec![discarded]);
}

/// CR 702.180a, 601.2b-f: harmonize a permission gives (Songcrafter Mage) is an alternative cost - the card's mana cost - that
/// an untapped creature's power comes off, the creature tapped as the cost is chosen, and the spell cast by it is exiled
/// instead of put anywhere else as it leaves the stack. It is offered whatever it costs, and looks payable only where some
/// creature's power covers what the mana in the pool does not; the same permission without harmonize is paid by no creature.
#[test]
fn a_harmonize_a_permission_gives_taps_a_creature_for_its_power_and_exiles_the_spell() {
    let harmonize = PlayGrant { harmonize: true, ..PlayGrant::CAST };
    // The mana cost is {2}: no creature does not cover it, one with power 1 does not - its own {T}: Add {C} is the tap that
    // reduces the cost (CR 702.180b) - unless it makes the rest without being tapped, one with power 2 does, and a cast without
    // harmonize is not paid by it.
    for (creature, grant, payable) in [
        (None, harmonize, false),
        (Some("Route Tapped Mana Creature"), harmonize, false),
        (Some("Route Untapped Mana Creature"), harmonize, true),
        (Some("Route Bear"), PlayGrant::CAST, false),
        (Some("Route Bear"), harmonize, true),
    ] {
        let (mut game, spell) = game_with("Route Probe", Zone::graveyard, 0);
        let source = put(&mut game, "Route Permission Source", ME);
        let tapper = creature.map(|name| put(&mut game, name, ME));
        // No summoning sickness (CR 302.6): what keeps the creature's {T} from making mana is harmonize.
        game.state.update_player(ME, |p| p.turn_began = 1);
        if let Some(id) = tapper {
            game.state.update_obj(id, |o| o.controlled_since = 0);
        }
        game.state.permission_push(permission(spell, source, grant));
        game.run();
        let options: Vec<ActionOption> = casts_of(&game, spell).into_iter().filter(|o| by(o) == Some(source)).collect();
        assert!(!options.is_empty(), "{creature:?} {grant:?}: offered whatever it costs");
        assert_eq!(options.iter().any(|o| looks(&game, o)), payable, "{creature:?} {grant:?}");
        if !payable || creature != Some("Route Bear") {
            continue;
        }
        assert_eq!(describe(&game, &options[0]), "Harmonize {2}", "named as the card's own harmonize would be");
        take(&mut game, &options[0]);
        resolve(&mut game);
        let probe = game.cards.find("Route Probe").unwrap();
        assert!(game.state.obj(tapper.unwrap()).tapped, "the creature is tapped for the cost");
        assert!(in_zone(&game, Zone::exile(ME), probe), "exiled as it leaves the stack");
        assert!(!in_zone(&game, Zone::graveyard(ME), probe));
    }
}

/// A permission whose alternative cost is a waterbend cost (Hama, the Bloodbender): `instead` generic mana, `more` extra.
fn waterbending(generic: u32, more: u8, when: Option<PlayCondition>) -> PlayGrant {
    PlayGrant { instead: Some(ManaCost { generic, ..ManaCost::ZERO }), waterbend: true, more, when, ..PlayGrant::CAST }
}

/// A game with the Probe ({2}, an instant) in exile, a permission source that is no artifact or creature to tap, `bears`
/// Bears and `pool` colorless mana, with `grant` for the probe.
fn waterbend_game(grant: PlayGrant, bears: usize, pool: u8) -> (RulesGame, ObjectId, ObjectId, Vec<ObjectId>) {
    waterbend_game_on(grant, bears, pool, ME)
}

/// [`waterbend_game`] on `active`'s turn, with the first player holding priority.
fn waterbend_game_on(grant: PlayGrant, bears: usize, pool: u8, active: PlayerId) -> (RulesGame, ObjectId, ObjectId, Vec<ObjectId>) {
    let (mut game, spell) = game_with("Route Probe", Zone::exile, pool);
    game.state.update_turn(|t| t.active = active);
    let source = put(&mut game, "Route Permission Source", ME);
    // The source is an artifact: tapped, so it pays nothing of the cost.
    game.state.update_obj(source, |o| o.tapped = true);
    let bears: Vec<ObjectId> = (0..bears).map(|_| put(&mut game, "Route Bear", ME)).collect();
    game.state.permission_push(permission(spell, source, grant));
    game.run();
    (game, spell, source, bears)
}

fn offered_by(game: &RulesGame, spell: ObjectId, source: ObjectId) -> Option<ActionOption> {
    casts_of(game, spell).into_iter().find(|o| by(o) == Some(source))
}

/// Whether the cast of `spell` by `source`'s permission looks payable (`looks`): it is offered whatever it costs.
fn looks_by(game: &RulesGame, spell: ObjectId, source: ObjectId) -> bool {
    let option = offered_by(game, spell, source).expect("offered whatever it costs");
    looks(game, &option)
}

/// Tries the cast `option` of `spell` by `source`'s permission, tapping for its waterbend costs whatever the payment lets be
/// tapped for them (CR 701.67a), then paying from the pool, and giving the cast up where that can't finish it (CR 601.2h,
/// 734.1): whether it was cast. Given up, the card is back in exile and nothing but the permission's source is left tapped.
fn bends(game: &mut RulesGame, option: &ActionOption, spell: ObjectId, source: ObjectId) -> bool {
    take(game, option);
    for _ in 0..16 {
        game.run();
        let request = game.pending().cloned().expect("asked");
        let RequestKind::PayCosts { options, .. } = &request.kind else {
            let made = game.log.iter().any(|r| matches!(r.event, Event::SpellCast { player: ME, .. }));
            if !made {
                assert_eq!(game.state.obj(spell).zone, Zone::exile(ME), "taken back");
                assert!(game.state.battlefield().iter().all(|&id| !game.state.obj(id).tapped || id == source), "nothing left tapped");
            }
            return made;
        };
        let pick = options
            .iter()
            .find(|o| o.kind == ActionKind::TapToPay && o.index == PAY_WATERBEND)
            .or_else(|| options.iter().find(|o| matches!(o.kind, ActionKind::AssignMana | ActionKind::ConfirmCasting)))
            .or_else(|| options.iter().find(|o| o.kind == ActionKind::CancelCasting))
            .expect("a way to go on")
            .clone();
        game.answer(request.id, request.player, Answer::Act(Action::of(&pick))).unwrap();
    }
    panic!("the attempt never ended");
}

/// CR 701.67a-b, 118.9: a permission whose alternative cost is a waterbend cost lets an untapped creature be tapped for each
/// of its generic mana: the card's cast by that permission, offered whatever it costs, looks payable where the taps pay it and
/// not where they cannot, and tried is cast or given up so; and the same permission that is no waterbend lets no creature pay.
#[test]
fn a_waterbend_alternative_cost_looks_payable_where_the_taps_pay_it() {
    for (bears, grant, payable) in [
        (0, waterbending(2, 0, None), false),
        (1, waterbending(2, 0, None), false),
        (2, waterbending(2, 0, None), true),
        (3, waterbending(2, 0, None), true),
        (0, waterbending(0, 0, None), true),
        // The Probe's own cost is {2}: the alternative cost of {1} is not paid with a creature where it is no waterbend.
        (1, PlayGrant { waterbend: false, ..waterbending(1, 0, None) }, false),
        (1, waterbending(1, 0, None), true),
    ] {
        let (mut game, spell, source, _) = waterbend_game(grant, bears, 0);
        assert_eq!(looks_by(&game, spell, source), payable, "{bears} Bears, {grant:?}");
        let option = offered_by(&game, spell, source).unwrap();
        assert_eq!(bends(&mut game, &option, spell, source), payable, "{bears} Bears, {grant:?}: tried");
    }
}

/// CR 701.67a: an untapped artifact pays {1} of a waterbend cost as a creature does, and either alone or both together may pay.
#[test]
fn an_untapped_artifact_pays_the_waterbend_cost_too() {
    for (cost, bears, artifacts, payable) in [(1, 0, 0, false), (1, 0, 1, true), (2, 1, 1, true), (2, 0, 1, false), (2, 1, 0, false), (2, 0, 2, true)] {
        let (mut game, spell) = game_with("Route Probe", Zone::exile, 0);
        let source = put(&mut game, "Route Permission Source", ME);
        game.state.update_obj(source, |o| o.tapped = true);
        for _ in 0..bears {
            put(&mut game, "Route Bear", ME);
        }
        for _ in 0..artifacts {
            put(&mut game, "Route Permission Source", ME);
        }
        game.state.permission_push(permission(spell, source, waterbending(cost, 0, None)));
        game.run();
        assert_eq!(looks_by(&game, spell, source), payable, "{cost} to pay with {bears} Bears and {artifacts} artifacts");
        let option = offered_by(&game, spell, source).unwrap();
        assert_eq!(bends(&mut game, &option, spell, source), payable, "{cost} to pay with {bears} Bears and {artifacts} artifacts: tried");
    }
}

/// CR 701.67a-b: a waterbend cost a card has of its own and the one a permission casts it by are two waterbend costs, and each
/// pays {1} per tap: with the permission's {1} and the card's own {1}, two creatures are needed, and no more.
#[test]
fn a_waterbend_cost_of_the_card_and_the_permissions_are_both_paid_by_taps() {
    for (bears, payable) in [(0, false), (1, false), (2, true), (3, true)] {
        let (mut game, spell) = game_with("Route Bender", Zone::exile, 0);
        let source = put(&mut game, "Route Permission Source", ME);
        game.state.update_obj(source, |o| o.tapped = true);
        for _ in 0..bears {
            put(&mut game, "Route Bear", ME);
        }
        game.state.permission_push(permission(spell, source, waterbending(1, 0, None)));
        game.run();
        assert_eq!(looks_by(&game, spell, source), payable, "{bears} Bears");
        let option = offered_by(&game, spell, source).unwrap();
        assert_eq!(bends(&mut game, &option, spell, source), payable, "{bears} Bears: tried");
    }
}

/// CR 701.67a: the card's own waterbend cost is paid by untapped artifacts as well as creatures (with the permission's {1} and
/// the card's own {1}: any two of them).
#[test]
fn artifacts_pay_a_waterbend_cost_of_the_card_too() {
    for (bears, artifacts, payable) in [(0, 1, false), (1, 1, true), (0, 2, true), (0, 3, true)] {
        let (mut game, spell) = game_with("Route Bender", Zone::exile, 0);
        let source = put(&mut game, "Route Permission Source", ME);
        game.state.update_obj(source, |o| o.tapped = true);
        for _ in 0..bears {
            put(&mut game, "Route Bear", ME);
        }
        for _ in 0..artifacts {
            put(&mut game, "Route Permission Source", ME);
        }
        game.state.permission_push(permission(spell, source, waterbending(1, 0, None)));
        game.run();
        assert_eq!(looks_by(&game, spell, source), payable, "{bears} Bears and {artifacts} artifacts");
        let option = offered_by(&game, spell, source).unwrap();
        assert_eq!(bends(&mut game, &option, spell, source), payable, "{bears} Bears and {artifacts} artifacts: tried");
    }
}

/// CR 701.67b: the taps of a waterbend pay generic mana only, not a symbol of the creature's color as convoke does: a red
/// Bear taps for the {1} of a waterbend cost of {1}{R}, and a second red Bear does not pay the {R}.
#[test]
fn a_tap_for_a_waterbend_pays_no_colored_symbol() {
    for (bears, pool, payable) in [(1, 0u8, false), (2, 0, false), (3, 0, false), (0, 1, false), (1, 1, true), (2, 1, true)] {
        let (mut game, spell) = game_with("Route Probe", Zone::exile, 0);
        let source = put(&mut game, "Route Permission Source", ME);
        game.state.update_obj(source, |o| o.tapped = true);
        for _ in 0..bears {
            put(&mut game, "Route Red Bear", ME);
        }
        if pool > 0 {
            game.state.add_mana(ME, Mana::R, u32::from(pool), ObjectId::NONE, None, ManaLasts::Step, false);
        }
        let grant = PlayGrant { instead: Some(ManaCost { generic: 1, symbols: [0, 0, 0, 1, 0, 0], ..ManaCost::ZERO }), waterbend: true, ..PlayGrant::CAST };
        game.state.permission_push(permission(spell, source, grant));
        game.run();
        assert_eq!(looks_by(&game, spell, source), payable, "{bears} red Bears and {pool} red mana");
        let option = offered_by(&game, spell, source).unwrap();
        assert_eq!(bends(&mut game, &option, spell, source), payable, "{bears} red Bears and {pool} red mana: tried");
    }
}

/// CR 701.67b: the same of a card's own waterbend cost: a Bear taps for its waterbend {1} and no more, however many red Bears
/// there are for the {1}{R} of its mana cost.
#[test]
fn the_taps_of_a_cards_own_waterbend_pay_no_colored_symbol() {
    for (bears, red, colorless, payable) in [(1, 0u8, 0u8, false), (2, 0, 0, false), (3, 0, 0, false), (0, 1, 1, false), (1, 1, 1, true), (1, 2, 0, true)] {
        let (mut game, spell) = game_with("Route Red Bender", Zone::exile, colorless);
        let source = put(&mut game, "Route Permission Source", ME);
        game.state.update_obj(source, |o| o.tapped = true);
        for _ in 0..bears {
            put(&mut game, "Route Red Bear", ME);
        }
        if red > 0 {
            game.state.add_mana(ME, Mana::R, u32::from(red), ObjectId::NONE, None, ManaLasts::Step, false);
        }
        game.state.permission_push(permission(spell, source, PlayGrant::CAST));
        game.run();
        assert_eq!(looks_by(&game, spell, source), payable, "{bears} red Bears, {red} red and {colorless} colorless mana");
        let option = offered_by(&game, spell, source).unwrap();
        assert_eq!(bends(&mut game, &option, spell, source), payable, "{bears} red Bears, {red} red and {colorless} colorless mana: tried");
    }
}

/// CR 701.67b: the taps pay only the waterbend cost's generic mana, never mana that is added to the cost (Elite Spellbinder's
/// "costs {2} more"): with one Bear for the waterbend {1} and a tax of {1}, the tax takes mana. Each cast is tried, every Bear
/// the payment lets be tapped tapped: a second Bear pays none of the tax, though the naive guess counts it (`looks`, which
/// judges each part of the cost alone).
#[test]
fn a_creature_pays_the_waterbend_cost_and_not_the_tax_on_it() {
    for (bears, pool, payable) in [(2, 0, false), (1, 0, false), (1, 1, true), (0, 1, false), (2, 1, true)] {
        let (mut game, spell, source, _) = waterbend_game(waterbending(1, 1, None), bears, pool);
        let option = offered_by(&game, spell, source).expect("offered whatever it costs");
        assert_eq!(looks(&game, &option), payable || bears == 2, "{bears} Bears and {pool} mana: the guess");
        assert_eq!(bends(&mut game, &option, spell, source), payable, "{bears} Bears and {pool} mana");
    }
}

/// CR 500.1: "during your turn" is asked as the card is cast: on the permitted player's turn the permission is offered, on
/// another's it is not.
#[test]
fn a_permission_during_your_turn_is_offered_on_that_players_turn_only() {
    for (active, when, offered) in [
        (ME, Some(PlayCondition::DuringYourTurn), true),
        (PlayerId(1), Some(PlayCondition::DuringYourTurn), false),
        // Without the condition the instant is cast on the other's turn all the same.
        (PlayerId(1), None, true),
    ] {
        let (game, spell, source, _) = waterbend_game_on(waterbending(1, 0, when), 1, 0, active);
        assert_eq!(offered_by(&game, spell, source).is_some(), offered, "{active:?}'s turn, {when:?}");
    }
}

/// CR 701.67a-c, 118.9: the cast pays the waterbend cost by tapping a creature for each of its generic mana, no more; the
/// Bears tapped are the ones chosen, the spell is cast from exile, it is a waterbend (`Event::Bent`) and nothing else is paid.
#[test]
fn a_waterbend_alternative_cost_is_paid_by_tapping_creatures_and_is_a_waterbend() {
    let (mut game, spell, source, bears) = waterbend_game(waterbending(2, 0, None), 3, 0);
    let option = offered_by(&game, spell, source).expect("offered");
    assert_eq!(describe(&game, &option), "Cast by waterbending {2} instead");
    take(&mut game, &option);
    let mut tapped = 0;
    for _ in 0..8 {
        let request = game.pending().cloned().expect("a payment");
        let RequestKind::PayCosts { options, .. } = &request.kind else { break };
        let pick = options.iter().find(|o| o.kind == ActionKind::TapToPay && o.index == PAY_WATERBEND).or_else(|| options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)));
        let pick = pick.expect("a way to go on").clone();
        tapped += usize::from(pick.kind == ActionKind::TapToPay);
        game.answer(request.id, request.player, Answer::Act(Action::of(&pick))).unwrap();
        game.run();
    }
    assert_eq!(tapped, 2, "a Bear for each of the waterbend {{2}}, and a third pays no more");
    assert_eq!(bears.iter().filter(|&&b| game.state.obj(b).tapped).count(), 2);
    assert_eq!(game.state.stack.len(), 1, "the spell is on the stack");
    assert!(game.log.iter().any(|r| matches!(r.event, Event::Bent { player: ME, bending: Bending::Water })), "paying it is waterbending");
    assert_eq!(game.log.iter().filter(|r| matches!(r.event, Event::Bent { .. })).count(), 1);
    assert!(game.log.iter().any(|r| matches!(r.event, Event::Cast(c) if c.from == ZoneKind::Exile && c.granted_by().is_some_and(|g| g.object == source))));
    resolve(&mut game);
}

/// CR 701.67c, 118.5: each waterbend cost paid is a waterbend, however much of it is tapped for: a permission's waterbend {0}
/// is one, tapping nothing; and with a card's own waterbend {1} besides the permission's {1}, the cast pays two waterbend
/// costs and is two waterbends ("whenever you waterbend" triggers for each).
#[test]
fn each_waterbend_cost_a_cast_pays_is_a_waterbend_a_zero_one_included() {
    for (name, generic, bears, bends) in [("Route Probe", 0, 0, 1), ("Route Bender", 1, 2, 2)] {
        let (mut game, spell) = game_with(name, Zone::exile, 0);
        let source = put(&mut game, "Route Permission Source", ME);
        game.state.update_obj(source, |o| o.tapped = true);
        for _ in 0..bears {
            put(&mut game, "Route Bear", ME);
        }
        game.state.permission_push(permission(spell, source, waterbending(generic, 0, None)));
        game.run();
        let option = offered_by(&game, spell, source).expect("offered");
        take(&mut game, &option);
        for _ in 0..8 {
            let request = game.pending().cloned().expect("a payment");
            let RequestKind::PayCosts { options, .. } = &request.kind else { break };
            let pick = options.iter().find(|o| o.kind == ActionKind::TapToPay && o.index == PAY_WATERBEND).or_else(|| options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)));
            let pick = pick.expect("a way to go on").clone();
            game.answer(request.id, request.player, Answer::Act(Action::of(&pick))).unwrap();
            game.run();
        }
        assert_eq!(game.state.stack.len(), 1, "{name}: the spell is on the stack");
        assert_eq!(game.log.iter().filter(|r| matches!(r.event, Event::Bent { player: ME, bending: Bending::Water })).count(), bends, "{name}");
    }
}

/// CR 113.6b, 613.1f, 611.2a: an ability an effect gives a card in a graveyard, which works from there, is the card's while
/// the effect lasts (Cursecloth Wrappings: "Target creature card in your graveyard gains embalm until end of turn"), and is
/// not before it is given or once it has ended.
#[test]
fn an_ability_an_effect_gives_a_card_in_a_graveyard_is_its_while_the_effect_lasts() {
    for (given, ended) in [(false, false), (true, false), (true, true)] {
        let (mut game, card) = game_with("Route Filler", Zone::graveyard, 0);
        let gift = game.cards.find("Route Graveyard Gift").unwrap();
        let source = put(&mut game, "Route Graveyard Gift", ME);
        if given {
            game.state.effect_push(ContinuousEffect {
                source,
                controller: ME,
                timestamp: 1,
                affected: card,
                kind: EffectKind::AddAbility(AbilityRef::delayed(gift, 0)),
                duration: Duration::EndOfTurn,
                words: Words::NONE,
            });
        }
        if ended {
            game.state.effects_retain(|_| false);
        }
        game.state.see_statics();
        game.run();
        assert_eq!(activations_of(&game, card).len(), usize::from(given && !ended), "given {given}, ended {ended}");
    }
}

/// CR 113.6b, 613.1f, 400.7: what an effect gives is given to a card in exile or a graveyard only - not to one in a hand or a
/// library, which no effect reaches - and only an ability: the same effect's change to its types is not made there.
#[test]
fn an_effect_reaches_a_card_in_exile_or_a_graveyard_for_its_ability_only() {
    for (zone, reached) in [(Zone::hand as fn(PlayerId) -> Zone, false), (Zone::library, false), (Zone::exile, true), (Zone::graveyard, true)] {
        let (mut game, card) = game_with("Route Filler", zone, 0);
        let gift = game.cards.find("Route Graveyard Gift").unwrap();
        let source = put(&mut game, "Route Graveyard Gift", ME);
        for kind in [EffectKind::AddAbility(AbilityRef::delayed(gift, 0)), EffectKind::AddTypes(TypeSet::of(&[CardType::Creature]))] {
            game.state.effect_push(ContinuousEffect { source, controller: ME, timestamp: 1, affected: card, kind, duration: Duration::EndOfTurn, words: Words::NONE });
        }
        game.state.see_statics();
        game.run();
        let chars = game.chars(card);
        assert_eq!(chars.abilities().count(), usize::from(reached), "its ability, in {zone:?}", zone = game.state.obj(card).zone);
        assert!(!chars.is(CardType::Creature), "not its types, in {zone:?}", zone = game.state.obj(card).zone);
    }
}

/// The cast of `card` its way `way` that `source` grants, if it is offered.
fn offered_way(game: &RulesGame, card: ObjectId, way: u8, source: Option<ObjectId>) -> Option<ActionOption> {
    casts_of(game, card).into_iter().find(|o| o.index == way && by(o) == source)
}

/// CR 118.9, 118.9a, 702.96a, 702.103a, 601.3: overload and bestow are alternative costs, open by a permission that names no
/// cost - with what it adds owed besides, at the time it says - and by none that names one: nothing, life, a flashback, a
/// harmonize or a waterbend cost. The overloaded spell needs nothing to target (CR 702.96b), where the card has no target. Open,
/// it is offered whatever it costs, and looks payable only where the mana pays it.
#[test]
fn an_overload_or_bestow_cost_is_open_by_each_permission_that_names_no_cost() {
    let one = ManaCost { generic: 1, ..ManaCost::ZERO };
    // Each case: whether the way is open, and whether it then looks payable.
    let cases: [(&str, PlayGrant, u8, bool, bool); 11] = [
        ("cast", PlayGrant::CAST, 1, true, true),
        ("cast, too little mana", PlayGrant::CAST, 0, true, false),
        ("as a sorcery", PlayGrant { sorcery_speed: true, ..PlayGrant::CAST }, 1, true, true),
        ("for {1} more", PlayGrant { more: 1, ..PlayGrant::CAST }, 2, true, true),
        ("for {1} more, too little mana", PlayGrant { more: 1, ..PlayGrant::CAST }, 1, true, false),
        ("for another cost", PlayGrant { instead: Some(one), ..PlayGrant::CAST }, 4, false, false),
        ("for life", PlayGrant { life_for_mana_value: true, ..PlayGrant::CAST }, 4, false, false),
        ("flashback", PlayGrant { flashback: true, ..PlayGrant::CAST }, 4, false, false),
        ("harmonize", PlayGrant { harmonize: true, ..PlayGrant::CAST }, 4, false, false),
        ("waterbend", waterbending(1, 0, None), 4, false, false),
        ("as its Adventure", PlayGrant { adventure_only: true, ..PlayGrant::CAST }, 4, false, false),
    ];
    for (name, way) in [("Route Overloader", WAY_OVERLOAD), ("Route Bestower", WAY_BESTOW)] {
        for (case, grant, pool, open, payable) in cases {
            let (mut game, spell) = game_with(name, Zone::exile, pool);
            let source = put(&mut game, "Route Permission Source", ME);
            put(&mut game, "Route Bear", ME);
            game.state.permission_push(permission(spell, source, grant));
            game.run();
            let offered = offered_way(&game, spell, way, Some(source));
            assert_eq!(offered.is_some(), open, "{name}: {case}");
            assert_eq!(offered.is_some_and(|o| looks(&game, &o)), payable, "{name}: {case}: looks payable");
            assert!(offered_way(&game, spell, way, None).is_none(), "{name}: {case}: from exile only by the permission");
        }
    }
}

/// CR 118.8, 118.9d, 601.2f: what a permission adds that is no mana is owed with an overload or a bestow cost: without the
/// artifact to return to hand, the cast, offered whatever it costs, looks unpayable, and tried it can't be paid.
#[test]
fn an_overload_or_bestow_cast_owes_what_the_permission_adds() {
    for (name, way) in [("Route Overloader", WAY_OVERLOAD), ("Route Bestower", WAY_BESTOW)] {
        for material in [false, true] {
            let (mut game, spell) = game_with(name, Zone::exile, 1);
            let source = put(&mut game, "Route Composed Permission", ME);
            put(&mut game, "Route Bear", ME);
            if material {
                put(&mut game, "Route Return Material", ME);
            }
            game.run();
            let option = offered_way(&game, spell, way, Some(source)).expect("offered whatever it costs");
            assert_eq!(looks(&game, &option), material, "{name}");
            if !material {
                assert!(!pays(&mut game, &option), "{name}: nothing to return");
                assert_eq!(game.state.obj(spell).zone, Zone::exile(ME), "{name}: taken back to exile");
                assert_eq!(game.state.player(ME).pool.0[Mana::C as usize], 1, "{name}: the mana kept");
            }
        }
    }
}

/// CR 702.96a-b, 601.3, 307.5: the spell cast by the permission is the overloaded one, with no target, its cost paid with what
/// the permission adds; and a permission to cast it only as a sorcery lets it be cast so only then.
#[test]
fn an_overloaded_cast_by_a_permission_is_made_on_its_terms() {
    let (mut game, spell) = game_with("Route Overloader", Zone::exile, 0);
    game.state.add_mana(ME, Mana::C, 3, ObjectId::NONE, None, ManaLasts::Step, false);
    let source = put(&mut game, "Route Permission Source", ME);
    game.state.permission_push(permission(spell, source, PlayGrant { more: 1, exile_instead: ExileInstead::Spell, ..PlayGrant::CAST }));
    game.run();
    let option = offered_way(&game, spell, WAY_OVERLOAD, Some(source)).expect("overloaded by the permission");
    assert_eq!((option.targets_required, option.target_candidates.len()), (0, 0));
    take(&mut game, &option);
    resolve(&mut game);
    assert!(game.log.iter().any(|r| matches!(r.event, Event::Cast(c) if c.way == WAY_OVERLOAD && c.from == ZoneKind::Exile && c.granted_by().is_some_and(|g| g.object == source))));
    assert_eq!(game.state.player(ME).pool.0[Mana::C as usize], 1, "{{1}} and {{1}} more");
    assert!(in_zone(&game, Zone::exile(ME), table().find("Route Overloader").unwrap()), "exiled instead, as the permission says");

    for (sorcery_speed, open) in [(false, true), (true, false)] {
        let (mut game, spell) = game_with("Route Overloader", Zone::exile, 1);
        game.state.update_turn(|t| t.active = PlayerId(1));
        let source = put(&mut game, "Route Permission Source", ME);
        game.state.permission_push(permission(spell, source, PlayGrant { sorcery_speed, ..PlayGrant::CAST }));
        game.run();
        assert_eq!(offered_way(&game, spell, WAY_OVERLOAD, Some(source)).is_some(), open, "as a sorcery: {sorcery_speed}");
    }
}

/// CR 601.3, 702.96a: the routes that are no permission for one card: the hand, the graveyard under Yawgmoth's Will's effect,
/// a static permission for exile, and the top of the library - for its costs, and not where life is paid instead.
#[test]
fn an_overload_cost_is_open_from_each_zone_a_rule_lets_the_card_be_cast_from() {
    let (mut game, spell) = game_with("Route Overloader", Zone::hand, 1);
    game.run();
    assert!(offered_way(&game, spell, WAY_OVERLOAD, None).is_some(), "from the hand");

    let (mut game, spell) = game_with("Route Overloader", Zone::graveyard, 1);
    game.run();
    assert!(casts_of(&game, spell).is_empty(), "nothing lets it be cast from the graveyard");
    let (mut game, spell) = game_with("Route Overloader", Zone::graveyard, 1);
    let source = put(&mut game, "Route Permission Source", ME);
    game.state.effect_push(ContinuousEffect { source, controller: ME, timestamp: 1, affected: source, kind: EffectKind::PlayFromGraveyard, duration: Duration::Indefinite, words: Words::NONE });
    game.run();
    assert_eq!(casts_of(&game, spell).iter().map(|o| o.index).collect::<Vec<_>>(), [WAY_OVERLOAD], "from the graveyard, overloaded alone");

    let (mut game, spell) = game_with("Route Overloader", Zone::exile, 1);
    let source = put(&mut game, "Route Exile Permission", ME);
    game.run();
    assert!(offered_way(&game, spell, WAY_OVERLOAD, Some(source)).is_some(), "from exile");

    let (mut game, top) = game_with("Route Overloader", Zone::library, 1);
    game.state.zone_remove(Zone::library(ME), top);
    game.state.zone_insert(Zone::library(ME), 0, top);
    let life = put(&mut game, "Route Library Life Source", ME);
    let mana = put(&mut game, "Route Library Mana Source", ME);
    game.run();
    assert!(offered_way(&game, top, WAY_OVERLOAD, Some(mana)).is_some(), "from the top of the library");
    assert!(offered_way(&game, top, WAY_OVERLOAD, Some(life)).is_none(), "not where life is the cost");
}

/// CR 608.2g, 118.9, 118.9a: a card an effect has cast as it resolves may be cast for its overload or bestow cost where its own
/// costs are paid, and for no such cost where the effect names one. With nothing to target only the overloaded spell could
/// be cast (CR 702.96b), so only then may it be at all; and with no creature to enchant it is not cast bestowed (CR 601.2c).
#[test]
fn a_cast_as_an_effect_resolves_is_open_to_overload_and_bestow_only_for_the_cards_own_costs() {
    for (name, creature, ways) in [("Route Overloader", true, 0x00_0001), ("Route Bestower", true, 0x11_1113), ("Route Bestower", false, 0x11_1111)] {
        let cards = table();
        let (probe, card, filler) = (cards.find("Route Ways Probe").unwrap(), cards.find(name).unwrap(), cards.find("Route Filler").unwrap());
        let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![probe, card, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
        let (probe, card) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
        move_to(&mut game, card, Zone::graveyard(ME));
        if creature {
            put(&mut game, "Route Bear", ME);
        }
        begin(&mut game, 0);
        game.run();
        let option = casts_of(&game, probe).into_iter().next().expect("the probe is castable");
        take(&mut game, &option);
        resolve(&mut game);
        assert_eq!(game.state.player(ME).life - 20, ways, "{name}, a creature: {creature}: {:#x}", game.state.player(ME).life - 20);
    }
}

/// CR 601.2c, 702.96b, 118.9a: with nothing to target, a card an effect has cast as it resolves is cast for its overload cost or not
/// at all: neither its mana cost nor an alternative cost another object gives, which leave it the target it needs, is a choice.
#[test]
fn only_the_overload_cost_is_a_choice_as_an_effect_resolves_where_nothing_can_be_targeted() {
    let cards = table();
    let (instruction, card, filler) = (cards.find("Route Flashback Instruction Probe").unwrap(), cards.find("Route Overloader").unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![instruction, card, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let (instruction, overloader) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
    move_to(&mut game, overloader, Zone::graveyard(ME));
    put(&mut game, "Route Free Alternative", ME);
    begin(&mut game, 1);
    game.run();
    let option = casts_of(&game, instruction).into_iter().find(|o| o.paid_by.is_none()).expect("the instruction is castable");
    take(&mut game, &option);
    for _ in 0..4 {
        game.run();
        let request = game.pending().cloned().expect("asked before the cast resolves");
        match request.kind {
            RequestKind::Priority { .. } => game.answer(request.id, request.player, Answer::Pass).unwrap(),
            RequestKind::ChooseModes { modes, .. } => {
                assert_eq!(modes, [Label::Overload(card)]);
                return;
            }
            other => panic!("unexpected request: {other:?}"),
        }
    }
    panic!("the cost was not asked for");
}

/// Whether `instruction`, resolving, has the first card of yours, `name` in `zone`, cast from there with `mana` in the pool: its
/// costs chosen and paid as `resolve` answers.
fn cast_as_it_resolves(instruction: &str, name: &str, zone: fn(PlayerId) -> Zone, mana: u32) -> bool {
    let cards = table();
    let (probe, card, filler) = (cards.find(instruction).unwrap(), cards.find(name).unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![probe, card, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let (probe, card) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
    if zone(ME) != Zone::hand(ME) {
        move_to(&mut game, card, zone(ME));
    }
    begin(&mut game, 0);
    game.state.add_mana(ME, Mana::C, mana, ObjectId::NONE, None, ManaLasts::Step, false);
    game.run();
    let option = casts_of(&game, probe).into_iter().find(|o| o.granted_by.is_none()).expect("the instruction is castable");
    take(&mut game, &option);
    resolve(&mut game);
    let from = zone(ME).kind();
    game.log.iter().any(|r| matches!(r.event, Event::Cast(c) if c.from == from))
}

/// CR 608.2g, 601.3 (Underworld Breach's ruling: "you choose which one to apply. The others have no effect"): a card an effect
/// has cast as it resolves is cast by that effect alone, so another permission to cast it from where it is - here the card's
/// own "you may cast this card from your graveyard" - is no second way to cast it for its mana cost: nothing is asked, and it
/// is cast.
#[test]
fn a_cast_as_an_effect_resolves_is_made_by_that_effect_alone() {
    assert_eq!(costs_asked("Route Cast First Probe", "Route Intrinsic Graveyard Probe", Zone::graveyard, 2, None), []);
    assert!(cast_as_it_resolves("Route Cast First Probe", "Route Intrinsic Graveyard Probe", Zone::graveyard, 2));
}

/// CR 608.2g, 601.3: what a card says of when it may be cast ("cast this spell only ...") holds for a cast an effect makes as it
/// resolves: one whose condition is not met is not cast, though its cost could be paid.
#[test]
fn a_cast_as_an_effect_resolves_is_not_made_where_the_card_says_it_cant_be() {
    assert!(cast_as_it_resolves("Route Cast First Probe", "Route Probe", Zone::graveyard, 2), "the control");
    assert!(!cast_as_it_resolves("Route Cast First Probe", "Route Suspend Never Probe", Zone::graveyard, 2));
}

/// CR 601.2b, 118.9: the costs a card an effect has cast as it resolves may be cast for are asked in one order: its mana cost,
/// its own alternative costs, those permanents give it, then the alternative costs other objects give.
#[test]
fn the_costs_of_a_cast_as_an_effect_resolves_are_asked_in_one_order() {
    let cards = table();
    let (card, grantor, free) = (cards.find("Route Costs Probe").unwrap(), cards.find("Route Hand Grantor").unwrap(), cards.find("Route Free Alternative").unwrap());
    let given = |n, generic| Label::GivenWay(AbilityRef::granted_way(grantor, n), ManaCost { generic, ..ManaCost::ZERO });
    assert_eq!(
        costs_asked_beside("Route Cast First Probe", "Route Costs Probe", Zone::hand, 2, &[("Route Free Alternative", ME), ("Route Hand Grantor", ME)]),
        [Label::ManaCost, Label::Way(card, 0), Label::Way(card, 1), given(3, 2), given(4, 0), Label::AlternativeCost(free, 0)]
    );
}

/// CR 702.102a: a split card with fuse is cast fused only from its owner's hand; cast from anywhere else it is cast as one
/// half (the ruling: "If you cast a split card with fuse from any zone other than your hand, you can't cast both halves").
#[test]
fn a_fuse_card_is_cast_fused_only_from_its_owners_hand() {
    let (mut game, card) = game_with("Route Fuse Probe", Zone::hand, 0);
    game.run();
    let ways: Vec<u8> = casts_of(&game, card).iter().map(|o| o.index).collect();
    assert_eq!(ways, [WAY_SPLIT_LEFT, WAY_SPLIT_RIGHT, WAY_FUSED]);
    let (mut game, card) = game_with("Route Fuse Probe", Zone::graveyard, 0);
    let source = put(&mut game, "Route Permission Source", ME);
    game.state.permission_push(permission(card, source, PlayGrant::CAST));
    game.run();
    let ways: Vec<u8> = casts_of(&game, card).iter().map(|o| o.index).collect();
    assert_eq!(ways, [WAY_SPLIT_LEFT, WAY_SPLIT_RIGHT]);
    // As an effect resolves (the ruling: a fuse card cast from a hand without paying its mana cost may be cast fused).
    let (left, right) = (table().find("Route Split Left").unwrap(), table().find("Route Split Right").unwrap());
    let fuse = table().find("Route Fuse Probe").unwrap();
    assert_eq!(faces_asked("Route Cast First Probe", "Route Fuse Probe", Zone::hand), [Label::Face(left), Label::Face(right), Label::Fused(fuse)]);
    assert_eq!(faces_asked("Route Cast First Probe", "Route Fuse Probe", Zone::graveyard), [Label::Face(left), Label::Face(right)]);
}

/// The faces asked about as `instruction` has the first card of yours, `name` in `zone`, cast with 6 mana in the pool.
fn faces_asked(instruction: &str, name: &str, zone: fn(PlayerId) -> Zone) -> Vec<Label> {
    let cards = table();
    let (probe, card, filler) = (cards.find(instruction).unwrap(), cards.find(name).unwrap(), cards.find("Route Filler").unwrap());
    let mut game = RulesGame::new(cards, &Setup { decks: vec![vec![probe, card, filler, filler, filler, filler, filler], vec![filler; 7]], seed: 1, ..Setup::default() });
    let (probe, card) = (game.state.zone(Zone::hand(ME))[0], game.state.zone(Zone::hand(ME))[1]);
    if zone(ME) != Zone::hand(ME) {
        move_to(&mut game, card, zone(ME));
    }
    begin(&mut game, 6);
    game.run();
    let option = casts_of(&game, probe).into_iter().find(|o| o.granted_by.is_none()).expect("the instruction is castable");
    take(&mut game, &option);
    for _ in 0..4 {
        game.run();
        let request = game.pending().cloned().expect("asked");
        match request.kind {
            RequestKind::ChooseModes { modes, .. } => return modes,
            RequestKind::Priority { .. } if !game.state.stack.is_empty() => game.answer(request.id, request.player, Answer::Pass).unwrap(),
            other => panic!("unexpected request: {other:?}"),
        }
    }
    panic!("no face was asked for");
}

/// CR 702.127a: an aftermath half "can't be cast from any zone other than a graveyard", so a way a permanent gives the cards
/// in a hand casts the other half alone - with priority, and as an effect resolves.
#[test]
fn a_way_given_to_cards_in_a_hand_never_casts_an_aftermath_half() {
    let (mut game, card) = game_with("Route Aftermath Probe", Zone::hand, 0);
    let grantor = put(&mut game, "Route Hand Grantor", ME);
    game.run();
    let ways: Vec<(u8, Option<ObjectId>)> = casts_of(&game, card).iter().map(|o| (o.index, by(o))).collect();
    assert!(ways.contains(&(WAY_SPLIT_LEFT, Some(grantor))), "{ways:?}");
    assert!(!ways.iter().any(|&(way, _)| way == WAY_SPLIT_RIGHT), "{ways:?}");
    // One face is left, so none is asked for: the costs asked are that half's.
    let given = |n, generic| Label::GivenWay(AbilityRef::granted_way(table().find("Route Hand Grantor").unwrap(), n), ManaCost { generic, ..ManaCost::ZERO });
    assert_eq!(costs_asked("Route Cast First Probe", "Route Aftermath Probe", Zone::hand, 2, Some(ME)), [Label::ManaCost, given(3, 2), given(4, 0)]);
}

/// CR 601.3e, 601.2a, 307.5: with priority, a cast by a way a permanent gives is judged as the spell that way makes: a creature
/// card the way makes a Spirit spell may be cast by it as though it had flash where Spirit spells may be, outside a main phase;
/// by nothing else.
#[test]
fn a_way_a_permanent_gives_is_judged_as_the_spell_it_makes() {
    let (mut game, card) = game_with("Route Bear", Zone::hand, 0);
    let grantor = put(&mut game, "Route Spirit Grantor", ME);
    put(&mut game, "Route Spirit Flash", ME);
    game.state.update_turn(|t| t.set_step(Step::Upkeep));
    game.run();
    let ways: Vec<(u8, Option<ObjectId>)> = casts_of(&game, card).iter().map(|o| (o.index, by(o))).collect();
    assert_eq!(ways, [(0, Some(grantor))]);
}
