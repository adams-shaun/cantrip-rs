//! Cost parts the engine once stopped at, over test cards: an activated ability's behold (CR 701.4a,
//! 602.2b), a mana ability whose cost returns a tapped permanent (CR 605.3a, 601.2g-h), and a cost paid as a spell
//! resolves that has parts other than mana and life (CR 118.3, 118.12).

use crate::actions::payable_options;
use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

fn is_bear(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).name == "Cost Test Bear"
}

fn is_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}

fn gain_three(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 3);
    Ok(())
}

static FILLER: CardDef = CardDef { name: "Cost Test Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

static BEAR: CardDef = CardDef {
    name: "Cost Test Bear",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

/// "{T}: Add {G}."
static DORK: CardDef = CardDef {
    name: "Cost Test Dork",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")],
    ..CardDef::BLANK
};

/// "{1}, Behold a Bear: You gain 3 life."
static SEER: CardDef = CardDef {
    name: "Cost Test Seer",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{1}").and(cantrip_mechanics::behold::cost(is_bear, "Bear")), gain_three, "{1}, Behold a Bear: You gain 3 life.")],
    ..CardDef::BLANK
};

/// "Behold a creature: You gain 3 life." A creature itself, it may behold itself.
static GAZER: CardDef = CardDef {
    name: "Cost Test Gazer",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[ability(cantrip_mechanics::behold::cost(is_creature, "creature"), gain_three, "Behold a creature: You gain 3 life.")],
    ..CardDef::BLANK
};

/// "{1}, Return a tapped creature you control to its owner's hand: Add {G}{G}{G}."
static RETURNER: CardDef = CardDef {
    name: "Cost Test Returner",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(cost("{1}").and(Cost::return_tapped_to_hand(1, is_creature)), add_n(Mana::G, 3), "{1}, Return a tapped creature you control to its owner's hand: Add {G}{G}{G}.")],
    ..CardDef::BLANK
};

/// "{T}, Return a tapped creature you control to its owner's hand: You gain 3 life."
static RECOILER: CardDef = CardDef {
    name: "Cost Test Recoiler",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[ability(TAP.and(Cost::return_tapped_to_hand(1, is_creature)), gain_three, "{T}, Return a tapped creature you control to its owner's hand: You gain 3 life.")],
    ..CardDef::BLANK
};

// Two distinct cost components cannot share a filter merely because both sacrifice a permanent.
fn is_dork(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).name == "Cost Test Dork"
}
static MULTIKICK_DIFFERENT_COSTS: CardDef = CardDef {
    name: "Multikick different costs", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three), additional_cost: Some(Cost::sacrifice(1, is_bear)),
    kicker: Some(Kicker { cost: ManaCost::ZERO, extra: Some(Cost::return_to_hand(1, is_dork)), multi: true, waterbend: false }),
    ..CardDef::BLANK
};
static CHOSEN_DIFFERENT_COSTS: CardDef = CardDef {
    name: "Chosen different activation costs", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::sacrifice(1, is_bear), gain_three, "Sacrifice a Bear and return a Dork: Gain 3 life.")
        .pay_one_of(&[ExtraCost { text: "Return a Dork", cost: Cost::return_to_hand(1, is_dork) }])],
    ..CardDef::BLANK
};
static TWO_DISTINCT_COSTS: CardDef = CardDef {
    name: "Cost Test Two Distinct Costs", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::sacrifice(1, is_bear).and(Cost::sacrifice(1, is_dork)), gain_three, "Sacrifice a Bear and a Dork: You gain 3 life.")],
    ..CardDef::BLANK
};

fn life_star_power(q: &dyn LayerQuery, id: ObjectId, chars: &mut Chars) {
    chars.power = Some((q.state().player(q.state().obj(id).controller).life / 2) as i32);
    chars.toughness = Some(1);
}
static LIFE_STAR: CardDef = CardDef {
    name: "Cost Test Life Star", types: TypeSet::of(&[CardType::Creature]),
    statics: &[characteristic_defining(Layer::PtDefine, life_star_power, "Its power is half your life total.")], ..CardDef::BLANK
};
fn is_life_star(q: &dyn Query, _: &Asker, id: ObjectId) -> bool { q.chars(id).name == "Cost Test Life Star" }
fn damage_from_paid_power(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let object = g.history().spell_cost_objects(item.object, CostOrigin::PrintedAdditional, CostPart(0)).next().unwrap();
    let power = g.chars(object).power.unwrap_or(0).max(0) as u32;
    g.damage(item.object, Target::Player(PlayerId(1)), power);
    Ok(())
}
fn reverse_life_power(q: &dyn LayerQuery, id: ObjectId, chars: &mut Chars) {
    chars.power = Some((18 - q.state().player(q.state().obj(id).controller).life) as i32);
    chars.toughness = Some(1);
}
static REVERSE_LIFE_STAR: CardDef = CardDef {
    name: "Cost Test Reverse Life Star", types: TypeSet::of(&[CardType::Creature]),
    statics: &[characteristic_defining(Layer::PtDefine, reverse_life_power, "Its power is 18 minus your life total.")], ..CardDef::BLANK
};
fn positive_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature) && q.chars(id).power.is_some_and(|n| n >= 1)
}
static SPELL_WITH_LIFE_AND_POWER_COST: CardDef = CardDef {
    name: "Cost Test Dynamic Power Cost", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], damage_from_paid_power),
    additional_cost: Some(Cost::sacrifice(1, positive_creature).plus_life(3)), ..CardDef::BLANK
};

static LIFE_MANA_SOURCE: CardDef = CardDef {
    name: "Cost Test Life Mana Source", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(life(3), add(Mana::G), "Pay 3 life: Add {G}.")], ..CardDef::BLANK
};
/// Channel's grant: a special action at mana-ability times (CR 116.2c, 117.1d), not a mana ability.
static LIFE_FOR_MANA_ACTION: CardDef = CardDef {
    name: "Cost Test Life For Mana Action",
    delayed: &[life_for_mana_action(1, add(Mana::C).pool, "Pay 1 life to add {C}.")], ..CardDef::BLANK
};
static SPELL_WITH_MANA_AND_DYNAMIC_BEHOLD: CardDef = CardDef {
    name: "Cost Test Mana And Dynamic Behold", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 1, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    additional_cost: Some(cantrip_mechanics::behold::cost(positive_creature, "positive-power creature")), ..CardDef::BLANK
};
static SPELL_WITH_MANA_AND_POWER_CHOICE: CardDef = CardDef {
    name: "Cost Test Mana And Power Choice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 1, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    additional_choice: &[ExtraCost { text: "Sacrifice a creature with positive power", cost: Cost::sacrifice(1, positive_creature) }],
    ..CardDef::BLANK
};
static SPELL_WITH_MANA_AND_OPTIONAL_POWER: CardDef = CardDef {
    name: "Cost Test Mana And Optional Power", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 1, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    optional_cost: Some(OptionalCost::new(Cost::sacrifice(1, positive_creature))),
    labels: & ["Without optional cost", "Sacrifice a creature with positive power"], ..CardDef::BLANK
};
static SPELL_WITH_LIFE_AND_OPTIONAL_POWER: CardDef = CardDef {
    name: "Cost Test Life And Optional Power", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three), additional_cost: Some(life(3)),
    optional_cost: Some(OptionalCost::new(Cost::sacrifice(1, positive_creature))),
    labels: &["Without optional cost", "Sacrifice a creature with positive power"], ..CardDef::BLANK
};

static SPELL_WITH_POWER_AND_OPTIONAL_LIFE: CardDef = CardDef {
    name: "Cost Test Power And Optional Life", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], damage_from_paid_power), additional_cost: Some(Cost::sacrifice(1, positive_creature)),
    optional_cost: Some(OptionalCost::new(life(3))), labels: &["Without optional cost", "Pay 3 life"], ..CardDef::BLANK
};

static SPELL_WITH_LIFE_AND_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Life And Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], damage_from_paid_power),
    additional_cost: Some(Cost::sacrifice(1, is_life_star).plus_life(3)), ..CardDef::BLANK
};

fn creature_while_one_mana_remains(q: &dyn Query, a: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature) && q.state().player(a.controller).pool.total() == 1
}
static SPELL_WITH_TWO_MANA_AND_MIDPAYMENT_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Mana And Midpayment Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 2, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    additional_cost: Some(Cost::sacrifice(1, creature_while_one_mana_remains)), ..CardDef::BLANK
};
fn creature_after_one_mana_was_spent(q: &dyn Query, a: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature) && q.history().mana_spent_to_cast(a.source).map(|(_, mana)| mana.total()).sum::<u32>() == 1
}
static SPELL_WITH_MANA_RECEIPT_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Mana Receipt Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 2, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    additional_cost: Some(Cost::sacrifice(1, creature_after_one_mana_was_spent)), ..CardDef::BLANK
};
fn dork_when_bear_is_tapped(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).name == "Cost Test Dork" && q.state().battlefield().iter().any(|&other| q.chars(other).name == "Cost Test Bear" && q.state().obj(other).tapped)
}
static SPELL_WITH_CONVOKE_MIDPAYMENT_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Convoke Midpayment Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 2, ..ManaCost::ZERO }, pay_with: PayWith { convoke: true, ..PayWith::NONE },
    spell: spell(&[], gain_three), additional_cost: Some(Cost::sacrifice(1, dork_when_bear_is_tapped)), ..CardDef::BLANK
};
fn dork_when_graveyard_is_empty(q: &dyn Query, a: &Asker, id: ObjectId) -> bool {
    q.chars(id).name == "Cost Test Dork" && q.state().zone(Zone::graveyard(a.controller)).is_empty()
}
fn dork_when_artifact_is_tapped(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).name == "Cost Test Dork" && q.state().battlefield().iter().any(|&other| q.chars(other).name == "Cost Test Counter And Self Sacrifice" && q.state().obj(other).tapped)
}
static SPELL_WITH_DELVE_MIDPAYMENT_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Delve Midpayment Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 2, ..ManaCost::ZERO }, pay_with: PayWith { delve: true, ..PayWith::NONE },
    spell: spell(&[], gain_three), additional_cost: Some(Cost::sacrifice(1, dork_when_graveyard_is_empty)), ..CardDef::BLANK
};
static SPELL_WITH_IMPROVISE_MIDPAYMENT_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Improvise Midpayment Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 2, ..ManaCost::ZERO }, pay_with: PayWith { improvise: true, ..PayWith::NONE },
    spell: spell(&[], gain_three), additional_cost: Some(Cost::sacrifice(1, dork_when_artifact_is_tapped)), ..CardDef::BLANK
};
static SPELL_WITH_WATERBEND_MIDPAYMENT_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Waterbend Midpayment Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 1, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    additional_cost: Some(Cost::waterbend(1, 0).and(Cost::sacrifice(1, dork_when_bear_is_tapped))), ..CardDef::BLANK
};
fn tap_batch_match(_: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    match event { Event::Tapped { permanent, .. } => Fired::about(Target::Object(*permanent)), _ => None }
}
static TAP_BATCH_WATCHER: CardDef = CardDef {
    name: "Cost Test Tap Batch Watcher", types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[triggered(when(EventMask::TAPPED, tap_batch_match), gain_three, "Whenever one or more permanents become tapped, gain 3 life.").once_per_batch()], ..CardDef::BLANK
};
static SPELL_WITH_SNOW_MANA_AND_LIFE: CardDef = CardDef {
    name: "Cost Test Snow Mana And Life", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: mana("{U}{S}"), spell: spell(&[], gain_three), additional_cost: Some(life(3)), ..CardDef::BLANK
};
static SPELL_WITH_MANA_AND_LIFE: CardDef = CardDef {
    name: "Cost Test Mana And Life", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost { generic: 1, ..ManaCost::ZERO },
    spell: spell(&[], gain_three), additional_cost: Some(life(3)), ..CardDef::BLANK
};

fn energy_power(q: &dyn LayerQuery, id: ObjectId, chars: &mut Chars) {
    chars.power = Some(q.state().player(q.state().obj(id).controller).energy() as i32);
    chars.toughness = Some(1);
}
static ENERGY_STAR: CardDef = CardDef {
    name: "Cost Test Energy Star", types: TypeSet::of(&[CardType::Creature]),
    statics: &[characteristic_defining(Layer::PtDefine, energy_power, "Its power is your energy.")], ..CardDef::BLANK
};
static SPELL_WITH_ENERGY_AND_POWER_COST: CardDef = CardDef {
    name: "Cost Test Energy And Power", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three), additional_cost: Some(Cost::sacrifice(1, positive_creature).and(Cost::pay_energy(2))), ..CardDef::BLANK
};
fn power_three(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature) && q.chars(id).power.is_some_and(|n| n >= 3)
}
static SPELL_WITH_COUNTER_AND_POWER_COST: CardDef = CardDef {
    name: "Cost Test Counter And Power", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three),
    additional_cost: Some(Cost::sacrifice(1, power_three).and(cantrip_api::remove_kind_counters_among(CounterKind::PlusOne, 1, is_creature))),
    ..CardDef::BLANK
};
fn power_two(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature) && q.chars(id).power.is_some_and(|n| n >= 2)
}
static SPELL_WITH_BLIGHT_AND_POWER_COST: CardDef = CardDef {
    name: "Cost Test Blight And Power", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three), additional_cost: Some(Cost::sacrifice(1, power_two).and(cantrip_mechanics::blight::cost(1))), ..CardDef::BLANK
};
static SPELL_WITH_MANA_AND_GRAVEYARD_EXILE: CardDef = CardDef {
    name: "Cost Test Mana And Graveyard Exile", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 1, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    additional_cost: Some(exile_from_graveyard(1)), ..CardDef::BLANK
};
static SPELL_WITH_MANA_AND_HAND_EXILE: CardDef = CardDef {
    name: "Cost Test Mana And Hand Exile", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 1, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    additional_cost: Some(exile_from_hand(1, is_creature)), ..CardDef::BLANK
};
static EVIDENCE_CARD: CardDef = CardDef {
    name: "Cost Test Evidence Card", types: TypeSet::of(&[CardType::Creature]), has_cost: true,
    cost: ManaCost { generic: 3, ..ManaCost::ZERO }, power: Some(1), toughness: Some(1), ..CardDef::BLANK
};
static SPELL_WITH_MANA_AND_EVIDENCE: CardDef = CardDef {
    name: "Cost Test Mana And Evidence", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 1, ..ManaCost::ZERO }, spell: spell(&[], gain_three),
    additional_cost: Some(cantrip_mechanics::collect_evidence::cost(3)), ..CardDef::BLANK
};
fn target_defined_exile(_: &dyn Query, _: &Asker, targets: &[Target]) -> Cost {
    exile_from_graveyard(targets.len() as u32)
}
static SPELL_WITH_LIFE_AND_EXILE_CHOICE: CardDef = CardDef {
    name: "Cost Test Life And Exile Choice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three), additional_cost: Some(life(1)),
    additional_choice: &[ExtraCost { text: "Exile a graveyard card", cost: exile_from_graveyard(1) }],
    ..CardDef::BLANK
};
static SPELL_WITH_DISCARD_AND_EXILE_CHOICE: CardDef = CardDef {
    name: "Cost Test Discard And Exile Choice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three), additional_cost: Some(discard_cards(1)),
    additional_choice: &[ExtraCost { text: "Exile a graveyard card", cost: exile_from_graveyard(1) }],
    ..CardDef::BLANK
};
static SPELL_WITH_TARGET_EXILE_ONLY: CardDef = CardDef {
    name: "Cost Test Target Exile Only", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[cantrip_mechanics::targets::CREATURE], gain_three), cost_of_targets: Some(target_defined_exile), ..CardDef::BLANK
};
static SPELL_WITH_DISCARD_AND_TARGET_EXILE: CardDef = CardDef {
    name: "Cost Test Discard And Target Exile", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[cantrip_mechanics::targets::CREATURE], gain_three),
    additional_cost: Some(discard_cards(1)), cost_of_targets: Some(target_defined_exile), ..CardDef::BLANK
};
static SPELL_WITH_DISCARD_AND_GRAVEYARD_EXILE: CardDef = CardDef {
    name: "Cost Test Discard And Graveyard Exile", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(discard_cards(1).and(exile_from_graveyard(1))), ..CardDef::BLANK
};
static SPELL_WITH_LIFE_AND_VARIABLE_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Life And Variable Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three), additional_cost: Some(life(3)),
    optional_cost: Some(OptionalCost::new(sacrifice_one_or_more(is_creature))),
    labels: &["Without optional cost", "Sacrifice one or more creatures"], ..CardDef::BLANK
};
static SPELL_WITH_BEHOLD_AND_DISCARD: CardDef = CardDef {
    name: "Cost Test Behold And Discard", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(cantrip_mechanics::behold::cost(is_creature, "creature").and(discard_cards(1))), ..CardDef::BLANK
};
const ONE_BEAR_DISCARD: Cost = discard(1, is_bear);
const ONE_DORK_DISCARD: Cost = discard(1, is_dork);
static SPELL_WITH_FOUR_DISCARDS: CardDef = CardDef {
    name: "Cost Test Four Discards", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(ONE_BEAR_DISCARD.and(ONE_DORK_DISCARD).and(ONE_BEAR_DISCARD).and(ONE_DORK_DISCARD)), ..CardDef::BLANK
};
static SPELL_WITH_TEAMWORK_AND_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Teamwork And Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three), additional_cost: Some(Cost::sacrifice(1, is_bear)),
    optional_cost: Some(cantrip_mechanics::teamwork::optional(2)), labels: &["Without teamwork", "Teamwork 2"], ..CardDef::BLANK
};
static SPELL_WITH_CONVOKE_AND_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Convoke And Sacrifice", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost { generic: 1, ..ManaCost::ZERO }, pay_with: PayWith { convoke: true, ..PayWith::NONE },
    spell: spell(&[], gain_three), additional_cost: Some(Cost::sacrifice(1, is_bear)), ..CardDef::BLANK
};
static ABILITY_WITH_LIFE_AND_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Ability Life And Sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::sacrifice(1, is_life_star).plus_life(3), gain_three, "Pay 3 life, sacrifice the creature: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_TAP_AND_SELF_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Tap And Self Sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(TAP.and(SACRIFICE_THIS), gain_three, "{T}, Sacrifice this: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_COUNTER_AND_SELF_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Counter And Self Sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(put_counters(CounterKind::PlusOne, 1).and(SACRIFICE_THIS), gain_three, "Put a +1/+1 counter on this, sacrifice it: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_VARIABLE_COUNTER_AND_SELF_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Variable Counter And Self Sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(remove_any_number_of_counters(CounterKind::Charge).and(SACRIFICE_THIS), gain_three, "Remove any number of charge counters from this, sacrifice it: gain 3 life.")], ..CardDef::BLANK
};
fn gain_x(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, item.x as i32);
    Ok(())
}
/// "Sacrifice one or more Bears: You gain 1 life for each Bear sacrificed this way." (Radiant Lotus's cost.)
static ABILITY_SACRIFICING_ONE_OR_MORE: CardDef = CardDef {
    name: "Cost Test One Or More", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(measured(&cantrip_api::pay::chosen::SACRIFICE_X_ONE_OR_MORE, is_bear), gain_x, "Sacrifice one or more Bears: You gain 1 life for each Bear sacrificed this way.")],
    ..CardDef::BLANK
};
/// "Sacrifice X Bears: You gain X life. X can't be 0." (Ruthless Technomancer's cost.)
static ABILITY_SACRIFICING_X: CardDef = CardDef {
    name: "Cost Test Sacrifice X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(measured(&cantrip_api::pay::chosen::SACRIFICE, is_bear), gain_x, "Sacrifice X Bears: You gain X life. X can't be 0.").x_cant_be_zero()],
    ..CardDef::BLANK
};
/// A creature of mana value `generic`, to be taken by a measured cost.
const fn measure_creature(name: &'static str, generic: u32) -> CardDef {
    CardDef { name, types: TypeSet::of(&[CardType::Creature]), has_cost: true, cost: ManaCost { generic, ..ManaCost::ZERO }, power: Some(1), toughness: Some(1), ..CardDef::BLANK }
}
static MEASURE_0: CardDef = measure_creature("Cost Test Measure 0", 0);
static MEASURE_1: CardDef = measure_creature("Cost Test Measure 1", 1);
static MEASURE_2: CardDef = measure_creature("Cost Test Measure 2", 2);
static MEASURE_3: CardDef = measure_creature("Cost Test Measure 3", 3);
/// "Exile X creature cards from your graveyard: You gain X life." (Winter, Cursed Rider's cost.)
static ABILITY_EXILING_X_FROM_GRAVEYARD: CardDef = CardDef {
    name: "Cost Test Exile X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(measured(&cantrip_api::pay::chosen::EXILE_FROM_GRAVEYARD, is_creature), gain_x, "Exile X creature cards from your graveyard: You gain X life.")],
    ..CardDef::BLANK
};
/// "{1}, Exile X creature cards from your graveyard: You gain X life.": a mana payment, so mana abilities while it is paid.
static ABILITY_EXILING_X_WITH_MANA: CardDef = CardDef {
    name: "Cost Test Exile X With Mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{1}").and(measured(&cantrip_api::pay::chosen::EXILE_FROM_GRAVEYARD, is_creature)), gain_x, "{1}, Exile X creature cards from your graveyard: You gain X life.")],
    ..CardDef::BLANK
};
/// "{X}, Exile X creature cards from your graveyard: You gain X life.": a mana payment only by its {X}.
static ABILITY_EXILING_X_PAYING_X: CardDef = CardDef {
    name: "Cost Test Exile X Paying X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost { mana: ManaCost { x: 1, ..ManaCost::ZERO }, ..measured(&cantrip_api::pay::chosen::EXILE_FROM_GRAVEYARD, is_creature) }, gain_x, "{X}, Exile X creature cards from your graveyard: You gain X life.")],
    ..CardDef::BLANK
};
/// A creature card a mana ability sacrifices: a creature card in the graveyard once it is activated.
static CREATURE_SACRIFICED_FOR_MANA: CardDef = CardDef {
    name: "Cost Test Creature Sacrificed For Mana", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1),
    abilities: &[mana_ability(SACRIFICE_THIS, add(Mana::G), "Sacrifice this: Add {G}.")], ..CardDef::BLANK
};
/// "Abilities of Cost Test Exile X cost {1} more to activate" (CR 601.2f by way of 602.2b): a mana payment added to a cost
/// that had none.
fn exile_x_mana_tax(q: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    match costed {
        Costed::Ability(source, ..) if q.chars(source).name == "Cost Test Exile X" => CostDelta::more(1),
        _ => CostDelta::NONE,
    }
}
static EXILE_X_MANA_TAX: CardDef = CardDef { name: "Cost Test Exile X Mana Tax", types: TypeSet::of(&[CardType::Enchantment]), cost_changes: &[exile_x_mana_tax], ..CardDef::BLANK };
/// "Sacrifice a creature with mana value X: You gain X life." (Sidisi, Regent of the Mire's cost.)
static ABILITY_SACRIFICING_MANA_VALUE_X: CardDef = CardDef {
    name: "Cost Test Sacrifice Mana Value X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(measured(&cantrip_mechanics::mana_value_x::SACRIFICE, is_creature), gain_x, "Sacrifice a creature with mana value X: You gain X life.")],
    ..CardDef::BLANK
};
/// "Exile one or more creatures you control with total mana value X: You gain X life." (Fabrication Foundry's cost.)
static ABILITY_EXILING_TOTAL_X: CardDef = CardDef {
    name: "Cost Test Exile Total X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(measured(&cantrip_mechanics::mana_value_x::EXILE_TOTAL, is_creature), gain_x, "Exile creatures you control with total mana value X: You gain X life.")],
    ..CardDef::BLANK
};
fn any_card(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
    true
}
/// "Discard a card with mana value X: You gain X life." (Kozilek, the Great Distortion's cost.)
static ABILITY_DISCARDING_MANA_VALUE_X: CardDef = CardDef {
    name: "Cost Test Discard Mana Value X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(measured(&cantrip_mechanics::mana_value_x::DISCARD, any_card), gain_x, "Discard a card with mana value X: You gain X life.")],
    ..CardDef::BLANK
};
/// "Sacrifice X creatures: You gain X life." (Chatterfang, Squirrel General's cost.)
static ABILITY_SACRIFICING_X_MEASURED: CardDef = CardDef {
    name: "Cost Test Sacrifice X Measured", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(measured(&cantrip_api::pay::chosen::SACRIFICE, is_creature), gain_x, "Sacrifice X creatures: You gain X life.")],
    ..CardDef::BLANK
};
/// "{1}, Sacrifice X creatures: You gain X life.": a mana payment, so mana abilities while it is paid.
static ABILITY_SACRIFICING_X_MEASURED_WITH_MANA: CardDef = CardDef {
    name: "Cost Test Sacrifice X Measured With Mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{1}").and(measured(&cantrip_api::pay::chosen::SACRIFICE, is_creature)), gain_x, "{1}, Sacrifice X creatures: You gain X life.")],
    ..CardDef::BLANK
};
fn add_and_copy_self(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::C, 1);
    g.create_token_copies(asker.source, asker.controller, 1)?;
    Ok(())
}
/// "{T}: Add {C}. Create a token that's a copy of this creature.": a mana ability that puts a creature onto the battlefield.
static CREATURE_COPIED_FOR_MANA: CardDef = CardDef {
    name: "Cost Test Creature Copied For Mana", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1),
    abilities: &[mana_ability(TAP, add_by(add_and_copy_self), "{T}: Add {C}. Create a token that's a copy of this creature.")], ..CardDef::BLANK
};
/// "Players can't sacrifice creatures with mana value 3 to cast spells or activate abilities": a ban on costs of Yasharn,
/// Implacable Earth's kind (`CardDef::cost_bans`, CR 101.2, 118.3), narrowed so that other creatures may still pay.
fn no_mana_value_3_sacrifices(q: &dyn Query, _: &Asker, _: PlayerId, _: CostFor, payment: CostPayment) -> bool {
    matches!(payment, CostPayment::Sacrifice(id) if q.mana_value(id) == 3)
}
static BANS_MANA_VALUE_3_SACRIFICES: CardDef = CardDef {
    name: "Cost Test Bans Mana Value 3 Sacrifices", types: TypeSet::of(&[CardType::Enchantment]), cost_bans: &[no_mana_value_3_sacrifices], ..CardDef::BLANK
};
/// A creature card costing {X}{2}: mana value 2 in a hand, its X 0 off the stack (CR 107.3g, 202.3e).
static MEASURE_X_2: CardDef = CardDef { cost: ManaCost { generic: 2, x: 1, ..ManaCost::ZERO }, ..measure_creature("Cost Test Measure X 2", 2) };
/// "{X}, Pay X life: You gain X life." (Krumar Initiate's cost.)
static ABILITY_PAYING_X_LIFE: CardDef = CardDef {
    name: "Cost Test Pay X Life", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::mana(ManaCost { x: 1, ..ManaCost::ZERO }).and(cantrip_api::pay_x_life()), gain_x, "{X}, Pay X life: You gain X life.")],
    ..CardDef::BLANK
};
/// "{X}, Pay 1 life, Pay X life: You gain X life.": a fixed life payment beside the X life.
static ABILITY_PAYING_ONE_AND_X_LIFE: CardDef = CardDef {
    name: "Cost Test Pay One And X Life", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::mana(ManaCost { x: 1, ..ManaCost::ZERO }).plus_life(1).and(cantrip_api::pay_x_life()), gain_x, "{X}, Pay 1 life, Pay X life: You gain X life.")],
    ..CardDef::BLANK
};
/// "Discard a card, Exile X creature cards from your graveyard: You gain X life.": the card discarded may be exiled.
static ABILITY_DISCARDING_AND_EXILING_X: CardDef = CardDef {
    name: "Cost Test Discard And Exile X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(discard_cards(1).and(measured(&cantrip_api::pay::chosen::EXILE_FROM_GRAVEYARD, is_creature)), gain_x, "Discard a card, Exile X creature cards from your graveyard: You gain X life.")],
    ..CardDef::BLANK
};
/// "Exile a creature card from your hand, Exile X creature cards from your graveyard: You gain X life."
static ABILITY_EXILING_FROM_HAND_AND_GRAVEYARD_X: CardDef = CardDef {
    name: "Cost Test Exile From Hand And Graveyard X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(exile_from_hand(1, is_creature).and(measured(&cantrip_api::pay::chosen::EXILE_FROM_GRAVEYARD, is_creature)), gain_x, "Exile a creature card from your hand, Exile X creature cards from your graveyard: You gain X life.")],
    ..CardDef::BLANK
};
/// "Exile a creature card from your hand, Exile creatures you control with total mana value X: You gain X life."
static ABILITY_EXILING_FROM_HAND_AND_TOTAL_X: CardDef = CardDef {
    name: "Cost Test Exile From Hand And Total X", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(exile_from_hand(1, is_creature).and(measured(&cantrip_mechanics::mana_value_x::EXILE_TOTAL, is_creature)), gain_x, "Exile a creature card from your hand, Exile creatures you control with total mana value X: You gain X life.")],
    ..CardDef::BLANK
};
/// "Activated abilities cost 1 life more to activate": a life payment added to the total (CR 601.2f by way of 602.2b).
fn ability_life_tax(_: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
    if matches!(costed, Costed::Ability(..)) { CostDelta::life(1) } else { CostDelta::NONE }
}
static ABILITY_LIFE_TAX: CardDef = CardDef { name: "Cost Test Ability Life Tax", types: TypeSet::of(&[CardType::Enchantment]), cost_changes: &[ability_life_tax], ..CardDef::BLANK };
static ABILITY_WITH_LOYALTY_AND_SELF_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Loyalty And Self Sacrifice", types: TypeSet::of(&[CardType::Planeswalker]),
    abilities: &[ability(loyalty(1).and(SACRIFICE_THIS), gain_three, "+1, Sacrifice this: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_EXERT_AND_SELF_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Exert And Self Sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(EXERT.and(SACRIFICE_THIS), gain_three, "Exert and sacrifice this: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_UNATTACH_AND_TAP: CardDef = CardDef {
    name: "Cost Test Unattach And Tap", types: TypeSet::of(&[CardType::Artifact]), subtypes: SubtypeSet::of(&[Subtype::Equipment]),
    abilities: &[ability(UNATTACH_THIS.and(TAP), gain_three, "Unattach and tap this: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_CRAFT_AND_LIFE: CardDef = CardDef {
    name: "Cost Test Craft And Life", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cantrip_mechanics::craft::cost(&cantrip_mechanics::craft::ARTIFACT).plus_life(3), gain_three, "Pay 3 life, exile this and an artifact: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_LIFE_AND_LIBRARY_TOP: CardDef = CardDef {
    name: "Cost Test Life And Library Top", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(put_self_into_library(LibraryPlace::Top).plus_life(3), gain_three, "Pay 3 life, put this on top of its owner's library: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_LIFE_AND_RANDOM_LIBRARY: CardDef = CardDef {
    name: "Cost Test Life And Shuffle", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(put_self_into_library(LibraryPlace::ShuffledIn).plus_life(3), gain_three, "Pay 3 life, shuffle this into its owner's library: gain 3 life.")], ..CardDef::BLANK
};
fn power_ten(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature) && q.chars(id).power.is_some_and(|n| n >= 10)
}
// A way to forage as a cost (CR 701.61a): its shape is a Bear sacrificed, marked as a forage.
const FORAGE_BEAR: Cost = Cost { parts: cantrip_api::pay::PayParts::one_filtered(&cantrip_api::pay::chosen::FORAGE_BY_SACRIFICING, 1, is_bear), ..Cost::NONE };
static FORAGE_WAY_ABILITY: CardDef = CardDef {
    name: "Cost Test Forage Way Ability", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(TAP, gain_three, "{T}, Forage: You gain 3 life.").pay_one_of(&[ExtraCost { text: "Forage: sacrifice a Bear", cost: FORAGE_BEAR }])],
    ..CardDef::BLANK
};
static SPELL_WITH_OPTIONAL_FORAGE: CardDef = CardDef {
    name: "Cost Test Optional Forage", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three), optional_cost: Some(OptionalCost::new(FORAGE_BEAR)), labels: &["Without optional cost", "Forage"],
    ..CardDef::BLANK
};

/// Three filtered parts as its additional cost, and two more as its optional cost: paid together, five parts, more than one cost
/// holds (`PayParts::MOST`).
const THREE_FILTERED: Cost = discard(1, is_bear).and(discard(1, is_dork)).and(exile_from_hand(1, is_bear));
const TWO_FILTERED: Cost = exile_from_graveyard_of(1, is_bear).and(exile_from_graveyard_of(1, is_dork));
static SPELL_WITH_OVERFULL_OPTIONAL: CardDef = CardDef {
    name: "Cost Test Overfull Optional", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three), additional_cost: Some(THREE_FILTERED), optional_cost: Some(OptionalCost::new(TWO_FILTERED)),
    labels: &["Without optional cost", "With optional cost"], ..CardDef::BLANK
};
/// The five joined as one printed cost: marked as more than a cost holds (`Cost::overflowed`).
static SPELL_WITH_OVERFULL_COST: CardDef = CardDef {
    name: "Cost Test Overfull Cost", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three), additional_cost: Some(THREE_FILTERED.and(TWO_FILTERED)), ..CardDef::BLANK
};

