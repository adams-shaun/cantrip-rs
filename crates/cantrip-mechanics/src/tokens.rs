//! The tokens the rules define by name (CR 111.10), as the C# `PredefinedTokens` names them.

use cantrip_api::*;
use crate::statics::itself;

/// A 1/1 colorless Thopter artifact creature token with flying (CR 111).
/// Pia, Determined Rebuilder and Retrofitter Foundry create this exact token.
pub static THOPTER: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    ..token!(Thopter)
};

/// "Create a 1/1 colorless Thopter artifact creature token with flying." (CR 111.1): one `THOPTER` under `item`'s
/// controller, the card file listing it in its `EXTRA`. Broadcast Rambler, Pia, Determined Rebuilder, Retrofitter Foundry,
/// Saheeli, Consul of Oversight and Saheeli, Jewel of Avishkar print it.
pub fn create_a_thopter(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &THOPTER, 1)?;
    Ok(())
}

/// The 1/1 colorless Drone artifact creature token with flying and "This token can block only creatures with flying." (CR 111).
/// Pinnacle Emissary and Desculpting Blast create this exact token.
pub static DRONE: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying, Keyword::CanBlockOnlyCreaturesWithFlying]),
    text: "Flying\nThis token can block only creatures with flying.",
    ..token!(Drone)
};

/// A 1/1 colorless Myr artifact creature token (CR 111). Memnarch, the Warden and Myr Battlesphere create this exact token.
pub static MYR: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Myr)
};

/// A 3/3 colorless Illusion artifact creature token (CR 111). Adversary by Algorithm and Hologram Stalker create this exact
/// token.
pub static ILLUSION_3_3_ARTIFACT: CardDef = CardDef {
    colors: Some(ColorSet::NONE),
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..token!(Illusion)
};

/// A colorless 4/3 Spacecraft Illusion artifact creature token with flying (CR 111). U.S.S. Stargazer, Here and There's
/// Picard Maneuver creates this exact token.
pub static SPACECRAFT_ILLUSION: CardDef = CardDef {
    colors: Some(ColorSet::NONE),
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(4),
    toughness: Some(3),
    keywords: Keywords::of(&[Keyword::Flying]),
    ..token!(Spacecraft Illusion)
};

/// A 1/1 colorless Borg artifact creature token (CR 111). Antagonist Incorporator, Assembly Specialist, Locutus of Borg,
/// Conquest Mission and Join the Collective create this exact token.
pub static BORG: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Borg)
};

/// "Create [COUNT] 1/1 colorless Borg artifact creature tokens" (CR 701.7, 111.2): every token is made at once, as one
/// event, under the ability's controller. Assembly Specialist, Tenacious Drone, Type-03 Borg Vessel and Class-4 Tactical
/// Cube print it, with one or two tokens.
pub fn create_borg<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &BORG, COUNT)?;
    Ok(())
}

/// A 1/1 white Tribble creature token with "This token can't block" (CR 111.1, 111.10). Tribble Cluster and Koloth,
/// Tribble Hunter create this exact token.
pub static TRIBBLE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::CantBlock]),
    text: "This token can't block.",
    ..token!(Tribble)
};

/// A Royal Role token (CR 111.10m, 303.7): "a colorless Aura Role enchantment token named Royal with enchant creature and
/// 'Enchanted creature gets +1/+1 and has ward {1}.'" Royal Treatment, Charmed Clothier, Gylwain, Casting Director,
/// Besotted Knight and Redtooth Genealogist make it, attached to a creature (`create_role`).
pub static ROYAL_ROLE: CardDef = CardDef {
    name: "Royal",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura, Subtype::Role]),
    enchant: Some(crate::targets::CREATURE),
    delayed: &[crate::triggers::ward::<1>("Ward {1}")],
    statics: &[
        static_ability(Layer::PtModify, crate::attach::attached_object, crate::statics::plus_pt::<1, 1>, "Enchanted creature gets +1/+1."),
        static_ability(Layer::Ability, crate::attach::attached_object, crate::statics::grant_delayed_ability, "Enchanted creature has ward {1}."),
    ],
    text: "Enchant creature\nEnchanted creature gets +1/+1 and has ward {1}.",
    ..CardDef::BLANK
};

/// A Monster Role token (CR 111.10k, 303.7): "a colorless Aura Role enchantment token named Monster with enchant creature
/// and 'Enchanted creature gets +1/+1 and has trample.'" Monstrous Rage makes it, attached to a creature
/// (`create_role`).
pub static MONSTER_ROLE: CardDef = CardDef {
    name: "Monster",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura, Subtype::Role]),
    enchant: Some(crate::targets::CREATURE),
    statics: &[
        static_ability(Layer::PtModify, crate::attach::attached_object, crate::statics::plus_pt::<1, 1>, "Enchanted creature gets +1/+1."),
        static_ability(Layer::Ability, crate::attach::attached_object, crate::statics::have_trample, "Enchanted creature has trample."),
    ],
    text: "Enchant creature
Enchanted creature gets +1/+1 and has trample.",
    ..CardDef::BLANK
};

/// A Cursed Role token (CR 111.10j, 303.7): "a colorless Aura Role enchantment token named Cursed with enchant creature and
/// 'Enchanted creature has base power and toughness 1/1.'" Cursed Courtier creates it, attached to itself (`create_role`).
pub static CURSED_ROLE: CardDef = CardDef {
    name: "Cursed",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura, Subtype::Role]),
    enchant: Some(crate::targets::CREATURE),
    statics: &[static_ability(Layer::PtSet, crate::attach::attached_object, crate::statics::base_pt::<1, 1>, "Enchanted creature has base power and toughness 1/1.")],
    text: "Enchant creature\nEnchanted creature has base power and toughness 1/1.",
    ..CardDef::BLANK
};

/// "Whenever this creature attacks, scry 1." (CR 701.22, 508.1m), the ability a Sorcerer Role gives (`grant_delayed_ability`).
fn attacks_scry_1(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    crate::effects::scry(g, item, 1)
}

/// A Sorcerer Role token (CR 111.10n, 303.7): "a colorless Aura Role enchantment token named Sorcerer with enchant creature and
/// 'Enchanted creature gets +1/+1 and has "Whenever this creature attacks, scry 1."'" Spellbook Vendor creates it, attached to a creature (`create_role`).
pub static SORCERER_ROLE: CardDef = CardDef {
    name: "Sorcerer",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura, Subtype::Role]),
    enchant: Some(crate::targets::CREATURE),
    delayed: &[triggered(crate::triggers::THIS_ATTACKS, attacks_scry_1, "Whenever this creature attacks, scry 1.")],
    statics: &[
        static_ability(Layer::PtModify, crate::attach::attached_object, crate::statics::plus_pt::<1, 1>, "Enchanted creature gets +1/+1."),
        static_ability(Layer::Ability, crate::attach::attached_object, crate::statics::grant_delayed_ability, "Enchanted creature has \"Whenever this creature attacks, scry 1.\""),
    ],
    text: "Enchant creature\nEnchanted creature gets +1/+1 and has \"Whenever this creature attacks, scry 1.\"",
    ..CardDef::BLANK
};

/// A Wicked Role token (CR 111.10q, 303.7): "a colorless Aura Role enchantment token named Wicked with enchant creature,
/// 'Enchanted creature gets +1/+1,' and 'When this token is put into a graveyard from the battlefield, each opponent loses 1
/// life.'" The trigger looks back at the token as it last existed (CR 603.10a), so its controller is the one whose opponents
/// lose the life. Conceited Witch, Eriette's Whisper, Not Dead After All, Shatter the Oath, Lord Skitter's Blessing, The
/// Witch's Vanity and Twisted Sewer-Witch create it (`create_role`).
pub static WICKED_ROLE: CardDef = CardDef {
    name: "Wicked",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura, Subtype::Role]),
    enchant: Some(crate::targets::CREATURE),
    abilities: &[triggered(
        crate::triggers::THIS_DIES,
        crate::effects::each_opponent_loses_1_life,
        "When this token is put into a graveyard from the battlefield, each opponent loses 1 life.",
    )],
    statics: &[static_ability(Layer::PtModify, crate::attach::attached_object, crate::statics::plus_pt::<1, 1>, "Enchanted creature gets +1/+1.")],
    text: "Enchant creature\nEnchanted creature gets +1/+1.\nWhen this token is put into a graveyard from the battlefield, each opponent loses 1 life.",
    ..CardDef::BLANK
};

/// "If its toughness is 3 or less" (CR 603.4): the creature that attacked, as it is now or as it last was.
fn its_toughness_is_3_or_less(q: &dyn Query, asker: &Asker) -> bool {
    q.chars(asker.source).toughness.is_some_and(|t| t <= 3)
}

/// A Young Hero Role token (CR 111.10r, 303.7): "a colorless Aura Role enchantment token named Young Hero with enchant creature
/// and 'Enchanted creature has "Whenever this creature attacks, if its toughness is 3 or less, put a +1/+1 counter on it."'"
/// Protective Parents creates it, attached to a creature (`create_role`).
pub static YOUNG_HERO_ROLE: CardDef = CardDef {
    name: "Young Hero",
    has_cost: false,
    types: TypeSet::of(&[CardType::Enchantment]),
    subtypes: SubtypeSet::of(&[Subtype::Aura, Subtype::Role]),
    enchant: Some(crate::targets::CREATURE),
    delayed: &[triggered(
        crate::triggers::THIS_ATTACKS,
        crate::effects::plus_one_counter_on_this,
        "Whenever this creature attacks, if its toughness is 3 or less, put a +1/+1 counter on it.",
    )
    .condition(its_toughness_is_3_or_less)],
    statics: &[static_ability(
        Layer::Ability,
        crate::attach::attached_object,
        crate::statics::grant_delayed_ability,
        "Enchanted creature has \"Whenever this creature attacks, if its toughness is 3 or less, put a +1/+1 counter on it.\"",
    )],
    text: "Enchant creature\nEnchanted creature has \"Whenever this creature attacks, if its toughness is 3 or less, put a +1/+1 counter on it.\"",
    ..CardDef::BLANK
};

/// "Create a [Role] token attached to [a creature]" (CR 111.10j-r, 303.7, 303.4): a Role token `role` under `controller`,
/// entering attached to `creature`, which the effect names and does not target; not created if the Role could not
/// enchant it (CR 303.4i). If `controller` already controls a Role on it, the state-based action puts the older one into
/// its owner's graveyard (CR 704.5z). The card file lists `role` in its `EXTRA`. The tokens created.
pub fn create_role(g: &mut dyn Game, role: &'static CardDef, controller: PlayerId, creature: ObjectId) -> Result<Vec<ObjectId>, Suspend> {
    create_roles(g, role, controller, &[creature])
}

/// "For each [creature], create a [Role] token attached to it" (CR 111.10j-r, 303.7, 101.4): `create_role` for each of
/// `creatures`, all created as one instruction, so what watches tokens entering sees one event (CR 603.2c;
/// `Game::create_tokens_attached`). Become Brutes' Monster Role on each target, Twisted Sewer-Witch's on each Rat, and Not
/// Dead After All's on each card of a merged permanent that returns. The tokens created.
pub fn create_roles(g: &mut dyn Game, role: &'static CardDef, controller: PlayerId, creatures: &[ObjectId]) -> Result<Vec<ObjectId>, Suspend> {
    let role = g.card_id(role);
    let tokens: Vec<(CardId, PlayerId, ObjectId)> = creatures.iter().map(|&creature| (role, controller, creature)).collect();
    g.create_tokens_attached(&tokens)
}

fn draw_a_card(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.draw(item.controller, 1);
    Ok(())
}

/// A colorless Clue artifact token with "{2}, Sacrifice this token: Draw a card." (CR 111.10f).
pub static CLUE: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{2}").and(SACRIFICE_THIS), draw_a_card, "{2}, Sacrifice this token: Draw a card.")],
    text: "{2}, Sacrifice this token: Draw a card.",
    ..token!(Clue)
};

/// A colorless Shard enchantment token with "{2}, Sacrifice this token: Scry 1, then draw a card." (CR 111.10e). Niko, Light of Hope creates two.
pub static SHARD: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[ability(cost("{2}").and(SACRIFICE_THIS), crate::effects::scry_then_draw::<1>, "{2}, Sacrifice this token: Scry 1, then draw a card.")],
    text: "{2}, Sacrifice this token: Scry 1, then draw a card.",
    ..token!(Shard)
};

/// A colorless Treasure artifact token with "{T}, Sacrifice this artifact: Add one mana of any color." (CR 111.10a).
pub static TREASURE: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP.and(SACRIFICE_THIS), add_any_color(1), "{T}, Sacrifice this artifact: Add one mana of any color.")],
    text: "{T}, Sacrifice this artifact: Add one mana of any color.",
    ..token!(Treasure)
};

/// Creates a Treasure token (CR 111.10a) under `controller`.
pub fn create_treasure(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &TREASURE, 1, false)?;
    Ok(())
}

/// The Treasures `player` controls, token or not (CR 205.3g: Treasure is an artifact type), through the layers. Smaug the
/// Magnificent counts them and Swashbuckler Extraordinaire sacrifices them.
pub fn treasures_controlled(q: &dyn Query, player: PlayerId) -> Vec<ObjectId> {
    q.permanents_of(player).into_iter().filter(|&id| q.chars(id).has_subtype(Subtype::Treasure)).collect()
}

/// Creates a tapped Treasure token (CR 111.10a) under `controller`. Generous Plunderer and Death to Our Enemies print it.
pub fn create_tapped_treasure(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &TREASURE, 1, true)?;
    Ok(())
}

/// A colorless Powerstone artifact token with "{T}: Add {C}. This mana can't be spent to cast a nonartifact spell."
/// (CR 111.10h, 106.6). Cityscape Leveler, Excavation Explosion, Fallaji Excavation and Thran Spider make it.
pub static POWERSTONE: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add_n(Mana::C, 1).only_for(ManaRestriction::NotNonartifactSpells), "{T}: Add {C}. This mana can't be spent to cast a nonartifact spell.")],
    text: "{T}: Add {C}. This mana can't be spent to cast a nonartifact spell.",
    ..token!(Powerstone)
};

/// Creates a tapped Powerstone token (CR 111.10h) under `controller`: "creates a tapped Powerstone token" as the Brothers'
/// War cards print it (the token itself is not defined as entering tapped).
pub fn create_tapped_powerstone(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &POWERSTONE, 1, true)?;
    Ok(())
}

/// A colorless Blood artifact token with "{1}, {T}, Discard a card, Sacrifice this token: Draw a card." (CR 111.10g).
pub static BLOOD: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{1}, {T}").and(SACRIFICE_THIS).and(discard_cards(1)), draw_a_card, "{1}, {T}, Discard a card, Sacrifice this token: Draw a card.")],
    text: "{1}, {T}, Discard a card, Sacrifice this token: Draw a card.",
    ..token!(Blood)
};

/// Investigate (CR 701.16a): create a Clue token. Used by Thraben Inspector and Tireless Tracker.
pub fn investigate(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &CLUE, 1, false)?;
    Ok(())
}

fn put_plus_one_counter(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Object(creature) = item.target(0) {
        g.add_counters(creature, CounterKind::PlusOne, 1);
    }
    Ok(())
}

/// A colorless Mutagen artifact token with "{1}, {T}, Sacrifice this token: Put a +1/+1 counter on target creature.
/// Activate only as a sorcery." (CR 111.10v). Michelangelo, Weirdness to 11 and Mutagen Man print it.
pub static MUTAGEN: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{1}, {T}").and(SACRIFICE_THIS), put_plus_one_counter, "{1}, {T}, Sacrifice this token: Put a +1/+1 counter on target creature. Activate only as a sorcery.")
        .sorcery_speed()
        .targets(&[crate::targets::CREATURE])],
    text: "{1}, {T}, Sacrifice this token: Put a +1/+1 counter on target creature. Activate only as a sorcery.",
    ..token!(Mutagen)
};

/// A colorless 1/1 Robot artifact creature token. Ravenous Robots, Mouser Attack! and Mouser Foundry create it. It shares its
/// name with the 2/2 Robot, a definition of its own.
pub static ROBOT_1_1: CardDef = CardDef {
    colors: Some(ColorSet::NONE),
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Robot)
};

/// A colorless 1/1 Robot artifact creature token with flying: the 1/1 Robot with the keyword. Spider-Slayer, Hatred Honed and
/// Robotics Mastery create it.
pub static ROBOT_1_1_FLYING: CardDef = CardDef { keywords: Keywords::of(&[Keyword::Flying]), ..ROBOT_1_1 };

/// A colorless 2/2 Robot artifact creature token. Melded Moxite and Pinnacle Starcage create it. It shares its name with
/// the 1/1 Robot, a definition of its own.
pub static ROBOT_2_2: CardDef = CardDef {
    colors: Some(ColorSet::NONE),
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Robot)
};

/// A colorless Map artifact token with "{1}, {T}, Sacrifice this token: Target creature you control explores.
/// Activate only as a sorcery." (CR 111.10s). Fanatical Offering and Seasoned Dungeoneer make it.
pub static MAP: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{1}, {T}").and(SACRIFICE_THIS), crate::effects::target_creature_explores, "{1}, {T}, Sacrifice this token: Target creature you control explores. Activate only as a sorcery.")
        .sorcery_speed()
        .targets(&[crate::targets::CREATURE_YOU_CONTROL])],
    text: "{1}, {T}, Sacrifice this token: Target creature you control explores. Activate only as a sorcery.",
    ..token!(Map)
};

/// Creates a Map token (CR 111.10s) under `controller`.
pub fn create_map(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &MAP, 1, false)?;
    Ok(())
}

/// A colorless Food artifact token with "{2}, {T}, Sacrifice this token: You gain 3 life." (CR 111.10b). Generous Ent
/// and Oko, Thief of Crowns create it.
pub static FOOD: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{2}, {T}").and(SACRIFICE_THIS), crate::effects::gain_three_life, "{2}, {T}, Sacrifice this token: You gain 3 life.")],
    text: "{2}, {T}, Sacrifice this token: You gain 3 life.",
    ..token!(Food)
};

/// Creates a Food token (CR 111.10b) under `controller`.
pub fn create_food(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &FOOD, 1, false)?;
    Ok(())
}

/// "Create a Food token" (CR 111.10b) as an effect: the resolving object's controller makes it. Heroic Feast, Hot Dog Cart, Iroh,
/// Neelix, Scavenger's Talent, Canyon Crawler, Replicator, Gilded Goose, Midnight Snack, Bake into a Pie, Cat Collector, Generous Ent,
/// Spider-Ham and Bumbleflower's Sharepot print it alone.
pub fn create_a_food_token(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create_food(g, item.controller)
}

/// A 2/2 white Samurai creature token with vigilance. The Wandering Emperor's -1 and Experimental Synthesizer's sacrifice
/// ability make it.
pub static SAMURAI: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Vigilance]),
    text: "Vigilance",
    ..token!(Samurai)
};

/// A 1/1 black Snake creature token with deathtouch (CR 111.4). Ophiomancer and Aphelia, Viper Whisperer make it.
pub static SNAKE_DEATHTOUCH: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Deathtouch]),
    text: "Deathtouch",
    ..token!(Snake)
};

/// A 1/1 blue Squid creature token with islandwalk (CR 111.4, 702.14). Chasm Skulker and Coral Barrier make it.
pub static SQUID_ISLANDWALK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Islandwalk]),
    text: "Islandwalk",
    ..token!(Squid)
};

/// A 1/1 blue Faerie Dragon creature token with flying (CR 111.4, 702.9). Feywild Caretaker and Ancient Gold Dragon make it.
pub static FAERIE_DRAGON: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Faerie Dragon)
};

/// A 2/2 white Knight creature token (CR 111.4). Battle Menu and Dion, Bahamut's Dominant make it.
pub static KNIGHT_2_2_WHITE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Knight)
};

/// A 2/2 white Knight creature token with vigilance (CR 111.4). Doom Foretold, Gallant Cavalry, Hopeful Vigil, Valorous Steed and
/// Banish into Fable make it.
pub static KNIGHT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Vigilance]),
    text: "Vigilance",
    ..token!(Knight)
};

/// A 1/1 colorless Shapeshifter creature token with changeling (CR 702.73a). Crib Swap, Personify and Stalactite Dagger make
/// it.
pub static SHAPESHIFTER: CardDef = CardDef {
    colors: Some(ColorSet::NONE),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Changeling]),
    text: "Changeling (This creature is every creature type.)",
    ..token!(Shapeshifter)
};

/// A 2/2 blue Shapeshifter creature token with changeling (CR 702.73a). Maskwood Nexus and The Bears of Littjara make it.
pub static SHAPESHIFTER_2_2_BLUE: CardDef = CardDef { colors: Some(ColorSet::of(Color::Blue)), power: Some(2), toughness: Some(2), ..SHAPESHIFTER };

/// A 1/1 white Monk creature token with prowess. Cori-Steel Cutter's flurry and Monastery Mentor make it.
pub static MONK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[crate::triggers::PROWESS],
    text: "Prowess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)",
    ..token!(Monk)
};

/// A 2/2 red Soldier creature token with firebending 1. Cruel Administrator, Fire Nation Attacks, Fire Nation Occupation and
/// Firebender Ascension make it.
pub static FIREBENDING_SOLDIER: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[crate::firebending::trigger::<1>("Firebending 1 (Whenever this creature attacks, add {R}. This mana lasts until end of combat.)")],
    text: "Firebending 1 (Whenever this creature attacks, add {R}. This mana lasts until end of combat.)",
    ..token!(Soldier)
};

/// A 1/1 red Monk creature token with prowess. Crescent Island Temple and Jaya, Fiery Negotiator make it.
pub static RED_MONK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[crate::triggers::PROWESS],
    text: "Prowess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)",
    ..token!(Monk)
};

/// The 1/1 blue and red Otter creature token with prowess. Ral, Crackling Wit's +1 and Stormchaser's Talent make it.
pub static OTTER: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::Blue).0 | ColorSet::of(Color::Red).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[crate::triggers::PROWESS],
    text: "Prowess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)",
    ..token!(Otter)
};

/// The 0/0 black Phyrexian Germ creature token living weapon makes (CR 702.92a): Nettlecyst, Kaldra Compleat.
pub static GERM: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(0),
    ..token!(Phyrexian Germ)
};

/// The colorless 3/3 Robot Villain artifact creature token named Doombot (CR 111.4): its name is "Doombot", it has no
/// mana cost or color, and its subtypes are Robot and Villain. Castle Doom and Doctor Doom make it.
pub static DOOMBOT: CardDef = CardDef {
    name: "Doombot",
    has_cost: false,
    colors: Some(ColorSet::NONE),
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Robot, Subtype::Villain]),
    power: Some(3),
    toughness: Some(3),
    ..CardDef::BLANK
};