static ABILITY_WITH_RANDOM_AND_DYNAMIC_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Shuffle And Dynamic Sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::sacrifice(1, power_ten).and(put_self_into_library(LibraryPlace::ShuffledIn).plus_life(3)), gain_three, "Pay 3 life, sacrifice a creature with power 10 or greater, shuffle this into its owner's library: gain 3 life.")], ..CardDef::BLANK
};
static ABILITY_WITH_TAP_AND_SELF_RETURN: CardDef = CardDef {
    name: "Cost Test Tap And Self Return", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(TAP.and(RETURN_THIS), gain_three, "{T}, Return this to its owner's hand: gain 3 life.")], ..CardDef::BLANK
};
static SPELL_WITH_TWO_GRAVEYARD_EXILES: CardDef = CardDef {
    name: "Cost Test Two Graveyard Exiles", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(exile_from_graveyard(1)),
    optional_cost: Some(OptionalCost::new(exile_from_graveyard(1))),
    labels: &["Without optional cost", "Exile another card"], ..CardDef::BLANK
};

static SPELL_WITH_HARMONIZE: CardDef = CardDef {
    name: "Cost Test Harmonize", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three),
    ways: &[cantrip_mechanics::harmonize::way(mana("{3}"), "Harmonize {3}")], ..CardDef::BLANK
};

static SPELL_WITH_TAP_AND_SACRIFICE: CardDef = CardDef {
    name: "Cost Test Spell Tap And Sacrifice", types: TypeSet::of(&[CardType::Sorcery]),
    has_cost: true, cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(Cost::sacrifice(1, is_bear)),
    optional_cost: Some(OptionalCost::new(Cost::tap_untapped(1, is_bear))),
    labels: &["Without optional cost", "Tap a Bear"], ..CardDef::BLANK
};

static SPELL_WITH_OVERLAPPING_COSTS: CardDef = CardDef {
    name: "Cost Test Spell With Overlapping Costs", types: TypeSet::of(&[CardType::Sorcery]),
    has_cost: true, cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(Cost::sacrifice(1, is_creature)),
    optional_cost: Some(OptionalCost::new(Cost::sacrifice(1, is_bear))),
    labels: &["Without optional cost", "Sacrifice a Bear"], ..CardDef::BLANK
};

static SPELL_WITH_TWO_ACTIONS: CardDef = CardDef {
    name: "Cost Test Spell With Two Actions", types: TypeSet::of(&[CardType::Sorcery]),
    has_cost: true, cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(Cost::sacrifice(1, is_bear)),
    optional_cost: Some(OptionalCost::new(Cost::return_to_hand(1, is_dork))),
    labels: &["Without optional cost", "Return a Dork"], ..CardDef::BLANK
};

static SPELL_WITH_TWO_COSTS: CardDef = CardDef {
    name: "Cost Test Spell With Two Costs", types: TypeSet::of(&[CardType::Sorcery]),
    has_cost: true, cost: ManaCost::ZERO,
    spell: spell(&[], gain_three),
    additional_cost: Some(Cost::sacrifice(1, is_bear)),
    optional_cost: Some(OptionalCost::new(Cost::sacrifice(1, is_dork))),
    labels: &["Without optional cost", "Sacrifice a Dork"],
    ..CardDef::BLANK
};

static TAP_AND_SACRIFICE_COSTS: CardDef = CardDef {
    name: "Cost Test Tap And Sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::tap_untapped(1, is_bear).and(Cost::sacrifice(1, is_bear)), gain_three, "Tap a Bear and sacrifice a Bear: You gain 3 life.")],
    ..CardDef::BLANK
};

static OVERLAPPING_COSTS: CardDef = CardDef {
    name: "Cost Test Overlapping Costs", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::sacrifice(1, is_creature).and(Cost::sacrifice(1, is_bear)), gain_three, "Sacrifice a creature and a Bear: You gain 3 life.")],
    ..CardDef::BLANK
};

fn mana_from_paid_power(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let n = g.mana_ability_cost_objects(CostPart(0)).iter().map(|&o| u32::try_from(g.chars(o).power.unwrap_or(0).max(0)).unwrap()).sum();
    g.add_mana(asker.controller, Mana::G, n);
    Ok(())
}
fn mana_after_another_sacrifice(g: &mut dyn cantrip_api::Game, asker: &Asker, color: Option<Color>) -> Result<(), Suspend> {
    let other = g.permanents_of(asker.controller).into_iter().find(|&id| is_dork(g, asker, id)).unwrap();
    g.sacrifice(asker.controller, &[other]);
    mana_from_paid_power(g, asker, color)
}
fn add_mana_ability_cost(_: &dyn Query, _: &Asker, _: Costed, _: &[Target]) -> CostDelta { CostDelta::more(1) }
static MANA_WITH_TAXED_DYNAMIC_SACRIFICE: CardDef = CardDef {
    name: "Mana with taxed dynamic sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, positive_creature), add(Mana::U), "Sacrifice a positive-power creature: Add {U}.").cost_change(add_mana_ability_cost)], ..CardDef::BLANK
};
static MANA_WITH_NESTED_DYNAMIC_SACRIFICE: CardDef = CardDef {
    name: "Mana with nested dynamic sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(cost("{G}").and(Cost::sacrifice(1, positive_creature)), add(Mana::U), "Pay {G}, sacrifice a positive-power creature: Add {U}.")], ..CardDef::BLANK
};
static DYNAMIC_COLOR_STAR: CardDef = CardDef {
    name: "Dynamic color star", types: TypeSet::of(&[CardType::Creature]),
    statics: &[characteristic_defining(Layer::PtDefine, reverse_life_power, "Its power is 18 minus your life total.")],
    abilities: &[mana_ability(TAP, add(Mana::R), "{T}: Add {R}.")], ..CardDef::BLANK
};
static MANA_WITH_DYNAMIC_COLOR: CardDef = CardDef {
    name: "Mana with dynamic color", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, positive_creature).plus_life(3), add_any_color(1), "Pay 3 life, sacrifice a positive-power creature: Add mana it could produce.").colors_from_sacrifice()], ..CardDef::BLANK
};
static MANA_WITH_LIFE_AND_DYNAMIC_SACRIFICE: CardDef = CardDef {
    name: "Mana with life and dynamic sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, positive_creature).plus_life(3), add(Mana::G), "Pay 3 life, sacrifice a positive-power creature: Add {G}.")], ..CardDef::BLANK
};
static MANA_WITH_LIFE_AND_SACRIFICE: CardDef = CardDef {
    name: "Mana with life and sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, is_life_star).plus_life(3), add_by(mana_from_paid_power), "Pay 3 life, sacrifice the creature: Add green mana equal to its power.")], ..CardDef::BLANK
};
static GRANTED_COLOR_MANA: CardDef = CardDef {
    name: "Granted sacrifice color mana",
    delayed: &[mana_ability(SACRIFICE_GIVER, add_any_color(1), "Sacrifice the granting permanent: Add mana it could produce.").colors_from_sacrifice()],
    ..CardDef::BLANK
};
static SELF_COLOR_MANA: CardDef = CardDef {
    name: "Self sacrifice color mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}."),
        mana_ability(SACRIFICE_THIS, add_any_color(1), "Sacrifice this: Add mana it could produce.").colors_from_sacrifice()],
    ..CardDef::BLANK
};
fn is_red_dork(q: &dyn Query, _: &Asker, id: ObjectId) -> bool { q.chars(id).name == "Red mana dork" }
static RED_DORK: CardDef = CardDef {
    name: "Red mana dork", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1),
    abilities: &[mana_ability(TAP, add(Mana::R), "{T}: Add {R}.")], ..CardDef::BLANK
};
static TWO_SACRIFICE_COLOR_MANA: CardDef = CardDef {
    name: "Two sacrifice color mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, is_dork).and(Cost::sacrifice(1, is_red_dork)), add_any_color(1), "Sacrifice two creatures: Add a type the second could produce.").colors_from_sacrifice_part(1)],
    ..CardDef::BLANK
};
static RETURN_THEN_COLOR_MANA: CardDef = CardDef {
    name: "Return then color mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::return_to_hand(1, is_bear).and(Cost::sacrifice(1, is_dork)), add_any_color(1), "Return a Bear, sacrifice a Dork: Add mana it could produce.").colors_from_sacrifice()],
    ..CardDef::BLANK
};
static MANA_AFTER_OTHER_SACRIFICE: CardDef = CardDef {
    name: "Mana after another sacrifice", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, is_bear), add_by(mana_after_another_sacrifice), "Sacrifice a Bear: Sacrifice a Dork, then add green mana equal to the Bear's power.")],
    ..CardDef::BLANK
};

fn mana_from_two_cost_parts(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let a = g.mana_ability_cost_objects(CostPart(0));
    let b = g.mana_ability_cost_objects(CostPart(1));
    assert_eq!(a.len(), 1);
    assert_eq!(b.len(), 1);
    assert_ne!(a[0], b[0]);
    let n = u32::try_from(g.chars(a[0]).power.unwrap_or(0).max(0)).unwrap();
    let m = u32::try_from(g.chars(b[0]).power.unwrap_or(0).max(0)).unwrap();
    g.add_mana(asker.controller, Mana::G, n);
    g.add_mana(asker.controller, Mana::B, m);
    Ok(())
}
static MANA_WITH_TWO_COSTS: CardDef = CardDef {
    name: "Mana with two distinct costs", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, is_bear).and(Cost::sacrifice(1, is_dork)), add_by(mana_from_two_cost_parts), "Sacrifice a Bear and a Dork: Add mana for each.")],
    ..CardDef::BLANK
};

fn is_artifact(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Artifact)
}
/// "Sacrifice a Bear, Sacrifice a Dork: Add {G}." One cost of two parts that take permanents chosen, not two costs.
static MANA_WITH_TWO_CHOSEN_PARTS: CardDef = CardDef {
    name: "Mana with two chosen parts", types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[mana_ability(Cost::sacrifice(1, is_bear).and(Cost::sacrifice(1, is_dork)), add(Mana::G), "Sacrifice a Bear, Sacrifice a Dork: Add {G}.")],
    ..CardDef::BLANK
};
/// "Sacrifice a Bear, Discard a card: You gain 3 life." Two chosen parts of different kinds joined in one cost.
static ABILITY_SACRIFICING_AND_DISCARDING: CardDef = CardDef {
    name: "Ability sacrificing and discarding", types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[ability(Cost::sacrifice(1, is_bear).and(discard_cards(1)), gain_three, "Sacrifice a Bear, Discard a card: You gain 3 life.")],
    ..CardDef::BLANK
};
/// "Tap an untapped artifact you control, Sacrifice a creature: You gain 3 life."
static ABILITY_TAPPING_AN_ARTIFACT_AND_SACRIFICING: CardDef = CardDef {
    name: "Ability tapping an artifact and sacrificing", types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[ability(Cost::tap_untapped(1, is_artifact).and(Cost::sacrifice(1, is_creature)), gain_three, "Tap an untapped artifact you control, Sacrifice a creature: You gain 3 life.")],
    ..CardDef::BLANK
};
static TRINKET: CardDef = CardDef { name: "Cost Test Trinket", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
static STEEL_BEAR: CardDef = CardDef {
    name: "Cost Test Steel Bear", types: TypeSet::of(&[CardType::Artifact, CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK
};

fn replace_sacrifice(_: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.reason == ZoneReason::Sacrifice && z.from.is(ZoneKind::Battlefield))
}
fn exile_sacrifice(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal { z.to = Zone::exile(z.to.player); }
}
fn prevent_sacrifice(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal { z.replaced = true; }
}
static PREVENT_SACRIFICES: CardDef = CardDef {
    name: "Cost Test Prevent Sacrifices", types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, replace_sacrifice, prevent_sacrifice, "It remains instead.")],
    ..CardDef::BLANK
};

fn color_mana(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::G, 1);
    g.add_effect(asker.source, asker.source, EffectKind::SetColors(ColorSet::of(Color::Red)), Duration::EndOfTurn);
    Ok(())
}
static COLOR_MANA: CardDef = CardDef {
    name: "Cost Test Color Mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add_by(color_mana), "{T}: Add {G}. This becomes red until end of turn.")], ..CardDef::BLANK
};
fn red_mana_source_exists(q: &dyn Query, asker: &Asker) -> bool {
    q.permanents_of(asker.controller).into_iter().any(|id| q.chars(id).name == "Cost Test Color Mana" && q.chars(id).colors.has(Color::Red))
}
static STATE_WATCHER: CardDef = CardDef {
    name: "Cost Test State Watcher", types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[state_triggered(red_mana_source_exists, gain_three, "When the mana source is red, gain 3 life.")], ..CardDef::BLANK
};
fn observe_after_payment(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let _ = g.may_pay(g.item_asker(item, item.controller), item.object, cost("{1}"), &PAY)?;
    let observed = g.state().triggers.iter().any(|trigger| g.chars(trigger.source).name == "Cost Test State Watcher");
    let mana_source = g.permanents_of(item.controller).into_iter().find(|&id| g.chars(id).name == "Cost Test Color Mana").unwrap();
    // End the condition before the state trigger resolves, so it triggers at most once.
    g.add_effect(item.object, mana_source, EffectKind::SetColors(ColorSet::NONE), Duration::EndOfTurn);
    if observed { g.gain_life(item.controller, 7); }
    Ok(())
}
static PAYMENT_BOUNDARY: CardDef = CardDef {
    name: "Cost Test Payment Boundary", has_cost: true, cost: ManaCost::ZERO, types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], observe_after_payment), ..CardDef::BLANK
};

static EXILE_SACRIFICES: CardDef = CardDef {
    name: "Cost Test Exile Sacrifices", types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, replace_sacrifice, exile_sacrifice, "Exile it instead.")],
    ..CardDef::BLANK
};

static OUTER_MANA_COST: CardDef = CardDef {
    name: "Cost Test Outer Mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(cost("{1}").and(Cost::sacrifice(1, is_bear)), add_by(mana_from_paid_power), "Pay {1}, sacrifice a Bear: Add green mana equal to its power.")],
    ..CardDef::BLANK
};
static INNER_MANA_COST: CardDef = CardDef {
    name: "Cost Test Inner Mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, is_dork), add(Mana::C), "Sacrifice a Dork: Add {C}.")],
    ..CardDef::BLANK
};

static MANA_FROM_PAID: CardDef = CardDef {
    name: "Mana from paid cost", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(Cost::sacrifice(1, is_creature), add_by(mana_from_paid_power), "Sacrifice a creature: Add green mana equal to its power.")],
    ..CardDef::BLANK
};

const PAY: Question = Question::new("Sacrifice", "pay {cost}?", "", "Pay", "Don't");

fn may_pay_with(g: &mut dyn cantrip_api::Game, item: &StackItem, cost: Cost) -> Result<(), Suspend> {
    if g.may_pay(g.item_asker(item, item.controller), item.object, cost, &PAY)? {
        g.gain_life(item.controller, 5);
    }
    Ok(())
}

/// "You may pay {1} and sacrifice a creature. If you do, you gain 5 life."
fn sacrifice_one(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, cost("{1}").and(Cost::sacrifice(1, is_creature)))
}

/// "You may pay {1} and return a tapped creature you control to its owner's hand. If you do, you gain 5 life."
fn return_tapped(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, cost("{1}").and(Cost::return_tapped_to_hand(1, is_creature)))
}

/// "You may discard a card and pay 1 energy. If you do, you gain 5 life."
fn discard_and_energy(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, discard_cards(1).and(Cost::pay_energy(1)))
}

/// "You may pay {B/P}. If you do, you gain 5 life." - a Phyrexian symbol in a cost paid as a spell resolves, as Ice Cave's
/// payer meets one in a spell's mana cost: paid with {B} or 2 life (CR 107.4f, 118.13b).
fn phyrexian_cost(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, cost("{B/P}"))
}