/// A colorless 3/3 Golem artifact creature token. Legion Extruder and Sandstorm Salvager make it.
pub static GOLEM: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..token!(Golem)
};

/// The 1/1 colorless Gnome artifact creature token. Cosmium Kiln and The Golden-Gear Colossus make it.
pub static GNOME: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Gnome)
};

/// The 1/1 red Mercenary creature token with "{T}: Target creature you control gets +1/+0 until end of turn. Activate only as a
/// sorcery." (CR 111.1, 602.5d): the target is chosen as the ability is activated, and may be the token itself. Angelic
/// Sell-Sword, At Knifepoint, Brimstone Roundup, Ertha Jo, Form a Posse, Hellspur Posse Boss, Lassoed by the Law, Mourner's
/// Surprise, Nezumi Linkbreaker, Prickly Pair, Prosperity Tycoon, Rakish Crew, Selvala, Unfortunate Accident, Wanted Griffin
/// and We Ride at Dawn make it.
pub static MERCENARY: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[ability(
        TAP,
        crate::effects::target_creature_gets::<1, 0>,
        "{T}: Target creature you control gets +1/+0 until end of turn. Activate only as a sorcery.",
    )
    .sorcery_speed()
    .targets(&[crate::targets::CREATURE_YOU_CONTROL])],
    text: "{T}: Target creature you control gets +1/+0 until end of turn. Activate only as a sorcery.",
    ..token!(Mercenary)
};

/// "Create a 1/1 red Mercenary creature token with \"{T}: Target creature you control gets +1/+0 until end of turn. Activate
/// only as a sorcery.\"" (CR 111.1): one `MERCENARY` under `item`'s controller, the card file listing it in its `EXTRA`. The
/// sixteen cards that print it (see `MERCENARY`) call it as a whole effect.
pub fn create_a_mercenary(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &MERCENARY, 1)?;
    Ok(())
}

/// A 3/1 red Dinosaur creature token (CR 111.1, 111.4). Bonehoard Dracosaur and Scalestorm Summoner make it (Poetic Ingenuity too).
pub static DINOSAUR: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(1),
    ..token!(Dinosaur)
};

/// A 3/3 green Dinosaur creature token with no abilities (CR 111.1, 111.4). Nurturing Bristleback and Huatli, Poet of Unity (chapter
/// I) and Palani's Hatcher make it. (The ones that also have trample are another token.)
pub static GREEN_DINOSAUR: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..token!(Dinosaur)
};

/// A 3/3 green Dinosaur creature token with trample (CR 111.1, 111.4, 702.19). Regisaur Alpha, Crested Herdcaller, Huatli,
/// Warrior Poet, Thundering Spineback and Raptor Hatchling make it.
pub static GREEN_DINOSAUR_TRAMPLE: CardDef = CardDef {
    keywords: Keywords::of(&[Keyword::Trample]),
    ..GREEN_DINOSAUR
};

/// The 3/2 colorless Vehicle artifact token with crew 1 (CR 111, 301.7, 702.122). Chandra, Spark Hunter and Mu Yanling, Wind Rider
/// make it.
pub static VEHICLE_CREW_1: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    power: Some(3),
    toughness: Some(2),
    abilities: &[crate::crew::crew(1, "Crew 1 (Tap any number of creatures you control with total power 1 or more: This Vehicle becomes an artifact creature until end of turn.)")],
    text: "Crew 1",
    ..token!(Vehicle)
};

/// The 1/1 colorless Pilot creature token: "This token crews Vehicles as though its power were 2 greater." Shorikai,
/// Genesis Engine and Reckoner Bankbuster make it.
pub static PILOT: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::CrewsAsThoughPowerTwoGreater]),
    text: "This token crews Vehicles as though its power were 2 greater.",
    ..token!(Pilot)
};

/// "Create a 1/1 colorless Pilot creature token with \"This token saddles Mounts and crews Vehicles as though its power were 2
/// greater.\"" (CR 111.1): one `PILOT_SADDLES_AND_CREWS` under `item`'s controller, the card file listing it in its
/// `EXTRA`. Defend the Rider and Roadside Assistance print it as a whole effect.
pub fn create_a_pilot(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &PILOT_SADDLES_AND_CREWS, 1)?;
    Ok(())
}

/// The 1/1 colorless Pilot creature token: "This token saddles Mounts and crews Vehicles as though its power were 2
/// greater." Defend the Rider, the Roads lands (Country Roads, Foul Roads, Reef Roads, Rocky Roads, Wild Roads),
/// Roadside Assistance, Back on Track, Cloudspire Coordinator and Valor's Flagship make it.
pub static PILOT_SADDLES_AND_CREWS: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::SaddlesAsThoughPowerTwoGreater, Keyword::CrewsAsThoughPowerTwoGreater]),
    text: "This token saddles Mounts and crews Vehicles as though its power were 2 greater.",
    ..token!(Pilot)
};

/// The 0/0 colorless Construct artifact creature token with "This token gets +1/+1 for each artifact you control". Urza's Saga
/// and Urza, Lord High Artificer make it.
pub static CONSTRUCT: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(0),
    toughness: Some(0),
    statics: &[static_ability(Layer::PtModify, itself, crate::statics::plus_one_plus_one_per_artifact_you_control, "This token gets +1/+1 for each artifact you control.")],
    text: "This token gets +1/+1 for each artifact you control.",
    ..token!(Construct)
};

/// The 0/0 colorless Phyrexian artifact creature an Incubator transforms into (CR 111.10i).
pub static PHYREXIAN: CardDef = CardDef {
    name: "Phyrexian Token",
    has_cost: false,
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Phyrexian]),
    power: Some(0),
    toughness: Some(0),
    ..CardDef::BLANK
};

fn transform_it(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.transform_by(item.object, item)
}

/// The double-faced Incubator artifact token (CR 111.10i, 701.53b): "{2}: Transform this token." Its counters are
/// those it was created with (`incubate`). A user lists this and `PHYREXIAN` in its `EXTRA`.
pub static INCUBATOR: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{2}"), transform_it, "{2}: Transform this token.")],
    back: Some(&PHYREXIAN),
    text: "{2}: Transform this token.",
    ..token!(Incubator)
};

/// Incubate N (CR 701.53a): create an Incubator token with N +1/+1 counters on it. Sunfall and Metamorphosis-style
/// incubators share it.
pub fn incubate(g: &mut dyn Game, controller: PlayerId, n: i32) -> Result<(), Suspend> {
    let incubator = g.card_id(&INCUBATOR);
    // The Incubator is the rule's (CR 701.53a, 111.10i), as are the words of incubate's reminder text (CR 207.2a).
    g.create_tokens_with_counters(incubator, controller, 1, false, &[(CounterKind::PlusOne, n)], Words::NONE)?;
    Ok(())
}

/// "When this token dies, you gain 1 life."
fn gain_a_life(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 1);
    Ok(())
}

/// The 1/1 black and green Pest creature token with "When this token dies, you gain 1 life."
pub static PEST: CardDef = CardDef {
    colors: Some(ColorSet(0b10100)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[triggered(crate::triggers::THIS_DIES, gain_a_life, "When this token dies, you gain 1 life.")],
    text: "When this token dies, you gain 1 life.",
    ..token!(Pest)
};

/// "Whenever you cast a noncreature spell, this token deals 1 damage to each opponent."
fn ping_each_opponent(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    crate::effects::damage_each_opponent(g, item, 1);
    Ok(())
}

/// The 0/1 black Wizard creature token with "Whenever you cast a noncreature spell, this token deals 1 damage to each
/// opponent." Mage Siege (Lindblum, Industrial Regency) and Circle of Power make it.
pub static WIZARD: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(1),
    abilities: &[triggered(crate::triggers::NONCREATURE_SPELL_YOU_CAST, ping_each_opponent, "Whenever you cast a noncreature spell, this token deals 1 damage to each opponent.")],
    text: "Whenever you cast a noncreature spell, this token deals 1 damage to each opponent.",
    ..token!(Wizard)
};

/// "Whenever this token attacks, you gain 1 life."
fn gain_a_life_on_attack(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 1);
    Ok(())
}

/// The 1/1 black and green Pest creature token with "Whenever this token attacks, you gain 1 life." Moseo, Vein's New Dean makes
/// it; the Pest with "When this token dies, you gain 1 life" is `PEST`.
pub static PEST_THAT_GAINS_LIFE_ON_ATTACK: CardDef = CardDef {
    colors: Some(ColorSet(0b10100)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    abilities: &[triggered(crate::triggers::THIS_ATTACKS, gain_a_life_on_attack, "Whenever this token attacks, you gain 1 life.")],
    text: "Whenever this token attacks, you gain 1 life.",
    ..token!(Pest)
};

/// "Create a 1/1 black and green Pest creature token with 'Whenever this token attacks, you gain 1 life.'" (CR 111.1): one
/// `PEST_THAT_GAINS_LIFE_ON_ATTACK` under `item`'s controller, the card file listing it in its `EXTRA`. Essenceknit Scholar, Moseo,
/// Vein's New Dean, Pest Friend and Send in the Pest print it.
pub fn create_a_pest_that_gains_life_on_attack(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &PEST_THAT_GAINS_LIFE_ON_ATTACK, 1)?;
    Ok(())
}

/// A colorless Gold artifact token with "Sacrifice this artifact: Add one mana of any color." (CR 111.10c).
pub static GOLD: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(SACRIFICE_THIS, add_any_color(1), "Sacrifice this artifact: Add one mana of any color.")],
    text: "Sacrifice this artifact: Add one mana of any color.",
    ..token!(Gold)
};

/// A red and green Heartwood artifact token with "{T}: Add {R} or {G}." (CR 111.10x). Aerid Konstrari, Heartwood Crafter, Konstrari Improviser and Hungering Puppetbeast make it.
pub static HEARTWOOD: CardDef = CardDef {
    colors: Some(ColorSet(0b11000)),
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add_one_of(&[Color::Red, Color::Green]), "{T}: Add {R} or {G}.")],
    text: "{T}: Add {R} or {G}.",
    ..token!(Heartwood)
};

/// Creates a Heartwood token under `controller`.
pub fn create_heartwood(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &HEARTWOOD, 1, false)?;
    Ok(())
}

/// Soul Tether, the prepare spell (CR 723) of Heartwood Crafter, Konstrari Improviser and Woodwork Prodigy: not a card, only ever a
/// copy cast from exile (CR 723.3c). "Create a Heartwood token."
pub static SOUL_TETHER: CardDef = CardDef {
    name: "Soul Tether",
    cost: mana("{2}{R/G}"),
    types: TypeSet::of(&[CardType::Sorcery]),
    spell: spell(&[], |g, item| create_heartwood(g, item.controller)),
    text: "Create a Heartwood token. (It's a red and green artifact with \"{T}: Add {R} or {G}.\")",
    ..CardDef::BLANK
};

/// Creates `count` tokens of `def` under `controller` (CR 111.1), untapped: the card file lists `def` in its `EXTRA`. The
/// tokens are created together (CR 101.4). Every card that makes a Soldier, a Servo or a Rebel calls it, as do those that
/// make a token of their own.
pub fn create(g: &mut dyn Game, controller: PlayerId, def: &'static CardDef, count: u32) -> Result<Vec<ObjectId>, Suspend> {
    let def = g.card_id(def);
    g.create_tokens(def, controller, count, false)
}