/// "You may pay {2/G} 150 times and {2/U} 150 times. If you do, you gain 5 life." - more monocolored hybrid symbols than a
/// choice of modes holds, which no printed card asks: how each is paid is still announced (CR 107.4e, 118.13b).
fn many_twobrids(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let mut twobrid = [0; 5];
    twobrid[Color::Blue as usize] = 150;
    twobrid[Color::Green as usize] = 150;
    may_pay_with(g, item, Cost::mana(ManaCost { twobrid, ..ManaCost::ZERO }))
}

/// "You may sacrifice 300 creatures. If you do, you gain 5 life." - a count past a byte, which a cumulative upkeep reaches with
/// 300 age counters (CR 702.24a).
fn sacrifice_three_hundred(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, Cost::sacrifice(300, is_creature))
}

/// A loyalty cost, which no resolving spell asks for (CR 606.4): never paid.
fn loyalty_cost(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, loyalty(-1))
}

fn high_life_cost(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, Cost::pay_life(65_536))
}

fn impossible_life_cost(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, Cost::pay_life(i32::MAX as u32 + 1))
}

fn resolution_life_then_sacrifice(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, Cost::sacrifice(1, positive_creature).plus_life(3))
}
fn resolution_one_payment(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    may_pay_with(g, item, Cost::sacrifice(1, is_creature))
}
static RESOLUTION_ONE_PAYMENT_ABILITY: CardDef = CardDef {
    name: "Resolution one payment ability", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(Cost::NONE, resolution_one_payment, "You may sacrifice a creature; if you do, gain 5 life.")], ..CardDef::BLANK
};
static RESOLUTION_ONE_PAYMENT: CardDef = CardDef {
    name: "Resolution one payment", types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], resolution_one_payment), ..CardDef::BLANK
};
fn resolution_two_payments(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let cost = Cost::sacrifice(1, is_creature);
    if g.may_pay(g.item_asker(item, item.controller), item.object, cost, &PAY)?
        && g.may_pay(g.item_asker(item, item.controller), item.object, cost, &PAY)? {
        g.gain_life(item.controller, 5);
    }
    Ok(())
}
static RESOLUTION_TWO_PAYMENTS: CardDef = CardDef {
    name: "Resolution two payments", types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], resolution_two_payments), ..CardDef::BLANK
};
static RESOLUTION_LIFE_AND_SACRIFICE: CardDef = CardDef {
    name: "Resolution life and sacrifice", types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], resolution_life_then_sacrifice), ..CardDef::BLANK
};
static OFFER: CardDef = CardDef { name: "Cost Test Offer", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], sacrifice_one), ..CardDef::BLANK };
static RECALL: CardDef = CardDef { name: "Cost Test Recall", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], return_tapped), ..CardDef::BLANK };
static TITHE: CardDef = CardDef { name: "Cost Test Tithe", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], discard_and_energy), ..CardDef::BLANK };
static TOLL: CardDef = CardDef { name: "Cost Test Toll", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], phyrexian_cost), ..CardDef::BLANK };
static HOARD: CardDef = CardDef { name: "Cost Test Hoard", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], many_twobrids), ..CardDef::BLANK };
static MASS_OFFER: CardDef = CardDef { name: "Cost Test Mass Offer", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], sacrifice_three_hundred), ..CardDef::BLANK };
/// "Put 300 -1/-1 counters on this creature: You gain 3 life." - a count past a byte (CR 702.24a, 118.3).
static WITHERER: CardDef = CardDef {
    name: "Cost Test Witherer",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1000),
    toughness: Some(1000),
    abilities: &[ability(put_counters(CounterKind::MinusOne, 300), gain_three, "Put 300 -1/-1 counters on this creature: You gain 3 life.")],
    ..CardDef::BLANK
};
static VOW: CardDef = CardDef { name: "Cost Test Vow", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], loyalty_cost), ..CardDef::BLANK };
static HIGH_LIFE: CardDef = CardDef { name: "Cost Test High Life", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], high_life_cost), ..CardDef::BLANK };
static IMPOSSIBLE_LIFE: CardDef = CardDef { name: "Cost Test Impossible Life", types: TypeSet::of(&[CardType::Sorcery]), spell: spell(&[], impossible_life_cost), ..CardDef::BLANK };

/// "Whenever a card is put into a hand or a library, you gain 2 life" (CR 603.10a: it looks back for a card all players can
/// see).
fn a_card_into_a_hand_or_library(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { old, to, .. } if (to.is(ZoneKind::Hand) || to.is(ZoneKind::Library)) && !q.obj(*old).token => Fired::PLAIN,
        _ => None,
    }
}

fn gain_two(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 2);
    Ok(())
}

static LIBRARIAN: CardDef = CardDef {
    name: "Cost Test Librarian",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[triggered(when(EventMask::ZONE_CHANGE, a_card_into_a_hand_or_library), gain_two, "Whenever a card is put into a hand or a library, you gain 2 life.")],
    ..CardDef::BLANK
};

/// An Arcane sorcery for {1}: "You gain 3 life."
static RITE: CardDef = CardDef {
    name: "Cost Test Rite",
    cost: ManaCost { generic: 1, ..ManaCost::ZERO },
    has_cost: true,
    types: TypeSet::of(&[CardType::Sorcery]),
    subtypes: SubtypeSet::of(&[Subtype::Arcane]),
    spell: spell(&[], gain_three),
    ..CardDef::BLANK
};

/// "You gain 3 life. Splice onto Arcane {1}."
static GRAFT: CardDef = CardDef {
    name: "Cost Test Graft",
    cost: ManaCost { generic: 1, ..ManaCost::ZERO },
    has_cost: true,
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], gain_three),
    splice: Some(ManaCost { generic: 1, ..ManaCost::ZERO }),
    ..CardDef::BLANK
};

/// "{T}: Add {C}. Put each card in your hand on top of your library, and each Librarian you control into your graveyard,
/// at once": a mana ability whose effect moves a card the spell being cast revealed (CR 605.1a, 601.2g).
fn stow(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::C, 1);
    let hand = g.state().zone(Zone::hand(asker.controller)).to_vec();
    let librarians: Vec<ObjectId> =
        g.state().battlefield().iter().copied().filter(|&id| g.chars(id).name == "Cost Test Librarian").collect();
    let moves: Vec<(ObjectId, Zone)> = hand
        .iter()
        .map(|&c| (c, Zone::library(asker.controller)))
        .chain(librarians.iter().map(|&l| (l, Zone::graveyard(asker.controller))))
        .collect();
    g.move_together(&moves, MoveReason::Other);
    Ok(())
}

static STOWER: CardDef = CardDef {
    name: "Cost Test Stower",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::C).by(stow), "{T}: Add {C}. Put each card in your hand on top of your library.")],
    ..CardDef::BLANK
};

// The grant's exact linked identity is part of the context for a cost's eligibility and final object choice.
fn is_granting_object(_: &dyn Query, asker: &Asker, object: ObjectId) -> bool {
    !asker.spell && asker.by.is_some_and(|by| by.object == object)
}
static GRANTED_CONTEXT_CHOOSE: CardDef = CardDef {
    name: "Granted choose context probe",
    delayed: &[ability(Cost::choose(is_granting_object, "granting permanent"), gain_three, "Choose the granting permanent: Gain 3 life.")],
    ..CardDef::BLANK
};

// A spell-only chooser becomes eligible after its controller pays life; the choice itself does not change state.
fn spell_bear_after_life(q: &dyn Query, asker: &Asker, object: ObjectId) -> bool {
    asker.spell && q.state().player(asker.controller).life < 20 && is_bear(q, asker, object)
}
static CHOOSE_ONLY_SPELL: CardDef = CardDef {
    name: "Choose-only spell probe", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(Cost::choose(is_creature, "creature")), ..CardDef::BLANK
};
static LIFE_THEN_CHOOSE_SPELL: CardDef = CardDef {
    name: "Life then choose spell probe", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(life(1).and(Cost::choose(spell_bear_after_life, "spell Bear"))), ..CardDef::BLANK
};

// A choice of an object is listed after the discards and before a behold (`Steps::Choose`), where the choice was listed
// before it was a part.
static DISCARD_CHOOSE_AND_BEHOLD_SPELL: CardDef = CardDef {
    name: "Discard, choose and behold spell probe", types: TypeSet::of(&[CardType::Sorcery]), has_cost: true,
    cost: ManaCost::ZERO, spell: spell(&[], gain_three),
    additional_cost: Some(cantrip_mechanics::behold::cost(is_creature, "creature").and(Cost::choose(is_creature, "creature")).and(discard_cards(1))),
    ..CardDef::BLANK
};

// Two independently named choices on an Arcane spell exercise declaration order against payment order and splice data. The
// life beside them changes what the second may choose (the Life Star's power, CR 604.3), so the payer is asked the order
// (CR 601.2h) and may pay the second choice first.
fn is_dork_or_life_star(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    is_dork(q, asker, id) || is_life_star(q, asker, id)
}
fn chosen_pair_effect(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    let objects = g.cost_objects(item);
    if objects.len() == 2 && g.chars(objects[0]).name == "Cost Test Bear" && g.chars(objects[1]).name == "Cost Test Dork" {
        g.gain_life(item.controller, 10);
    }
    Ok(())
}
static ARCANE_CHOOSE_PAIR: CardDef = CardDef {
    name: "Arcane choose pair probe",
    cost: ManaCost { generic: 1, ..ManaCost::ZERO },
    has_cost: true,
    types: TypeSet::of(&[CardType::Sorcery]),
    subtypes: SubtypeSet::of(&[Subtype::Arcane]),
    additional_cost: Some(life(1).and(Cost::choose(is_bear, "Bear")).and(Cost::choose(is_dork_or_life_star, "Dork"))),
    spell: spell(&[], chosen_pair_effect),
    ..CardDef::BLANK
};

/// "When this is exiled from the battlefield while you are activating an ability, gain 3 life.": Market Gnome's condition, asked
/// of a move that happens while an ability's costs are paid (CR 602.2, 603.2).
fn exiled_while_activating(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { old, from, to, .. }
            if *old == source && from.is(ZoneKind::Battlefield) && to.is(ZoneKind::Exile) && q.activation_under_way().is_some_and(|a| a.player == q.controller(source)) =>
        {
            Fired::PLAIN
        }
        _ => None,
    }
}
static ACTIVATION_WATCHER: CardDef = CardDef {
    name: "Cost Test Activation Watcher", types: TypeSet::of(&[CardType::Artifact, CardType::Creature]), power: Some(1), toughness: Some(1),
    abilities: &[triggered(when(EventMask::ZONE_CHANGE, exiled_while_activating), gain_three, "When this is exiled from the battlefield while you are activating an ability, gain 3 life.")], ..CardDef::BLANK
};
/// "{1}, Exile this and an artifact: gain 3 life": a craft ability paid with mana.
static CRAFT_FOR_MANA: CardDef = CardDef {
    name: "Cost Test Craft For Mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{1}").and(cantrip_mechanics::craft::cost(&cantrip_mechanics::craft::ARTIFACT)), gain_three, "Craft with an artifact {1}: gain 3 life.")], ..CardDef::BLANK
};
/// "Whenever another artifact leaves the battlefield, gain 3 life." A leaves-the-battlefield ability, so it looks back on an
/// artifact that leaves with its own source (CR 603.10a).
fn another_artifact_left(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { old, from, .. } if *old != source && from.is(ZoneKind::Battlefield) && q.chars(*old).is(CardType::Artifact) => Fired::PLAIN,
        _ => None,
    }
}
/// "Craft with artifact: gain 3 life", and "whenever another artifact leaves the battlefield, gain 3 life".
static CRAFT_WATCHING_ARTIFACTS: CardDef = CardDef {
    name: "Cost Test Craft Watching Artifacts", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[
        ability(cantrip_mechanics::craft::cost(&cantrip_mechanics::craft::ARTIFACT), gain_three, "Craft with an artifact: gain 3 life."),
        triggered(when(EventMask::ZONE_CHANGE, another_artifact_left), gain_three, "Whenever another artifact leaves the battlefield, gain 3 life."),
    ],
    ..CardDef::BLANK
};
fn exile_watchers(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::C, 1);
    let moves: Vec<(ObjectId, Zone)> =
        g.state().battlefield().iter().copied().filter(|&id| g.chars(id).name == "Cost Test Activation Watcher").map(|id| (id, Zone::exile(asker.controller))).collect();
    g.move_together(&moves, MoveReason::Exile);
    Ok(())
}
/// "{T}: Add {C}. Exile each Activation Watcher you control."
static EXILING_MANA: CardDef = CardDef {
    name: "Cost Test Exiling Mana", types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::C).by(exile_watchers), "{T}: Add {C}. Exile each Activation Watcher you control.")], ..CardDef::BLANK
};

/// Your precombat main phase with priority, nothing anywhere.
fn game() -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&CHOOSE_ONLY_SPELL, &LIFE_THEN_CHOOSE_SPELL, &DISCARD_CHOOSE_AND_BEHOLD_SPELL, &GRANTED_CONTEXT_CHOOSE, &ARCANE_CHOOSE_PAIR, &FILLER, &BEAR, &DORK, &SEER, &GAZER, &RETURNER, &OFFER, &RECALL, &TITHE, &VOW, &RECOILER, &LIBRARIAN, &RITE, &GRAFT, &STOWER, &TOLL, &HOARD, &HIGH_LIFE, &IMPOSSIBLE_LIFE, &MASS_OFFER, &WITHERER, &RESOLUTION_LIFE_AND_SACRIFICE, &RESOLUTION_ONE_PAYMENT_ABILITY, &RESOLUTION_ONE_PAYMENT, &RESOLUTION_TWO_PAYMENTS, &TWO_DISTINCT_COSTS, &CHOSEN_DIFFERENT_COSTS, &MULTIKICK_DIFFERENT_COSTS, &MANA_FROM_PAID, &MANA_WITH_LIFE_AND_SACRIFICE, &MANA_WITH_LIFE_AND_DYNAMIC_SACRIFICE, &DYNAMIC_COLOR_STAR, &MANA_WITH_DYNAMIC_COLOR, &MANA_WITH_NESTED_DYNAMIC_SACRIFICE, &MANA_WITH_TAXED_DYNAMIC_SACRIFICE, &GRANTED_COLOR_MANA, &SELF_COLOR_MANA, &RED_DORK, &TWO_SACRIFICE_COLOR_MANA, &RETURN_THEN_COLOR_MANA, &OVERLAPPING_COSTS, &MANA_AFTER_OTHER_SACRIFICE, &MANA_WITH_TWO_COSTS, &TAP_AND_SACRIFICE_COSTS, &SPELL_WITH_TWO_COSTS, &SPELL_WITH_TWO_ACTIONS, &OUTER_MANA_COST, &INNER_MANA_COST, &EXILE_SACRIFICES, &SPELL_WITH_OVERLAPPING_COSTS, &SPELL_WITH_TAP_AND_SACRIFICE, &PREVENT_SACRIFICES, &COLOR_MANA, &STATE_WATCHER, &PAYMENT_BOUNDARY, &LIFE_STAR, &SPELL_WITH_LIFE_AND_SACRIFICE, &REVERSE_LIFE_STAR, &SPELL_WITH_LIFE_AND_POWER_COST, &SPELL_WITH_MANA_AND_LIFE, &SPELL_WITH_TWO_MANA_AND_MIDPAYMENT_SACRIFICE, &SPELL_WITH_SNOW_MANA_AND_LIFE, &SPELL_WITH_MANA_RECEIPT_SACRIFICE, &SPELL_WITH_CONVOKE_MIDPAYMENT_SACRIFICE, &SPELL_WITH_DELVE_MIDPAYMENT_SACRIFICE, &SPELL_WITH_IMPROVISE_MIDPAYMENT_SACRIFICE, &SPELL_WITH_WATERBEND_MIDPAYMENT_SACRIFICE, &TAP_BATCH_WATCHER, &SPELL_WITH_HARMONIZE, &SPELL_WITH_LIFE_AND_OPTIONAL_POWER, &LIFE_MANA_SOURCE, &LIFE_FOR_MANA_ACTION, &SPELL_WITH_MANA_AND_OPTIONAL_POWER, &SPELL_WITH_MANA_AND_POWER_CHOICE, &SPELL_WITH_MANA_AND_DYNAMIC_BEHOLD, &SPELL_WITH_POWER_AND_OPTIONAL_LIFE, &ENERGY_STAR, &SPELL_WITH_ENERGY_AND_POWER_COST, &SPELL_WITH_COUNTER_AND_POWER_COST, &SPELL_WITH_BLIGHT_AND_POWER_COST, &SPELL_WITH_MANA_AND_GRAVEYARD_EXILE, &SPELL_WITH_MANA_AND_HAND_EXILE, &SPELL_WITH_MANA_AND_EVIDENCE, &SPELL_WITH_DISCARD_AND_GRAVEYARD_EXILE, &SPELL_WITH_DISCARD_AND_TARGET_EXILE, &SPELL_WITH_TARGET_EXILE_ONLY, &SPELL_WITH_DISCARD_AND_EXILE_CHOICE, &SPELL_WITH_LIFE_AND_EXILE_CHOICE, &SPELL_WITH_LIFE_AND_VARIABLE_SACRIFICE, &SPELL_WITH_BEHOLD_AND_DISCARD, &SPELL_WITH_FOUR_DISCARDS, &SPELL_WITH_TEAMWORK_AND_SACRIFICE, &SPELL_WITH_CONVOKE_AND_SACRIFICE, &ABILITY_WITH_LIFE_AND_SACRIFICE, &ABILITY_WITH_TAP_AND_SELF_SACRIFICE, &ABILITY_WITH_TAP_AND_SELF_RETURN, &ABILITY_WITH_COUNTER_AND_SELF_SACRIFICE, &ABILITY_WITH_VARIABLE_COUNTER_AND_SELF_SACRIFICE, &ABILITY_SACRIFICING_ONE_OR_MORE, &ABILITY_SACRIFICING_X, &MEASURE_0, &MEASURE_1, &MEASURE_2, &MEASURE_3, &ABILITY_EXILING_X_FROM_GRAVEYARD, &ABILITY_SACRIFICING_MANA_VALUE_X, &ABILITY_EXILING_TOTAL_X, &ABILITY_DISCARDING_MANA_VALUE_X, &MEASURE_X_2, &ABILITY_PAYING_X_LIFE, &ABILITY_PAYING_ONE_AND_X_LIFE, &ABILITY_LIFE_TAX, &ABILITY_DISCARDING_AND_EXILING_X, &ABILITY_EXILING_FROM_HAND_AND_GRAVEYARD_X, &ABILITY_EXILING_FROM_HAND_AND_TOTAL_X, &ABILITY_WITH_LOYALTY_AND_SELF_SACRIFICE, &ABILITY_WITH_EXERT_AND_SELF_SACRIFICE, &ABILITY_WITH_UNATTACH_AND_TAP, &ABILITY_WITH_CRAFT_AND_LIFE, &ABILITY_WITH_LIFE_AND_LIBRARY_TOP, &ABILITY_WITH_LIFE_AND_RANDOM_LIBRARY, &ABILITY_WITH_RANDOM_AND_DYNAMIC_SACRIFICE, &EVIDENCE_CARD, &SPELL_WITH_TWO_GRAVEYARD_EXILES, &FORAGE_WAY_ABILITY, &SPELL_WITH_OPTIONAL_FORAGE, &SPELL_WITH_OVERFULL_OPTIONAL, &SPELL_WITH_OVERFULL_COST, &ACTIVATION_WATCHER, &CRAFT_FOR_MANA, &CRAFT_WATCHING_ARTIFACTS, &EXILING_MANA, &ABILITY_EXILING_X_WITH_MANA, &ABILITY_EXILING_X_PAYING_X, &CREATURE_SACRIFICED_FOR_MANA, &EXILE_X_MANA_TAX, &MANA_WITH_TWO_CHOSEN_PARTS, &ABILITY_SACRIFICING_AND_DISCARDING, &ABILITY_TAPPING_AN_ARTIFACT_AND_SACRIFICING, &TRINKET, &STEEL_BEAR, &ABILITY_SACRIFICING_X_MEASURED, &ABILITY_SACRIFICING_X_MEASURED_WITH_MANA, &CREATURE_COPIED_FOR_MANA, &BANS_MANA_VALUE_3_SACRIFICES])));
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    // What is put on the battlefield below has been there since before the turn began: no creature is summoning sick.
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

fn put(g: &mut Game, def: &'static CardDef, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), YOU, zone));
    g.state.zone_push(zone, id);
    id
}

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

fn add_mana(g: &mut Game, n: u32) {
    let source = g.state.battlefield().first().copied().unwrap_or(ObjectId(0));
    g.state.add_mana(YOU, Mana::C, n, source, None, ManaLasts::Step, false);
}

/// Runs to the next question and gives it back.
fn next(g: &mut Game) -> Request {
    g.run();
    g.pending().cloned().unwrap_or_else(|| panic!("no question: over {} outcome {:?} agenda {}", g.is_over(), g.state.outcome, g.state.agenda.len()))
}

fn answer(g: &mut Game, r: &Request, a: Answer) {
    g.answer(r.id, r.player, a).expect("a legal answer");
}

/// Answers the question of which cost to pay next with the one `pick` finds, where the payment asks it (CR 601.2h), and
/// goes on to the next question; where the order cannot matter it is not asked (`order_matters`), and `r` is that next
/// question already.
fn pay_first(g: &mut Game, r: Request, pick: impl Fn(&[CostPaymentChoice]) -> Option<usize>) -> Request {
    match &r.kind {
        RequestKind::ChooseCostPayment { choices, .. } => {
            let at = pick(choices).unwrap_or(0);
            answer(g, &r, Answer::CostPayment(at));
            next(g)
        }
        _ => r,
    }
}

/// Answers a choice of cards with the one of `wanted` it offers, whichever of the costs choosing them comes first.
fn answer_offered(g: &mut Game, r: &Request, wanted: &[ObjectId]) {
    let pick = match &r.kind {
        RequestKind::ChooseCards { cards, .. } => wanted.iter().copied().find(|id| cards.contains(id)),
        _ => None,
    };
    answer(g, r, Answer::Cards(pick.into_iter().collect()));
}

/// Closes a mana ability window still open (CR 601.2g); one the mana made covers what is owed closed by itself, and `r` is
/// the next question already.
fn close_window(g: &mut Game, r: Request) -> Request {
    if let RequestKind::PayCosts { options, mana_abilities: true, .. } = &r.kind
        && let Some(close) = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting)
    {
        let close = close.clone();
        answer(g, &r, Answer::Act(Action::of(&close)));
        return next(g);
    }
    r
}

/// Pay the first currently offered cost operation until the announcement completes.
fn finish_cost_order(g: &mut Game) {
    loop {
        let r = next(g);
        if !matches!(r.kind, RequestKind::ChooseCostPayment { .. }) { return; }
        answer(g, &r, Answer::CostPayment(0));
    }
}

/// The option `YOU` have to activate `source`'s ability, or to cast `source`.
fn option_of(g: &Game, r: &Request, source: ObjectId) -> Option<ActionOption> {
    match &r.kind {
        RequestKind::Priority { options } => options.iter().find(|o| o.source == Some(source)).cloned(),
        RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. } => options.iter().find(|o| o.source == Some(source)).cloned(),
        _ => None,
    }
    .filter(|_| r.player == YOU && !g.is_over())
}

/// Both players pass until the stack is empty, answering nothing else.
fn resolve_all(g: &mut Game) -> Request {
    loop {
        let r = next(g);
        if g.state.stack.is_empty() || !matches!(r.kind, RequestKind::Priority { .. }) {
            return r;
        }
        answer(g, &r, Answer::Pass);
    }
}