/// "Create `count` tapped [token]" (CR 111.1, 110.5b): `create`, the tokens entering tapped, their colors and creature
/// types the words of the text making them (CR 612.2a, 612.4). Arnim Zola, Bio-Fanatic, Gisa, the Hellraiser, HYDRA
/// Troopers, Infinite Guideline Station, The Final Days and Zahur, Glory's Past print it.
pub fn create_tapped(g: &mut dyn Game, controller: PlayerId, def: &'static CardDef, count: u32) -> Result<Vec<ObjectId>, Suspend> {
    let def = g.card_id(def);
    g.create_tokens(def, controller, count, true)
}

/// "Create a number of `def` tokens equal to its power" (CR 111.1, 608.2h): the power the source creature has as the ability
/// resolves, or as it last existed on the battlefield if it has left (CR 113.7a, 608.2h); none if that is 0 or less
/// (CR 107.1b). The card file lists `def` in its `EXTRA`. Jacked Rabbit and Threefold Thunderhulk print it.
pub fn create_equal_to_its_power(g: &mut dyn Game, item: &StackItem, def: &'static CardDef) -> Result<(), Suspend> {
    let power = g.chars(item.object).power.unwrap_or(0).max(0) as u32;
    if power > 0 {
        create(g, item.controller, def, power)?;
    }
    Ok(())
}

/// "Each player creates `count` [token]" (CR 111.1, 101.4): `count` tokens of `def` for each player in turn order starting
/// with the active player, each under their own control, all made together as one event so that a trigger on "one or more
/// tokens enter" fires once; a player who has left the game is not "each player" (CR 800.4a). Edge Rover (a Lander), Party
/// Dude (a Food) and Koloth, Tribble Hunter (two Tribbles) print it. The tokens created.
pub fn each_player_creates(g: &mut dyn Game, def: &'static CardDef, count: u32) -> Result<Vec<ObjectId>, Suspend> {
    let def = g.card_id(def);
    let tokens: Vec<(CardId, PlayerId)> =
        g.state().apnap().collect::<Vec<_>>().into_iter().flat_map(|player| std::iter::repeat((def, player)).take(count as usize)).collect();
    g.create_tokens_together(&tokens)
}

/// "Create `count` 2/1 red Klingon Warrior creature tokens with haste" (CR 111.1): the KLINGON token, made together as one
/// event (CR 101.4). Boarding Action, Cha'DIch Investigator, The Duras Sisters and Sins of the Father make it.
pub fn create_klingons(g: &mut dyn Game, controller: PlayerId, count: u32) -> Result<(), Suspend> {
    create(g, controller, &KLINGON, count)?;
    Ok(())
}

/// "create X [tokens], where X is its power" (CR 608.2h, 107.1b): `count` tokens of `def` made together (CR 101.4) under
/// the ability's controller, `count` being the power the object the ability came from had as it last existed on the
/// battlefield - its counters, pumps and everything else it had as it left - and none for a power of 0 or less, since a
/// negative number of tokens is none (CR 107.1b). `tapped` as the card prints it. The tokens are what the card's text says,
/// so a text change of it changes their color words and creature types (CR 612.2a, 612.4). Goldvein Hydra calls it.
pub fn create_equal_to_last_known_power(g: &mut dyn Game, item: &StackItem, def: &'static CardDef, tapped: bool) -> Result<(), Suspend> {
    let power = crate::targets::power_or_last_known(g, item.object);
    if power > 0 {
        let def = g.card_id(def);
        g.create_tokens(def, item.controller, power as u32, tapped)?;
    }
    Ok(())
}

/// "Create a [0/0 token]. Put `n` +1/+1 counters on it" or "create a [0/0 token], then put `n` +1/+1 counters on it" (CR
/// 111.1, 122.1, 608.2c): two instructions, the counters put on every token that was made (a token doubler makes two) all
/// together as one event (CR 101.4). With `n` of 0 nothing is put, and the 0/0 token goes to the graveyard as a state-based
/// action (CR 704.5f). The card file lists `def` in its `EXTRA`. The tokens made. Additive Evolution, Berta, Wise
/// Extrapolator, Emil, Vastlands Roamer, Fractal Anomaly, Fractal Tender and Wild Hypothesis print it with
/// `tokens::FRACTAL`, and Zimone, All-Questioning with Primo, the Indivisible.
pub fn create_with_counters(g: &mut dyn Game, controller: PlayerId, def: &'static CardDef, n: i32) -> Result<Vec<ObjectId>, Suspend> {
    let made = create(g, controller, def, 1)?;
    g.end_sentence();
    if n > 0 {
        let puts: Vec<(ObjectId, CounterKind, i32)> = made.iter().map(|&token| (token, CounterKind::PlusOne, n)).collect();
        g.add_counters_together(&puts);
    }
    Ok(made)
}

/// "Create a Mutagen token" (CR 111.10): as a triggered or spell's effect. Crustacean Commando, Ray Fillet, Michelangelo, Weirdness
/// to 11 and Michelangelo, Mutant BFF print it.
pub fn create_mutagen(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &MUTAGEN, 1)?;
    Ok(())
}

/// "Create `count` [`power`/`toughness`] [token]" for `controller`, the size given as they are made (CR 111.4, 707.2): never
/// a 0/0 for a moment, so what triggers on them entering sees their size; a size of 0 makes a 0/0, and a negative one a
/// token of that negative size (CR 107.1b's exception, 111.3), that state-based actions put into the graveyard unless
/// something raises its toughness above 0 (CR 704.5f). The tokens are what the text of `source` that makes them says (CR 612.4,
/// 612.2a, `Query::token_copy`): a text change of it changes their color words, creature types and the name they take from
/// those types. Created together (CR 101.4). The tokens made. Misty Salon, Unwilling Vessel, Shark Typhoon, Abzan
/// Monument, Skyclave Apparition, Severance Priest (X/X), Urabrask's Forge (X/1), Great Arashin City and Revival of the
/// Ancestors (1/1) print it.
pub fn create_sized(
    g: &mut dyn Game,
    source: ObjectId,
    controller: PlayerId,
    def: &'static CardDef,
    (power, toughness): (i32, i32),
    count: u32,
) -> Result<Vec<ObjectId>, Suspend> {
    let values = sized_values(g, source, def, (power, toughness));
    g.create_token_copies_of(values, controller, count)
}

/// The copiable values of a [`power`/`toughness`] `def` token that `source`'s text makes (`create_sized`), for an effect that
/// gives one such token to each of several players together (`Game::create_token_copies_together`).
pub fn sized_values(g: &mut dyn Game, source: ObjectId, def: &'static CardDef, (power, toughness): (i32, i32)) -> Copiable {
    let card = g.card_id(def);
    g.token_copy(card, source).unwrap_or(Copiable::of(card)).sized(power, toughness)
}

/// Creates `count` tokens of `def` under `controller`, a token whose characteristics a rule defines and no printed text:
/// a predefined token (CR 111.10: a Treasure, a Clue, a Heartwood), a keyword's own (job select's Hero, recruit's Human
/// Soldier, a gift's Fish), or one created by name, whose characteristics are the Oracle card's of that name (CR 111.11:
/// Ginger, Queen of Sweets's Gingerbrute, made of Gingerbrute's own definition). A text change of the text making
/// it changes nothing of it (CR 612.2): its color words and creature types are not that text's, and a keyword's
/// reminder text is no rules text (CR 207.2a). Created together (CR 101.4), `tapped` as given. Only for such tokens: a
/// token whose color or creature type a card's own text names ("create a tapped 2/2 black Zombie creature token") is made
/// with `create` or `create_tapped`, which keep the words of that text (CR 612.2a, 612.4).
pub fn create_by_rule(g: &mut dyn Game, controller: PlayerId, def: &'static CardDef, count: u32, tapped: bool) -> Result<Vec<ObjectId>, Suspend> {
    let def = g.card_id(def);
    // By count, never as a list made here: the core makes the list no longer than a creation makes a player (RX-11).
    g.create_tokens_with_counters(def, controller, count, tapped, &[], Words::NONE)
}

fn fetch_basic_land_tapped(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    crate::lands::search_basic_land_to_battlefield(g, item.controller, item.object, true)
}

/// A colorless Lander artifact token with "{2}, {T}, Sacrifice this token: Search your library for a basic land card, put
/// it onto the battlefield tapped, then shuffle." (CR 111.10u). Biotech Specialist makes it.
pub static LANDER: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(
        cost("{2}").and(TAP).and(SACRIFICE_THIS),
        fetch_basic_land_tapped,
        "{2}, {T}, Sacrifice this token: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
    )],
    text: "{2}, {T}, Sacrifice this token: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
    ..token!(Lander)
};

/// Creates a Lander token (CR 111.10u) under `controller`.
pub fn create_lander(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &LANDER, 1, false)?;
    Ok(())
}

/// Creates a Blood token (CR 111.10g) under `controller`. Bloodtithe Harvester and Ivora, Insatiable Heir make it.
pub fn create_blood(g: &mut dyn Game, controller: PlayerId) -> Result<(), Suspend> {
    create_by_rule(g, controller, &BLOOD, 1, false)?;
    Ok(())
}

/// Gives `player` the emblem `def` (CR 114.2): an object in the command zone that nothing moves. The planeswalker lists
/// `def` in its `EXTRA`. None for a player who has left the game (CR 800.4d). Wrenn and Six and Teferi, Hero of Dominaria make theirs so.
pub fn create_emblem(g: &mut dyn Game, player: PlayerId, def: &'static CardDef) -> Option<ObjectId> {
    let def = g.card_id(def);
    g.create_emblem(def, player)
}

/// `create_emblem` for an emblem whose text says "the chosen type" (CR 607.2d): `subtype`, chosen as the creating ability resolved,
/// is kept on it for its abilities to read (`chosen_type::creatures_you_control_of_chosen_type`). Oko, Shadowmoor Scion makes it.
pub fn create_emblem_choosing_subtype(g: &mut dyn Game, player: PlayerId, def: &'static CardDef, subtype: Subtype) -> Option<ObjectId> {
    let def = g.card_id(def);
    g.create_emblem_choosing_subtype(def, player, subtype)
}

/// `create_emblem` for an emblem whose text names the object that made it (CR 114.2, 400.7): `by`, the ability making it as it
/// resolves (`Query::linked` of the item), is kept on it for its abilities to read (`Query::made_by`).
pub fn create_emblem_made_by(g: &mut dyn Game, player: PlayerId, def: &'static CardDef, by: Linked) -> Option<ObjectId> {
    let def = g.card_id(def);
    g.create_emblem_made_by(def, player, by)
}

/// "As this permanent enters, you get an emblem with ..." (CR 614.12, 114.2), from its `CardDef::enters`: the player it enters
/// under gets `def` as it arrives, kept on the emblem as the permanent it arrives as (`Entering::emblem`, `Query::made_by`). A
/// replacement effect, so a permanent that would have lost its abilities gets none, and none comes of an entry sent
/// elsewhere. The permanent lists `def` in its `EXTRA`. Tibalt, Cosmic Impostor makes his so.
pub fn emblem_as_enters(g: &mut dyn Game, entering: &mut Entering, def: &'static CardDef) {
    entering.emblem = Some(g.card_id(def));
}

/// The 4/4 green Rhino Warrior creature token. Titan of Industry, Vivien on the Hunt, Workshop Warchief, Crash the Party and
/// Killer Service make it.
pub static RHINO_WARRIOR: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    ..token!(Rhino Warrior)
};

/// The 2/2 white Ox creature token. Bovine Intervention and Bruse Tarl, Roving Rancher make it.
pub static OX: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Ox)
};

/// The 1/1 white Ally creature token. Appa, Steadfast Guardian and Iroh, Tea Master make it.
pub static ALLY: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Ally)
};

/// "Create a 1/1 white Ally creature token" as an effect (CR 111.1): one `ALLY` under the controller of the resolving spell or
/// ability. Appa, Invasion Reinforcements, Kyoshi Warriors and Suki, Courageous Rescuer print it.
pub fn create_an_ally(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &ALLY, 1)?;
    Ok(())
}

/// "Create [COUNT] 1/1 red Goblin creature tokens" (CR 701.7, 111.1) as an ability's or spell's whole effect: every token is made
/// at once under the controller of the resolving object, the card file listing `GOBLIN` in its `EXTRA`. Searslicer Goblin and
/// Underfoot Underdogs make one; Frontline Rush and Goblin Surprise two; Goblin Warrens three.
pub fn create_goblins<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &GOBLIN, COUNT)?;
    Ok(())
}

/// "Create X [tokens], where X is the number of [subtype]s you control" (CR 701.7, 608.2h): X is counted as the ability resolves,
/// before any token exists, through the layers, and the tokens are made together (CR 101.4). The subtype is read through the
/// source's words, as the card's text says it (CR 612). The Unbeatable Squirrel Girl (Squirrels) and Krenko, Mob Boss (Goblins)
/// print it.
pub fn create_x_where_x_is_the_number_you_control(g: &mut dyn Game, item: &StackItem, def: &'static CardDef, subtype: Subtype) -> Result<(), Suspend> {
    let subtype = g.words(item.object).subtype(subtype);
    let x = crate::permanents_with_subtype_you_control(g, item.controller, subtype) as u32;
    create(g, item.controller, def, x)?;
    Ok(())
}

/// The 1/1 red Goblin creature token. Frontline Rush and Den of the Bugbear make it.
pub static GOBLIN: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Goblin)
};

/// The 1/1 black and red Goblin creature token (CR 111.4). Elder Auntie and Sourbread Auntie make it.
pub static BLACK_RED_GOBLIN: CardDef = CardDef {
    // Black (bit 2) and red (bit 3).
    colors: Some(ColorSet(0b01100)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Goblin)
};

/// The 1/1 red Phyrexian Goblin creature token. Charforger, Chimney Rabble and Gleeful Demolition make it.
pub static PHYREXIAN_GOBLIN: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Phyrexian Goblin)
};

/// The 2/2 black Zombie creature token (CR 111.1, 111.4). Liliana, Dreadhorde General and Cryptcaller Chariot make it.
pub static ZOMBIE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Zombie)
};

/// The 2/2 blue and black Zombie Rogue creature token (CR 111.1, 111.4). Geralf, the Fleshwright and Outlaw Stitcher make it.
pub static ZOMBIE_ROGUE: CardDef = CardDef {
    // Blue (bit 1) and black (bit 2).
    colors: Some(ColorSet(0b00110)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Zombie Rogue)
};

/// The 2/2 black Zombie Druid creature token (CR 111.1, 111.4). Essence Anchor, Adorned Crocodile, Sultai Monument, Teval's
/// Judgment, Teval, the Balanced Scale, The Sibsig Ceremony and Welcome the Dead make it.
pub static ZOMBIE_DRUID: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Zombie Druid)
};

/// The 1/1 green and white Citizen creature token (CR 111.4). Grand Crescendo and Rakish Revelers make it.
pub static CITIZEN: CardDef = CardDef {
    // White (bit 0) and green (bit 4).
    colors: Some(ColorSet(0b10001)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Citizen)
};

/// The 1/1 green and white Kithkin creature token. Clachan Festival and Kinbinding make it.
pub static KITHKIN: CardDef = CardDef {
    colors: Some(ColorSet(0b10001)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Kithkin)
};

/// The 1/1 colorless Hero creature token. Job select (Astrologian's Planisphere, Dark Knight's Greatsword, Samurai's Katana)
/// and Aerith Rescue Mission make it.
pub static HERO_1_1_COLORLESS: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Hero)
};

/// The 3/2 white Hero creature token with vigilance. Pet Avengers and Borough Backup make it.
pub static HERO_3_2_WHITE_VIGILANCE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Vigilance]),
    text: "Vigilance",
    ..token!(Hero)
};

/// The 2/1 black Villain creature token with menace. Agents of HYDRA, Arnim Zola, Bio-Fanatic, HYDRA Troopers, Madame Masque
/// and Construct a Cosmic Cube make it.
pub static VILLAIN_2_1_BLACK_MENACE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Menace]),
    text: "Menace",
    ..token!(Villain)
};

/// The 3/3 black Wraith creature token with menace. In the Darkness Bind Them and Lord of the Nazgûl make it.
pub static WRAITH_3_3_BLACK_MENACE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    keywords: Keywords::of(&[Keyword::Menace]),
    text: "Menace",
    ..token!(Wraith)
};

/// The 0/4 colorless Wall creature token with defender. Doctor Spectrum, Super-Skrull, The Fantastic Four, Wall Off and
/// Invisible Woman, Sue Storm make it.
pub static WALL_0_4_DEFENDER: CardDef = CardDef {
    colors: Some(ColorSet::NONE),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(4),
    keywords: Keywords::of(&[Keyword::Defender]),
    text: "Defender",
    ..token!(Wall)
};

/// The 1/1 white Soldier creature token. Hero of Bladehold, Elspeth, Storm Slayer and Torsten, Founder of Benalia make
/// it. (Third Path Iconoclast's is an artifact Soldier of the same name.)
pub static SOLDIER: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Soldier)
};

/// The 2/2 white Soldier creature token. Teeming Dragonstorm and Riling Dawnbreaker's omen, Signaling Roar, make it.
pub static SOLDIER_2_2: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Soldier)
};

/// The X/X green Elemental creature token (CR 111.4): the generic definition, 0/0, its size given as it is made with
/// `create_sized` (CR 707.2), so it is never a 0/0 for a moment. Dance of the Tumbleweeds and Tumbleweed Rising make it,
/// as do Budoka Gardener, Marath, Will of the Wild and Seed Guardian.
pub static ELEMENTAL_X_X_GREEN: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(0),
    ..token!(Elemental)
};

/// The 5/5 green Elephant creature token. Mammoth Bellow, Roar of Endless Song and Temur Monument make it.
pub static ELEPHANT_5_5: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(5),
    toughness: Some(5),
    ..token!(Elephant)
};

/// The 3/3 green Elk creature token. Oko, Lorwyn Liege and Oko, the Ringleader make it.
pub static ELK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..token!(Elk)
};

/// "Create `COUNT` 3/3 green Elk creature tokens" as an effect (CR 111.1): `ELK`s under the controller of the resolving spell or
/// ability. Oko, Lorwyn Liege (two) and Oko, the Ringleader (one) print it.
pub fn create_elks<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &ELK, COUNT)?;
    Ok(())
}

/// The 3/3 green Elephant creature token. Autarch Mammoth and March of the World Ooze make it.
pub static ELEPHANT_3_3: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..token!(Elephant)
};

/// "Create a 3/3 green Elephant creature token" as an effect (CR 111.1): one `ELEPHANT_3_3` under the controller of the
/// resolving spell or ability. Autarch Mammoth and March of the World Ooze print it.
pub fn create_a_3_3_elephant(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &ELEPHANT_3_3, 1)?;
    Ok(())
}

/// The 10/10 colorless Eldrazi creature token. Idol of Oblivion, Desolation Twin and Ulamog's Dreadsire make it.
pub static ELDRAZI_10_10: CardDef = CardDef {
    colors: Some(ColorSet::NONE),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(10),
    toughness: Some(10),
    ..token!(Eldrazi)
};

/// The 0/1 colorless Eldrazi Spawn creature token with "Sacrifice this token: Add {C}." (CR 111.4, 605.1a). Malevolent Rumble and
/// Glaring Fleshraker make it.
pub static ELDRAZI_SPAWN: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(1),
    abilities: &[mana_ability(SACRIFICE_THIS, add(Mana::C), "Sacrifice this token: Add {C}.")],
    text: "Sacrifice this token: Add {C}.",
    ..token!(Eldrazi Spawn)
};

/// "Create a 0/1 colorless Eldrazi Spawn creature token with "Sacrifice this token: Add {C}."" as the whole effect of an
/// ability (CR 111.1): one `ELDRAZI_SPAWN` under `item`'s controller, the card file listing it in its `EXTRA`. Glaring
/// Fleshraker, Nest Invader, Idol of False Gods and Propagator Drone print it.
pub fn create_an_eldrazi_spawn(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &ELDRAZI_SPAWN, 1)?;
    Ok(())
}

/// The 2/2 red Mutant creature token. Jennika, Bad Apple Big Sister, Mighty Mutanimals, Sally Pride, Slash, Turtle Blimp, Wooden
/// Cane, Old Hob and Splinter & Leo make it.
pub static MUTANT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Mutant)
};

/// The 1/1 black Ninja creature token. Dark Leo & Shredder, Endless Foot Assault, Foot Chopper, Foot Mystic and Uneasy Alliance make it.
pub static NINJA: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Ninja)
};

/// "Create a 2/2 red Mutant creature token" as an effect (CR 111.1): one `MUTANT` under the controller of the resolving
/// spell or ability. Jennika, Bad Apple Big Sister and Mighty Mutanimals print it.
pub fn create_a_mutant(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &MUTANT, 1)?;
    Ok(())
}

/// The 1/1 green Insect creature token. Ant-Man, Colony Commander, The Astonishing Ant-Man and Springheart Nantuko make it.
pub static INSECT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Insect)
};

/// The 1/1 black and green Insect creature token with flying (CR 111.4, 205.3m). The Swarmweaver and Infestation Sage make it.
pub static INSECT_BLACK_GREEN_FLYING: CardDef = CardDef {
    // Black and green: bits 2 and 4 of W, U, B, R, G.
    colors: Some(ColorSet(0b10100)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    ..token!(Insect)
};

/// "Create [COUNT] 1/1 black and green Insect creature tokens with flying" (CR 111.1): every token is made at once, under the
/// ability's controller, the card file listing `INSECT_BLACK_GREEN_FLYING` in its `EXTRA`. Infestation Sage makes one; The Swarmweaver
/// makes two.
pub fn create_black_green_insects<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &INSECT_BLACK_GREEN_FLYING, COUNT)?;
    Ok(())
}

/// The 4/4 white Angel creature token with flying and vigilance. Resplendent Angel and Parhelion II make it.
pub static ANGEL: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    keywords: Keywords::of(&[Keyword::Flying, Keyword::Vigilance]),
    ..token!(Angel)
};

/// The 4/4 white Angel creature token with flying (CR 111.4), no vigilance: it shares its name with [`ANGEL`]. Ob Nixilis, the
/// Ascended and Court of Grace make it.
pub static WHITE_FLYING_ANGEL: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    keywords: Keywords::of(&[Keyword::Flying]),
    ..token!(Angel)
};

/// The 2/1 green Spider creature token with reach. Spiders-Man, Heroic Horde and Peter Parker make it.
pub static SPIDER: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Reach]),
    ..token!(Spider)
};

/// The 2/2 green Spider creature token with reach. Twitching Doll makes it.
pub static SPIDER_2_2: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Reach]),
    ..token!(Spider)
};