#[test]
fn an_activated_ability_beholds_a_permanent_once_its_mana_is_paid_and_not_without_one() {
    let mut g = game();
    let seer = put(&mut g, &SEER, Zone::BATTLEFIELD);
    add_mana(&mut g, 1);
    // Nothing to behold: not offered (CR 602.2b, 118.3).
    assert!(!payable_options(&mut cx(&mut g), YOU).iter().any(|o| o.source == Some(seer)));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, seer).expect("the Seer's ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let mut r = next(&mut g);
    if let RequestKind::ChooseCostPayment { choices, .. } = &r.kind {
        let mana = choices.iter().position(|choice| choice.kind == CostPaymentKind::Mana).expect("mana can be paid first");
        answer(&mut g, &r, Answer::CostPayment(mana));
        r = next(&mut g);
    }
    if let RequestKind::PayCosts { options, .. } = &r.kind {
        let confirm = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("the pool pays it");
        answer(&mut g, &r, Answer::Act(Action::of(confirm)));
        r = next(&mut g);
    }
    match &r.kind {
        RequestKind::ChooseCards { purpose: Purpose::Behold, .. } => {
            assert_eq!(crate::first_choices(&g, &r), vec![bear]);
            assert_eq!(g.state.player(YOU).pool.total(), 0, "the mana is paid before the behold is chosen");
        }
        other => panic!("expected the behold, got {other:?}"),
    }
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let life = g.state.player(YOU).life;
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, life + 3);
    // The Bear was only chosen: it is still there (CR 701.4a).
    assert!(g.state.obj(bear).zone.is(ZoneKind::Battlefield));
}

#[test]
fn an_activated_ability_may_behold_its_own_source() {
    let mut g = game();
    let gazer = put(&mut g, &GAZER, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, gazer).expect("the Gazer may behold itself");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    match &r.kind {
        RequestKind::ChooseCards { purpose: Purpose::Behold, .. } => assert_eq!(crate::first_choices(&g, &r), vec![gazer]),
        other => panic!("expected the behold, got {other:?}"),
    }
    answer(&mut g, &r, Answer::Cards(vec![gazer]));
    let life = g.state.player(YOU).life;
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, life + 3);
}

/// A card in the hand is revealed to behold it (CR 701.4a).
#[test]
fn an_activated_ability_beholds_a_card_from_the_hand_by_revealing_it() {
    let mut g = game();
    let seer = put(&mut g, &SEER, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    add_mana(&mut g, 1);
    let r = next(&mut g);
    let activate = option_of(&g, &r, seer).expect("offered");
    answer(&mut g, &r, Answer::Act(Action::of(&activate)));
    let mut r = next(&mut g);
    if let RequestKind::ChooseCostPayment { choices, .. } = &r.kind {
        let mana = choices.iter().position(|choice| choice.kind == CostPaymentKind::Mana).expect("mana can be paid first");
        answer(&mut g, &r, Answer::CostPayment(mana));
        r = next(&mut g);
    }
    if let RequestKind::PayCosts { options, .. } = &r.kind {
        let confirm = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("the pool pays it");
        answer(&mut g, &r, Answer::Act(Action::of(confirm)));
        r = next(&mut g);
    }
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    assert!(g.log.iter().any(|rec| matches!(&rec.event, Event::Revealed { card, .. } if *card == bear)), "the Bear was revealed");
    // It stays revealed until the ability leaves the stack (CR 701.20a): one of the objects its cost chose.
    let item = *g.state.stack.last().expect("the ability is on the stack");
    assert_eq!(g.state.members(item.members), &[bear]);
    let cx = crate::Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    assert!(crate::ops::seen_by_all(&cx, bear, false), "the Bear is public while the ability is on the stack");
}

/// The Returner's {1} is paid by tapping the Dork for mana while it is activated (CR 605.3a, 601.2g); the tapped creature
/// it returns is chosen after that (CR 601.2h), so the Dork it just tapped is one.
#[test]
fn a_mana_ability_returns_a_tapped_creature_chosen_once_its_own_mana_is_paid() {
    let mut g = game();
    let returner = put(&mut g, &RETURNER, Zone::BATTLEFIELD);
    // No creature at all: not offered.
    assert!(!payable_options(&mut cx(&mut g), YOU).iter().any(|o| o.source == Some(returner)));
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, returner).expect("the Dork could be tapped for its mana: offered");
    assert!(option.target_candidates.is_empty(), "the tapped creature is not chosen with the activation");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let tap_dork = option_of(&g, &r, dork).expect("the Dork's mana ability is offered while paying");
    answer(&mut g, &r, Answer::Act(Action::of(&tap_dork)));
    let mut r = next(&mut g);
    if let RequestKind::PayCosts { options, .. } = &r.kind {
        let confirm = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("the pool pays it");
        answer(&mut g, &r, Answer::Act(Action::of(confirm)));
        r = next(&mut g);
    }
    if let RequestKind::ChooseCostPayment { choices, .. } = &r.kind {
        let mana = choices.iter().position(|c| c.kind == CostPaymentKind::Mana).expect("mana can be paid first");
        answer(&mut g, &r, Answer::CostPayment(mana));
        r = next(&mut g);
        if let RequestKind::PayCosts { options, .. } = &r.kind {
            let confirm = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("the pool pays it");
            answer(&mut g, &r, Answer::Act(Action::of(confirm)));
            r = next(&mut g);
        }
    }
    match &r.kind {
        RequestKind::ChooseCards { purpose: Purpose::ReturnToHand, .. } => assert_eq!(crate::first_choices(&g, &r), vec![dork]),
        other => panic!("expected the tapped creature, got {other:?}"),
    }
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    next(&mut g);
    assert!(g.state.obj(dork).became.is_some_and(|d| g.state.obj(d).zone == Zone::hand(YOU)), "the Dork went back to the hand");
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 3);
}

/// Casts `spell` (free: it has no mana cost) and passes until it resolves, giving back the payment question.
fn cast_to_payment(g: &mut Game, spell: ObjectId) -> Request {
    let r = next(g);
    let cast = option_of(g, &r, spell).expect("the spell is offered");
    answer(g, &r, Answer::Act(Action::of(&cast)));
    let r = resolve_all(g);
    assert!(matches!(r.kind, RequestKind::UnlessPays { .. }), "expected the payment, got {:?}", r.kind);
    r
}

/// Casts `spell` (free) and passes until it resolves, its cost one the payer can't pay: nothing is asked (CR 118.3), and
/// the payer is given priority again.
fn cast_unasked(g: &mut Game, spell: ObjectId) {
    let r = next(g);
    let cast = option_of(g, &r, spell).expect("the spell is offered");
    answer(g, &r, Answer::Act(Action::of(&cast)));
    let r = resolve_all(g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "an unpayable cost asks nothing, got {:?}", r.kind);
}

fn pays(r: &Request) -> Option<ActionOption> {
    match &r.kind {
        RequestKind::UnlessPays { options, .. } => options.iter().find(|o| o.kind == ActionKind::PayCost).cloned(),
        _ => None,
    }
}

#[test]
fn resolution_life_payment_above_u16_is_exact() {
    let mut g = game();
    g.state.update_player(YOU, |p| p.life = 65_535);
    let spell = put(&mut g, &HIGH_LIFE, Zone::hand(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = resolve_all(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "65,535 life cannot pay 65,536");
    assert_eq!(g.state.player(YOU).life, 65_535);

    let mut g = game();
    g.state.update_player(YOU, |p| p.life = i32::MAX);
    let spell = put(&mut g, &IMPOSSIBLE_LIFE, Zone::hand(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = resolve_all(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "a life cost above i32::MAX cannot be paid");
    assert_eq!(g.state.player(YOU).life, i32::MAX);

    let mut g = game();
    g.state.update_player(YOU, |p| p.life = 65_536);
    let spell = put(&mut g, &HIGH_LIFE, Zone::hand(YOU));
    let r = cast_to_payment(&mut g, spell);
    assert!(matches!(r.kind, RequestKind::UnlessPays { life: 65_536, .. }));
    let pay = pays(&r).expect("65,536 life pays the full cost");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, 5, "full cost paid before the effect gains five life");
}

#[test]
fn a_resolving_spell_takes_mana_and_a_sacrificed_creature_chosen_as_it_is_paid() {
    // No mana: only declining.
    let mut g = game();
    let offer = put(&mut g, &OFFER, Zone::hand(YOU));
    put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let r = cast_to_payment(&mut g, offer);
    assert!(pays(&r).is_none());
    // No creature: nothing is asked.
    let mut g = game();
    let offer = put(&mut g, &OFFER, Zone::hand(YOU));
    add_mana(&mut g, 1);
    cast_unasked(&mut g, offer);
    assert_eq!(g.state.player(YOU).pool.total(), 1, "nothing was paid");

    let mut g = game();
    let offer = put(&mut g, &OFFER, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    add_mana(&mut g, 1);
    let r = cast_to_payment(&mut g, offer);
    let pay = pays(&r).expect("the pool and the Bear pay it");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    match &r.kind {
        RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. } => assert_eq!(crate::first_choices(&g, &r), vec![bear]),
        other => panic!("expected the sacrifice, got {other:?}"),
    }
    let life = g.state.player(YOU).life;
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    next(&mut g);
    assert!(g.state.zone(Zone::graveyard(YOU)).iter().any(|&c| g.state.obj(c).card == g.cards.id_of(&BEAR)), "the Bear was sacrificed");
    assert_eq!(g.state.player(YOU).life, life + 5);
    assert_eq!(g.state.player(YOU).pool.total(), 0);
}

/// "Return a tapped creature" during a resolution, the Dork untapped: paying is offered once its mana ability has tapped
/// it for the {1} (CR 605.3a), and the Dork is then the tapped creature returned.
#[test]
fn a_resolving_spells_tapped_creature_is_judged_after_the_mana_abilities() {
    let mut g = game();
    let recall = put(&mut g, &RECALL, Zone::hand(YOU));
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = cast_to_payment(&mut g, recall);
    assert!(pays(&r).is_none(), "nothing tapped and no mana yet");
    let tap = option_of(&g, &r, dork).expect("the Dork's mana ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&tap)));
    let r = next(&mut g);
    let pay = pays(&r).expect("the Dork is tapped and its {G} pays the {1}");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Return));
    match &r.kind {
        RequestKind::ChooseCards { purpose: Purpose::ReturnToHand, .. } => assert_eq!(crate::first_choices(&g, &r), vec![dork]),
        other => panic!("expected the tapped creature, got {other:?}"),
    }
    let life = g.state.player(YOU).life;
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, life + 5);
    assert!(g.state.zone(Zone::hand(YOU)).iter().any(|&c| g.state.obj(c).card == g.cards.id_of(&DORK)));
}

/// A discard and energy: offered only with a card and the energy; the card chosen is discarded and the energy paid. A
/// choice given up is undone, and the payer asked again.
#[test]
fn a_resolving_spell_takes_a_discard_and_energy_and_a_choice_given_up_asks_again() {
    let mut g = game();
    let tithe = put(&mut g, &TITHE, Zone::hand(YOU));
    let card = put(&mut g, &BEAR, Zone::hand(YOU));
    // No energy: nothing is asked.
    cast_unasked(&mut g, tithe);

    let mut g = game();
    let tithe = put(&mut g, &TITHE, Zone::hand(YOU));
    let card2 = put(&mut g, &BEAR, Zone::hand(YOU));
    let _ = card;
    crate::ops::change_energy(&mut cx(&mut g), YOU, 2, YOU);
    let r = cast_to_payment(&mut g, tithe);
    let pay = pays(&r).expect("a card and the energy");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Discard));
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::Discard, .. }));
    // Given up: asked to pay again.
    answer(&mut g, &r, Answer::Cancel);
    let r = next(&mut g);
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::ResolutionPaymentBegan { .. })), "the abandoned payment left no receipt");
    let pay = pays(&r).expect("asked again");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Discard));
    let life = g.state.player(YOU).life;
    answer(&mut g, &r, Answer::Cards(vec![card2]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, life + 5);
    assert_eq!(g.state.player(YOU).energy(), 1);
    assert!(g.state.zone(Zone::graveyard(YOU)).iter().any(|&c| g.state.obj(c).card == g.cards.id_of(&BEAR)));
    let payments: Vec<_> = g.events().iter().filter_map(|r| match r.event { Event::ResolutionPaymentBegan { payment, .. } => Some(payment), _ => None }).collect();
    assert_eq!(payments.len(), 1);
    assert_eq!(g.history().resolution_cost_objects(payments[0], CostPart(0)).collect::<Vec<_>>(), vec![card2]);
}

/// A loyalty cost is no resolution's: never paid, and nothing is asked.
#[test]
fn a_resolving_spell_never_pays_a_part_only_an_activation_has() {
    let mut g = game();
    let vow = put(&mut g, &VOW, Zone::hand(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, vow).expect("offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let life = g.state.player(YOU).life;
    let r = resolve_all(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }) && g.state.stack.is_empty());
    assert_eq!(g.state.player(YOU).life, life);
}

/// "{T}, Return a tapped creature you control": the parts are paid in any order (CR 601.2h by way of 602.2b), so {T} taps
/// the Recoiler and it is the tapped creature returned - offered with no other creature, and the only one to choose.
#[test]
fn a_cost_with_its_own_tap_returns_its_source_as_the_tapped_creature() {
    let mut g = game();
    let recoiler = put(&mut g, &RECOILER, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, recoiler).expect("offered: its own {T} taps it");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    match &r.kind {
        RequestKind::ChooseCards { purpose: Purpose::ReturnToHand, .. } => assert_eq!(crate::first_choices(&g, &r), vec![recoiler]),
        other => panic!("expected the tapped creature, got {other:?}"),
    }
    answer(&mut g, &r, Answer::Cards(vec![recoiler]));
    let life = g.state.player(YOU).life;
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, life + 3);
    assert!(g.state.zone(Zone::hand(YOU)).iter().any(|&c| g.state.obj(c).card == g.cards.id_of(&RECOILER)), "it went back to the hand");
}

/// A card spliced onto a spell is revealed from the spell's announcement until it leaves the stack (CR 701.20a, 702.47a),
/// before it has become cast (CR 601.2i) as much as after: a mana ability activated while the spell's cost is paid (CR
/// 601.2g) puts the hand into the library as the Librarian dies, and the Librarian, judged as it was just before (CR
/// 603.10a), triggers for the spliced card, one all players could see. Not spliced, every card it moves is hidden.
#[test]
fn a_card_revealed_for_a_spell_being_cast_is_looked_back_on_as_a_mana_ability_moves_it() {
    for spliced in [true, false] {
        let mut g = game();
        let librarian = put(&mut g, &LIBRARIAN, Zone::BATTLEFIELD);
        let stower = put(&mut g, &STOWER, Zone::BATTLEFIELD);
        let rite = put(&mut g, &RITE, Zone::hand(YOU));
        let graft = put(&mut g, &GRAFT, Zone::hand(YOU));
        add_mana(&mut g, if spliced { 1 } else { 0 });
        let r = next(&mut g);
        let cast = option_of(&g, &r, rite).expect("the Rite may be cast");
        answer(&mut g, &r, Answer::Act(Action::of(&cast)));
        let r = next(&mut g);
        assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::Splice, .. }), "splice is offered: {:?}", r.kind);
        answer(&mut g, &r, Answer::Cards(if spliced { vec![graft] } else { Vec::new() }));
        let r = next(&mut g);
        let stow = option_of(&g, &r, stower).expect("the Stower's mana ability may pay");
        answer(&mut g, &r, Answer::Act(Action::of(&stow)));
        assert!(g.state.obj(graft).became.is_some_and(|c| g.state.obj(c).zone.is(ZoneKind::Library)), "the Graft is in the library");
        assert!(!g.state.battlefield().contains(&librarian));
        let triggered = g.state.triggers.iter().any(|t| t.source == librarian)
            || g.state.stack.iter().any(|i| i.kind == StackKind::Triggered && i.object == librarian);
        assert_eq!(triggered, spliced, "the Librarian looks back only on a card all players could see");
    }
}

/// A Phyrexian symbol in a cost paid as a spell resolves is paid with its color or 2 life, chosen immediately before the cost
/// is paid (CR 107.4f, 118.13b): with no mana, paying is offered and takes 2 life; with {B} the payer may pay it with the
/// mana instead; with neither {B} nor 2 life to pay, only declining is offered.
#[test]
fn a_phyrexian_symbol_in_a_cost_paid_as_a_spell_resolves_is_paid_with_its_color_or_two_life() {
    // No mana: 2 life.
    let mut g = game();
    let toll = put(&mut g, &TOLL, Zone::hand(YOU));
    let r = cast_to_payment(&mut g, toll);
    let pay = pays(&r).expect("2 life pays it");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    match &r.kind {
        RequestKind::ChooseModes { modes, at_most, .. } => {
            assert_eq!(modes, &vec![Label::PayLife(Color::Black)]);
            assert_eq!(*at_most, 1);
        }
        other => panic!("expected the choice of life for {{B/P}}, got {other:?}"),
    }
    answer(&mut g, &r, Answer::Modes(vec![0]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, 20 - 2 + 5, "2 life paid, 5 gained");

    // {B} in the pool: paid with the mana, no life.
    let mut g = game();
    let toll = put(&mut g, &TOLL, Zone::hand(YOU));
    g.state.add_mana(YOU, Mana::B, 1, toll, None, ManaLasts::Step, false);
    let r = cast_to_payment(&mut g, toll);
    let pay = pays(&r).expect("{B} pays it");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseModes { .. }), "how {{B/P}} is paid is asked: {:?}", r.kind);
    answer(&mut g, &r, Answer::Modes(Vec::new()));
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, 25, "no life paid");
    assert_eq!(g.state.player(YOU).pool.get(Mana::B), 0, "the {{B}} was spent");

    // Neither {B} nor 2 life: only declining.
    let mut g = game();
    let toll = put(&mut g, &TOLL, Zone::hand(YOU));
    g.state.update_player(YOU, |p| p.life = 1);
    let r = cast_to_payment(&mut g, toll);
    assert!(pays(&r).is_none(), "a {{B/P}} with no {{B}} and 1 life can't be paid");
}

/// 300 monocolored hybrid symbols in a cost paid as a spell resolves, more than a choice of modes holds (255): which are
/// paid with {2} is asked a page at a time, 255 then 45, none of them lost to a count cut to a byte (CR 107.4e, 118.13b).
#[test]
fn more_monocolored_hybrid_symbols_than_a_choice_holds_are_asked_a_page_at_a_time() {
    let mut g = game();
    let hoard = put(&mut g, &HOARD, Zone::hand(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, hoard).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = resolve_all(&mut g);
    let RequestKind::ChooseModes { modes, at_most, .. } = &r.kind else { panic!("which {{2/C}} to pay with {{2}}, not {:?}", r.kind) };
    assert_eq!((modes.len(), *at_most), (255, 255));
    assert!(modes.iter().all(|m| matches!(m, Label::PayGeneric(_))));
    answer(&mut g, &r, Answer::Modes(Vec::new()));
    let r = next(&mut g);
    let RequestKind::ChooseModes { modes, at_most, .. } = &r.kind else { panic!("the rest, not {:?}", r.kind) };
    assert_eq!((modes.len(), *at_most), (45, 45));
    answer(&mut g, &r, Answer::Modes(Vec::new()));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::UnlessPays { .. }), "then the payment, not {:?}", r.kind);
}

/// A cost of 300 creatures sacrificed is paid in full: not a cost nobody can pay, and not a smaller one.
#[test]
fn a_sacrifice_cost_past_a_byte_is_paid_in_full() {
    let mut g = game();
    let offer = put(&mut g, &MASS_OFFER, Zone::hand(YOU));
    let bears: Vec<ObjectId> = (0..300).map(|_| put(&mut g, &BEAR, Zone::BATTLEFIELD)).collect();
    let r = cast_to_payment(&mut g, offer);
    let pay = pays(&r).expect("300 creatures pay 300 sacrificed");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }));
    let life = g.state.player(YOU).life;
    answer(&mut g, &r, Answer::Cards(bears));
    next(&mut g);
    assert_eq!(g.state.zone(Zone::graveyard(YOU)).iter().filter(|&&c| g.state.obj(c).card == g.cards.id_of(&BEAR)).count(), 300);
    assert_eq!(g.state.player(YOU).life, life + 5);

    // One creature short is not payable.
    let mut g = game();
    let offer = put(&mut g, &MASS_OFFER, Zone::hand(YOU));
    for _ in 0..299 {
        put(&mut g, &BEAR, Zone::BATTLEFIELD);
    }
    // 299 creatures cannot sacrifice 300: nothing is asked.
    cast_unasked(&mut g, offer);
}

/// A cost of 300 counters put on the creature is paid in full: 300 -1/-1 counters, as 300 age counters ask of Aboroth.
#[test]
fn a_counters_cost_past_a_byte_puts_every_counter() {
    let mut g = game();
    let witherer = put(&mut g, &WITHERER, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, witherer).expect("300 counters can be put on it");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    resolve_all(&mut g);
    assert_eq!(g.state.obj(witherer).counters(CounterKind::MinusOne), 300);
}

#[test]
fn separate_sacrifice_cost_components_keep_their_own_filters() {
    let mut g = game();
    let source = put(&mut g, &TWO_DISTINCT_COSTS, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    assert!(payable_options(&mut cx(&mut g), YOU).iter().any(|o| o.source == Some(source)),
        "one Bear and one Dork pay two separate sacrifice components");
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |_| Some(0));
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }));
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    resolve_all(&mut g);
    assert!(g.state.obj(bear).became.is_some());
    assert!(g.state.obj(dork).became.is_some());
}

#[test]
fn mana_ability_reads_the_exact_permanent_paid_for_its_cost() {
    let mut g = game();
    let source = put(&mut g, &MANA_FROM_PAID, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the mana ability is available");
    answer(&mut g, &r, Answer::Act(Action { targets: vec![Target::Object(bear)], ..Action::of(&option) }));
    next(&mut g);
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 2, "the callback reads the Bear as it was sacrificed");
}


#[test]
fn a_later_unrelated_sacrifice_does_not_replace_the_mana_cost_object() {
    let mut g = game();
    let source = put(&mut g, &MANA_AFTER_OTHER_SACRIFICE, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the mana ability is available");
    answer(&mut g, &r, Answer::Act(Action { targets: vec![Target::Object(bear)], ..Action::of(&option) }));
    next(&mut g);
    assert!(g.state.obj(dork).became.is_some(), "an unrelated permanent left after the paid Bear");
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 2);
}

#[test]
fn mana_callback_distinguishes_two_separate_cost_components() {
    let mut g = game();
    let source = put(&mut g, &MANA_WITH_TWO_COSTS, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the mana ability is available");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |_| Some(0));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 2);
    assert_eq!(g.state.player(YOU).pool.get(Mana::B), 1);
}

#[test]
fn separate_tap_and_sacrifice_components_can_use_the_same_permanent() {
    let mut g = game();
    let source = put(&mut g, &TAP_AND_SACRIFICE_COSTS, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the same Bear can pay both different actions");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Tap));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCards { .. }), "second prompt: {:?}", r.kind);
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    resolve_all(&mut g);
    assert!(g.state.obj(bear).became.is_some());
    assert!(g.state.obj(bear).tapped, "the Bear was tapped as it left");
}

#[test]
fn printed_and_optional_spell_costs_record_distinct_objects() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_TWO_COSTS, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, spell).expect("the spell is available");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseModes { .. }));
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |_| Some(0));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    finish_cost_order(&mut g);
    let stack_spell = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(stack_spell, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(stack_spell, CostOrigin::Optional, CostPart(0)).collect::<Vec<_>>(), vec![dork]);
}

#[test]
fn printed_sacrifice_and_optional_return_are_separate_costs() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_TWO_ACTIONS, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, spell).expect("the spell is available");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |_| Some(0));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    finish_cost_order(&mut g);
    assert!(g.state.obj(bear).became.is_some_and(|id| g.state.obj(id).zone == Zone::graveyard(YOU)));
    assert!(g.state.obj(dork).became.is_some_and(|id| g.state.obj(id).zone == Zone::hand(YOU)));
    let stack_spell = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(stack_spell, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(stack_spell, CostOrigin::Optional, CostPart(0)).collect::<Vec<_>>(), vec![dork]);
}