/// The 1/2 green Spider creature token with reach. Arasta of the Endless Web, Brood Weaver and Twin-Silk Spider make it.
pub static SPIDER_1_2: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Reach]),
    ..token!(Spider)
};

/// The 1/1 green and white Human Citizen creature token. Silk, Web Weaver and News Helicopter make it.
pub static HUMAN_CITIZEN: CardDef = CardDef {
    colors: Some(ColorSet(0b10001)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Human Citizen)
};

/// The 1/1 white Human creature token. Adeline, Resplendent Cathar and Castle Ardenvale make it.
pub static HUMAN: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Human)
};

/// The 1/1 white Halfling creature token (CR 111.4). Farmer Cotton, Field-Tested Frying Pan, Of Herbs and Stewed Rabbit and
/// Saradoc, Master of Buckland make it.
pub static HALFLING: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Halfling)
};

/// A 2/2 red Dwarf creature token (CR 111). Fíli the Pathfinder, The Lonely Mountain, An Unexpected Party and Dwarven
/// Shortsword create this exact token.
pub static DWARF: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Dwarf)
};

/// A 1/1 white Cat creature token (CR 111). Ocelot Pride and Arahbo, the First Fang create this exact token.
pub static CAT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Cat)
};

/// "Create [COUNT] 1/1 white Cat creature tokens with lifelink" (CR 701.7, 111.1): every token is made at once, as one event,
/// under the ability's controller, the card file listing `CAT_LIFELINK` in its `EXTRA`. Basri, Tomorrow's Champion makes one;
/// Cubwarden and Regal Caracal make two.
pub fn create_lifelink_cats<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &CAT_LIFELINK, COUNT)?;
    Ok(())
}

/// A 1/1 white Cat creature token with lifelink (CR 111). Cubwarden, Basri, Tomorrow's Champion and Liberated Livestock
/// create this exact token.
pub static CAT_LIFELINK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Lifelink]),
    ..token!(Cat)
};

/// A 1/1 white Vampire creature token with lifelink (CR 111). Preacher of the Schism and Charismatic Conqueror create this exact
/// token (Legion's Landing, Martyr of Dusk, Mavren Fein, Paladin of the Bloodstained and Squire's Devotion print it too).
pub static VAMPIRE_LIFELINK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Lifelink]),
    ..token!(Vampire)
};

/// A 1/1 white and black Vampire creature token with lifelink (CR 111). Edgar Markov's Coffin and Glass-Cast Heart create this
/// exact token. It shares its name with the white-only [`VAMPIRE_LIFELINK`] but is another token definition.
pub static VAMPIRE_WHITE_BLACK_LIFELINK: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::White).0 | ColorSet::of(Color::Black).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Lifelink]),
    ..token!(Vampire)
};

/// A 2/2 black Vampire creature token with flying (CR 111). Bloodline Keeper and Sorin, Solemn Visitor create this exact token. It
/// shares its name with the 1/1 white [`VAMPIRE_LIFELINK`].
pub static VAMPIRE_FLYING_2_2: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Vampire)
};

/// "Create a 2/2 black Vampire creature token with flying" (CR 111.1, 701.7) as an ability's whole effect: one `VAMPIRE_FLYING_2_2`
/// under the ability's controller, the card file listing it in its `EXTRA`. Bloodline Keeper (both faces' {T} abilities) and Sorin, Solemn
/// Visitor (its -2) print it.
pub fn create_a_vampire_2_2_with_flying(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &VAMPIRE_FLYING_2_2, 1)?;
    Ok(())
}

/// A 1/2 white Moogle creature token with lifelink (CR 111). Moogles' Valor and Mog, Moogle Warrior create this exact token.
pub static MOOGLE_1_2_LIFELINK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Lifelink]),
    ..token!(Moogle)
};

/// The colorless Equipment artifact token named Axe, "Equipped creature gets +1/+0" and equip {2}: its name is "Axe"
/// (CR 111.4), it has no mana cost or color, and its subtype is Equipment (CR 301.5). Dáin Ironfoot and Iron Hills
/// Blacksmith create this exact token.
pub static AXE: CardDef = CardDef {
    name: "Axe",
    has_cost: false,
    types: TypeSet::of(&[CardType::Artifact]),
    subtypes: SubtypeSet::of(&[Subtype::Equipment]),
    abilities: &[crate::attach::equip(mana("{2}"), "Equip {2}")],
    statics: &[static_ability(Layer::PtModify, crate::attach::attached_object, crate::statics::plus_pt::<1, 0>, "Equipped creature gets +1/+0.")],
    text: "Equipped creature gets +1/+0.\nEquip {2}",
    ..CardDef::BLANK
};

/// The 1/1 white Human Soldier creature token. Cosmogrand Zenith makes it, and recruit (CR 701.70a: The Queen of Dale) does.
pub static HUMAN_SOLDIER: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Human Soldier)
};

/// The 1/1 green Forest Dryad land creature token (CR 111, 305.6: its Forest subtype gives it "{T}: Add {G}"). Autumn Willow,
/// Harmony, Awaken the Woods, Jyoti, Moag Ancient and Staff of Titania create this exact token.
pub static FOREST_DRYAD: CardDef = CardDef {
    text: "(This creature is affected by summoning sickness, and it has \"{T}: Add {G}.\")",
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Land, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Forest Dryad)
};

/// The 2/2 red Rebel creature token. Glimmer Lens and Otharri, Suns' Glory make it.
pub static REBEL: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Rebel)
};

/// "Create a 1/1 colorless Servo artifact creature token." (CR 111.1) as an ability's whole effect: one `SERVO` under `item`'s
/// controller (the ability's controller, as it resolves, CR 603.3a), the card file listing it in its `EXTRA`. Nesting Bot,
/// Retrofitter Foundry and Saheeli, Sublime Artificer print it.
pub fn create_a_servo(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &SERVO, 1)?;
    Ok(())
}

/// The 1/1 colorless Servo artifact creature token. Nesting Bot, Retrofitter Foundry and Saheeli, Sublime Artificer make it.
pub static SERVO: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Servo)
};

/// The 2/2 green Wolf creature token (CR 111.4). Chief Warg's Company and Head of the Hunt make it.
pub static WOLF: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Wolf)
};

/// The 1/1 green Squirrel creature token (CR 111.4). Comet, Stellar Pup and The Unbeatable Squirrel Girl make it.
pub static SQUIRREL: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Squirrel)
};

/// The 1/1 black Snail creature token (CR 111.4). Wick, the Whorled Mind makes it.
pub static SNAIL: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Snail)
};

/// A 1/1 blue Fish creature token (CR 702.174f). Into the Flood Maw's gift makes it, tapped.
pub static FISH: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Fish)
};

/// "Create a 1/1 blue Fish creature token." (CR 111.1): one `FISH` under `item`'s controller, the card file listing it in its `EXTRA`.
/// Knightfisher, Fountainport and Fishing Pole print it.
pub fn create_a_fish(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &FISH, 1)?;
    Ok(())
}

/// An 8/8 blue Octopus creature token (CR 702.174i). "Gift an Octopus" makes it.
pub static OCTOPUS: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(8),
    toughness: Some(8),
    ..token!(Octopus)
};

/// A 3/3 green Beast creature token. Garruk Wildspeaker and Thragtusk make it.
pub static BEAST_3_3: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..token!(Beast)
};

/// "Create a 3/3 green Beast creature token" as an effect (CR 111.1): one `BEAST_3_3` under the controller of the resolving
/// ability. Elder Gargaroth and Primeval Bounty print it.
pub fn create_a_3_3_beast(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &BEAST_3_3, 1)?;
    Ok(())
}

/// The 3/3 green Frog Lizard creature token (CR 111.1, 111.4). Rapid Hybridization and Incubation // Incongruity make it.
pub static FROG_LIZARD: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    ..token!(Frog Lizard)
};

/// A 4/4 green Beast creature token. Baloth Prime and Rampaging Baloths make it.
pub static BEAST_4_4: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    ..token!(Beast)
};

/// A 4/4 green Beast creature token with trample. Garruk, Curse Breaker and Garruk, Veiled Butcher make it.
pub static BEAST_4_4_TRAMPLE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    keywords: Keywords::of(&[Keyword::Trample]),
    ..token!(Beast)
};

/// A 1/1 white Rabbit creature token. Jacked Rabbit and Hop to It make it.
pub static RABBIT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Rabbit)
};

/// The 2/2 colorless Wizard Soldier creature token named Cadet (CR 111.4). Ajani Unrelenting, Stingerquill Charm and
/// Ingris Stingerquill make it.
pub static CADET: CardDef = CardDef {
    name: "Cadet",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Wizard, Subtype::Soldier]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

/// A 1/1 black Bat creature token with flying. Sanguine Evangelist and Aclazotz, Deepest Betrayal make it.
pub static BAT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    ..token!(Bat)
};

/// The 1/1 black Rat creature token (CR 111.1). Rat King, Verminister and Revenge of the Rats make it; the card file lists it
/// in its `EXTRA`.
pub static RAT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Rat)
};

/// "Create [COUNT] 1/1 black Rat creature tokens with 'This token can't block.'" (CR 701.7, 111.1, 509.1b) as an ability's or spell's
/// whole effect: every token is made at once under the controller of the resolving object, the card file listing `RAT_CANT_BLOCK` in
/// its `EXTRA`. Lord Skitter, Sewer King makes one; Redcap Gutter-Dweller two.
pub fn create_rats_that_cant_block<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &RAT_CANT_BLOCK, COUNT)?;
    Ok(())
}

/// The 1/1 black Rat creature token with "This token can't block." (CR 111.1, 509.1b). Song of Totentanz and Lord Skitter,
/// Sewer King make it; the card file lists it in its `EXTRA`.
pub static RAT_CANT_BLOCK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::CantBlock]),
    text: "This token can't block.",
    ..token!(Rat)
};

/// "Create [COUNT] 1/1 black Fungus creature tokens with 'This token can't block.'" (CR 701.7, 111.1, 509.1b) as an ability's or
/// spell's whole effect: every token is made at once under the controller of the resolving object, the card file listing
/// `FUNGUS_CANT_BLOCK` in its `EXTRA`. Broodrage Mycoid makes one; Synapse Necromage two.
pub fn create_fungi_that_cant_block<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &FUNGUS_CANT_BLOCK, COUNT)?;
    Ok(())
}

/// The 1/1 black Fungus creature token with "This token can't block." (CR 111.1, 509.1b). Broodrage Mycoid and Synapse Necromage
/// make it; the card file lists it in its `EXTRA`.
pub static FUNGUS_CANT_BLOCK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::CantBlock]),
    text: "This token can't block.",
    ..token!(Fungus)
};

/// The 1/1 colorless Phyrexian Mite artifact creature token with toxic 1 and "This token can't block." (CR 111.1, 702.164a,
/// 509.1b). Mirrex, Mite Overseer, Skrelv's Hive, Infested Fleshcutter, Crawling Chorus, Stinging Hivemaster and
/// Indoctrination Attendant make it; the card file lists it in its `EXTRA`.
pub static PHYREXIAN_MITE: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::CantBlock]),
    toxic: 1,
    text: "Toxic 1 (Players dealt combat damage by this creature also get a poison counter.)\nThis token can't block.",
    ..token!(Phyrexian Mite)
};

/// "This token can't block or be blocked by non-Spirit creatures" (CR 509.1b): of any possible block it is in, the other
/// creature must be a Spirit, read through the token's words (CR 612).
fn spirit_blocking(q: &dyn Query, source: ObjectId, blocker: ObjectId, attacker: ObjectId) -> bool {
    if source != blocker && source != attacker {
        return true;
    }
    let other = if source == blocker { attacker } else { blocker };
    q.chars(other).has_subtype(q.words(source).subtype(Subtype::Spirit))
}