#[test]
fn ability_copies_retain_the_originals_distinct_paid_cost_objects() {
    let mut g = game();
    let source = put(&mut g, &TWO_DISTINCT_COSTS, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the ability is available");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |_| Some(0));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    next(&mut g);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    let first = crate::ops::copy_ability(&mut cx(&mut g), Target::Ability(serial), YOU, false).unwrap().unwrap();
    let second = crate::ops::copy_ability(&mut cx(&mut g), Target::Ability(first), YOU, false).unwrap().unwrap();
    for item in [serial, first, second] {
        assert_eq!(g.history().ability_cost_objects(item, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
        assert_eq!(g.history().ability_cost_objects(item, CostPart(1)).collect::<Vec<_>>(), vec![dork]);
    }
}

#[test]
fn mana_cost_objects_survive_a_nested_sacrificial_mana_activation() {
    let mut g = game();
    let outer = put(&mut g, &OUTER_MANA_COST, Zone::BATTLEFIELD);
    let inner = put(&mut g, &INNER_MANA_COST, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, outer).expect("the outer ability is payable with the inner ability");
    answer(&mut g, &r, Answer::Act(Action { targets: vec![Target::Object(bear)], ..Action::of(&option) }));
    let r = next(&mut g);
    let option = option_of(&g, &r, inner).expect("the inner mana ability is offered during payment");
    answer(&mut g, &r, Answer::Act(Action { targets: vec![Target::Object(dork)], ..Action::of(&option) }));
    loop {
        let r = next(&mut g);
        match &r.kind {
            RequestKind::ChooseCostPayment { choices, .. } => {
                let pick = choices.iter().position(|c| c.kind == CostPaymentKind::Mana).unwrap_or(0);
                answer(&mut g, &r, Answer::CostPayment(pick));
            }
            RequestKind::PayCosts { options, .. } => {
                let pay = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::AssignMana)).expect("the inner mana pays the cost");
                answer(&mut g, &r, Answer::Act(Action::of(pay)));
            }
            RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. } => answer(&mut g, &r, Answer::Cards(vec![bear])),
            RequestKind::Priority { .. } => break,
            other => panic!("unexpected mana cost question {other:?}"),
        }
    }
    assert!(g.state.obj(bear).became.is_some() && g.state.obj(dork).became.is_some());
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 2, "the outer callback reads the Bear, not the nested Dork");
}

#[test]
fn mana_cost_object_uses_old_incarnation_when_sacrifice_is_redirected() {
    let mut g = game();
    let source = put(&mut g, &MANA_FROM_PAID, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    put(&mut g, &EXILE_SACRIFICES, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the mana ability is available");
    answer(&mut g, &r, Answer::Act(Action { targets: vec![Target::Object(bear)], ..Action::of(&option) }));
    next(&mut g);
    assert!(g.state.obj(bear).became.is_some_and(|id| g.state.obj(id).zone == Zone::exile(YOU)));
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 2, "the paid object's last-known power is retained");
}



#[test]
fn a_prevented_sacrifice_does_not_attest_a_paid_spell_cost() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_TWO_COSTS, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    put(&mut g, &PREVENT_SACRIFICES, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, spell).expect("the spell can be proposed");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Modes(vec![0]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    next(&mut g);
    assert!(g.state.obj(bear).became.is_none(), "the cost did not move the Bear");
    assert!(g.state.stack.is_empty(), "the cast was taken back");
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { .. })), "an abandoned payment has no paid-object record");
}

#[test]
fn declined_payment_judges_state_changed_by_a_mana_ability_before_effect_continues() {
    let mut g = game();
    let spell = put(&mut g, &PAYMENT_BOUNDARY, Zone::hand(YOU));
    put(&mut g, &STATE_WATCHER, Zone::BATTLEFIELD);
    let mana = put(&mut g, &COLOR_MANA, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = cast_to_payment(&mut g, spell);
    let option = option_of(&g, &r, mana).expect("the mana ability is offered during payment");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let decline = match &r.kind { RequestKind::UnlessPays { options, .. } => options.iter().find(|o| o.kind == ActionKind::DeclineCost).unwrap(), _ => panic!("expected payment") };
    answer(&mut g, &r, Answer::Act(Action::of(decline)));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 30, "the state trigger must already be queued when the effect continues");
}

#[test]
fn successful_payment_judges_state_changed_by_a_mana_ability_before_effect_continues() {
    let mut g = game();
    let spell = put(&mut g, &PAYMENT_BOUNDARY, Zone::hand(YOU));
    put(&mut g, &STATE_WATCHER, Zone::BATTLEFIELD);
    let mana = put(&mut g, &COLOR_MANA, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = cast_to_payment(&mut g, spell);
    let option = option_of(&g, &r, mana).expect("the mana ability is offered during payment");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let pay = match &r.kind { RequestKind::UnlessPays { options, .. } => options.iter().find(|o| o.kind == ActionKind::PayCost).unwrap(), _ => panic!("expected payment") };
    answer(&mut g, &r, Answer::Act(Action::of(pay)));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 30, "the state trigger must already be queued when the effect continues");
    assert_eq!(g.state.player(YOU).pool.total(), 0, "the produced mana paid the cost");
}

#[test]
fn payment_state_trigger_is_restored_on_rollback_and_replay() {
    let mut g = game();
    let spell = put(&mut g, &PAYMENT_BOUNDARY, Zone::hand(YOU));
    put(&mut g, &STATE_WATCHER, Zone::BATTLEFIELD);
    let mana = put(&mut g, &COLOR_MANA, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = cast_to_payment(&mut g, spell);
    let before = g.checkpoint();
    let state = g.state.clone();
    let log = g.log.clone();
    let option = option_of(&g, &r, mana).expect("the mana ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let decline = match &r.kind { RequestKind::UnlessPays { options, .. } => options.iter().find(|o| o.kind == ActionKind::DeclineCost).unwrap(), _ => panic!("expected payment") };
    answer(&mut g, &r, Answer::Act(Action::of(decline)));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 30);
    g.rollback(before);
    assert!(g.state == state && g.log == log, "rollback restores the pending payment and trigger state");
    let r = next(&mut g);
    let option = option_of(&g, &r, mana).expect("the mana ability is offered again");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let pay = match &r.kind { RequestKind::UnlessPays { options, .. } => options.iter().find(|o| o.kind == ActionKind::PayCost).unwrap(), _ => panic!("expected payment") };
    answer(&mut g, &r, Answer::Act(Action::of(pay)));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 30, "replay judges the state trigger once");
}

#[test]
fn player_can_pay_life_before_sacrificing_a_life_dependent_creature() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_LIFE_AND_SACRIFICE, Zone::hand(YOU));
    let star = put(&mut g, &LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, spell).expect("the spell is available");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.contains("Pay 3 life")));
    answer(&mut g, &r, Answer::Cards(vec![star]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 17);
    assert_eq!(g.state.player(PlayerId(1)).life, 12, "the sacrificed creature had power 8 after paying life");
}

#[test]
fn cancelling_after_a_life_payment_restores_cast_and_paid_costs() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_LIFE_AND_SACRIFICE, Zone::hand(YOU));
    let star = put(&mut g, &LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.contains("Pay 3 life")));
    answer(&mut g, &r, Answer::Cancel);
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, 20, "the life payment was taken back");
    assert!(g.state.zone(Zone::hand(YOU)).contains(&spell));
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&star));
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { .. })));
}

#[test]
fn source_counter_can_be_placed_before_sacrificing_it() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_COUNTER_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Counters));
    assert!(g.state.obj(source).became.is_some());
    assert_eq!(g.state.obj(source).counters(CounterKind::PlusOne), 1);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
}

#[test]
fn variable_source_counter_can_be_removed_before_sacrificing_it() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_VARIABLE_COUNTER_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    crate::counters::put(&mut cx(&mut g), source, CounterKind::Charge, 1, YOU, crate::counters::How::Effect);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Announce(1));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Counters));
    assert!(g.state.obj(source).became.is_some());
    assert_eq!(g.state.obj(source).counters(CounterKind::Charge), 0);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
}

#[test]
fn loyalty_can_be_paid_before_sacrificing_its_source() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_LOYALTY_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    crate::counters::put(&mut cx(&mut g), source, CounterKind::Loyalty, 1, YOU, crate::counters::How::Effect);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Counters));
    assert!(g.state.obj(source).became.is_some());
    assert_eq!(g.state.obj(source).counters(CounterKind::Loyalty), 2);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
}

#[test]
fn source_can_be_exerted_before_sacrificing_it() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_EXERT_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.starts_with("Exert ")));
    assert!(g.state.obj(source).became.is_some());
    assert_eq!(g.state.obj(source).marks.exerted_by, 1 << YOU.0);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
}

#[test]
fn source_can_be_unattached_before_it_is_tapped() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_UNATTACH_AND_TAP, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    g.state.update_obj(source, |o| o.attached_to = Some(bear));
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Unattach));
    assert_eq!(g.state.obj(source).attached_to, None);
    assert!(g.state.obj(source).tapped);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
    assert!(g.events().iter().any(|r| matches!(r.event, Event::Unattached { attachment, from } if attachment == source && from == bear)));
}

#[test]
fn craft_can_be_paid_before_life() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_CRAFT_AND_LIFE, Zone::BATTLEFIELD);
    let material = put(&mut g, &ABILITY_WITH_COUNTER_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Exile));
    answer(&mut g, &r, Answer::Cards(vec![material]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, 17);
    assert!(g.state.obj(source).became.is_some() && g.state.obj(material).became.is_some());
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    // The source is the "exile this" part's, the first of the cost, and the materials the craft part's, the second
    // (`cantrip_mechanics::craft::cost`: this, then them), the source recorded first.
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(1)).collect::<Vec<_>>(), vec![material]);
    let paid: Vec<ObjectId> = g.history().all().iter().filter_map(|r| match r.event {
        Event::AbilityCostObjectPaid { serial: s, object, .. } if s == serial => Some(object),
        _ => None,
    }).collect();
    assert_eq!(paid, vec![source, material]);
}

/// Craft exiles its source and its materials in one move (CR 702.167a, 601.2h): the source's "whenever another artifact leaves
/// the battlefield" looks back on the material that left with it (CR 603.10a).
#[test]
fn craft_exiles_its_source_with_its_materials_at_once() {
    let mut g = game();
    let source = put(&mut g, &CRAFT_WATCHING_ARTIFACTS, Zone::BATTLEFIELD);
    let material = put(&mut g, &ABILITY_WITH_COUNTER_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the craft ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::Craft, .. }), "the materials are asked: {:?}", r.kind);
    answer(&mut g, &r, Answer::Cards(vec![material]));
    next(&mut g);
    assert!(g.state.obj(source).became.is_some() && g.state.obj(material).became.is_some(), "both were exiled");
    assert!(watcher_triggered(&g, source), "the source left with the material, and looks back on it");
}

/// "Craft with artifact" takes exactly one (CR 702.167a): of two artifacts, one is an answer and both are not.
#[test]
fn craft_with_one_material_takes_exactly_one() {
    let mut g = game();
    let source = put(&mut g, &CRAFT_WATCHING_ARTIFACTS, Zone::BATTLEFIELD);
    let first = put(&mut g, &ABILITY_WITH_COUNTER_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    let second = put(&mut g, &ABILITY_WITH_COUNTER_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the craft ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::Craft, .. }), "the materials are asked: {:?}", r.kind);
    assert!(crate::validate::check(&g, &r, &Answer::Cards(vec![first, second])).is_err(), "two materials are not one");
    assert!(crate::validate::check(&g, &r, &Answer::Cards(vec![second])).is_ok(), "one is");
}

fn watcher_triggered(g: &Game, watcher: ObjectId) -> bool {
    g.state.triggers.iter().any(|t| t.source == watcher) || g.state.stack.iter().any(|i| i.kind == StackKind::Triggered && i.object == watcher)
}

/// A permanent exiled as a craft ability's material is exiled while that ability is activated (CR 602.2b, 601.2h): "when this is
/// exiled from the battlefield while you are activating an ability" triggers (CR 603.2), and the activation is over once its costs
/// are paid, so nothing later is asked as part of it (CR 601.2i).
#[test]
fn a_permanent_exiled_as_material_is_exiled_while_its_controller_activates() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_CRAFT_AND_LIFE, Zone::BATTLEFIELD);
    let watcher = put(&mut g, &ACTIVATION_WATCHER, Zone::BATTLEFIELD);
    assert_eq!(g.activation_under_way(), None);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Exile));
    answer(&mut g, &r, Answer::Cards(vec![watcher]));
    next(&mut g);
    assert!(watcher_triggered(&g, watcher), "it was exiled while its controller was activating");
    assert_eq!(g.activation_under_way(), None, "the costs are paid: no activation is under way");
}

/// A mana ability activated to pay a craft ability's cost is part of activating it (CR 605.3a, 602.2b): what it exiles is exiled
/// while that ability is activated. The same ability paying a spell's cost is not an activation (CR 601.2g).
#[test]
fn a_mana_ability_exiling_while_an_ability_is_paid_for_is_exiled_while_activating_it() {
    for activating in [true, false] {
        let mut g = game();
        let watcher = put(&mut g, &ACTIVATION_WATCHER, Zone::BATTLEFIELD);
        let exiler = put(&mut g, &EXILING_MANA, Zone::BATTLEFIELD);
        let costed = if activating { put(&mut g, &CRAFT_FOR_MANA, Zone::BATTLEFIELD) } else { put(&mut g, &SPELL_WITH_MANA_AND_LIFE, Zone::hand(YOU)) };
        if activating {
            put(&mut g, &ABILITY_WITH_COUNTER_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
        }
        let r = next(&mut g);
        let start = option_of(&g, &r, costed).expect("it may be activated or cast");
        answer(&mut g, &r, Answer::Act(Action::of(&start)));
        let mut r = next(&mut g);
        for _ in 0..6 {
            if let Some(exile) = option_of(&g, &r, exiler) {
                answer(&mut g, &r, Answer::Act(Action::of(&exile)));
                break;
            }
            r = match &r.kind {
                RequestKind::ChooseCostPayment { .. } => pay_first(&mut g, r, |_| Some(0)),
                _ => panic!("expected the mana ability to be offered: {:?}", r.kind),
            };
        }
        assert_eq!(watcher_triggered(&g, watcher), activating, "exiled while activating: {activating}");
    }
}

#[test]
fn nonrandom_library_cost_can_be_paid_before_life() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_LIFE_AND_LIBRARY_TOP, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Library));
    assert_eq!(g.state.obj(g.state.obj(source).became.unwrap()).zone, Zone::library(YOU));
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
}

#[test]
fn random_library_cost_is_paid_after_nonrandom_costs() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_LIFE_AND_RANDOM_LIBRARY, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    next(&mut g);
    let events = g.events();
    let life = events.iter().position(|r| matches!(r.event, Event::LifeChange { player, delta: -3, .. } if player == YOU)).expect("life was paid");
    let shuffle = events.iter().position(|r| matches!(r.event, Event::Shuffled { player, .. } if player == YOU)).expect("the library was shuffled");
    assert!(life < shuffle, "the nonrandom cost precedes the random library cost");
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
}

#[test]
fn random_library_cost_waits_when_a_nonrandom_payment_becomes_impossible() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_RANDOM_AND_DYNAMIC_SACRIFICE, Zone::BATTLEFIELD);
    let star = put(&mut g, &LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let before = g.events().len();
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("sacrificing first can pay the ability");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    let life = match &r.kind {
        RequestKind::ChooseCostPayment { choices, .. } => {
            assert!(!choices.iter().any(|c| c.kind == CostPaymentKind::Library), "shuffle cannot precede the other costs");
            choices.iter().position(|c| c.kind == CostPaymentKind::Life).unwrap()
        }
        other => panic!("expected payment order, got {other:?}"),
    };
    answer(&mut g, &r, Answer::CostPayment(life));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }));
    assert_eq!(g.state.player(YOU).life, 20);
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&source) && g.state.zone(Zone::BATTLEFIELD).contains(&star));
    assert!(!g.events()[before..].iter().any(|r| matches!(r.event, Event::Shuffled { player, .. } if player == YOU)));
}













#[test]
fn source_can_be_tapped_before_it_is_returned_for_the_same_activation() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_TAP_AND_SELF_RETURN, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Tap));
    let returned = g.state.obj(source).became.expect("source returned");
    assert_eq!(g.state.obj(returned).zone, Zone::hand(YOU));
    assert!(g.state.obj(source).tapped);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(1)).collect::<Vec<_>>(), vec![source]);
}


#[test]
fn ability_controller_can_choose_life_before_sacrifice() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_LIFE_AND_SACRIFICE, Zone::BATTLEFIELD);
    let star = put(&mut g, &LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Life));
    answer(&mut g, &r, Answer::Cards(vec![star]));
    next(&mut g);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![star]);
    assert_eq!(g.chars(star).power, Some(8), "last-known power reflects life paid before sacrifice");
}



#[test]
fn a_cost_keeps_as_many_filtered_discards_as_it_holds_parts_apart() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_FOUR_DISCARDS, Zone::hand(YOU));
    let cards: Vec<_> = (0..4).map(|i| put(&mut g, if i % 2 == 0 { &BEAR } else { &DORK }, Zone::hand(YOU))).collect();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("all four filtered discards are payable");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    for &card in &cards {
        let mut r = next(&mut g);
        if matches!(r.kind, RequestKind::ChooseCostPayment { .. }) {
            answer(&mut g, &r, Answer::CostPayment(0));
            r = next(&mut g);
        }
        answer(&mut g, &r, Answer::Cards(vec![card]));
    }
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    for (place, &card) in cards.iter().enumerate() {
        assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(place)).collect::<Vec<_>>(), vec![card]);
    }
}


#[test]
fn variable_sacrifice_can_precede_life_and_records_the_paid_object() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_LIFE_AND_VARIABLE_SACRIFICE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    // "One or more" is one question: as many as the payer chooses, one at least.
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, 17);
    let item = g.state.stack.last().expect("the spell was cast");
    assert_eq!(item.paid, 1);
    assert_eq!(g.history().spell_cost_objects(item.object, CostOrigin::Optional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
}



#[test]
fn unpaid_target_defined_cost_reverses_the_cast() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_TARGET_EXILE_ONLY, Zone::hand(YOU));
    let target = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let life = g.state.player(YOU).life;
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell may begin");
    answer(&mut g, &r, Answer::Act(Action { targets: vec![Target::Object(target)], ..Action::of(&cast) }));
    assert!(matches!(next(&mut g).kind, RequestKind::Priority { .. }));
    assert!(g.state.stack.is_empty());
    assert_eq!(g.state.obj(spell).zone, Zone::hand(YOU));
    assert!(g.state.zone(Zone::graveyard(YOU)).is_empty());
    assert_eq!(g.state.player(YOU).life, life);
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { .. })));
}

#[test]
fn discard_can_feed_target_defined_graveyard_cost() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_DISCARD_AND_TARGET_EXILE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    let target = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell may begin");
    answer(&mut g, &r, Answer::Act(Action { targets: vec![Target::Object(target)], ..Action::of(&cast) }));
    let r = next(&mut g);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::Discard, .. }));
    assert!(crate::first_choices(&g, &r).contains(&bear));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    let discarded = g.state.obj(bear).became.expect("discard created a graveyard object");
    assert!(crate::first_choices(&g, &r).contains(&discarded));
    answer(&mut g, &r, Answer::Cards(vec![discarded]));
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::Targets, CostPart(0)).collect::<Vec<_>>(), vec![discarded]);
}

#[test]
fn discard_can_put_a_new_object_in_the_graveyard_for_another_cost() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_DISCARD_AND_GRAVEYARD_EXILE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    put(&mut g, &DORK, Zone::graveyard(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Discard));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    let discarded = g.state.obj(bear).became.expect("the discard made a graveyard object");
    assert!(crate::first_choices(&g, &r).contains(&discarded));
    answer(&mut g, &r, Answer::Cards(vec![discarded]));
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(1)).collect::<Vec<_>>(), vec![discarded]);
}


#[test]
fn hand_exile_can_be_paid_before_mana_and_records_its_object() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_MANA_AND_HAND_EXILE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    add_mana(&mut g, 1);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Exile));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).pool.total(), 0);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
}


#[test]
fn distinct_graveyard_exile_costs_record_each_origin() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_TWO_GRAVEYARD_EXILES, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::graveyard(YOU));
    let dork = put(&mut g, &DORK, Zone::graveyard(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.contains("additional cost of")));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    assert!(!crate::first_choices(&g, &r).contains(&bear), "one card cannot pay both exiles");
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::Optional, CostPart(0)).collect::<Vec<_>>(), vec![dork]);
}


#[test]
fn blight_and_sacrifice_order_changes_eligibility_and_retries() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_BLIGHT_AND_POWER_COST, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.starts_with("Blight")));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "the now-impossible sacrifice reverses the cast");
    assert_eq!(g.state.obj(bear).counters(CounterKind::MinusOne), 0);
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { .. })));
    let cast = option_of(&g, &r, spell).expect("the spell can be retried");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    next(&mut g);
    assert!(g.state.obj(bear).became.is_some());
    assert_eq!(g.state.obj(dork).counters(CounterKind::MinusOne), 1);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(1)).collect::<Vec<_>>(), vec![dork]);
}

#[test]
fn counter_removal_and_sacrifice_order_changes_eligibility_and_retries() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_COUNTER_AND_POWER_COST, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    crate::counters::put(&mut cx(&mut g), bear, CounterKind::PlusOne, 1, YOU, crate::counters::How::Effect);
    crate::counters::put(&mut cx(&mut g), dork, CounterKind::PlusOne, 1, YOU, crate::counters::How::Effect);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Counters));
    answer(&mut g, &r, Answer::Counters(vec![(bear, CounterKind::PlusOne, 1)]));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "the now-impossible sacrifice reverses the cast");
    assert_eq!(g.state.obj(bear).counters(CounterKind::PlusOne), 1);
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { .. })));
    let cast = option_of(&g, &r, spell).expect("the spell can be retried");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Counters(vec![(dork, CounterKind::PlusOne, 1)]));
    next(&mut g);
    assert!(g.state.obj(bear).became.is_some());
    assert_eq!(g.state.obj(dork).counters(CounterKind::PlusOne), 0);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(1)).collect::<Vec<_>>(), vec![dork]);
}

#[test]
fn energy_and_sacrifice_order_changes_eligibility_and_retries() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_ENERGY_AND_POWER_COST, Zone::hand(YOU));
    let star = put(&mut g, &ENERGY_STAR, Zone::BATTLEFIELD);
    crate::ops::change_energy(&mut cx(&mut g), YOU, 2, YOU);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Energy));
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "the now-impossible sacrifice reverses the cast");
    assert_eq!(g.state.player(YOU).energy(), 2);
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&star));
    let cast = option_of(&g, &r, spell).expect("the spell can be retried");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    answer(&mut g, &r, Answer::Cards(vec![star]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).energy(), 0);
    assert!(g.state.obj(star).became.is_some());
    assert!(g.state.stack.last().is_some_and(|item| item.kind == StackKind::Spell));
}




#[test]
fn harmonize_creature_is_not_tapped_until_after_the_mana_window() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_HARMONIZE, Zone::graveyard(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let source = put(&mut g, &COLOR_MANA, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("harmonize is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::TapToReduce { .. }));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    assert!(!g.state.obj(bear).tapped, "the harmonize tap is a cost, paid after mana abilities");
    let activate = option_of(&g, &r, source).expect("the mana ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&activate)));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.objects.contains(&bear)));
    assert!(g.state.obj(bear).tapped, "the selected creature paid the harmonize cost");
    assert_eq!(g.state.player(YOU).pool.total(), 0);
}

/// The creature chosen for harmonize (CR 702.180b) and then tapped for mana as the mana abilities are activated (CR 601.2g)
/// can't be tapped for harmonize as the total is paid (CR 601.2h): the cast is taken back (CR 734.1), never paid without it.
#[test]
fn a_harmonize_creature_tapped_for_mana_meanwhile_takes_the_cast_back() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_HARMONIZE, Zone::graveyard(YOU));
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let source = put(&mut g, &COLOR_MANA, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("harmonize is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::TapToReduce { .. }));
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    // {3} less the dork's power 1: {2}, which the dork's {G} and the artifact's make.
    let r = next(&mut g);
    let activate = option_of(&g, &r, dork).expect("the dork's mana ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&activate)));
    let r = next(&mut g);
    let activate = option_of(&g, &r, source).expect("the artifact's mana ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&activate)));
    let r = next(&mut g);
    let r = close_window(&mut g, r);
    let r = pay_first(&mut g, r, |_| None);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "the cast is over, got {:?}", r.kind);
    assert!(g.state.stack.is_empty(), "the cast was taken back");
    assert!(g.state.zone(Zone::graveyard(YOU)).contains(&spell), "the card is back in the graveyard");
    assert!(!g.events().iter().any(|e| matches!(e.event, Event::Cast(_))), "nothing was cast");
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 20);
}

#[test]
fn player_can_sacrifice_a_life_dependent_creature_before_paying_life() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_LIFE_AND_SACRIFICE, Zone::hand(YOU));
    let star = put(&mut g, &LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, spell).expect("the spell is available");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.starts_with("Sacrifice")));
    answer(&mut g, &r, Answer::Cards(vec![star]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 17);
    assert_eq!(g.state.player(PlayerId(1)).life, 10, "the sacrificed creature had power 10 before paying life");
}

#[test]
fn cost_objects_are_chosen_when_paid_after_earlier_costs_change_eligibility() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_LIFE_AND_POWER_COST, Zone::hand(YOU));
    put(&mut g, &LIFE_STAR, Zone::BATTLEFIELD);
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, spell).expect("the spell is available");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.contains("Pay 3 life")));
    assert!(crate::first_choices(&g, &r).contains(&reverse), "the creature became eligible after life was paid");
    answer(&mut g, &r, Answer::Cards(vec![reverse]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 17);
    assert_eq!(g.state.player(PlayerId(1)).life, 19);
}








#[test]
fn discard_can_enable_a_graveyard_exile_when_the_graveyard_starts_empty() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_DISCARD_AND_GRAVEYARD_EXILE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("discarding first makes the graveyard exile payable");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCards { .. }));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    let discarded = g.state.obj(bear).became.expect("the discard made a graveyard object");
    answer(&mut g, &r, Answer::Cards(vec![discarded]));
    next(&mut g);
    assert!(g.state.stack.last().is_some_and(|item| item.kind == StackKind::Spell));
}




#[test]
fn color_from_sacrifice_ignores_an_earlier_return_component() {
    let mut g = game();
    let source = put(&mut g, &RETURN_THEN_COLOR_MANA, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the ability is offered");
    assert!(option.color_choices.has(Color::Green));
    let mut action = Action::of(&option);
    action.color = Some(Color::Green);
    answer(&mut g, &r, Answer::Act(action));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Return));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![dork]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 1);
    assert!(g.state.obj(bear).became.is_some_and(|id| g.state.obj(id).zone == Zone::hand(YOU)));
    assert!(g.state.obj(dork).became.is_some_and(|id| g.state.obj(id).zone == Zone::graveyard(YOU)));
}



#[test]
fn color_from_sacrificing_the_source_uses_its_producible_mana() {
    let mut g = game();
    let source = put(&mut g, &SELF_COLOR_MANA, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = match &r.kind { RequestKind::Priority { options } => options.iter().find(|o| o.source == Some(source) && o.index == 1).unwrap().clone(), other => panic!("expected priority, got {other:?}") };
    assert!(option.color_choices.has(Color::Green));
    let mut action = Action::of(&option);
    action.color = Some(Color::Green);
    answer(&mut g, &r, Answer::Act(action));
    next(&mut g);
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 1);
    assert!(g.state.obj(source).became.is_some_and(|id| g.state.obj(id).zone == Zone::graveyard(YOU)));
}


#[test]
fn color_from_sacrificing_the_granter_uses_that_granters_producible_mana() {
    let mut g = game();
    let granter = put(&mut g, &SELF_COLOR_MANA, Zone::BATTLEFIELD);
    let holder = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let stamp = g.state.timestamp();
    g.state.effect_push(ContinuousEffect { source: granter, affected: holder, controller: YOU, timestamp: stamp,
        kind: EffectKind::AddAbility(AbilityRef::delayed(g.cards.id_of(&GRANTED_COLOR_MANA), 0)), duration: Duration::EndOfTurn, words: Words::NONE });
    g.state.see_statics();
    let r = next(&mut g);
    let option = match &r.kind { RequestKind::Priority { options } => options.iter().find(|o| o.source == Some(holder) && o.kind == ActionKind::ActivateAbility).unwrap().clone(), other => panic!("expected priority, got {other:?}") };
    assert!(option.color_choices.has(Color::Green));
    let mut action = Action::of(&option);
    action.color = Some(Color::Green);
    answer(&mut g, &r, Answer::Act(action));
    next(&mut g);
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 1);
    assert!(g.state.obj(granter).became.is_some_and(|id| g.state.obj(id).zone == Zone::graveyard(YOU)));
    assert!(g.state.zone(Zone::BATTLEFIELD).contains(&holder));
}





#[test]
fn chosen_activation_cost_retains_each_distinct_operation_and_receipt() {
    let mut g = game();
    let source = put(&mut g, &CHOSEN_DIFFERENT_COSTS, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the ability can be proposed");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Return));
    answer_offered(&mut g, &r, &[dork, bear]);
    let r = next(&mut g);
    answer_offered(&mut g, &r, &[dork, bear]);
    next(&mut g);
    let serial = g.state.stack.last().unwrap().serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(1)).collect::<Vec<_>>(), vec![dork]);
    assert!(g.state.obj(bear).became.is_some_and(|id| g.state.obj(id).zone == Zone::graveyard(YOU)));
    assert!(g.state.obj(dork).became.is_some_and(|id| g.state.obj(id).zone == Zone::hand(YOU)));
}

#[test]
fn multikicker_and_printed_cost_retain_different_operations() {
    let mut g = game();
    let spell = put(&mut g, &MULTIKICK_DIFFERENT_COSTS, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell can be proposed");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Announce(1));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Return));
    answer_offered(&mut g, &r, &[dork, bear]);
    let r = next(&mut g);
    answer_offered(&mut g, &r, &[dork, bear]);
    next(&mut g);
    let item = g.state.stack.last().expect("the spell was cast");
    assert_eq!(g.history().spell_cost_objects(item.object, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(item.object, CostOrigin::Kicker(0), CostPart(0)).collect::<Vec<_>>(), vec![dork]);
}


#[test]
fn repeated_resolution_payments_have_distinct_object_receipts() {
    let mut g = game();
    let spell = put(&mut g, &RESOLUTION_TWO_PAYMENTS, Zone::hand(YOU));
    let first = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let second = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = cast_to_payment(&mut g, spell);
    let serial = g.state.stack.last().expect("the spell is resolving").serial;
    let pay = pays(&r).unwrap();
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![first]));
    let r = next(&mut g);
    let pay = pays(&r).unwrap();
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![second]));
    next(&mut g);
    let payments: Vec<_> = g.events().iter().filter_map(|r| match r.event { Event::ResolutionPaymentBegan { payment, .. } => Some(payment), _ => None }).collect();
    assert_eq!(payments.len(), 2);
    assert_ne!(payments[0], payments[1]);
    assert_eq!(g.history().resolution_payments(serial).collect::<Vec<_>>(), payments);
    assert_eq!(g.history().resolution_cost_objects(payments[0], CostPart(0)).collect::<Vec<_>>(), vec![first]);
    assert_eq!(g.history().resolution_cost_objects(payments[1], CostPart(0)).collect::<Vec<_>>(), vec![second]);
    assert_eq!(g.state.player(YOU).life, 25);
}


#[test]
fn copied_spell_resolution_payments_belong_to_each_resolving_serial() {
    let mut g = game();
    let spell = put(&mut g, &RESOLUTION_ONE_PAYMENT, Zone::hand(YOU));
    let first = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let second = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).unwrap();
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    next(&mut g);
    let original = *g.state.stack.last().unwrap();
    let copy = cantrip_api::Game::copy_spell(&mut cx(&mut g), original.object, YOU, false).unwrap().unwrap();
    let copied = *g.state.stack.last().unwrap();
    assert_eq!(copied.object, copy);
    assert_ne!(original.serial, copied.serial);
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.frame_push(Frame::new(FrameKind::Priority));
    for object in [first, second] {
        let r = resolve_all(&mut g);
        let pay = pays(&r).unwrap_or_else(|| panic!("the resolving instance can pay: {:?}", r.kind));
        answer(&mut g, &r, Answer::Act(Action::of(&pay)));
        let r = next(&mut g);
        answer(&mut g, &r, Answer::Cards(vec![object]));
    }
    next(&mut g);
    let copy_payments: Vec<_> = g.history().resolution_payments(copied.serial).collect();
    let original_payments: Vec<_> = g.history().resolution_payments(original.serial).collect();
    assert_eq!(copy_payments.len(), 1);
    assert_eq!(original_payments.len(), 1);
    assert_ne!(copy_payments, original_payments);
    assert_eq!(g.history().resolution_cost_objects(copy_payments[0], CostPart(0)).collect::<Vec<_>>(), vec![first]);
    assert_eq!(g.history().resolution_cost_objects(original_payments[0], CostPart(0)).collect::<Vec<_>>(), vec![second]);
    assert_eq!(g.state.player(YOU).life, 30);
}

#[test]
fn copied_ability_resolution_payments_belong_to_each_resolving_serial() {
    let mut g = game();
    let source = put(&mut g, &RESOLUTION_ONE_PAYMENT_ABILITY, Zone::BATTLEFIELD);
    let first = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let second = put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let activate = option_of(&g, &r, source).unwrap();
    answer(&mut g, &r, Answer::Act(Action::of(&activate)));
    next(&mut g);
    let original = g.state.stack.last().unwrap().serial;
    let copied = cantrip_api::Game::copy_ability(&mut cx(&mut g), Target::Ability(original), YOU, false).unwrap().unwrap();
    assert_ne!(original, copied);
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.frame_push(Frame::new(FrameKind::Priority));
    for object in [first, second] {
        let r = resolve_all(&mut g);
        let pay = pays(&r).expect("the resolving instance can pay");
        answer(&mut g, &r, Answer::Act(Action::of(&pay)));
        let r = next(&mut g);
        answer(&mut g, &r, Answer::Cards(vec![object]));
    }
    next(&mut g);
    let copy_payments: Vec<_> = g.history().resolution_payments(copied).collect();
    let original_payments: Vec<_> = g.history().resolution_payments(original).collect();
    assert_eq!(copy_payments.len(), 1);
    assert_eq!(original_payments.len(), 1);
    assert_ne!(copy_payments, original_payments);
    assert_eq!(g.history().resolution_cost_objects(copy_payments[0], CostPart(0)).collect::<Vec<_>>(), vec![first]);
    assert_eq!(g.history().resolution_cost_objects(original_payments[0], CostPart(0)).collect::<Vec<_>>(), vec![second]);
    assert_eq!(g.state.player(YOU).life, 30);
}




/// The steps of a cost whose order the payer is asked (CR 601.2h: the discard may take the card the behold would show) are
/// offered as they are listed: the discard, the choice of an object, the behold, whatever order the card prints them in.
#[test]
fn a_choice_of_an_object_is_listed_after_the_discards_and_before_the_behold() {
    let mut g = game();
    let spell = put(&mut g, &DISCARD_CHOOSE_AND_BEHOLD_SPELL, Zone::hand(YOU));
    put(&mut g, &BEAR, Zone::hand(YOU));
    put(&mut g, &DORK, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let RequestKind::ChooseCostPayment { choices, .. } = &r.kind else { panic!("the order is asked: {:?}", r.kind) };
    assert_eq!(choices.iter().map(|c| c.kind).collect::<Vec<_>>(), vec![CostPaymentKind::Discard, CostPaymentKind::Choose, CostPaymentKind::Behold]);
}

#[test]
fn spliced_arcane_cost_choices_keep_prefix_order_and_copy_effects() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    put(&mut g, &LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let spell = put(&mut g, &ARCANE_CHOOSE_PAIR, Zone::hand(YOU));
    let graft = put(&mut g, &GRAFT, Zone::hand(YOU));
    add_mana(&mut g, 2);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("Arcane probe offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::Splice, .. }));
    answer(&mut g, &r, Answer::Cards(vec![graft]));
    let mut selected_dork = false;
    // The objects in the order their choices were paid: the second declared first.
    let mut paid_order = Vec::new();
    for _ in 0..30 {
        let r = next(&mut g);
        match &r.kind {
            RequestKind::ChooseCostPayment { choices, .. } => {
                // Deliberately pay the second declared choice before the first.
                let index = if !selected_dork {
                    choices.iter().position(|c| c.kind == CostPaymentKind::Choose && c.label.contains("Dork"))
                } else { choices.iter().position(|c| c.kind == CostPaymentKind::Choose) }
                    .or_else(|| choices.iter().position(|c| c.kind == CostPaymentKind::Life))
                    .or_else(|| choices.iter().position(|c| c.kind == CostPaymentKind::Mana))
                    .unwrap_or_else(|| panic!("unexpected payment choices: {choices:?}"));
                answer(&mut g, &r, Answer::CostPayment(index));
            }
            RequestKind::ChooseCards { purpose: Purpose::Choose, cards, rule, .. } => {
                let object = if cards.contains(&dork) && rule.listed_card(dork) && !selected_dork { selected_dork = true; dork } else { bear };
                paid_order.push(object);
                answer(&mut g, &r, Answer::Cards(vec![object]));
            }
            RequestKind::PayCosts { options, .. } => {
                let option = options.iter().find(|o| o.kind == ActionKind::ConfirmCasting)
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::AssignMana))
                    .unwrap_or_else(|| panic!("unexpected mana choices: {options:?}"));
                answer(&mut g, &r, Answer::Act(Action::of(option)));
            }
            RequestKind::Priority { .. } => break,
            other => panic!("unexpected question: {other:?}"),
        }
    }
    assert!(selected_dork);
    assert_eq!(paid_order, vec![dork, bear], "the second declared choice was paid first");
    let original = *g.state.stack.last().expect("cast spell on stack");
    assert_eq!(g.state.members(original.members), &[graft, bear, dork], "kept in the order declared, not the order paid");
    assert_eq!(original.data[0], 1);
    let copy = cantrip_api::Game::copy_spell(&mut cx(&mut g), original.object, YOU, false).unwrap().unwrap();
    let copied = *g.state.stack.last().unwrap();
    assert_eq!(copied.object, copy);
    assert_eq!(g.state.members(copied.members), &[graft, bear, dork]);
    assert_eq!(copied.data[0], 1);
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.frame_push(Frame::new(FrameKind::Priority));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 45, "1 life paid; both the original and its copy resolve their chosen-object and spliced effects");
}

#[test]
fn granted_choice_uses_the_same_link_for_eligibility_and_payment() {
    let mut g = game();
    let granter = put(&mut g, &FILLER, Zone::BATTLEFIELD);
    let holder = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let without_grant = Asker { instance: None, source: holder, controller: YOU, by: None, spell: false };
    assert!(!is_granting_object(&cx(&mut g), &without_grant, holder), "the same object is ineligible without grant context");
    let stamp = g.state.timestamp();
    g.state.effect_push(ContinuousEffect { source: granter, affected: holder, controller: YOU, timestamp: stamp,
        kind: EffectKind::AddAbility(AbilityRef::delayed(g.cards.id_of(&GRANTED_CONTEXT_CHOOSE), 0)), duration: Duration::EndOfTurn, words: Words::NONE });
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, holder).expect("the granted ability is offered with its linked granter");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    match &r.kind {
        RequestKind::ChooseCards { purpose: Purpose::Choose, cards, rule, .. } => {
            assert!(cards.contains(&holder) && rule.listed_card(holder), "linked ability identity is its holder: {cards:?}");
            assert!(!cards.contains(&granter) || !rule.listed_card(granter));
        }
        other => panic!("expected the granted-cost choice, got {other:?}"),
    }
    answer(&mut g, &r, Answer::Cards(vec![holder]));
    next(&mut g);
    let item = *g.state.stack.last().expect("ability remains on stack");
    assert_eq!(g.state.members(item.members), &[holder]);
    assert_eq!(g.history().ability_cost_objects(item.serial, CostPart(0)).collect::<Vec<_>>(), vec![holder]);
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 23);
}


#[test]
fn added_mana_cost_can_enable_an_outer_cost_object() {
    let mut g = game();
    let outer = put(&mut g, &MANA_WITH_TAXED_DYNAMIC_SACRIFICE, Zone::BATTLEFIELD);
    let source = put(&mut g, &LIFE_MANA_SOURCE, Zone::BATTLEFIELD);
    let star = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, outer).expect("the taxed mana ability may begin");
    let action = Action::of(&option);
    assert!(crate::validate::check(&g, &r, &Answer::Act(action.clone())).is_ok());
    answer(&mut g, &r, Answer::Act(action));
    let r = next(&mut g);
    let nested = option_of(&g, &r, source).expect("the nested life-paying mana ability is available");
    answer(&mut g, &r, Answer::Act(Action::of(&nested)));
    let r = next(&mut g);
    let r = close_window(&mut g, r);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    assert_eq!(g.state.player(YOU).life, 17);
    assert!(crate::first_choices(&g, &r).contains(&star));
    answer(&mut g, &r, Answer::Cards(vec![star]));
    next(&mut g);
    assert!(g.state.obj(star).became.is_some());
    assert_eq!(g.state.player(YOU).pool.get(Mana::U), 1);
}

#[test]
fn another_cost_origin_can_make_the_optional_sacrifice_payable() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_LIFE_AND_OPTIONAL_POWER, Zone::hand(YOU));
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let RequestKind::ChooseModes { eligible, .. } = &r.kind else { panic!("expected optional-cost choice") };
    assert!(eligible.contains(&1), "the mandatory life payment can make this optional cost payable");
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    assert_eq!(g.state.player(YOU).life, 17);
    answer(&mut g, &r, Answer::Cards(vec![reverse]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 20);
    assert!(g.state.obj(reverse).became.is_some());
}









#[test]
fn convoke_can_tap_a_creature_before_another_cost_sacrifices_it() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_CONVOKE_AND_SACRIFICE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("convoke then sacrifice can pay the spell");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Mana));
    let convoke = match &r.kind { RequestKind::PayCosts { options, .. } => options.iter().find(|o| o.kind == ActionKind::TapToPay && o.source == Some(bear)).expect("the Bear may convoke"), other => panic!("expected mana payment, got {other:?}") };
    answer(&mut g, &r, Answer::Act(Action::of(convoke)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert!(g.history().convoked(cast).any(|object| object == bear));
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::ManaTotal, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
}

#[test]
fn declining_the_only_enabling_optional_cost_reverses_the_cast() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_POWER_AND_OPTIONAL_LIFE, Zone::hand(YOU));
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell can be proposed");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Modes(vec![0]));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }));
    assert!(g.state.zone(Zone::hand(YOU)).contains(&spell) && g.state.zone(Zone::BATTLEFIELD).contains(&reverse));
    assert_eq!(g.state.player(YOU).life, 20);
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { .. })));
}


#[test]
fn discard_can_feed_a_chosen_additional_graveyard_cost() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_DISCARD_AND_EXILE_CHOICE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell may begin");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::Discard, .. }));
    assert!(crate::first_choices(&g, &r).contains(&bear));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    let discarded = g.state.obj(bear).became.expect("discard created a graveyard object");
    assert!(crate::first_choices(&g, &r).contains(&discarded));
    answer(&mut g, &r, Answer::Cards(vec![discarded]));
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::AdditionalChoice(0), CostPart(0)).collect::<Vec<_>>(), vec![discarded]);
}


#[test]
fn earlier_life_payment_can_make_a_previously_ineligible_creature_payable() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_LIFE_AND_POWER_COST, Zone::hand(YOU));
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("paying life first makes the creature eligible to be sacrificed");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    // The sacrifice is not yet payable, so the only available operation pays life.
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }));
    assert_eq!(g.state.player(YOU).life, 17);
    answer(&mut g, &r, Answer::Cards(vec![reverse]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 17);
    assert_eq!(g.state.player(PlayerId(1)).life, 19, "the creature's power was 1 when sacrificed");
}







#[test]
fn life_paid_for_mana_can_enable_a_behold_cost() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_MANA_AND_DYNAMIC_BEHOLD, Zone::hand(YOU));
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    let source = put(&mut g, &LIFE_MANA_SOURCE, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    assert!(matches!(&r.kind, RequestKind::PayCosts { mana_abilities: true, .. }), "expected mana window, got {:?}", r.kind);
    let ability = option_of(&g, &r, source).expect("life-paying mana ability is available");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    let r = close_window(&mut g, r);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Behold));
    assert!(crate::first_choices(&g, &r).contains(&reverse));
    answer(&mut g, &r, Answer::Cards(vec![reverse]));
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![reverse]);
}

#[test]
fn life_paid_for_mana_can_enable_a_chosen_additional_sacrifice() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_MANA_AND_POWER_CHOICE, Zone::hand(YOU));
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    let source = put(&mut g, &LIFE_MANA_SOURCE, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the chosen cost remains available until the mana window");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    let r = close_window(&mut g, r);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    assert!(crate::first_choices(&g, &r).contains(&reverse));
    answer(&mut g, &r, Answer::Cards(vec![reverse]));
    resolve_all(&mut g);
    assert!(g.state.obj(reverse).became.is_some());
    assert_eq!(g.state.player(YOU).life, 20);
}

#[test]
fn life_paid_by_a_mana_special_action_can_enable_an_optional_sacrifice() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_MANA_AND_OPTIONAL_POWER, Zone::hand(YOU));
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    let granter = put(&mut g, &FILLER, Zone::graveyard(YOU));
    g.state.effect_push(ContinuousEffect {
        source: granter, affected: granter, controller: YOU,
        kind: EffectKind::PlayerSpecialAction {
            ability: AbilityRef::delayed(g.cards.id_of(&LIFE_FOR_MANA_ACTION), 0),
            about: Target::None,
            timing: SpecialActionTiming::ManaAbility,
        },
        duration: Duration::EndOfTurn, timestamp: 1, words: Words::NONE,
    });
    // At 18 life the star's power is 0; the action's 1 life, paid for the spell's {1} first (CR 601.2g), makes it 1.
    g.state.update_player(YOU, |p| p.life = 18);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let RequestKind::ChooseModes { eligible, .. } = &r.kind else { panic!("expected optional-cost choice, got {:?}", r.kind) };
    assert!(eligible.contains(&1), "the special action can pay life and make the sacrifice payable");
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    let action = option_of(&g, &r, granter).filter(|o| o.index >= PLAYER_SPECIAL_ACTION).expect("the action is offered in the mana window");
    answer(&mut g, &r, Answer::Act(Action::of(&action)));
    let r = next(&mut g);
    let r = close_window(&mut g, r);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    assert_eq!(g.state.player(YOU).life, 17);
    assert!(crate::first_choices(&g, &r).contains(&reverse));
    answer(&mut g, &r, Answer::Cards(vec![reverse]));
    resolve_all(&mut g);
    assert!(g.state.obj(reverse).became.is_some());
    assert_eq!(g.state.player(YOU).life, 20);
}

#[test]
fn life_paid_for_mana_can_enable_an_optional_sacrifice() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_MANA_AND_OPTIONAL_POWER, Zone::hand(YOU));
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    let source = put(&mut g, &LIFE_MANA_SOURCE, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let RequestKind::ChooseModes { eligible, .. } = &r.kind else { panic!("expected optional-cost choice, got {:?}", r.kind) };
    assert!(eligible.contains(&1), "a mana ability can pay life and make the sacrifice payable");
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("life-paying mana ability is available");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    let r = close_window(&mut g, r);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    assert!(crate::first_choices(&g, &r).contains(&reverse));
    answer(&mut g, &r, Answer::Cards(vec![reverse]));
    resolve_all(&mut g);
    assert!(g.state.obj(reverse).became.is_some());
    assert_eq!(g.state.player(YOU).life, 20);
}

#[test]
fn mana_ability_can_begin_before_its_cost_object_becomes_eligible() {
    let mut g = game();
    let source = put(&mut g, &MANA_WITH_LIFE_AND_DYNAMIC_SACRIFICE, Zone::BATTLEFIELD);
    let star = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the mana ability may begin");
    assert!(option.target_candidates.is_empty(), "no creature is eligible until life is paid");
    let action = Action::of(&option);
    assert!(crate::validate::check(&g, &r, &Answer::Act(action.clone())).is_ok(), "no premature cost object is required");
    let mut invalid = action.clone();
    invalid.targets = vec![Target::Object(source)];
    assert!(crate::validate::check(&g, &r, &Answer::Act(invalid)).is_err(), "an explicitly named invalid object is still refused");
    answer(&mut g, &r, Answer::Act(action));
    let r = next(&mut g);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }));
    assert_eq!(g.state.player(YOU).life, 17);
    assert!(crate::first_choices(&g, &r).contains(&star));
    answer(&mut g, &r, Answer::Cards(vec![star]));
    next(&mut g);
    assert!(g.state.obj(star).became.is_some());
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 1);
}