/// The 1/1 colorless Spirit creature token with "This token can't block or be blocked by non-Spirit creatures." Wan Shi
/// Tong, All-Knowing and Realm of Koh make it.
pub static SPIRIT: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    block_rules: &[spirit_blocking],
    text: "This token can't block or be blocked by non-Spirit creatures.",
    ..token!(Spirit)
};

/// The 1/1 white Spirit creature token with flying. Lingering Souls, Occult Epiphany, Staff of the Storyteller and Doomed
/// Traveler make it. It shares its name with the colorless [`SPIRIT`].
pub static WHITE_FLYING_SPIRIT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Spirit)
};

/// The 1/1 white and black Spirit creature token with flying. Soul Search, Teysa, Opulent Oligarch and Kaya, Spirits' Justice make
/// it. It shares its name with the white [`WHITE_FLYING_SPIRIT`].
pub static WHITE_BLACK_FLYING_SPIRIT: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::White).0 | ColorSet::of(Color::Black).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Spirit)
};

/// The X/X blue Spirit creature token with flying, its size given as it is made (`create_sized`). Unwilling Vessel and Misty
/// Salon make it.
pub static BLUE_FLYING_SPIRIT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(0),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Spirit)
};

/// The 2/2 white Spirit creature token with flying (CR 111.4). Phantom Interference, Wrangler of the Damned and Obscura
/// Ascendancy make it. It shares its name with the 1/1 [`WHITE_FLYING_SPIRIT`].
pub static WHITE_FLYING_SPIRIT_2_2: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Spirit)
};

/// "Create a 1/1 white Spirit creature token with flying" (CR 111.1) for the ability's controller, as the body of a spell or
/// ability, the controller being the one it has as it resolves (a leaves-the-battlefield trigger: as the creature left, CR 603.10a):
/// the card file lists `tokens::WHITE_FLYING_SPIRIT` in its `EXTRA`. Bishop of Wings, Doomed Traveler, Kykar, Zephyr
/// Awakener and Staff of the Storyteller print it.
pub fn create_a_white_flying_spirit(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &WHITE_FLYING_SPIRIT, 1)?;
    Ok(())
}

/// The 1/1 white Bird creature token with flying. Wingblade Disciple, Seller of Songbirds, Emeria Angel and Aether Channeler
/// make it.
pub static BIRD: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Bird)
};

/// The 2/2 blue Bird creature token with flying. Swan Song, Strix Serenade, Radagast, Wizard of Wilds and Song of Eärendil
/// make it. It shares its name with the 1/1 white [`BIRD`].
pub static BLUE_BIRD: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Bird)
};

/// The 1/1 white and black Inkling creature token with flying. Emeritus of Truce, Eager Glyphmage, Informed Inkwright and
/// Harsh Annotation make it.
pub static INKLING: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::White).0 | ColorSet::of(Color::Black).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Inkling)
};

/// The 2/1 white and black Inkling creature token with flying. Inkshield, Inkling Summoning, Umbral Juke, Fain, the Broker and
/// Dramatic Finale make it. It shares its name with the 1/1 [`INKLING`].
pub static INKLING_2_1: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::White).0 | ColorSet::of(Color::Black).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Inkling)
};

/// The 1/1 blue Faerie creature token with flying. Faebloom Trick, Troi, Winging It, Mischievous Mystic and others make it.
pub static FAERIE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Faerie)
};

/// "Create a 1/1 blue Faerie creature token with flying." (CR 111.1): one `FAERIE` under `item`'s controller, the card file
/// listing it in its `EXTRA`. Troi, Winging It and Mischievous Mystic print it.
pub fn create_a_faerie(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &FAERIE, 1)?;
    Ok(())
}

/// The 1/1 blue Faerie creature token with flying and "This token can block only creatures with flying." (CR 111, 702.9). Faerie
/// Slumber Party and Into the Fae Court create this exact token.
pub static FAERIE_THAT_BLOCKS_ONLY_FLIERS: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying, Keyword::CanBlockOnlyCreaturesWithFlying]),
    text: "Flying\nThis token can block only creatures with flying.",
    ..token!(Faerie)
};

/// The 1/1 blue and black Faerie creature token with flying. Pestered Wellguard and Glen Elendra's Answer make it.
pub static FAERIE_BLUE_BLACK: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::Blue).0 | ColorSet::of(Color::Black).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Faerie)
};

/// The 1/1 black Faerie Rogue creature token with flying (CR 111.1, 111.4). Bitterblossom, Alela, Cunning Conqueror and
/// Violet Pall make it.
pub static FAERIE_ROGUE: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Faerie Rogue)
};

/// The 1/1 blue Merfolk creature token. Namora, the Sea Queen, Namor, the Sub-Mariner and A Killer Among Us make it.
pub static MERFOLK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Blue)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Merfolk)
};

/// The 1/1 white and blue Merfolk creature token. Silvergill Mentor and Wanderwine Farewell make it.
pub static MERFOLK_WHITE_BLUE: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::White).0 | ColorSet::of(Color::Blue).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Merfolk)
};

/// The 2/2 red and white Spirit creature token. Antiquities on the Loose and Group Project make it.
pub static SPIRIT_2_2_RED_WHITE: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::Red).0 | ColorSet::of(Color::White).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Spirit)
};

/// The 1/1 red and white Soldier creature token with haste (CR 111.1, 111.4). Caesar, Legion's Emperor, Assemble the Legion,
/// Blaze Commando and Sunhome Guildmage make it.
pub static SOLDIER_RED_WHITE_HASTE: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::Red).0 | ColorSet::of(Color::White).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Haste]),
    text: "Haste",
    ..token!(Soldier)
};

/// "Create a Treasure token" as an effect (CR 111.10a): one Treasure under the controller of the resolving spell or ability. Bejeweled
/// Warg, Fable of the Mirror-Breaker's Reflection, Fountainport, Magda, Brazen Outlaw, Monument to Endurance, Sanar, Unfinished
/// Genius and Smaug the Magnificent print it.
pub fn create_a_treasure(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create_treasure(g, item.controller)
}

/// "Create a 3/2 colorless Vehicle artifact token with crew 1" as an effect (CR 111.1): one `VEHICLE_CREW_1` under the controller of the
/// resolving spell or ability. Chandra, Spark Hunter and Mu Yanling, Wind Rider print it.
pub fn create_a_crew_1_vehicle(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &VEHICLE_CREW_1, 1)?;
    Ok(())
}

/// "Target player creates N Treasure tokens" (CR 111.10a): all at once, under the player the item targeted in `slot`, if that
/// target is still legal (CR 608.2b). Ashling's Command (two) and Prismari Command (one) print it.
pub fn target_player_creates_treasures(g: &mut dyn Game, item: &StackItem, slot: usize, n: u32) -> Result<(), Suspend> {
    if let Some(player) = crate::targets::player(g, item, slot) {
        create_by_rule(g, player, &TREASURE, n, false)?;
    }
    Ok(())
}

/// The 0/0 black Goblin Army creature token amass Goblins makes when its controller has no Army (CR 701.47a). Down, Down to
/// Goblin Town and Azog, Moria's Ruin amass Goblins.
pub static GOBLIN_ARMY: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(0),
    ..token!(Goblin Army)
};

/// The 0/0 black Orc Army creature token amass Orcs makes when its controller has no Army (CR 701.47a). Orcish Bowmasters and
/// Sauron, the Dark Lord amass Orcs.
pub static ORC_ARMY: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(0),
    ..token!(Orc Army)
};

/// A 4/4 red Dragon creature token with flying. Dragonback Assault and Dragon Trainer make it.
pub static DRAGON_4_4: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Dragon)
};

/// "Create a 4/4 red Dragon creature token with flying" (CR 111.1, 701.7) as an ability's whole effect: one `DRAGON_4_4` under
/// the ability's controller, the card file listing it in its `EXTRA`. Dragonback Assault and Dragon Trainer print it.
pub fn create_a_dragon_4_4(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &DRAGON_4_4, 1)?;
    Ok(())
}

/// "Create a 5/5 red Dragon creature token with flying" (CR 111.1, 701.7) as an ability's whole effect: one `DRAGON_5_5` under
/// the ability's controller, the card file listing it in its `EXTRA`. Kiora of Fire and Ashes and Rite of the Dragoncaller print it.
pub fn create_a_dragon_5_5(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &DRAGON_5_5, 1)?;
    Ok(())
}

/// A 5/5 red Dragon creature token with flying. Sarkhan, Fireblood and Kiora of Fire and Ashes make it, and Draconic
/// Visitor makes it instead of artifact tokens.
pub static DRAGON_5_5: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(5),
    toughness: Some(5),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Dragon)
};

/// A 6/6 red Dragon creature token with flying. Utvara Hellkite, Mega Flare (kicked) and The Misty Mountains Cold make it.
pub static DRAGON_6_6: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(6),
    toughness: Some(6),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Dragon)
};

/// The 1/1 red Officer creature token (CR 111.1, 111.4). Academy Instructor, Captain Benjamin Sisko, Captain James T. Kirk,
/// Captain Jean-Luc Picard, Excalbian Gamemaster, Georgiou, Terran Emperor, Impossible Choice, Kobayashi Maru Scenario, MACO
/// Strike Team and Make It So make it.
pub static OFFICER: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Officer)
};

/// The colorless Planet land token named New Planet, with "{T}: Add one mana of any color." (CR 111.4, 205.3i). Artificial
/// Anomaly, David and Carol Marcus, Creators, Gaseous Anomaly and Genesis Effect make it, tapped.
pub static NEW_PLANET: CardDef = CardDef {
    name: "New Planet",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    subtypes: SubtypeSet::of(&[Subtype::Planet]),
    abilities: &[mana_ability(TAP, add_any_color(1), "{T}: Add one mana of any color.")],
    text: "{T}: Add one mana of any color.",
    ..CardDef::BLANK
};

/// The 2/1 red Klingon Warrior creature token with haste (CR 111.1, 111.4). Boarding Action, Cha'DIch Investigator, D-7 Battle
/// Cruiser and L'Rell, Fierce Visionary make it.
pub static KLINGON: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Haste]),
    text: "Haste",
    ..token!(Klingon Warrior)
};

/// The 2/2 red and green Worm creature token with "This token can't block." (CR 111.1, 509.1b). Cleveland Booker, Empath
/// makes it.
pub static RED_AND_GREEN_WORM: CardDef = CardDef {
    colors: Some(ColorSet(0b11000)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    keywords: Keywords::of(&[Keyword::CantBlock]),
    text: "This token can't block.",
    ..token!(Worm)
};

/// The 2/2 black Romulan creature token (CR 111.1, 111.4). Cloak and Phaser and In the Pale Moonlight make it.
pub static ROMULAN: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Black)),
    types: TypeSet::of(&[CardType::Creature]),
    subtypes: SubtypeSet::of(&[Subtype::Romulan]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Romulan)
};

/// The 2/2 green Bear creature token (CR 111.1, 111.4). Argoth, Sanctum of Nature, Ayula's Influence, Bearscape, Caller of the
/// Claw, Dancing from Dark to Dawn, Path to the World Tree and Words of Wilding make it.
pub static BEAR: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Bear)
};