#[test]
fn nested_mana_ability_can_enable_an_outer_cost_object() {
    let mut g = game();
    let outer = put(&mut g, &MANA_WITH_NESTED_DYNAMIC_SACRIFICE, Zone::BATTLEFIELD);
    let source = put(&mut g, &LIFE_MANA_SOURCE, Zone::BATTLEFIELD);
    let star = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, outer).expect("the outer mana ability may begin");
    assert!(option.target_candidates.is_empty());
    let action = Action::of(&option);
    assert!(crate::validate::check(&g, &r, &Answer::Act(action.clone())).is_ok());
    answer(&mut g, &r, Answer::Act(action));
    let r = next(&mut g);
    let nested = option_of(&g, &r, source).expect("the nested life-paying mana ability is available");
    answer(&mut g, &r, Answer::Act(Action::of(&nested)));
    let r = next(&mut g);
    let r = close_window(&mut g, r);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    assert_eq!(g.state.player(YOU).life, 17);
    assert!(crate::first_choices(&g, &r).contains(&star));
    answer(&mut g, &r, Answer::Cards(vec![star]));
    next(&mut g);
    assert!(g.state.obj(star).became.is_some());
    assert_eq!(g.state.player(YOU).pool.get(Mana::U), 1);
}

#[test]
fn optional_cost_can_make_an_additional_sacrifice_payable() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_POWER_AND_OPTIONAL_LIFE, Zone::hand(YOU));
    let reverse = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("paying the optional life cost first makes the mandatory sacrifice payable");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    assert_eq!(g.state.player(YOU).life, 17);
    answer(&mut g, &r, Answer::Cards(vec![reverse]));
    resolve_all(&mut g);
    assert_eq!(g.state.player(PlayerId(1)).life, 19);
}





#[test]
fn resolution_cost_can_pay_life_before_the_sacrifice_it_enables() {
    let mut g = game();
    let spell = put(&mut g, &RESOLUTION_LIFE_AND_SACRIFICE, Zone::hand(YOU));
    let creature = put(&mut g, &REVERSE_LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = cast_to_payment(&mut g, spell);
    let pay = pays(&r).expect("paying life first makes the creature eligible");
    answer(&mut g, &r, Answer::Act(Action::of(&pay)));
    let r = next(&mut g);
    assert_eq!(g.state.player(YOU).life, 17, "the only currently payable operation was paid first");
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }));
    answer(&mut g, &r, Answer::Cards(vec![creature]));
    next(&mut g);
    assert_eq!(g.state.player(YOU).life, 22);
    assert!(g.state.obj(creature).became.is_some_and(|id| g.state.obj(id).zone == Zone::graveyard(YOU)));
    let payment = g.events().iter().find_map(|r| match r.event { Event::ResolutionPaymentBegan { payment, payer, .. } if payer == YOU => Some(payment), _ => None }).expect("the resolution payment has an identity");
    assert_eq!(g.history().resolution_cost_objects(payment, CostPart(0)).collect::<Vec<_>>(), vec![creature]);
    assert!(!g.events().iter().any(|r| matches!(r.event, Event::CostObjectPaid { object, .. } if object == creature)), "the object did not pay the spell's casting cost");
}



#[test]
fn source_can_be_tapped_before_it_is_sacrificed_for_the_same_activation() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_WITH_TAP_AND_SELF_SACRIFICE, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Tap));
    assert!(g.state.obj(source).became.is_some());
    assert!(g.state.obj(source).tapped);
    let serial = g.state.stack.last().expect("the activation is on the stack").serial;
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(0)).collect::<Vec<_>>(), vec![source]);
    assert_eq!(g.history().ability_cost_objects(serial, CostPart(1)).collect::<Vec<_>>(), vec![source]);
}

#[test]
fn spell_cost_can_tap_and_sacrifice_one_object_across_origins() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_TAP_AND_SACRIFICE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let option = option_of(&g, &r, spell).expect("the spell is available");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.label.starts_with("Tap")));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    next(&mut g);
    assert!(g.state.obj(bear).became.is_some(), "the Bear paid the sacrifice cost");
    assert!(g.state.obj(bear).tapped, "the Bear was tapped before it left");
    let stack_spell = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(stack_spell, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(stack_spell, CostOrigin::Optional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
}


#[test]
fn teamwork_can_tap_a_creature_before_another_cost_sacrifices_it() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_TEAMWORK_AND_SACRIFICE, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Modes(vec![1]));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Tap));
    assert!(matches!(r.kind, RequestKind::ChooseCards { .. }));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::Optional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert!(g.events().iter().any(|r| matches!(r.event, Event::TappedForTeamwork { creature, spell } if creature == bear && spell == cast)));
}

/// A card of the hand beheld is chosen as it is paid and revealed only as the spell is committed, after the last question of
/// its payment (RX-9): at the discard asked after it nobody has seen it, and once the spell is cast it was revealed (CR 701.4a).
#[test]
fn a_card_beheld_from_the_hand_is_revealed_only_as_the_spell_is_committed() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_BEHOLD_AND_DISCARD, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    let discarded = put(&mut g, &DORK, Zone::hand(YOU));
    let revealed = |g: &Game| g.events().iter().any(|r| matches!(r.event, Event::Revealed { card, .. } if card == bear));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Behold));
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::Behold, .. }), "the behold is asked first: {:?}", r.kind);
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCards { .. }), "the discard is asked next: {:?}", r.kind);
    assert!(!revealed(&g), "the Bear is not shown before the payment is complete");
    answer(&mut g, &r, Answer::Cards(vec![discarded]));
    next(&mut g);
    assert!(g.state.stack.last().is_some_and(|i| i.kind == StackKind::Spell), "the spell was cast");
    assert!(revealed(&g), "the Bear was revealed as the spell was committed");
}

#[test]
fn behold_can_precede_discard_of_the_same_card_and_records_both() {
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_BEHOLD_AND_DISCARD, Zone::hand(YOU));
    let bear = put(&mut g, &BEAR, Zone::hand(YOU));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Behold));
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    let r = next(&mut g);
    answer(&mut g, &r, Answer::Cards(vec![bear]));
    next(&mut g);
    let cast = g.state.stack.last().expect("the spell was cast").object;
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
    assert_eq!(g.history().spell_cost_objects(cast, CostOrigin::PrintedAdditional, CostPart(0)).collect::<Vec<_>>(), vec![bear]);
}

#[test]
fn mana_ability_can_pay_life_before_sacrificing_its_cost_object() {
    let mut g = game();
    let source = put(&mut g, &MANA_WITH_LIFE_AND_SACRIFICE, Zone::BATTLEFIELD);
    let star = put(&mut g, &LIFE_STAR, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the mana ability is offered");
    let mut action = Action::of(&option);
    action.targets = vec![Target::Object(star)];
    answer(&mut g, &r, Answer::Act(action));
    let r = next(&mut g);
    // Paying the life first changes what the sacrificed creature is (its power is half its controller's life), so the
    // payer is asked which to pay first (CR 601.2h).
    assert!(matches!(r.kind, RequestKind::ChooseCostPayment { .. }), "the order is asked: {:?}", r.kind);
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Life));
    if matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }) {
        answer(&mut g, &r, Answer::Cards(vec![star]));
        next(&mut g);
    }
    assert_eq!(g.state.player(YOU).life, 17);
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 8, "the callback reads the sacrificed creature after the life payment");
    assert!(g.state.obj(star).became.is_some());
}

/// Activates `source`, announces `announce` after checking the announcement's bounds, sacrifices `chosen` and resolves: what
/// the variable sacrifice of an activated ability does (CR 107.3a, 601.2b and 601.2h by way of 602.2b).
fn activate_variable_sacrifice(g: &mut Game, source: ObjectId, least: u32, most: u32, announce: u32, chosen: &[ObjectId]) {
    let r = next(g);
    let ability = option_of(g, &r, source).expect("the ability is offered");
    answer(g, &r, Answer::Act(Action::of(&ability)));
    let r = next(g);
    match &r.kind {
        RequestKind::PayCosts { announcing: true, least: l, most: m, governs, .. } => {
            assert_eq!((*l, *m), (least, most), "the bounds of the announcement");
            // Not an X paid in mana: the player is told what it counts, and no mana advice is given for it.
            assert_eq!(*governs, "the number of permanents you sacrifice");
        }
        other => panic!("how many is announced as the ability is activated: {other:?}"),
    }
    answer(g, &r, Answer::Announce(announce));
    let r = next(g);
    let r = pay_first(g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Sacrifice));
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }), "the permanents are chosen as the cost is paid: {:?}", r.kind);
    answer(g, &r, Answer::Cards(chosen.to_vec()));
    resolve_all(g);
}

#[test]
fn an_abilitys_sacrifice_one_or_more_announces_at_least_one_up_to_the_permanents_there_are() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_ONE_OR_MORE, Zone::BATTLEFIELD);
    let bears: Vec<ObjectId> = (0..3).map(|_| put(&mut g, &BEAR, Zone::BATTLEFIELD)).collect();
    let life = g.state.player(YOU).life;
    // One at least, never none (CR 701.21a); no more than the three Bears there are.
    activate_variable_sacrifice(&mut g, source, 1, 3, 2, &bears[..2]);
    assert!(bears[..2].iter().all(|&b| g.state.obj(b).became.is_some()), "the two chosen are sacrificed");
    assert!(g.state.obj(bears[2]).became.is_none(), "the third stays");
    assert_eq!(g.state.player(YOU).life, life + 2, "the effect reads how many were sacrificed");
}

#[test]
fn an_abilitys_sacrifice_x_announces_x_up_to_the_permanents_there_are_and_not_zero_when_x_cant_be() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_X, Zone::BATTLEFIELD);
    let bears: Vec<ObjectId> = (0..2).map(|_| put(&mut g, &BEAR, Zone::BATTLEFIELD)).collect();
    let life = g.state.player(YOU).life;
    // "X can't be 0" (CR 107.3a): 1 at least; no more than the two Bears there are.
    activate_variable_sacrifice(&mut g, source, 1, 2, 2, &bears);
    assert!(bears.iter().all(|&b| g.state.obj(b).became.is_some()), "both are sacrificed");
    assert_eq!(g.state.player(YOU).life, life + 2);
}

/// Activates `source` and reads the announcement of a measured cost's X (CR 107.3a, 601.2b by way of 602.2b): its bounds and
/// what it counts, which is answered with `announce`; the question that comes next.
fn announce_measured(g: &mut Game, source: ObjectId, bounds: (u32, u32), governs: &str, announce: u32) -> Request {
    let r = next(g);
    let ability = option_of(g, &r, source).expect("the ability is offered");
    answer(g, &r, Answer::Act(Action::of(&ability)));
    let r = next(g);
    match &r.kind {
        RequestKind::PayCosts { announcing: true, least, most, governs: what, .. } => {
            assert_eq!((*least, *most), bounds, "the bounds of the announcement");
            assert_eq!(*what, governs);
        }
        other => panic!("X is announced as the ability is activated: {other:?}"),
    }
    answer(g, &r, Answer::Announce(announce));
    next(g)
}

/// A payment that can't be made is an illegal action, taken back (CR 734.1): nothing paid, nothing on the stack.
fn assert_taken_back(g: &mut Game, source: ObjectId) {
    let r = next(g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "back to priority: {:?}", r.kind);
    assert!(g.state.stack.is_empty(), "the ability is not on the stack");
    assert!(option_of(g, &r, source).is_some(), "it can be activated again");
}

#[test]
fn an_abilitys_exile_x_cards_from_the_graveyard_announces_x_and_exiles_that_many() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_X_FROM_GRAVEYARD, Zone::BATTLEFIELD);
    let cards: Vec<ObjectId> = (0..3).map(|_| put(&mut g, &MEASURE_1, Zone::graveyard(YOU))).collect();
    let life = g.state.player(YOU).life;
    // CR 107.3a: any number from 0 up to the cards there are to exile (CR 118.3).
    let r = announce_measured(&mut g, source, (0, 3), "the number of cards you exile", 2);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::ExileToPay, .. }), "the cards are chosen as the cost is paid: {:?}", r.kind);
    answer(&mut g, &r, Answer::Cards(cards[..2].to_vec()));
    resolve_all(&mut g);
    assert!(cards[..2].iter().all(|&c| g.state.obj(c).became.is_some()), "the two chosen are exiled");
    assert!(g.state.obj(cards[2]).became.is_none(), "the third stays");
    assert_eq!(g.state.player(YOU).life, life + 2, "the effect reads the X announced");
}

#[test]
fn an_abilitys_exile_x_is_not_announced_past_the_cards_there_are_and_x_of_zero_takes_nothing() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_X_FROM_GRAVEYARD, Zone::BATTLEFIELD);
    let card = put(&mut g, &MEASURE_1, Zone::graveyard(YOU));
    let life = g.state.player(YOU).life;
    // The one card there is: no more than 1; and the source itself (a card of the graveyard only when it is one) is no part of it.
    announce_measured(&mut g, source, (0, 1), "the number of cards you exile", 0);
    resolve_all(&mut g);
    assert!(g.state.obj(card).became.is_none(), "X = 0 exiles nothing");
    assert_eq!(g.state.player(YOU).life, life);
}

/// A cost with no mana payment opens no window for mana abilities (CR 601.2g), so a creature card one of them could
/// sacrifice is no part of the most X an exile from the graveyard may be announced as.
#[test]
fn an_abilitys_exile_x_with_no_mana_to_pay_counts_no_card_a_mana_ability_could_put_into_the_graveyard() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_X_FROM_GRAVEYARD, Zone::BATTLEFIELD);
    put(&mut g, &MEASURE_1, Zone::graveyard(YOU));
    put(&mut g, &CREATURE_SACRIFICED_FOR_MANA, Zone::BATTLEFIELD);
    announce_measured(&mut g, source, (0, 1), "the number of cards you exile", 0);
}

/// X is announced before the mana abilities of CR 601.2g are activated and the cards chosen after them (CR 601.2b, 601.2h
/// by way of 602.2b): a creature card sacrificed for the cost's {1} may be one of the X.
#[test]
fn an_abilitys_exile_x_takes_a_card_a_mana_ability_put_into_the_graveyard_while_its_mana_was_paid() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_X_WITH_MANA, Zone::BATTLEFIELD);
    let card = put(&mut g, &MEASURE_1, Zone::graveyard(YOU));
    let creature = put(&mut g, &CREATURE_SACRIFICED_FOR_MANA, Zone::BATTLEFIELD);
    let life = g.state.player(YOU).life;
    let r = announce_measured(&mut g, source, (0, 2), "the number of cards you exile", 2);
    let sacrifice = option_of(&g, &r, creature).expect("the mana ability is offered while the cost is paid");
    answer(&mut g, &r, Answer::Act(Action::of(&sacrifice)));
    let r = next(&mut g);
    let RequestKind::ChooseCards { purpose: Purpose::ExileToPay, .. } = &r.kind else { panic!("the cards are chosen once the mana is paid: {:?}", r.kind) };
    let sacrificed = g.state.obj(creature).became.expect("the creature was sacrificed");
    answer(&mut g, &r, Answer::Cards(vec![card, sacrificed]));
    resolve_all(&mut g);
    assert!(g.state.obj(card).became.is_some() && g.state.obj(sacrificed).became.is_some(), "both are exiled");
    assert_eq!(g.state.player(YOU).life, life + 2);
}

/// An {X} in the cost is a mana payment (CR 601.2g), whatever X is announced: the card a mana ability could sacrifice counts.
#[test]
fn an_abilitys_exile_x_paid_with_x_mana_counts_a_card_a_mana_ability_could_put_into_the_graveyard() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_X_PAYING_X, Zone::BATTLEFIELD);
    put(&mut g, &MEASURE_1, Zone::graveyard(YOU));
    put(&mut g, &CREATURE_SACRIFICED_FOR_MANA, Zone::BATTLEFIELD);
    announce_measured_x(&mut g, source, 2, 0);
}

/// A cost increase that adds mana to a cost with none makes the total include a mana payment (CR 601.2f-g by way of 602.2b):
/// the card a mana ability could sacrifice then counts.
#[test]
fn an_abilitys_exile_x_a_cost_increase_adds_mana_to_counts_a_card_a_mana_ability_could_put_into_the_graveyard() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_X_FROM_GRAVEYARD, Zone::BATTLEFIELD);
    put(&mut g, &MEASURE_1, Zone::graveyard(YOU));
    put(&mut g, &CREATURE_SACRIFICED_FOR_MANA, Zone::BATTLEFIELD);
    put(&mut g, &EXILE_X_MANA_TAX, Zone::BATTLEFIELD);
    announce_measured(&mut g, source, (0, 2), "the number of cards you exile", 0);
}

#[test]
fn an_abilitys_sacrifice_of_mana_value_x_takes_a_creature_of_that_mana_value_and_x_is_its_value() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let one = put(&mut g, &MEASURE_1, Zone::BATTLEFIELD);
    let three = put(&mut g, &MEASURE_3, Zone::BATTLEFIELD);
    let life = g.state.player(YOU).life;
    // Up to the greatest mana value there is (CR 107.3a, 601.2b); the creature is chosen as the cost is paid (CR 601.2h).
    let r = announce_measured(&mut g, source, (0, 3), "the mana value of the permanent you sacrifice", 3);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }), "the creature is chosen as the cost is paid: {:?}", r.kind);
    answer(&mut g, &r, Answer::Cards(vec![three]));
    resolve_all(&mut g);
    assert!(g.state.obj(three).became.is_some(), "the creature of mana value 3 is sacrificed");
    assert!(g.state.obj(one).became.is_none(), "the other stays");
    assert_eq!(g.state.player(YOU).life, life + 3);
}

#[test]
fn an_abilitys_sacrifice_of_a_mana_value_nothing_has_is_an_announcement_taken_back() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let one = put(&mut g, &MEASURE_1, Zone::BATTLEFIELD);
    let three = put(&mut g, &MEASURE_3, Zone::BATTLEFIELD);
    // No creature has mana value 2, so X of 2 can't be paid (CR 118.3, 734.1).
    announce_measured(&mut g, source, (0, 3), "the mana value of the permanent you sacrifice", 2);
    assert_taken_back(&mut g, source);
    assert!(g.state.obj(one).became.is_none() && g.state.obj(three).became.is_none(), "nothing was sacrificed");
}

#[test]
fn an_abilitys_exile_of_total_mana_value_x_takes_creatures_that_add_up_to_x_and_no_other_total() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_TOTAL_X, Zone::BATTLEFIELD);
    let creatures: Vec<ObjectId> = [&MEASURE_1, &MEASURE_2, &MEASURE_3].into_iter().map(|d| put(&mut g, d, Zone::BATTLEFIELD)).collect();
    let life = g.state.player(YOU).life;
    // Up to the total of everything there is to exile (1 + 2 + 3).
    let r = announce_measured(&mut g, source, (0, 6), "the total mana value of the permanents you exile", 3);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::ExileToPay, .. }), "{:?}", r.kind);
    // Mana values 1 and 2 total exactly 3.
    answer(&mut g, &r, Answer::Cards(vec![creatures[0], creatures[1]]));
    resolve_all(&mut g);
    assert!(creatures[..2].iter().all(|&c| g.state.obj(c).became.is_some()), "both are exiled");
    assert!(g.state.obj(creatures[2]).became.is_none());
    assert_eq!(g.state.player(YOU).life, life + 3);
}

#[test]
fn an_abilitys_exile_of_total_mana_value_x_refuses_a_total_that_is_not_x_and_takes_the_action_back() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_TOTAL_X, Zone::BATTLEFIELD);
    let creatures: Vec<ObjectId> = [&MEASURE_1, &MEASURE_2, &MEASURE_3].into_iter().map(|d| put(&mut g, d, Zone::BATTLEFIELD)).collect();
    let r = announce_measured(&mut g, source, (0, 6), "the total mana value of the permanents you exile", 3);
    // 2 and 3 total 5, past the 3 announced (CR 107.3a: "total mana value X" is exactly X): no answer to the question.
    assert!(g.answer(r.id, r.player, Answer::Cards(vec![creatures[1], creatures[2]])).is_err(), "a total past X is not chosen");
    // 1 alone falls short of it: chosen, it doesn't pay, and the activation is taken back (CR 734.1).
    answer(&mut g, &r, Answer::Cards(vec![creatures[0]]));
    assert_taken_back(&mut g, source);
    assert!(creatures.iter().all(|&c| g.state.obj(c).became.is_none()), "nothing was exiled");
}

#[test]
fn an_abilitys_pay_x_life_announces_x_up_to_the_life_there_is_and_pays_it_with_the_mana() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_PAYING_X_LIFE, Zone::BATTLEFIELD);
    add_mana(&mut g, 5);
    g.state.update_player(YOU, |p| p.life = 3);
    // Five mana could pay X = 5, but only 3 life could (CR 119.4, 118.3).
    let r = announce_measured_x(&mut g, source, 3, 2);
    close_window(&mut g, r);
    resolve_all(&mut g);
    // 3 - 2 paid, + 2 gained: the payment was made, not skipped (which would leave 5).
    assert_eq!(g.state.player(YOU).life, 3);
}

#[test]
fn an_abilitys_exile_x_of_one_exiles_the_one_card_chosen() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_EXILING_X_FROM_GRAVEYARD, Zone::BATTLEFIELD);
    let cards: Vec<ObjectId> = (0..2).map(|_| put(&mut g, &MEASURE_1, Zone::graveyard(YOU))).collect();
    let life = g.state.player(YOU).life;
    let r = announce_measured(&mut g, source, (0, 2), "the number of cards you exile", 1);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::ExileToPay, .. }), "the card is chosen as the cost is paid: {:?}", r.kind);
    answer(&mut g, &r, Answer::Cards(vec![cards[1]]));
    resolve_all(&mut g);
    assert!(g.state.obj(cards[1]).became.is_some(), "the one chosen is exiled");
    assert!(g.state.obj(cards[0]).became.is_none());
    assert_eq!(g.state.player(YOU).life, life + 1);
}

#[test]
fn an_abilitys_sacrifice_of_mana_value_zero_still_sacrifices_a_creature_of_mana_value_zero() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let zero = put(&mut g, &MEASURE_0, Zone::BATTLEFIELD);
    // "Sacrifice a creature with mana value X" with X = 0 is still a sacrifice (CR 107.3a, 118.3): of a creature of mana value 0.
    let r = announce_measured(&mut g, source, (0, 0), "the mana value of the permanent you sacrifice", 0);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }), "the creature is chosen: {:?}", r.kind);
    answer(&mut g, &r, Answer::Cards(vec![zero]));
    resolve_all(&mut g);
    assert!(g.state.obj(zero).became.is_some(), "the creature of mana value 0 is sacrificed");
}

#[test]
fn an_abilitys_sacrifice_of_mana_value_x_must_choose_a_creature() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let three = put(&mut g, &MEASURE_3, Zone::BATTLEFIELD);
    let r = announce_measured(&mut g, source, (0, 3), "the mana value of the permanent you sacrifice", 3);
    // "a creature" is one, not up to one (CR 118.3).
    assert!(g.answer(r.id, r.player, Answer::Cards(Vec::new())).is_err(), "no creature is not an answer");
    answer(&mut g, &r, Answer::Cards(vec![three]));
    resolve_all(&mut g);
    assert!(g.state.obj(three).became.is_some());
}

/// A creature a ban on costs forbids to sacrifice (Yasharn, Implacable Earth's kind, CR 101.2, 118.3) is none of what "Sacrifice
/// X creatures" may take: X is announced up to the others (CR 107.3a, 601.2b), and it is not taken as the cost is paid.
#[test]
fn an_abilitys_sacrifice_x_counts_no_creature_a_ban_forbids_it_to_sacrifice() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_X_MEASURED, Zone::BATTLEFIELD);
    let ones: Vec<ObjectId> = (0..2).map(|_| put(&mut g, &MEASURE_1, Zone::BATTLEFIELD)).collect();
    let three = put(&mut g, &MEASURE_3, Zone::BATTLEFIELD);
    put(&mut g, &BANS_MANA_VALUE_3_SACRIFICES, Zone::BATTLEFIELD);
    let life = g.state.player(YOU).life;
    let r = announce_measured(&mut g, source, (0, 2), "the number of permanents you sacrifice", 2);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }), "{:?}", r.kind);
    assert!(g.answer(r.id, r.player, Answer::Cards(vec![ones[0], three])).is_err(), "the creature the ban forbids does not pay");
    answer(&mut g, &r, Answer::Cards(ones.clone()));
    resolve_all(&mut g);
    assert!(ones.iter().all(|&c| g.state.obj(c).became.is_some()) && g.state.obj(three).became.is_none());
    assert_eq!(g.state.player(YOU).life, life + 2);
}

/// "Sacrifice a creature with mana value X" is not announced as the mana value of a creature a ban on costs forbids to sacrifice
/// (CR 101.2, 107.3a, 118.3): only the creatures that may pay it measure X.
#[test]
fn an_abilitys_sacrifice_of_mana_value_x_is_announced_only_up_to_a_creature_it_may_sacrifice() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let one = put(&mut g, &MEASURE_1, Zone::BATTLEFIELD);
    let three = put(&mut g, &MEASURE_3, Zone::BATTLEFIELD);
    put(&mut g, &BANS_MANA_VALUE_3_SACRIFICES, Zone::BATTLEFIELD);
    let life = g.state.player(YOU).life;
    let r = announce_measured(&mut g, source, (0, 1), "the mana value of the permanent you sacrifice", 1);
    answer(&mut g, &r, Answer::Cards(vec![one]));
    resolve_all(&mut g);
    assert!(g.state.obj(one).became.is_some() && g.state.obj(three).became.is_none());
    assert_eq!(g.state.player(YOU).life, life + 1);
}

/// X is announced before the mana abilities of CR 601.2g are activated and the creatures chosen after them (CR 601.2b, 601.2h
/// by way of 602.2b): with a mana ability that puts a creature onto the battlefield, X may be announced past the creatures
/// there are, and paid with the one it made.
#[test]
fn an_abilitys_sacrifice_x_takes_a_creature_a_mana_ability_made_while_its_mana_was_paid() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_SACRIFICING_X_MEASURED_WITH_MANA, Zone::BATTLEFIELD);
    let creature = put(&mut g, &CREATURE_COPIED_FOR_MANA, Zone::BATTLEFIELD);
    let life = g.state.player(YOU).life;
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let r = next(&mut g);
    let RequestKind::PayCosts { announcing: true, most, .. } = &r.kind else { panic!("X is announced as the ability is activated: {:?}", r.kind) };
    assert!(*most >= 2, "past the one creature there is: {most}");
    answer(&mut g, &r, Answer::Announce(2));
    let r = next(&mut g);
    let copy = option_of(&g, &r, creature).expect("the mana ability is offered while the cost is paid");
    answer(&mut g, &r, Answer::Act(Action::of(&copy)));
    let r = next(&mut g);
    let RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. } = &r.kind else { panic!("the creatures are chosen once the mana is paid: {:?}", r.kind) };
    let token = g.state.battlefield().iter().copied().find(|&id| id != creature && g.state.obj(id).card == g.state.obj(creature).card).expect("the copy");
    answer(&mut g, &r, Answer::Cards(vec![creature, token]));
    resolve_all(&mut g);
    assert!(g.state.obj(creature).became.is_some(), "both are sacrificed");
    assert_eq!(g.state.player(YOU).life, life + 2);
}

/// `game` with `YOU`'s opening hand exiled, so that what is in the hand is only what a test puts there.
fn game_with_empty_hand() -> Game {
    let mut g = game();
    for id in g.state.zone(Zone::hand(YOU)).to_vec() {
        g.state.zone_remove(Zone::hand(YOU), id);
        g.state.update_obj(id, |o| o.zone = Zone::exile(YOU));
        g.state.zone_push(Zone::exile(YOU), id);
    }
    g
}

/// The card `card` became by the discard `YOU` made of it (CR 701.9a, 400.7), its characteristics defined (CR 701.9c).
fn discarded_as(g: &Game, card: ObjectId) -> ObjectId {
    let new = g.state.obj(card).became.expect("the card left the hand");
    assert!(g.log.iter().any(|r| matches!(r.event, Event::Discarded { player: YOU, card: c, undefined: false } if c == new)), "it was discarded");
    assert!(g.state.obj(new).zone.is(ZoneKind::Graveyard), "into the graveyard");
    new
}

#[test]
fn an_abilitys_discard_of_mana_value_x_discards_a_card_of_that_mana_value_chosen_from_the_hand() {
    let mut g = game_with_empty_hand();
    let source = put(&mut g, &ABILITY_DISCARDING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let land = put(&mut g, &FILLER, Zone::hand(YOU));
    let one = put(&mut g, &MEASURE_1, Zone::hand(YOU));
    let three = put(&mut g, &MEASURE_3, Zone::hand(YOU));
    let life = g.state.player(YOU).life;
    // Up to the greatest mana value in the hand (CR 107.3a, 601.2b); the card is chosen as the cost is paid (CR 601.2h).
    let r = announce_measured(&mut g, source, (0, 3), "the mana value of the card you discard", 3);
    let RequestKind::ChooseCards { purpose: Purpose::Discard, cards, .. } = &r.kind else { panic!("the card is chosen as the cost is paid: {:?}", r.kind) };
    assert_eq!(cards, &vec![land, one, three], "the hand is shown whole");
    assert!(g.answer(r.id, r.player, Answer::Cards(vec![one])).is_err(), "a card of another mana value does not pay");
    answer(&mut g, &r, Answer::Cards(vec![three]));
    resolve_all(&mut g);
    discarded_as(&g, three);
    assert!(g.state.obj(one).became.is_none() && g.state.obj(land).became.is_none(), "the others stay");
    assert_eq!(g.state.player(YOU).life, life + 3, "the effect reads the X announced");
}

#[test]
fn an_abilitys_discard_of_mana_value_zero_discards_a_land() {
    let mut g = game_with_empty_hand();
    let source = put(&mut g, &ABILITY_DISCARDING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let land = put(&mut g, &FILLER, Zone::hand(YOU));
    let life = g.state.player(YOU).life;
    // A land has no mana cost and mana value 0 (CR 202.3a): X = 0 is still a discard of one card (CR 118.3).
    let r = announce_measured(&mut g, source, (0, 0), "the mana value of the card you discard", 0);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::Discard, .. }), "{:?}", r.kind);
    answer(&mut g, &r, Answer::Cards(vec![land]));
    resolve_all(&mut g);
    discarded_as(&g, land);
    assert_eq!(g.state.player(YOU).life, life);
}

#[test]
fn an_abilitys_discard_of_mana_value_x_reads_an_x_in_a_cards_mana_cost_as_zero() {
    let mut g = game_with_empty_hand();
    let source = put(&mut g, &ABILITY_DISCARDING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let card = put(&mut g, &MEASURE_X_2, Zone::hand(YOU));
    let life = g.state.player(YOU).life;
    // {X}{2} in a hand is mana value 2 (CR 107.3g, 202.3e).
    let r = announce_measured(&mut g, source, (0, 2), "the mana value of the card you discard", 2);
    answer(&mut g, &r, Answer::Cards(vec![card]));
    resolve_all(&mut g);
    discarded_as(&g, card);
    assert_eq!(g.state.player(YOU).life, life + 2);
}

#[test]
fn an_abilitys_discard_of_a_mana_value_no_card_in_hand_has_is_an_announcement_taken_back() {
    let mut g = game_with_empty_hand();
    let source = put(&mut g, &ABILITY_DISCARDING_MANA_VALUE_X, Zone::BATTLEFIELD);
    let one = put(&mut g, &MEASURE_1, Zone::hand(YOU));
    let three = put(&mut g, &MEASURE_3, Zone::hand(YOU));
    // No card has mana value 2, so X of 2 can't be paid (CR 118.3, 734.1).
    announce_measured(&mut g, source, (0, 3), "the mana value of the card you discard", 2);
    assert_taken_back(&mut g, source);
    assert!(g.state.obj(one).became.is_none() && g.state.obj(three).became.is_none(), "nothing was discarded");
}

#[test]
fn an_abilitys_discard_of_mana_value_x_looks_unpayable_with_an_empty_hand() {
    // "a card" is one card at least, whatever X is (CR 118.3): offered either way, it looks payable only with one.
    for in_hand in [false, true] {
        let mut g = game_with_empty_hand();
        let source = put(&mut g, &ABILITY_DISCARDING_MANA_VALUE_X, Zone::BATTLEFIELD);
        if in_hand {
            put(&mut g, &FILLER, Zone::hand(YOU));
        }
        let r = next(&mut g);
        let option = option_of(&g, &r, source).expect("offered whatever it costs");
        assert_eq!(crate::actions::looks(&g, YOU, &option), in_hand, "it looks payable only with a card to discard");
    }
}

#[test]
fn a_discard_paid_before_an_exile_x_from_the_graveyard_lets_the_card_discarded_be_exiled() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_DISCARDING_AND_EXILING_X, Zone::BATTLEFIELD);
    let in_hand = put(&mut g, &MEASURE_1, Zone::hand(YOU));
    let there = put(&mut g, &MEASURE_2, Zone::graveyard(YOU));
    let life = g.state.player(YOU).life;
    // The discard may put a creature card in the graveyard before the exile is paid (CR 601.2h: the costs in any order).
    let r = announce_measured(&mut g, source, (0, 1), "the number of cards you exile", 1);
    let RequestKind::ChooseCostPayment { choices, .. } = &r.kind else { panic!("which cost is paid first is asked: {:?}", r.kind) };
    let kinds: Vec<CostPaymentKind> = choices.iter().map(|c| c.kind).collect();
    assert!(kinds.contains(&CostPaymentKind::Discard) && kinds.contains(&CostPaymentKind::Exile), "a discard and an exile: {kinds:?}");
    assert!(!kinds.contains(&CostPaymentKind::Sacrifice), "nothing is sacrificed: {kinds:?}");
    let r = pay_first(&mut g, r, |choices| choices.iter().position(|c| c.kind == CostPaymentKind::Discard));
    answer(&mut g, &r, Answer::Cards(vec![in_hand]));
    let r = next(&mut g);
    let r = pay_first(&mut g, r, |_| Some(0));
    assert!(matches!(&r.kind, RequestKind::ChooseCards { purpose: Purpose::ExileToPay, .. }), "{:?}", r.kind);
    // The card discarded is a new object in the graveyard (CR 400.7), offered beside the one there was.
    let RequestKind::ChooseCards { cards, .. } = &r.kind else { unreachable!() };
    let discarded = cards.iter().copied().find(|&c| c != there).filter(|_| cards.len() == 2 && cards.contains(&there)).expect("the card discarded may be exiled");
    assert!(g.state.obj(in_hand).became.is_some(), "it was discarded");
    answer(&mut g, &r, Answer::Cards(vec![discarded]));
    resolve_all(&mut g);
    assert!(g.state.obj(discarded).became.is_some(), "the card discarded is exiled");
    assert!(g.state.obj(there).became.is_none(), "the other stays");
    assert_eq!(g.state.player(YOU).life, life + 1);
}

/// An exile from the hand and a measured exile elsewhere take from different places and put nothing in the other's: the
/// order cannot matter, and it is not asked.
fn assert_order_not_asked(def: &'static CardDef, measure_zone: Zone, bounds: (u32, u32), governs: &str) {
    let mut g = game();
    let source = put(&mut g, def, Zone::BATTLEFIELD);
    let in_hand = put(&mut g, &MEASURE_2, Zone::hand(YOU));
    let measured = put(&mut g, &MEASURE_1, measure_zone);
    let r = announce_measured(&mut g, source, bounds, governs, 1);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { .. }), "the cards are chosen, with no question of order: {:?}", r.kind);
    answer_offered(&mut g, &r, &[in_hand, measured]);
    let r = next(&mut g);
    assert!(matches!(&r.kind, RequestKind::ChooseCards { .. }), "{:?}", r.kind);
    answer_offered(&mut g, &r, &[in_hand, measured]);
    resolve_all(&mut g);
    assert!(g.state.obj(in_hand).became.is_some() && g.state.obj(measured).became.is_some(), "both are exiled");
}

#[test]
fn an_exile_from_the_hand_beside_an_exile_x_from_the_graveyard_is_paid_without_asking_the_order() {
    assert_order_not_asked(&ABILITY_EXILING_FROM_HAND_AND_GRAVEYARD_X, Zone::graveyard(YOU), (0, 1), "the number of cards you exile");
}

#[test]
fn an_exile_from_the_hand_beside_an_exile_of_total_mana_value_x_is_paid_without_asking_the_order() {
    assert_order_not_asked(&ABILITY_EXILING_FROM_HAND_AND_TOTAL_X, Zone::BATTLEFIELD, (0, 1), "the total mana value of the permanents you exile");
}

#[test]
fn an_abilitys_pay_x_life_is_announced_up_to_the_life_left_beside_its_other_life() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_PAYING_ONE_AND_X_LIFE, Zone::BATTLEFIELD);
    add_mana(&mut g, 5);
    g.state.update_player(YOU, |p| p.life = 4);
    // 4 life, 1 of it owed besides: X no more than 3 (CR 119.4, 118.3).
    let r = announce_measured_x(&mut g, source, 3, 2);
    close_window(&mut g, r);
    resolve_all(&mut g);
    // 4 - 1 - 2 paid, + 2 gained.
    assert_eq!(g.state.player(YOU).life, 3);
}

#[test]
fn an_abilitys_pay_x_life_with_a_life_tax_it_cannot_pay_beside_is_taken_back() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_PAYING_X_LIFE, Zone::BATTLEFIELD);
    put(&mut g, &ABILITY_LIFE_TAX, Zone::BATTLEFIELD);
    add_mana(&mut g, 5);
    g.state.update_player(YOU, |p| p.life = 4);
    // X = 4 is all the life there is; the 1 life the tax adds to the total (CR 601.2f) can't be paid beside it (CR 119.4),
    // so the activation is taken back (CR 734.1).
    announce_measured_x(&mut g, source, 4, 4);
    assert_taken_back(&mut g, source);
    assert_eq!(g.state.player(YOU).life, 4, "no life was paid");
}

#[test]
fn an_abilitys_pay_x_life_with_a_life_tax_pays_both() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_PAYING_X_LIFE, Zone::BATTLEFIELD);
    put(&mut g, &ABILITY_LIFE_TAX, Zone::BATTLEFIELD);
    add_mana(&mut g, 5);
    g.state.update_player(YOU, |p| p.life = 4);
    let r = announce_measured_x(&mut g, source, 4, 2);
    close_window(&mut g, r);
    resolve_all(&mut g);
    // 4 - 2 - 1 paid, + 2 gained.
    assert_eq!(g.state.player(YOU).life, 3);
}

/// Activates `source` whose X is in its mana cost, checks X may be announced up to `most`, and announces `announce`.
fn announce_measured_x(g: &mut Game, source: ObjectId, most: u32, announce: u32) -> Request {
    let r = next(g);
    let ability = option_of(g, &r, source).expect("the ability is offered");
    answer(g, &r, Answer::Act(Action::of(&ability)));
    let r = next(g);
    match &r.kind {
        RequestKind::PayCosts { announcing: true, most: m, .. } => assert_eq!(*m, most, "X is announced up to the life there is"),
        other => panic!("X is announced as the ability is activated: {other:?}"),
    }
    answer(g, &r, Answer::Announce(announce));
    next(g)
}

/// The forages `YOU` made this turn: one `Event::Foraged` for each way to forage paid (CR 701.61a).
fn forages(g: &Game) -> usize {
    g.history().this_turn().iter().filter(|r| matches!(r.event, Event::Foraged { player: YOU, .. })).count()
}

#[test]
fn a_way_to_forage_paid_for_an_activated_ability_is_one_forage() {
    let mut g = game();
    let source = put(&mut g, &FORAGE_WAY_ABILITY, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let r = next(&mut g);
    let ability = option_of(&g, &r, source).expect("the ability is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&ability)));
    let mut r = next(&mut g);
    while !matches!(r.kind, RequestKind::Priority { .. }) {
        match &r.kind {
            RequestKind::ChooseCostPayment { .. } => answer(&mut g, &r, Answer::CostPayment(0)),
            RequestKind::ChooseModes { .. } => answer(&mut g, &r, Answer::Modes(vec![0])),
            _ => answer_offered(&mut g, &r, &[bear]),
        }
        r = next(&mut g);
    }
    assert!(g.state.obj(bear).became.is_some(), "the Bear is sacrificed to forage");
    assert_eq!(forages(&g), 1);
}

#[test]
fn an_optional_forage_paid_to_cast_a_spell_is_one_forage_and_unpaid_is_none() {
    for pay in [false, true] {
        let mut g = game();
        let spell = put(&mut g, &SPELL_WITH_OPTIONAL_FORAGE, Zone::hand(YOU));
        let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
        let r = next(&mut g);
        let cast = option_of(&g, &r, spell).expect("the spell is offered");
        answer(&mut g, &r, Answer::Act(Action::of(&cast)));
        let r = next(&mut g);
        answer(&mut g, &r, Answer::Modes(vec![u8::from(pay)]));
        let mut r = next(&mut g);
        while !matches!(r.kind, RequestKind::Priority { .. }) {
            match &r.kind {
                RequestKind::ChooseCostPayment { .. } => answer(&mut g, &r, Answer::CostPayment(0)),
                _ => answer_offered(&mut g, &r, &[bear]),
            }
            r = next(&mut g);
        }
        assert_eq!(g.state.obj(bear).became.is_some(), pay);
        assert_eq!(forages(&g), usize::from(pay), "paid: {pay}");
    }
}

/// A cast whose costs come to more parts than a cost holds (`PayParts::MOST`) can't be paid: taken back with nothing paid, never a
/// panic and never paid as less (docs/known-issues.md, KI-129). Its additional cost alone is paid as ever.
#[test]
fn a_cast_whose_costs_join_past_what_a_cost_holds_is_taken_back() {
    for optional in [false, true] {
        let mut g = game();
        let spell = put(&mut g, &SPELL_WITH_OVERFULL_OPTIONAL, Zone::hand(YOU));
        let hand: Vec<ObjectId> = [&BEAR, &DORK, &BEAR].into_iter().map(|def| put(&mut g, def, Zone::hand(YOU))).collect();
        let graveyard: Vec<ObjectId> = [&BEAR, &DORK].into_iter().map(|def| put(&mut g, def, Zone::graveyard(YOU))).collect();
        let r = next(&mut g);
        let cast = option_of(&g, &r, spell).expect("the spell is offered");
        answer(&mut g, &r, Answer::Act(Action::of(&cast)));
        let r = next(&mut g);
        answer(&mut g, &r, Answer::Modes(vec![u8::from(optional)]));
        let mut r = next(&mut g);
        let all: Vec<ObjectId> = hand.iter().chain(&graveyard).copied().collect();
        while !matches!(r.kind, RequestKind::Priority { .. }) {
            match &r.kind {
                RequestKind::ChooseCostPayment { .. } => answer(&mut g, &r, Answer::CostPayment(0)),
                RequestKind::ChooseCards { cards, rule, .. } => {
                    let eligible = rule.among.as_ref().unwrap_or(cards);
                    let pick = all.iter().copied().find(|id| eligible.contains(id));
                    answer(&mut g, &r, Answer::Cards(pick.into_iter().collect()));
                }
                other => panic!("unexpected question {other:?}"),
            }
            r = next(&mut g);
        }
        if optional {
            assert!(g.state.stack.is_empty(), "the cast was taken back");
            assert!(all.iter().all(|&c| g.state.obj(c).became.is_none()), "nothing was paid");
            assert!(option_of(&g, &r, spell).is_some(), "it can be cast again");
        } else {
            assert!(hand.iter().all(|&c| g.state.obj(c).became.is_some()), "the additional cost alone was paid");
        }
    }
}

/// A printed cost joined past what a cost holds is marked (`Cost::overflowed`), never a panic, and no payment pays it.
#[test]
fn a_cost_joined_past_what_a_cost_holds_is_never_paid() {
    assert!(SPELL_WITH_OVERFULL_COST.additional_cost.is_some_and(|c| c.overflowed()));
    let mut g = game();
    let spell = put(&mut g, &SPELL_WITH_OVERFULL_COST, Zone::hand(YOU));
    let mut all: Vec<ObjectId> = [&BEAR, &DORK, &BEAR].into_iter().map(|def| put(&mut g, def, Zone::hand(YOU))).collect();
    all.extend([&BEAR, &DORK].into_iter().map(|def| put(&mut g, def, Zone::graveyard(YOU))));
    let r = next(&mut g);
    let cast = option_of(&g, &r, spell).expect("the spell is offered, whatever its cost");
    answer(&mut g, &r, Answer::Act(Action::of(&cast)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::Priority { .. }), "taken back before anything is asked: {:?}", r.kind);
    assert!(g.state.stack.is_empty(), "the cast was taken back");
    assert!(all.iter().all(|&c| g.state.obj(c).became.is_none()), "nothing was paid");
}

/// Answers each question of cards the payment asks with the one of `wanted` it offers, until the next is another kind of question.
fn answer_each_offered(g: &mut Game, mut r: Request, wanted: &[ObjectId]) -> Request {
    while matches!(r.kind, RequestKind::ChooseCards { .. }) {
        answer_offered(g, &r, wanted);
        r = next(g);
    }
    r
}

#[test]
fn a_mana_ability_of_two_chosen_parts_names_the_first_parts_candidates_and_chooses_each_as_it_is_paid() {
    let mut g = game();
    let source = put(&mut g, &MANA_WITH_TWO_CHOSEN_PARTS, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    let dork = put(&mut g, &DORK, Zone::BATTLEFIELD);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("the mana ability is offered");
    // The option names the candidates of the first part alone, and its activation chooses each part's as it is paid.
    assert_eq!(option.target_candidates, vec![Target::Object(bear)]);
    assert!(option.targets_optional, "two parts that take permanents choose theirs as each is paid");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    assert!(matches!(r.kind, RequestKind::ChooseCards { purpose: Purpose::SacrificeCost, .. }), "the parts are asked as they are paid");
    answer_each_offered(&mut g, r, &[bear, dork]);
    assert!(g.state.obj(bear).became.is_some() && g.state.obj(dork).became.is_some(), "each part took its own permanent");
    assert_eq!(g.state.player(YOU).pool.get(Mana::G), 1);
}

#[test]
fn two_chosen_parts_of_different_kinds_joined_in_one_cost_are_each_paid() {
    // Joined, parts of one kind that say only how many add up; parts of two kinds stay two.
    let joined = discard_cards(1).and(discard_cards(1));
    assert_eq!((joined.parts.iter().count(), joined.parts.discards()), (1, 2));
    let two = Cost::sacrifice(1, is_bear).and(discard_cards(1));
    assert_eq!(two.parts.iter().count(), 2);
    let setup = |card: bool| {
        let mut g = game_with_empty_hand();
        let source = put(&mut g, &ABILITY_SACRIFICING_AND_DISCARDING, Zone::BATTLEFIELD);
        let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
        let card = card.then(|| put(&mut g, &FILLER, Zone::hand(YOU)));
        g.state.see_statics();
        (g, source, bear, card)
    };
    let lit = |g: &mut Game, source: ObjectId| payable_options(&mut cx(g), YOU).iter().any(|o| o.source == Some(source));
    let (mut g, source, _, _) = setup(false);
    next(&mut g);
    assert!(!lit(&mut g, source), "with no card to discard the cost can't be paid (CR 118.3)");
    let (mut g, source, bear, card) = setup(true);
    let card = card.unwrap();
    let r = next(&mut g);
    assert!(lit(&mut g, source), "a Bear and a card pay it");
    let option = option_of(&g, &r, source).expect("it is offered");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    let r = answer_each_offered(&mut g, r, &[bear, card]);
    assert!(matches!(r.kind, RequestKind::Priority { .. }));
    assert!(g.state.obj(bear).became.is_some(), "the Bear was sacrificed");
    assert!(g.state.obj(card).became.is_some(), "the card was discarded");
    resolve_all(&mut g);
    assert_eq!(g.state.player(YOU).life, 23);
}

#[test]
fn a_tapped_permanent_a_tap_part_cannot_take_never_makes_the_order_of_the_parts_a_question() {
    let mut g = game();
    let source = put(&mut g, &ABILITY_TAPPING_AN_ARTIFACT_AND_SACRIFICING, Zone::BATTLEFIELD);
    let trinket = put(&mut g, &TRINKET, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, Zone::BATTLEFIELD);
    // An artifact creature, tapped: the sacrifice may take it, the tap can't (CR 118.3), so the two parts share nothing.
    let steel = put(&mut g, &STEEL_BEAR, Zone::BATTLEFIELD);
    g.state.update_obj(steel, |o| o.tapped = true);
    g.state.see_statics();
    let r = next(&mut g);
    let option = option_of(&g, &r, source).expect("an untapped artifact and a creature pay it");
    answer(&mut g, &r, Answer::Act(Action::of(&option)));
    let r = next(&mut g);
    assert!(!matches!(r.kind, RequestKind::ChooseCostPayment { .. }), "no order is asked of parts whose objects can't overlap");
    let r = answer_each_offered(&mut g, r, &[trinket, steel]);
    assert!(matches!(r.kind, RequestKind::Priority { .. }));
    assert!(g.state.obj(trinket).tapped);
    assert!(g.state.obj(steel).became.is_some(), "the tapped artifact creature was sacrificed");
    assert!(g.state.obj(bear).became.is_none());
}