/// The 1/1 green Elf creature token (CR 111.1, 111.4). Down in the Valley's Saga, Thranduil the Strategist and Thranduil,
/// Sindarin Liege make it.
pub static ELF: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Elf)
};

/// The 1/1 green Elf Warrior creature token (CR 111.1, 111.4). Elfsworn Giant, Dwynen's Elite and Lathril make it.
pub static ELF_WARRIOR: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Elf Warrior)
};

/// "Create a 1/1 green Elf Warrior creature token" as an ability's whole effect (CR 111.1, 701.7a): one, under its controller.
/// Elfsworn Giant and Dwynen's Elite print it.
pub fn create_an_elf_warrior(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &ELF_WARRIOR, 1)?;
    Ok(())
}

/// The 2/2 black and green Elf creature token (CR 111.1, 111.4). Morcant's Eyes and Unforgiving Aim make it.
pub static ELF_BLACK_GREEN: CardDef = CardDef {
    colors: Some(ColorSet(0b10100)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Elf)
};

/// The 3/4 green Treefolk creature token with reach (CR 111.1, 111.4). Sapling Nursery and Tend the Sprigs make it.
pub static TREEFOLK: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(4),
    keywords: Keywords::of(&[Keyword::Reach]),
    ..token!(Treefolk)
};

/// "Create a 1/1 green Elf creature token" as an ability's whole effect (CR 111.1, 701.7a): one, under its controller. Down in the
/// Valley's Saga ability, Thranduil the Strategist and Thranduil, Sindarin Liege print it.
pub fn create_an_elf(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &ELF, 1)?;
    Ok(())
}

/// The 2/2 green Bird creature token with "Whenever a land you control enters, this token gets +1/+0 until end of turn." (CR 111.1,
/// 111.4, 603.2): the landfall pump is the token's own ability. Call the Mountain Chocobo and Choco-Comet make it.
pub static LANDFALL_BIRD: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[triggered(
        crate::triggers::LANDFALL,
        crate::effects::this_gets::<1, 0>,
        "Whenever a land you control enters, this token gets +1/+0 until end of turn.",
    )],
    ..token!(Bird)
};

/// "Create a 2/2 green Bird creature token with 'Whenever a land you control enters, this token gets +1/+0 until end of turn.'"
/// (CR 111.1, 701.7a): one, under the controller of the ability or spell, as its whole effect. The card file lists
/// `tokens::LANDFALL_BIRD` in its `EXTRA`. Chocobo Racetrack, Gysahl Greens, Sidequest: Raise a Chocobo and Summon: Fat Chocobo
/// print it.
pub fn create_a_landfall_bird(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &LANDFALL_BIRD, 1)?;
    Ok(())
}

/// The 0/0 green and blue Fractal creature token. Oracle's Gift (Jadzi, Steward of Fate) and Fractal Anomaly make it.
pub static FRACTAL: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::Green).0 | ColorSet::of(Color::Blue).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(0),
    ..token!(Fractal)
};

/// The 1/1 red Elemental creature token. Seasoned Pyromancer and Chandra, Acolyte of Flame make it.
pub static ELEMENTAL_1_1_RED: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Elemental)
};

/// The 3/3 blue and red Elemental creature token with flying. Campus Composer's Aqueous Aria and Muse's Encouragement make it.
pub static ELEMENTAL_3_3_BLUE_RED: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::Blue).0 | ColorSet::of(Color::Red).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(3),
    toughness: Some(3),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying",
    ..token!(Elemental)
};

/// The 4/4 white and blue Elemental creature token. Hylda of the Icy Crown makes it.
pub static ELEMENTAL_4_4_WHITE_BLUE: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::White).0 | ColorSet::of(Color::Blue).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    ..token!(Elemental)
};

/// The 4/4 blue and red Elemental creature token. Elemental Masterpiece, Elemental Summoning and Magma Opus make it.
pub static ELEMENTAL_4_4_BLUE_RED: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::Blue).0 | ColorSet::of(Color::Red).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(4),
    toughness: Some(4),
    ..token!(Elemental)
};

/// The 5/5 red and green Elemental creature token. Omnath, Locus of Rage and Elemental Spectacle make it.
pub static ELEMENTAL_5_5_RED_GREEN: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::Red).0 | ColorSet::of(Color::Green).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(5),
    toughness: Some(5),
    ..token!(Elemental)
};

/// "Create a 1/1 green and white Kithkin creature token" as an ability's whole effect (CR 111.1, 701.7a): one, under its
/// controller. Clachan Festival's {4}{W} ability and Goldmeadow Nomad print it.
pub fn create_a_kithkin(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &KITHKIN, 1)?;
    Ok(())
}

/// A 1/1 white Warrior creature token with vigilance (CR 111). Cartouche of Solidarity, Oketra the True and Oketra's
/// Monument create this exact token.
pub static WARRIOR_1_1_WHITE: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    colors: Some(ColorSet(1)),
    power: Some(1),
    toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Vigilance]),
    ..token!(Warrior)
};

/// A 1/1 colorless Spirit creature token (CR 111). Sokenzan, Crucible of Defiance and the Architect of Restoration
/// face of The Restoration of Eiganjo create this exact token.
pub static SPIRIT_1_1_COLORLESS: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Spirit)
};

/// A 2/2 white Knight Ally creature token (CR 111). Allied Reinforcements and Gideon, Ally of Zendikar create
/// this exact token.
pub static KNIGHT_ALLY: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    colors: Some(ColorSet::of(Color::White)),
    power: Some(2),
    toughness: Some(2),
    ..token!(Knight Ally)
};

/// A 1/1 green Human Monk creature token (CR 111). Careful Cultivation and Jugan Defends the Temple // Remnant of the
/// Rising Star create this exact token.
pub static HUMAN_MONK: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    colors: Some(ColorSet::of(Color::Green)),
    power: Some(1),
    toughness: Some(1),
    text: "{T}: Add {G}.",
    abilities: &[mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")],
    ..token!(Human Monk)
};

/// A 1/1 white, red, and green Sand Warrior creature token (CR 111).
/// Hazezon Tamar, Hazezon, Shaper of Sand and Desert Warfare create this exact token.
pub static SAND_WARRIOR: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    colors: Some(ColorSet(25)),
    power: Some(1),
    toughness: Some(1),
    ..token!(Sand Warrior)
};

/// A 1/1 green Saproling creature token (CR 111). Aether Mutation, Artifact Mutation and Aura Mutation create this
/// exact token.
pub static SAPROLING: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    colors: Some(ColorSet(16)),
    power: Some(1),
    toughness: Some(1),
    ..token!(Saproling)
};

/// "Create a 1/1 green Saproling creature token." (CR 111.1): one `SAPROLING` under `item`'s controller, made with the words of
/// its source's text (CR 612), the card file listing it in its `EXTRA`. Thallid, Elvish Farmer and Thallid Devourer
/// (`spore::SAPROLING`) and Night Soil print it.
pub fn create_a_saproling(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let token = g.card_id(&SAPROLING);
    g.create_tokens_worded(&[(token, item.controller)], false, None, g.words(item.object))?;
    Ok(())
}

/// A 1/1 white Citizen creature token (CR 111). Icatian Crier and Icatian Town create this exact token.
pub static CITIZEN_1_1_WHITE: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Creature]),
    colors: Some(ColorSet(1)),
    power: Some(1),
    toughness: Some(1),
    ..token!(Citizen)
};

/// The 1/1 white Dog creature token. Release the Dogs and Krovod Haunch make it.
pub static DOG: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Dog)
};

/// The 2/2 white and blue Detective creature token. Museum Nightwatch, Unyielding Gatekeeper and Inside Source make it.
pub static WHITE_BLUE_DETECTIVE: CardDef = CardDef {
    colors: Some(ColorSet(ColorSet::of(Color::White).0 | ColorSet::of(Color::Blue).0)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..token!(Detective)
};

/// "Create a 2/2 white and blue Detective creature token." (CR 111.1) as an ability's whole effect: one `WHITE_BLUE_DETECTIVE` under
/// `item`'s controller (the ability's controller, as it resolves, CR 603.3a), the card file listing it in its `EXTRA`. Museum
/// Nightwatch and Inside Source print it.
pub fn create_a_white_blue_detective(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &WHITE_BLUE_DETECTIVE, 1)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn officer_is_a_red_one_one_creature_token() {
        assert_eq!(OFFICER.name, "Officer Token");
        assert_eq!(OFFICER.token_words, &[Subtype::Officer]);
        assert_eq!(OFFICER.colors, Some(ColorSet::of(Color::Red)));
        assert_eq!(OFFICER.types, TypeSet::of(&[CardType::Creature]));
        assert_eq!(OFFICER.power, Some(1));
        assert_eq!(OFFICER.toughness, Some(1));
    }
}

/// "Create a 2/2 black Zombie creature token" / "create `COUNT` 2/2 black Zombie creature tokens" (CR 111.1): `COUNT` of `ZOMBIE`
/// under `item`'s controller, the card file listing it in its `EXTRA`. Embalmed Ascendant, Hour of Victory, Risen Necroregent and
/// Liliana, Dreadhorde General print one; Maalfeld Twins's death trigger and Suspicious Shambler's graveyard ability two each.
pub fn create_zombies<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &ZOMBIE, COUNT)?;
    Ok(())
}

/// "Create a 1/1 colorless Gnome artifact creature token" / "create `COUNT` 1/1 colorless Gnome artifact creature tokens" (CR 111.1):
/// `COUNT` of `GNOME` at once under `item`'s controller, the card file listing it in its `EXTRA`. Oltec Matterweaver's mode, Envoy of
/// Okinec Ahau's ability and Oltec Cloud Guard print one; Tinker's Tote two.
pub fn create_gnomes<const COUNT: u32>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &GNOME, COUNT)?;
    Ok(())
}

/// "Create a 1/1 white Cat creature token." (CR 111.1): one `CAT` under `item`'s controller, the card file listing it in its
/// `EXTRA`. Arahbo, the First Fang, Cat Collector and Prideful Parent print it.
pub fn create_a_cat(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &CAT, 1)?;
    Ok(())
}

/// "Create a 1/1 white Soldier creature token." (CR 111.1): one `SOLDIER` under `item`'s controller, the card file listing it in
/// its `EXTRA`. Black Panther Vanguard's first mode and Resolute Reinforcements print it.
pub fn create_a_soldier(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &SOLDIER, 1)?;
    Ok(())
}

/// The 1/1 white Glimmer enchantment creature token (CR 111). Glimmer Seeker and Grand Entryway create this exact token; the
/// card file lists it in its `EXTRA`.
pub static GLIMMER: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::White)),
    types: TypeSet::of(&[CardType::Enchantment, CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Glimmer)
};

/// The 1/1 red Gremlin creature token (CR 111.4). Razorkin Hordecaller, Gremlin Tamer, Midnight Mayhem and Scurry of Gremlins
/// make it.
pub static GREMLIN: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Red)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(1),
    toughness: Some(1),
    ..token!(Gremlin)
};

/// "Create a 1/1 red Gremlin creature token" as an ability's whole effect (CR 111.1, 701.7a): one, under its controller.
/// Razorkin Hordecaller and Gremlin Tamer print it.
pub fn create_a_gremlin(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    create(g, item.controller, &GREMLIN, 1)?;
    Ok(())
}

/// The 0/1 green Plant creature token (CR 111.4). Audience with Trostani and Insidious Roots make it.
pub static PLANT: CardDef = CardDef {
    colors: Some(ColorSet::of(Color::Green)),
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(0),
    toughness: Some(1),
    ..token!(Plant)
};
