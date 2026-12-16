//! A seat's `PlayerView` from the native engine's state: what that seat may see and nothing else.
//!
//! Visibility (`cantrip_engine::visibility`, shared with the AI's observations) follows the C# projector (`Cantrip.Projection.PlayerViewProjector`): the battlefield, the stack, the
//! graveyards, exile and the command zone to everyone, a hand to its owner, a library to nobody (CR 401.2). Cards a
//! prompt or a reveal is showing right now cross to the seat they are shown to (`extra`), as the C# `alsoReveal` does:
//! they are objects of the view with handles, though the zone they sit in stays closed.
//!
//! Characteristics are computed (`Game::chars`), never printed: power, toughness, types, colors and subtypes come out
//! of the layers, so an anthem shows.
//!
//! # Left at the default, because the engine has no notion of it
//!
//! - `ObjectView::fingerprint` and `spent_lines`.
//! - `known_by` and `ZoneView::known`: the AI's `Knowledge` (cantrip-ai) folds who has been shown which hidden card
//!   from the history, but the host does not use it yet, so only a reveal of this step crosses (as an object).
//! - `SpellTargetView::text` is empty and `still_legal` always true.

use std::collections::HashSet;

use cantrip_engine::*;
pub use cantrip_engine::visibility::*;

use crate::handles::HandleSpace;
use crate::protocol::*;

/// Seat number of a player: one-based. The public (`PUBLIC`) is no seat: zero, as a view's `Viewer` that is no player's.
pub fn seat(player: PlayerId) -> i32 {
    if player == PUBLIC { 0 } else { i32::from(player.0) + 1 }
}

/// The player at a seat number, or none for zero and for a number no player's seat can be: never another seat's player for
/// one past the last (257 is not seat 1), nor the public (`PUBLIC`), which is no seat.
pub fn player_at(seat: i32) -> Option<PlayerId> {
    let index = u8::try_from(seat.checked_sub(1)?).ok()?;
    Some(PlayerId(index)).filter(|&p| p != PUBLIC)
}

pub fn zone_kind_view(kind: ZoneKind) -> ZoneKindView {
    match kind {
        ZoneKind::Library => ZoneKindView::Library,
        ZoneKind::Hand => ZoneKindView::Hand,
        ZoneKind::Graveyard => ZoneKindView::Graveyard,
        ZoneKind::Exile => ZoneKindView::Exile,
        ZoneKind::Battlefield => ZoneKindView::Battlefield,
        ZoneKind::Stack => ZoneKindView::Stack,
        ZoneKind::Command => ZoneKindView::Command,
        ZoneKind::Sideboard => ZoneKindView::Sideboard,
        // Where a token that left, or an object that never was, would be: the closest thing the wire has.
        ZoneKind::Gone => ZoneKindView::Exile,
        // A phased-out permanent is still a permanent (CR 702.26d), drawn on the battlefield as phased out
        // (`ObjectView::phased_out`).
        ZoneKind::PhasedOut => ZoneKindView::Battlefield,
    }
}

/// Seat owning a zone, or zero for a shared one.
pub fn zone_owner(zone: Zone) -> i32 {
    match zone.kind() {
        ZoneKind::Library | ZoneKind::Hand | ZoneKind::Graveyard | ZoneKind::Sideboard | ZoneKind::Command => seat(zone.player),
        _ => 0,
    }
}

pub fn step_view(step: Step) -> TurnStepView {
    match step {
        Step::Untap => TurnStepView::Untap,
        Step::Upkeep => TurnStepView::Upkeep,
        Step::Draw => TurnStepView::Draw,
        Step::PrecombatMain => TurnStepView::PrecombatMain,
        Step::BeginCombat => TurnStepView::BeginCombat,
        Step::DeclareAttackers => TurnStepView::DeclareAttackers,
        Step::DeclareBlockers => TurnStepView::DeclareBlockers,
        Step::CombatDamage => TurnStepView::CombatDamage,
        Step::EndOfCombat => TurnStepView::EndOfCombat,
        Step::PostcombatMain => TurnStepView::PostcombatMain,
        Step::End => TurnStepView::End,
        Step::Cleanup => TurnStepView::Cleanup,
    }
}

fn step_name(step: Step) -> &'static str {
    match step {
        Step::Untap => "untap step",
        Step::Upkeep => "upkeep",
        Step::Draw => "draw step",
        Step::PrecombatMain => "precombat main phase",
        Step::BeginCombat => "beginning of combat",
        Step::DeclareAttackers => "declare attackers step",
        Step::DeclareBlockers => "declare blockers step",
        Step::CombatDamage => "combat damage step",
        Step::EndOfCombat => "end of combat",
        Step::PostcombatMain => "postcombat main phase",
        Step::End => "end step",
        Step::Cleanup => "cleanup step",
    }
}

pub fn color_view(color: Color) -> ColorView {
    match color {
        Color::White => ColorView::White,
        Color::Blue => ColorView::Blue,
        Color::Black => ColorView::Black,
        Color::Red => ColorView::Red,
        Color::Green => ColorView::Green,
    }
}

pub fn color_of(view: ColorView) -> Color {
    match view {
        ColorView::White => Color::White,
        ColorView::Blue => Color::Blue,
        ColorView::Black => Color::Black,
        ColorView::Red => Color::Red,
        ColorView::Green => Color::Green,
    }
}

/// What a source was as it produced mana told apart by that (`ManaPart::kinds`), as the wire says it: "Cave", "artifact,
/// Treasure"; empty for none of the kinds asked about.
pub(crate) fn source_was(kinds: SourceKinds) -> String {
    kinds.iter().map(SourceKind::name).collect::<Vec<_>>().join(", ")
}

/// What a restriction on mana is, as the wire says it (CR 106.6): what the mana may be spent on, what it does to what it
/// pays for, the subtypes the spell must have one of and the least mana value it may have. Every restriction has its
/// own, so `restriction_of` reads it back.
pub fn restriction_view(restriction: ManaRestriction) -> (ManaSpendFilterView, ManaSpendEffectView, Vec<String>, i32) {
    let mut subtypes = Vec::new();
    let mut mana_value = 0;
    let filter = match restriction {
        ManaRestriction::ManaValue(m) => {
            mana_value = i32::from(m.at_least);
            match (m.creature, m.or_x) {
                (false, false) => ManaSpendFilterView::ManaValueSpells,
                (false, true) => ManaSpendFilterView::ManaValueOrXSpells,
                (true, false) => panic!("a mana restriction the wire has no word for: {}", restriction.name()),
                (true, true) => ManaSpendFilterView::CreatureManaValueOrXSpells,
            }
        }
        r if r == ManaRestriction::NONCREATURE_SPELLS => ManaSpendFilterView::NoncreatureSpells,
        // Colorless spells of the subtypes, or abilities of colorless permanents of them (Eldrazi Temple's), the one colorless
        // form a card prints (`ManaRestriction::is_known`).
        ManaRestriction::Subtypes(s) if s.colorless => {
            subtypes = s.subtypes.iter().map(|t| t.name().to_string()).collect();
            match (s.creature, s.abilities, s.equip, s.unlock) {
                (false, Some(AbilitiesOf::Permanents), false, false) => ManaSpendFilterView::ColorlessSubtypeSpellsOrAbilitiesOfPermanents,
                _ => panic!("a mana restriction the wire has no word for: {}", restriction.name()),
            }
        }
        // Equipment spells or equip abilities: the equip abilities come with no other kind of ability or creature limit.
        ManaRestriction::Subtypes(s) if s.equip && !s.creature && s.abilities.is_none() => {
            subtypes = s.subtypes.iter().map(|t| t.name().to_string()).collect();
            ManaSpendFilterView::SubtypeSpellsOrEquipAbilities
        }
        // Room spells and unlocking doors: the unlock comes with no other kind of ability or creature limit.
        ManaRestriction::Subtypes(s) if s.unlock && !s.creature && s.abilities.is_none() && !s.equip => {
            subtypes = s.subtypes.iter().map(|t| t.name().to_string()).collect();
            ManaSpendFilterView::SubtypeSpellsOrUnlockingDoors
        }
        ManaRestriction::Subtypes(s) => {
            subtypes = s.subtypes.iter().map(|t| t.name().to_string()).collect();
            match (s.creature, s.abilities) {
                (true, Some(AbilitiesOf::Sources)) => ManaSpendFilterView::SubtypeCreatureSpellsOrAbilities,
                (false, Some(AbilitiesOf::Sources)) => ManaSpendFilterView::SubtypeSpellsOrAbilities,
                (false, Some(AbilitiesOf::Permanents)) => ManaSpendFilterView::SubtypeSpellsOrAbilitiesOfPermanents,
                (true, None) => ManaSpendFilterView::SubtypeCreatureSpells,
                (false, None) => ManaSpendFilterView::SubtypeSpells,
                (true, Some(AbilitiesOf::Permanents)) => panic!("a mana restriction the wire has no word for: {}", restriction.name()),
            }
        }
        ManaRestriction::CumulativeUpkeep => ManaSpendFilterView::CumulativeUpkeep,
        ManaRestriction::XCosts => ManaSpendFilterView::XCosts,
        ManaRestriction::NotNonartifactSpells => ManaSpendFilterView::NotNonartifactSpells,
        ManaRestriction::GainsHaste => ManaSpendFilterView::None,
        // No limit; the subtypes beside its haste say which creature spells it gives haste to (Carnelian Orb of Dragonkind's
        // Dragons).
        ManaRestriction::SubtypeGainsHaste(named) => {
            subtypes = named.iter().map(|t| t.name().to_string()).collect();
            ManaSpendFilterView::None
        }
        // Told apart on the wire by their effects.
        ManaRestriction::LegendaryUncounterable | ManaRestriction::LegendarySpells => ManaSpendFilterView::LegendarySpells,
        ManaRestriction::YourCommander => ManaSpendFilterView::YourCommander,
        r if r == ManaRestriction::SPELLS => ManaSpendFilterView::Spells,
        r if r == ManaRestriction::ARTIFACT_SPELLS => ManaSpendFilterView::ArtifactSpells,
        r if r == ManaRestriction::ENCHANTMENT_SPELLS => ManaSpendFilterView::EnchantmentSpells,
        r if r == ManaRestriction::UNLOCK_DOORS => ManaSpendFilterView::UnlockingDoors,
        r if r == ManaRestriction::FACE_DOWN_SPELLS => ManaSpendFilterView::FaceDownSpells,
        r if r == ManaRestriction::COLORLESS_SPELLS => ManaSpendFilterView::ColorlessSpells,
        r if r == ManaRestriction::TURN_FACE_UP => ManaSpendFilterView::TurningFaceUp,
        r if r == ManaRestriction::TURN_CREATURES_FACE_UP => ManaSpendFilterView::TurningCreaturesFaceUp,
        r if r == ManaRestriction::INSTANT_OR_SORCERY_SPELLS => ManaSpendFilterView::InstantOrSorcerySpells,
        r if r == ManaRestriction::PLANESWALKER_SPELLS => ManaSpendFilterView::PlaneswalkerSpells,
        r if r == ManaRestriction::ABILITIES => ManaSpendFilterView::ActivatedAbilities,
        r if r == ManaRestriction::LAND_ABILITIES => ManaSpendFilterView::LandAbilities,
        r if r == ManaRestriction::ARTIFACT_ABILITIES => ManaSpendFilterView::ArtifactAbilities,
        r if r == ManaRestriction::CREATURE_SPELLS => ManaSpendFilterView::CreatureSpells,
        r if r == ManaRestriction::CREATURE_ABILITIES => ManaSpendFilterView::CreatureAbilities,
        r if r == ManaRestriction::SPELLS_FROM_EXILE => ManaSpendFilterView::SpellsFromExile,
        r if r == ManaRestriction::NOT_SPELLS_FROM_HAND => ManaSpendFilterView::NotSpellsFromHand,
        r if r == ManaRestriction::ABILITIES_OF_ARTIFACTS => ManaSpendFilterView::AbilitiesOfArtifacts,
        r if r == ManaRestriction::CREATURE_SPELLS_OR_ABILITIES_OF_CREATURES => ManaSpendFilterView::CreatureSpellsOrAbilitiesOfCreatures,
        r if r == ManaRestriction::CREATURE_SPELLS_OR_ABILITIES => ManaSpendFilterView::CreatureSpellsOrAbilities,
        r if r == ManaRestriction::ARTIFACT_SPELLS_OR_ABILITIES_OF_ARTIFACTS => ManaSpendFilterView::ArtifactSpellsOrAbilitiesOfArtifacts,
        r if r == ManaRestriction::ARTIFACT_SPELLS_OR_ABILITIES => ManaSpendFilterView::ArtifactSpellsOrAbilities,
        r if r == ManaRestriction::ARTIFACT_SPELLS_OR_ANY_ABILITY => ManaSpendFilterView::ArtifactSpellsOrAnyAbility,
        r if r == ManaRestriction::ENCHANTMENT_SPELLS_OR_UNLOCKING_DOORS_OR_TURNING_UP => {
            ManaSpendFilterView::EnchantmentSpellsOrUnlockingDoorsOrTurningFaceUp
        }
        r if r == ManaRestriction::FACE_DOWN_SPELLS_OR_TURNING_CREATURES_FACE_UP => ManaSpendFilterView::FaceDownSpellsOrTurningCreaturesFaceUp,
        // The card goes beside it as the viewer's handle for it (`spend_card`).
        ManaRestriction::Card(_) => ManaSpendFilterView::Card,
        r => panic!("a mana restriction the wire has no word for: {}", r.name()),
    };
    let effect = match restriction.effects() {
        MANA_GIVES_HASTE => ManaSpendEffectView::GainsHaste,
        MANA_MAKES_UNCOUNTERABLE => ManaSpendEffectView::CantBeCountered,
        _ => ManaSpendEffectView::None,
    };
    (filter, effect, subtypes, mana_value)
}

/// What the viewer is shown as the card a restriction limits mana to (`ManaRestriction::Card`): the card where it is, or the
/// spell it became as it is cast (CR 601.2a, 400.7), the one place the mana may still go; none for every other restriction,
/// for a card never named, and for one gone anywhere else, which the mana can no longer be spent on.
fn restriction_card_shown(game: &Game, restriction: ManaRestriction) -> Option<ObjectId> {
    let card = restriction.names_card().filter(|&card| card != ObjectId::NONE)?;
    match game.state.obj(card).became {
        None => Some(card),
        Some(spell) => game.state.obj(spell).zone.is(ZoneKind::Stack).then_some(spell),
    }
}

/// The viewer's handle for the card a restriction limits mana to (`restriction_card_shown`), beside `restriction_view`, given
/// them now if they had none; none where nothing is shown.
pub fn restriction_card(handles: &mut HandleSpace, game: &Game, restriction: ManaRestriction) -> ViewHandle {
    restriction_card_shown(game, restriction).map_or(ViewHandle::NONE, |shown| handles.handle(shown))
}

/// `restriction_card` as the viewer already holds it, for reading an answer back: none where they hold no handle for it.
pub fn restriction_card_held(handles: &HandleSpace, game: &Game, restriction: ManaRestriction) -> ViewHandle {
    restriction_card_shown(game, restriction).map_or(ViewHandle::NONE, |shown| handles.existing(shown))
}

/// The restriction a filter, an effect and subtypes from the wire name; none for unrestricted mana. `card` is the card
/// `ManaSpendFilterView::Card` names (`restriction_card`), as the object it was when the mana was made.
pub fn restriction_of(filter: ManaSpendFilterView, effect: ManaSpendEffectView, subtypes: &[String], mana_value: i32, card: ObjectId) -> Option<ManaRestriction> {
    if (filter, effect) == (ManaSpendFilterView::None, ManaSpendEffectView::None) {
        return None;
    }
    if filter == ManaSpendFilterView::Card {
        return Some(ManaRestriction::Card(card));
    }
    let mana_value_filter = match filter {
        ManaSpendFilterView::ManaValueSpells => Some((false, false)),
        ManaSpendFilterView::ManaValueOrXSpells => Some((false, true)),
        ManaSpendFilterView::CreatureManaValueOrXSpells => Some((true, true)),
        _ => None,
    };
    if let Some((creature, or_x)) = mana_value_filter {
        let at_least = u8::try_from(mana_value).ok()?;
        return Some(ManaRestriction::ManaValue(ManaValueSpells { at_least, or_x, creature }));
    }
    if matches!(
        filter,
        ManaSpendFilterView::SubtypeSpells
            | ManaSpendFilterView::SubtypeCreatureSpells
            | ManaSpendFilterView::SubtypeSpellsOrAbilities
            | ManaSpendFilterView::SubtypeCreatureSpellsOrAbilities
            | ManaSpendFilterView::SubtypeSpellsOrAbilitiesOfPermanents
            | ManaSpendFilterView::SubtypeSpellsOrEquipAbilities
            | ManaSpendFilterView::SubtypeSpellsOrUnlockingDoors
            | ManaSpendFilterView::ColorlessSubtypeSpellsOrAbilitiesOfPermanents
    ) {
        let mut named = SubtypeSet::NONE;
        for name in subtypes {
            named = named.with(Subtype::named(name)?);
        }
        return Some(ManaRestriction::Subtypes(SubtypeSpells {
            subtypes: named,
            chosen: false,
            creature: matches!(filter, ManaSpendFilterView::SubtypeCreatureSpells | ManaSpendFilterView::SubtypeCreatureSpellsOrAbilities),
            colorless: filter == ManaSpendFilterView::ColorlessSubtypeSpellsOrAbilitiesOfPermanents,
            uncounterable: effect == ManaSpendEffectView::CantBeCountered,
            equip: filter == ManaSpendFilterView::SubtypeSpellsOrEquipAbilities,
            unlock: filter == ManaSpendFilterView::SubtypeSpellsOrUnlockingDoors,
            abilities: match filter {
                ManaSpendFilterView::SubtypeSpellsOrAbilities | ManaSpendFilterView::SubtypeCreatureSpellsOrAbilities => Some(AbilitiesOf::Sources),
                ManaSpendFilterView::SubtypeSpellsOrAbilitiesOfPermanents | ManaSpendFilterView::ColorlessSubtypeSpellsOrAbilitiesOfPermanents => {
                    Some(AbilitiesOf::Permanents)
                }
                _ => None,
            },
        }));
    }
    // Haste for creature spells of the subtypes beside it, with no limit.
    if (filter, effect) == (ManaSpendFilterView::None, ManaSpendEffectView::GainsHaste) && !subtypes.is_empty() {
        let mut named = SubtypeSet::NONE;
        for name in subtypes {
            named = named.with(Subtype::named(name)?);
        }
        return Some(ManaRestriction::SubtypeGainsHaste(named));
    }
    let unions = ManaRestriction::ANY_OF.into_iter().map(ManaRestriction::AnyOf);
    ManaRestriction::NAMED.into_iter().map(|(r, _)| r).chain(unions).find(|&r| restriction_view(r) == (filter, effect, Vec::new(), 0))
}

pub fn mana_view(mana: Mana) -> ManaTypeView {
    match mana {
        Mana::W => ManaTypeView::White,
        Mana::U => ManaTypeView::Blue,
        Mana::B => ManaTypeView::Black,
        Mana::R => ManaTypeView::Red,
        Mana::G => ManaTypeView::Green,
        Mana::C => ManaTypeView::Colorless,
    }
}

pub fn mana_of(view: ManaTypeView) -> Mana {
    match view {
        ManaTypeView::White => Mana::W,
        ManaTypeView::Blue => Mana::U,
        ManaTypeView::Black => Mana::B,
        ManaTypeView::Red => Mana::R,
        ManaTypeView::Green => Mana::G,
        ManaTypeView::Colorless => Mana::C,
    }
}

pub fn colors_view(set: ColorSet) -> Vec<ColorView> {
    set.iter().map(color_view).collect()
}

/// The order a type line prints card types in.
const TYPE_ORDER: [(CardType, CardTypeView); 10] = [
    (CardType::Kindred, CardTypeView::Kindred),
    (CardType::Artifact, CardTypeView::Artifact),
    (CardType::Enchantment, CardTypeView::Enchantment),
    (CardType::Land, CardTypeView::Land),
    (CardType::Planeswalker, CardTypeView::Planeswalker),
    (CardType::Battle, CardTypeView::Battle),
    (CardType::Creature, CardTypeView::Creature),
    (CardType::Instant, CardTypeView::Instant),
    (CardType::Sorcery, CardTypeView::Sorcery),
    (CardType::Dungeon, CardTypeView::Dungeon),
];

pub fn types_view(types: TypeSet) -> Vec<CardTypeView> {
    TYPE_ORDER.iter().filter(|(t, _)| types.has(*t)).map(|(_, v)| *v).collect()
}

/// The spells a "cast as though they had flash" permission names (`EffectKind::CastAsThoughFlash`), as Oracle text words them:
/// "spells" for every card type (`cantrip_mechanics::effects::cast_spells_as_though_flash_this_turn`), otherwise
/// its types ("sorcery spells", "instant and sorcery spells", "artifact, creature, and sorcery spells").
fn flash_spells_text(types: TypeSet) -> String {
    if types == TypeSet::of(&CardType::ALL) {
        return "spells".to_string();
    }
    let words: Vec<String> = types.iter().map(|t| t.name().to_lowercase()).collect();
    let list = match words.as_slice() {
        [] => "no".to_string(),
        [one] => one.clone(),
        [a, b] => format!("{a} and {b}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    };
    format!("{list} spells")
}

pub fn supertypes_view(s: Supertypes) -> Vec<SupertypeView> {
    let mut out = Vec::new();
    if s.legendary {
        out.push(SupertypeView::Legendary);
    }
    if s.basic {
        out.push(SupertypeView::Basic);
    }
    if s.snow {
        out.push(SupertypeView::Snow);
    }
    if s.world {
        out.push(SupertypeView::World);
    }
    out
}

pub fn subtypes_view(set: SubtypeSet) -> Vec<String> {
    set.iter().map(|t| t.name().to_string()).collect()
}

/// "Hexproof from [quality]" as a card's text words it (CR 702.11d, 702.11f-g): "Hexproof from monocolored", "Hexproof from
/// white and from black", "Hexproof from artifacts, creatures, and enchantments", "Hexproof from each color".
pub fn hexproof_from_text(qualities: HexproofFrom) -> String {
    let mut words: Vec<String> = Vec::new();
    if qualities.colors() == ColorSet(0x1f) {
        words.push("each color".to_string());
    } else {
        words.extend(qualities.colors().iter().map(|c| c.name().to_lowercase()));
    }
    if qualities.has(HexproofFrom::MONOCOLORED) {
        words.push("monocolored".to_string());
    }
    if qualities.has(HexproofFrom::MULTICOLORED) {
        words.push("multicolored".to_string());
    }
    words.extend(qualities.types().iter().map(|t| format!("{}s", t.name().to_lowercase())));
    match words.len() {
        0 => String::new(),
        1 => format!("Hexproof from {}", words[0]),
        2 => format!("Hexproof from {} and from {}", words[0], words[1]),
        n => format!("Hexproof from {}, and {}", words[..n - 1].join(", "), words[n - 1]),
    }
}

/// The keywords as a card's text words them, for the ones an effect gave an object or took from it.
const KEYWORD_WORDS: [(Keyword, &str); 87] = [
    (Keyword::Flying, "Flying"),
    (Keyword::Haste, "Haste"),
    (Keyword::Vigilance, "Vigilance"),
    (Keyword::Trample, "Trample"),
    (Keyword::FirstStrike, "First strike"),
    (Keyword::DoubleStrike, "Double strike"),
    (Keyword::Deathtouch, "Deathtouch"),
    (Keyword::Lifelink, "Lifelink"),
    (Keyword::Reach, "Reach"),
    (Keyword::Defender, "Defender"),
    (Keyword::Flash, "Flash"),
    (Keyword::Hexproof, "Hexproof"),
    (Keyword::Indestructible, "Indestructible"),
    (Keyword::Menace, "Menace"),
    (Keyword::Infect, "Infect"),
    (Keyword::Shadow, "Shadow"),
    (Keyword::Shroud, "Shroud"),
    (Keyword::CantBeCountered, "This spell can't be countered."),
    (Keyword::CantBlock, "This creature can't block."),
    (Keyword::CantAttack, "This creature can't attack."),
    (Keyword::CanBlockOnlyCreaturesWithFlying, "This creature can block only creatures with flying."),
    (Keyword::DoesNotUntap, "This permanent doesn't untap during your untap step."),
    (Keyword::CrewsAsThoughPowerTwoGreater, "This creature crews Vehicles as though its power were 2 greater."),
    (Keyword::CantBeBlocked, "This creature can't be blocked."),
    (Keyword::CantSpendManaToCast, "You can't spend mana to cast this spell."),
    (Keyword::CastFromYourGraveyard, "You may cast this card from your graveyard."),
    (Keyword::Retrace, "Retrace"),
    (Keyword::Daybound, "Daybound"),
    (Keyword::Nightbound, "Nightbound"),
    (Keyword::SplitSecond, "Split second"),
    (Keyword::CantBeAttacked, "This permanent can't be attacked."),
    (Keyword::CantBeBlockedByPowerTwoOrLess, "This creature can't be blocked by creatures with power 2 or less."),
    (Keyword::CantBeBlockedExceptByThreeOrMore, "This creature can't be blocked except by three or more creatures."),
    (Keyword::Changeling, "Changeling"),
    (Keyword::Decayed, "Decayed"),
    (Keyword::CantBeBlockedByMoreThanOne, "This creature can't be blocked by more than one creature."),
    (Keyword::Islandwalk, "Islandwalk"),
    (Keyword::Plainswalk, "Plainswalk"),
    (Keyword::Swampwalk, "Swampwalk"),
    (Keyword::Mountainwalk, "Mountainwalk"),
    (Keyword::Forestwalk, "Forestwalk"),
    (Keyword::Banding, "Banding"),
    (Keyword::SaddlesAsThoughPowerTwoGreater, "This creature saddles Mounts as though its power were 2 greater."),
    (Keyword::CantBeSacrificed, "This permanent can't be sacrificed."),
    (Keyword::Horsemanship, "Horsemanship"),
    (Keyword::Fear, "Fear"),
    (Keyword::Intimidate, "Intimidate"),
    (Keyword::Skulk, "Skulk"),
    (Keyword::NonbasicLandwalk, "Nonbasic landwalk"),
    (Keyword::LegendaryLandwalk, "Legendary landwalk"),
    (Keyword::SnowPlainswalk, "Snow plainswalk"),
    (Keyword::SnowIslandwalk, "Snow islandwalk"),
    (Keyword::SnowSwampwalk, "Snow swampwalk"),
    (Keyword::SnowMountainwalk, "Snow mountainwalk"),
    (Keyword::SnowForestwalk, "Snow forestwalk"),
    (Keyword::SnowLandwalk, "Snow landwalk"),
    (Keyword::Desertwalk, "Desertwalk"),
    (Keyword::SnowCavewalk, "Snow cavewalk"),
    (Keyword::SnowDesertwalk, "Snow desertwalk"),
    (Keyword::SnowGatewalk, "Snow gatewalk"),
    (Keyword::SnowLairwalk, "Snow lairwalk"),
    (Keyword::SnowLocuswalk, "Snow locuswalk"),
    (Keyword::SnowMinewalk, "Snow minewalk"),
    (Keyword::SnowPlanetwalk, "Snow planetwalk"),
    (Keyword::SnowPowerPlantwalk, "Snow power-plantwalk"),
    (Keyword::SnowSpherewalk, "Snow spherewalk"),
    (Keyword::SnowTowerwalk, "Snow towerwalk"),
    (Keyword::SnowTownwalk, "Snow townwalk"),
    (Keyword::SnowUrzaswalk, "Snow Urza'swalk"),
    (Keyword::Cavewalk, "Cavewalk"),
    (Keyword::Gatewalk, "Gatewalk"),
    (Keyword::Lairwalk, "Lairwalk"),
    (Keyword::Locuswalk, "Locuswalk"),
    (Keyword::Minewalk, "Minewalk"),
    (Keyword::Planetwalk, "Planetwalk"),
    (Keyword::PowerPlantwalk, "Power-plantwalk"),
    (Keyword::Spherewalk, "Spherewalk"),
    (Keyword::Towerwalk, "Towerwalk"),
    (Keyword::Townwalk, "Townwalk"),
    (Keyword::Urzaswalk, "Urza'swalk"),
    (Keyword::Wither, "Wither"),
    (Keyword::Phasing, "Phasing"),
    (Keyword::CantBeCopied, "This spell can't be copied."),
    (Keyword::ReadAhead, "Read ahead"),
    (Keyword::AssignsDamageByToughness, "This creature assigns combat damage equal to its toughness rather than its power."),
    (Keyword::Suspend, "Suspend"),
    (Keyword::Rebound, "Rebound"),
];

/// A rules line without its parenthesized reminder text, trimmed.
fn without_reminder(line: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for ch in line.chars() {
        match ch {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_string()
}

/// A mana cost in oracle notation; empty for no mana cost at all (CR 202.1b).
pub fn cost_text(def: &CardDef) -> String {
    if def.has_cost { def.cost.to_string() } else { String::new() }
}

/// One printed card as a card to be read: its name, cost, type line, text and printed power and toughness, and its
/// colors from its cost and color indicator (CR 202.2). No handle, no state.
/// The power and toughness box `def` prints, both or none, where `shown`.
fn printed_box(shown: bool, def: &CardDef) -> Option<(i32, i32)> {
    match (shown, def.power, def.toughness) {
        (true, Some(p), Some(t)) => Some((i32::from(p), i32::from(t))),
        _ => None,
    }
}

pub fn printed(def: &CardDef) -> ObjectView {
    ObjectView {
        handle: ViewHandle::NONE,
        known: true,
        card_id: def.name.to_string(),
        name: def.name.to_string(),
        mana_cost: cost_text(def),
        mana_value: if def.has_cost { def.cost.mana_value() as i32 } else { 0 },
        oracle_text: def.text.to_string(),
        supertypes: supertypes_view(def.supertypes),
        card_types: types_view(def.types),
        subtypes: subtypes_view(def.subtypes),
        colors: colors_view(def.colors()),
        power: def.power.map(i32::from),
        toughness: def.toughness.map(i32::from),
        produces_mana: def.abilities.iter().any(|a| matches!(a, AbilityDef::Activated(d) if d.is_mana_ability())),
        starting_counter: def.loyalty.map(i32::from),
        station_pt: cantrip_oracle::station_pt(def.name).unwrap_or_default().to_string(),
        other_face: def.back.map(|back| Box::new(printed(back))),
        halves: def.split.map_or_else(Vec::new, |(left, right)| vec![printed(left), printed(right)]),
        inset_spell: inset_spell(def),
        prepare_spell: prepare_spell(def),
        prototype: def.prototype.map_or_else(String::new, |p| p.text.to_string()),
        prototyped: def.prototyped,
        ..Default::default()
    }
}

/// The Adventure or Omen printed in a card's inset frame (CR 716.2, 721.2), as printed, for a player to read beside the
/// card: it is part of the card in every zone, though the card has only its normal characteristics there (CR 716.4, 721.4).
fn inset_spell(def: &CardDef) -> Option<Box<ObjectView>> {
    def.inset_faces().next().map(|(_, face)| Box::new(printed(face)))
}

/// A preparation card's prepare spell (CR 723.2a), as printed, for a player to read beside the card as a double-faced card's
/// back is: printed on the card, it is part of it whether or not the permanent is prepared.
fn prepare_spell(def: &CardDef) -> Option<Box<ObjectView>> {
    def.prepare.map(|spell| Box::new(printed(spell)))
}

fn target_view(game: &Game, handles: &mut HandleSpace, target: Target) -> Option<TargetMessage> {
    match target {
        Target::Player(p) => Some(TargetMessage::player(seat(p))),
        Target::Object(id) => Some(TargetMessage::object(handles.handle(id))),
        Target::Ability(serial) => {
            let _ = game;
            Some(TargetMessage::object(handles.handle(ability_key(serial))))
        }
        Target::None => None,
    }
}

pub struct Projector<'a> {
    pub game: &'a Game,
    pub viewer: PlayerId,
    pub names: &'a [String],
    /// Seats that conceded: they read as such rather than as lost.
    pub conceded: &'a [bool],
    /// Objects whose face is shown to the viewer right now: revealed (CR 701.20a) or looked at (CR 701.20e). A face-down
    /// permanent among them is seen as what it really is while it is shown, though it stays face down (a manifested or cloaked
    /// instant an effect would turn up, CR 701.40g, 701.58g); once it is not, the viewer may look at it only as `knows_face`
    /// allows (CR 708.5).
    pub faces: &'a HashSet<ObjectId>,
}

/// `viewer`'s view of the game. `extra` are objects shown to the viewer right now, `faces` those of them whose face is
/// shown (`Projector::faces`), and `mentioned` objects whose handles must survive this projection because the events going
/// out beside it name them.
pub fn player_view(
    game: &Game,
    viewer: PlayerId,
    handles: &mut HandleSpace,
    names: &[String],
    conceded: &[bool],
    extra: &HashSet<ObjectId>,
    faces: &HashSet<ObjectId>,
    mentioned: &HashSet<ObjectId>,
) -> PlayerView {
    let projector = Projector { game, viewer, names, conceded, faces };
    projector.build(handles, extra, mentioned)
}

impl<'a> Projector<'a> {
    fn build(&self, handles: &mut HandleSpace, extra: &HashSet<ObjectId>, mentioned: &HashSet<ObjectId>) -> PlayerView {
        let game = self.game;
        let s = &game.state;
        let mut visible = observable(game, self.viewer, extra);
        // A face-down permanent or spell revealed as its owner left the game (CR 708.9) has ceased to exist, in no zone, but it
        // is shown right now all the same, so that what was revealed can be named.
        visible.extend(extra.iter().copied().filter(|&id| {
            !is_ability_key(id) && id.index() < s.objects.len() && s.obj(id).zone.is(ZoneKind::Gone) && s.obj(id).became.is_none()
        }));
        // An object a question names that has since become another (CR 400.7), shown as it last existed: "a source of your
        // choice" may be a permanent that died while a delayed ability naming it waits (CR 609.7a). It is in no zone, so the
        // board draws nothing of it; its view is there for the question's own list (`ZoneKindView::Gone`).
        if let Some(request) = game.pending().filter(|r| s.sees_as(self.viewer, r.player)) {
            let named = cantrip_engine::visibility::request_objects(&request);
            visible.extend(extra.iter().copied().filter(|&id| {
                !is_ability_key(id) && id.index() < s.objects.len() && s.obj(id).became.is_some() && named.contains(&id)
            }));
        }
        // Before anything is minted: whatever this viewer can no longer see loses its handle, so if it ever comes back
        // it comes back unrecognisable.
        handles.retain(|o| visible.contains(&o) || mentioned.contains(&o));

        let pending = game.pending();
        let mut view = PlayerView {
            viewer: seat(self.viewer),
            turn: s.turn.number as i32,
            step: Some(step_view(s.turn.step())),
            active_player: seat(s.turn.active),
            priority_player: match pending {
                Some(r) if matches!(r.kind, RequestKind::Priority { .. }) => seat(r.player),
                _ => 0,
            },
            day_night: DayNightView::Neither,
            ..Default::default()
        };
        match s.outcome {
            Outcome::InProgress => {}
            Outcome::Draw => view.outcome = GameOutcomeView::Draw,
            Outcome::Won(p) => {
                view.outcome = GameOutcomeView::TeamWon;
                view.winning_team = seat(p);
            }
        }

        for p in s.seats() {
            view.players.push(self.summarise(p, handles));
        }

        // In id order so the wire bytes depend on the position and not on map enumeration order.
        let mut ordered: Vec<ObjectId> = visible.iter().copied().collect();
        ordered.sort();
        let entries = stack_entries(s);
        for id in ordered {
            let handle = crate::prompt::offered_handle(game, handles, id);
            if is_ability_key(id) {
                if let Some(StackEntry::Ability { item }) = entries.iter().find(|e| e.key() == id) {
                    let described = self.describe_ability(item, handle, handles);
                    view.objects.push(described);
                }
                continue;
            }
            let item = entries.iter().find_map(|e| match e {
                StackEntry::Spell { id: s, item } if *s == id => *item,
                _ => None,
            });
            let described = self.describe(id, handle, item, handles);
            view.objects.push(described);
        }
        view.objects.sort_by_key(|o| o.handle);

        for p in s.seats() {
            view.zones.push(self.zone_view(ZoneKind::Library, p, handles, &visible));
            view.zones.push(self.zone_view(ZoneKind::Hand, p, handles, &visible));
            view.zones.push(self.zone_view(ZoneKind::Graveyard, p, handles, &visible));
            view.zones.push(self.zone_view(ZoneKind::Sideboard, p, handles, &visible));
        }
        for kind in [ZoneKind::Battlefield, ZoneKind::Stack, ZoneKind::Exile] {
            view.zones.push(self.zone_view(kind, PlayerId(0), handles, &visible));
        }
        for p in s.seats() {
            view.zones.push(self.zone_view(ZoneKind::Command, p, handles, &visible));
        }
        view.combat = self.combat(handles);
        view
    }

    /// A player as the subject of a sentence: "You" for the viewer, else their name.
    fn player_name(&self, p: PlayerId) -> String {
        if p == self.viewer { "You".to_string() } else { self.names.get(p.index()).cloned().unwrap_or_else(|| format!("Player {}", p.0 + 1)) }
    }

    fn summarise(&self, p: PlayerId, handles: &mut HandleSpace) -> PlayerSummaryView {
        let game = self.game;
        let s = &game.state;
        let player = s.player(p);
        let mut summary = PlayerSummaryView {
            seat: seat(p),
            name: self.names.get(p.index()).cloned().unwrap_or_default(),
            team: seat(p),
            life: player.life,
            status: if self.conceded.get(p.index()).copied().unwrap_or(false) {
                PlayerStatusView::Conceded
            } else if player.lost {
                PlayerStatusView::Lost
            } else {
                PlayerStatusView::Active
            },
            poison_counters: crate::prompt::wire(player.poison()),
            hand_count: s.zone(Zone::hand(p)).len() as i32,
            library_count: s.zone(Zone::library(p)).len() as i32,
            lands_played_this_turn: crate::prompt::wire(player.lands_played),
            is_monarch: player.monarch,
            has_initiative: player.initiative,
            has_citys_blessing: player.citys_blessing,
            has_enduring_story: player.enduring_story,
            speed: player.speed.map(i32::from),
            energy: crate::prompt::wire(player.energy()),
            // The player's other counters, by name (CR 122.1): experience counters, which cards like Meren of Clan Nel Toth
            // count, and rad counters (CR 122.1i), which mill the player at the beginning of their precombat main phase (CR
            // 729.1). Poison and energy are sent apart above.
            counters: [("experience", player.experience()), ("rad", player.rad())]
                .into_iter()
                .filter(|&(_, n)| n > 0)
                .map(|(name, n)| CounterView { name: name.to_string(), count: crate::prompt::wire(n) })
                .collect(),
            // Asked of the history: every completion is recorded (CR 309.7).
            dungeons_completed: crate::prompt::wire(count_u32(game.history().select(EventQuery::kind(EventMask::DUNGEON_COMPLETED).player(p)).count())),
            ..Default::default()
        };
        for mana in Mana::ALL {
            summary.mana[mana as usize] = count(player.pool.get(mana));
        }
        // Mana a rule tells apart by the source that produced it (CR 106.3) is a kind of its own, as restricted mana is, shown
        // apart from the rest and named by what its source was as it produced it (`ManaPart::kinds`), and by that source where
        // the rule asks whose mana it is (`ManaPart::source`).
        // The mana a "when that mana is spent" ability rides is told apart too, shown as its source's and named by its rider,
        // apart from its source's other mana and every other rider's. Snow mana is shown apart from other mana, told apart or
        // not. The parts told apart come first, then the snow mana, then the restricted mana that is neither.
        let told = game.mana_told_apart(p);
        let part_of = |e: &ManaFrom| told.iter().position(|part| part.holds(e));
        let mut apart: Vec<&ManaFrom> = s.mana_from_of(p).filter(|e| e.snow() || part_of(e).is_some()).collect();
        apart.sort_by_key(|e| if e.snow() { told.len() } else { part_of(e).unwrap_or(0) });
        for entry in apart {
            let (filter, effect, spend_subtypes, spend_mana_value) = entry.restriction.map_or((ManaSpendFilterView::None, ManaSpendEffectView::None, Vec::new(), 0), restriction_view);
            let spend_card = entry.restriction.map_or(ViewHandle::NONE, |r| restriction_card(handles, game, r));
            let (source, rider, source_was) = match part_of(entry) {
                Some(at) => (told[at].source.map_or(ViewHandle::NONE, |s| handles.handle(s)), entry.rider, source_was(told[at].kinds)),
                None => (ViewHandle::NONE, 0, String::new()),
            };
            for mana in Mana::ALL {
                let n = entry.pool.get(mana);
                if n == 0 { continue; }
                if entry.restriction.is_none() { summary.mana[mana as usize] -= count(n); }
                match summary.restricted_mana.iter_mut().find(|r| r.snow == entry.snow() && r.source == source && r.rider == rider && r.source_was == source_was && r.r#type == Some(mana_view(mana))
                    && r.filter == filter && r.effect == effect && r.spend_subtypes == spend_subtypes && r.spend_mana_value == spend_mana_value && r.spend_card == spend_card) {
                    Some(r) => r.amount += count(n),
                    None => summary.restricted_mana.push(RestrictedManaView { r#type: Some(mana_view(mana)), amount: count(n),
                        filter, effect, spend_subtypes: spend_subtypes.clone(), spend_mana_value, spend_card, source, source_was: source_was.clone(), snow: entry.snow(), rider }),
                }
            }
        }
        for (restriction, pool) in s.restricted_of(p) {
            for mana in Mana::ALL {
                let shown: u32 = s.mana_from_of(p).filter(|e| (e.snow() || part_of(e).is_some()) && e.restriction == Some(restriction)).map(|e| e.pool.get(mana)).sum();
                let n = pool.get(mana) - shown;
                if n > 0 {
                    let (filter, effect, spend_subtypes, spend_mana_value) = restriction_view(restriction);
                    summary.restricted_mana.push(RestrictedManaView {
                        r#type: Some(mana_view(mana)),
                        amount: count(n),
                        filter,
                        effect,
                        spend_subtypes,
                        spend_mana_value,
                        spend_card: restriction_card(handles, game, restriction),
                        ..Default::default()
                    });
                }
            }
        }
        // "The next spell you cast this turn can't be countered" (CR 611.2c): an effect about the player, one per activation,
        // that sits on no object.
        let waiting = s.effects.iter().filter(|e| e.controller == p && e.kind == EffectKind::NextSpellCantBeCountered).count();
        for _ in 0..waiting {
            let whose = if p == self.viewer { "you" } else { "they" };
            summary.pending_effects.push(format!("The next spell {whose} cast this turn can't be countered."));
        }
        // "You may play an additional land this turn" (CR 305.2, 611.2c): a permission about the player, one effect for each
        // resolution that gave it, on no object; the lands they add are summed. What a permanent allows (Exploration, Rites of
        // Flourishing) is read on the permanent, as every static ability is, and is no part of this line.
        let extra_lands: u32 = s.effects.iter().filter(|e| e.controller == p).map(|e| if let EffectKind::ExtraLandPlays(n) = e.kind { n } else { 0 }).sum();
        if extra_lands > 0 {
            let who = if p == self.viewer { "You" } else { "They" };
            let lands = if extra_lands == 1 { "an additional land".to_string() } else { format!("{extra_lands} additional lands") };
            summary.pending_effects.push(format!("{who} may play {lands} this turn."));
        }
        // "Target opponent skips their next X turns" (CR 500.11, 614.10): one effect for each turn still to skip, about the
        // player and on no object.
        let skips = s.effects.iter().filter(|e| e.kind == EffectKind::SkipNextTurn(p)).count();
        if skips > 0 {
            let (who, whose) = if p == self.viewer { ("You", "your") } else { ("They", "their") };
            let turns = if skips == 1 { "turn".to_string() } else { format!("{skips} turns") };
            summary.pending_effects.push(format!("{who} skip {whose} next {turns}."));
        }
        // "You control target player during that player's next turn" (CR 724.1): the control now, and each effect still
        // waiting for the player's next turn, about the player and on no object. The last created is the one that will work
        // (724.1a); each that gives an extra turn after it gives it whichever works.
        if let Some(companion) = revealed_companion(s, p) {
            summary.companion = handles.handle(companion);
        }
        let controller = s.player_controller(p);
        if controller != p {
            summary.controlled_by = seat(controller);
            let (who, whose) = if p == self.viewer { ("you", "your") } else { ("them", "their") };
            let verb = if controller == self.viewer { "control" } else { "controls" };
            // The control that works is the newest (724.1a): of a combat phase, of the turn, or of a resolution (CR 724.2).
            let working = s.effects.iter()
                .filter(|e| e.kind == EffectKind::ControlsPlayer(p) && s.in_game(e.controller))
                .max_by_key(|e| e.timestamp);
            let text = match working.map(|e| e.duration) {
                Some(Duration::EndOfCombat) => format!("{} {verb} {who} during {whose} combat phase.", self.player_name(controller)),
                Some(Duration::UntilResolved(serial)) => {
                    let what = s.stack.iter().find(|i| i.serial == serial).map_or("it", |i| self.game.name(i.object));
                    format!("{} {verb} {who} until {what} finishes resolving.", self.player_name(controller))
                }
                _ => format!("{} {verb} {who} during {whose} turn.", self.player_name(controller)),
            };
            summary.pending_effects.push(text);
        }
        for e in s.effects.iter() {
            if let EffectKind::ControlNext { player, window } = e.kind
                && player == p
            {
                let (who, whose, they) = if p == self.viewer { ("you", "your", "you take") } else { ("them", "their", "they take") };
                let verb = if e.controller == self.viewer { "control" } else { "controls" };
                let (next, extra) = match window {
                    ControlWindow::Turn { then_extra_turn } => (
                        "turn",
                        if then_extra_turn { format!(" After that turn, {they} an extra turn.") } else { String::new() },
                    ),
                    ControlWindow::CombatPhase => ("combat phase", String::new()),
                    // "While that spell is resolving" (CR 724.2): about the spell it waits on.
                    ControlWindow::Resolution => {
                        summary.pending_effects.push(format!("{} {verb} {who} while {} is resolving.", self.player_name(e.controller), self.game.name(e.affected)));
                        continue;
                    }
                };
                summary.pending_effects.push(format!("{} {verb} {who} during {whose} next {next}.{extra}", self.player_name(e.controller)));
            }
        }
        // "The 'legend rule' doesn't apply to permanents you control this turn" (CR 704.5j, 611.2c): a rule about the player, on
        // no object.
        if let Some(e) = s.effects.iter().find(|e| e.kind == EffectKind::NoLegendRule(p)) {
            let whose = if p == self.viewer { "you" } else { "they" };
            let until = if e.duration == Duration::EndOfTurn { " this turn" } else { "" };
            summary.pending_effects.push(format!("The \"legend rule\" doesn't apply to permanents {whose} control{until}."));
        }
        // "Artifact spells you cast this turn cost {1} less to cast" (CR 611.2c, 601.2f): a cost change a resolved spell or ability
        // made about the player's spells, on no object, so the page says it beside their life total in the card's own words,
        // named for the card that made it. The other seat is told whose spells it changes.
        for e in s.effects.iter() {
            if let EffectKind::SpellCostChange { card, index, player, .. } = e.kind
                && player == p
            {
                let def = game.cards.get(card);
                let text = def.lasting_cost_changes[index as usize].text;
                summary.pending_effects.push(if p == self.viewer {
                    format!("{}: {text}", def.name)
                } else {
                    format!("{}'s effect on their spells: {text}", def.name)
                });
            }
        }
        // "For one spell this turn, you may spend mana as though it were mana of any type to pay that spell's mana cost" (CR
        // 609.4b, 611.2a): a rule a resolved ability gave the player for paying their spells' mana costs, on no object, said as
        // the cost changes are, in the card's own words and named for it, until it ends or a spell uses it up.
        for e in s.effects.iter() {
            if let EffectKind::ManaCostRuleForOneSpell { card, index } = e.kind
                && e.controller == p
                && let Some(rule) = game.cards.get(card).mana_cost_spend_rules.get(index as usize)
            {
                let name = game.cards.get(card).name;
                summary.pending_effects.push(if p == self.viewer {
                    format!("{name}: {}", rule.text)
                } else {
                    format!("{name}'s effect on their spells: {}", rule.text)
                });
            }
        }
        // "The next red or green creature spell you cast this turn can be cast without paying its mana cost" (CR 611.2c, 118.9): an
        // alternative cost a resolved spell or ability gave the player's next spell, said as the cost changes are.
        for e in s.effects.iter() {
            if let EffectKind::SpellAlternative { card, index, player, words } = e.kind
                && player == p
            {
                let def = game.cards.get(card);
                // Read through the words the effect was made with ("red or green" as the Saga had it then, CR 612.1).
                let text = crate::text::changed_text(def.lasting_spell_alternatives[index as usize].text, def, game.cards, words);
                summary.pending_effects.push(if p == self.viewer {
                    format!("{}: {text}", def.name)
                } else {
                    format!("{}'s effect on their spells: {text}", def.name)
                });
            }
        }
        // A rule a resolved spell or ability gives an open set of objects (CR 611.2c: "creatures without flying can't block this
        // turn"): about no one object, and reaching ones that arrive later, so the page says it beside its controller's life
        // total too, in the card's words and named for it. The other seat is told whose it is. A rule made once for each of
        // several players (Memory Vessel's "they can't play cards from their hand") is said once, for the first of them; one
        // made twice about the same player (Summon: Yojimbo's chapters II and III, whose costs add up) is said twice.
        for (i, e) in s.effects.iter().enumerate().filter(|(_, e)| e.controller == p) {
            if let EffectKind::LastingRule { card, index, about } = e.kind
                && let Some(rule) = game.cards.get(card).lasting_rules.get(index as usize)
                && s.effects
                    .iter()
                    .take(i)
                    .find_map(|o| match o.kind {
                        EffectKind::LastingRule { card: c, index: n, about: first }
                            if o.source == e.source && o.controller == p && c == card && n == index => Some(first),
                        _ => None,
                    })
                    .is_none_or(|first| first == about)
            {
                let name = game.cards.get(card).name;
                let text = crate::text::changed_text(rule.text, game.cards.get(card), game.cards, e.words);
                summary.pending_effects.push(if p == self.viewer { format!("{name}: {text}") } else { format!("Their {name}'s effect: {text}") });
            }
            // A replacement of the declaration of blockers (CR 614.1a, 509.1: Camouflage's "this turn, instead of declaring
            // blockers, ..."): about no object either, said the same way.
            if let EffectKind::BlockersInstead { card, index } = e.kind
                && let Some(instead) = game.cards.get(card).blockers_instead.get(index as usize)
            {
                let name = game.cards.get(card).name;
                let text = instead.text;
                summary.pending_effects.push(if p == self.viewer { format!("{name}: {text}") } else { format!("Their {name}'s effect: {text}") });
            }
            // "You choose which creatures block this combat and how those creatures block" (CR 509.1: Melee): about no object,
            // said beside the life total of the player who chooses, named for the card that made it.
            if e.kind == EffectKind::ChoosesBlocks {
                let name = self.game.name(e.source);
                let until = self.until_text(e.duration);
                summary.pending_effects.push(if p == self.viewer {
                    format!("{name}: You choose which creatures block{until} and how those creatures block.")
                } else {
                    format!("Their {name}'s effect: They choose which creatures block{until} and how those creatures block.")
                });
            }
        }
        // A play rule a resolved ability gave the player for a duration (CR 611.2a, 401.2: "until end of turn, you may play cards
        // from the top of your library"): a permission about the player, on no object (the card may be gone), said in the rule's
        // own words and named for the card that gave it, as the lasting rules are.
        for e in s.effects.iter().filter(|e| e.controller == p) {
            if let EffectKind::PlayerPlayRule(ability) = e.kind {
                let name = game.cards.get(ability.card).name;
                let text = game.cards.ability(ability).text();
                summary.pending_effects.push(if p == self.viewer { format!("{name}: {text}") } else { format!("Their {name}'s effect: {text}") });
            }
            // An action a resolved spell lets the player take at a later time, until the effect ends (CR 116.2c: Guardian
            // Angel's "until end of turn, you may pay {1}"): the other seat is told of it too, and what it is about.
            if let EffectKind::PlayerSpecialAction { ability, about, .. } = e.kind {
                let name = game.cards.get(ability.card).name;
                let text = crate::prompt::players_own_text(game, self.viewer, ability, about);
                summary.pending_effects.push(if p == self.viewer { format!("{name}: {text}") } else { format!("Their {name}'s effect: {text}") });
            }
        }
        // "Whenever [event] this turn" / "when you next [event] this turn" / "until your next turn, whenever [event]" (CR 603.7b):
        // a delayed triggered ability that waits for its event, on no object, so the page says it beside its controller's life
        // total, in the ability's own words
        // and named for the object it came from (the words may say "that creature"). The other seat is told whose it is. So is
        // one that triggers at each such step for the rest of the game (paradigm, CR 702.192a): the card it came from may be
        // anywhere, or nowhere it can be seen; and one waiting for a step of an extra turn (Final Fortune's "at the beginning of
        // that turn's end step, you lose the game"), whose spell is gone; and one waiting for a step of a player's next turn (Kav
        // Landseeker's "sacrifice that token"), which outlasts the turn its source may leave in; and one waiting for an event of an object it watches
        // ("when that land dies or is put into exile, return it", earthbend), which nothing on that object shows.
        // And one riding mana in a pool ("when that mana is spent ...", Path of Ancestry), which the pool does not say.
        for d in s.delayed.iter().filter(|d| {
            d.controller == p
                && matches!(
                    d.when,
                    DelayedWhen::ThisTurn
                        | DelayedWhen::ThisCombat
                        | DelayedWhen::WatchingThisTurn
                        | DelayedWhen::Step { .. }
                        | DelayedWhen::StepOfNextTurn { .. }
                        | DelayedWhen::NextThisTurn
                        | DelayedWhen::UntilNextTurnOf(_)
                        | DelayedWhen::WatchingUntilNextTurnOf(_)
                        | DelayedWhen::ThroughNextTurnOf { .. }
                        | DelayedWhen::EachStep { .. }
                        | DelayedWhen::ExtraTurnStep { .. }
                        | DelayedWhen::NextTurnStep { .. }
                        | DelayedWhen::WhenEvent
                        | DelayedWhen::AnyOfObjectsLeaves
                        | DelayedWhen::ThatMana(_)
                )
        }) {
            let printed = game.cards.ability(d.ability).text();
            let text = match d.when {
                DelayedWhen::NextTurnStep { player, after, .. } => self.next_turn_step_text(printed, player, after),
                _ => printed.to_string(),
            };
            let from = game.cards.get(game.chars(d.source).card).name;
            summary.pending_effects.push(if p == self.viewer {
                format!("{from}: {text}")
            } else {
                format!("They have {from}'s delayed ability: {text}")
            });
        }
        // "You may activate loyalty abilities of Jace planeswalkers you control ... any time you could cast an instant"
        // (CR 606.3, 611.2c): a permission about the player, on no object.
        for e in s.effects.iter().filter(|e| e.controller == p) {
            if let EffectKind::InstantLoyalty(kind) = e.kind {
                let they = if p == self.viewer { "you" } else { "they" };
                let walkers = kind.map_or("planeswalkers".to_string(), |t| format!("{} planeswalkers", t.name()));
                let until = if e.duration == Duration::EndOfTurn { " this turn" } else { "" };
                summary.pending_effects.push(format!(
                    "{}{} may activate loyalty abilities of {walkers} {they} control any time {they} could cast an instant{until}.",
                    they[..1].to_uppercase(),
                    &they[1..]
                ));
            }
        }
        // "Your opponents can't cast spells from anywhere other than their hands" until a turn (CR 101.2, 611.2c): a restriction
        // on the player, on no object, so the player it stops is told where they may still cast from.
        for e in s.effects.iter() {
            if let EffectKind::CantCastSpellsFrom(barred, zones) = e.kind
                && barred == p
            {
                summary.pending_effects.push(self.cant_cast_text(p, zones, e.duration));
            }
        }
        // A prevention effect a spell or ability made about the player (CR 615.7: "prevent the next 3 damage that would be dealt
        // to target player"), shown beside the player it shields; one of damage to anyone (Fog) beside its controller's.
        for e in s.effects.iter() {
            let whom = match e.kind {
                EffectKind::Prevention { to: Target::Player(q), .. } if q == p => {
                    if p == self.viewer { "you" } else { "them" }
                }
                // One about an object it names more than as the damage's recipient is on that object (Maze of Ith's).
                EffectKind::Prevention { to: Target::None, card, index, .. }
                    if e.controller == p && self.game.cards.get(card).granted_preventions.get(index as usize).is_some_and(|d| d.of_it.is_none()) =>
                {
                    ""
                }
                _ => continue,
            };
            if let Some(text) = self.prevention_text(e, whom) {
                summary.pending_effects.push(text);
            }
        }
        // A player's own protection, hexproof and unchanging life total (CR 702.16j, 702.11c, 119.7-119.8): resolved effects about
        // the player (Teferi's Protection, The One Ring, Dawn's Truce), with how long they last.
        for e in s.effects.iter() {
            let you = if p == self.viewer { "You" } else { "They" };
            let text = match e.kind {
                EffectKind::PlayerProtectionFromEverything if e.controller == p => format!("{you} have protection from everything"),
                EffectKind::PlayerHexproof if e.controller == p => format!("{you} have hexproof"),
                // "Hexproof from blue and from black" (CR 702.11d, 702.11f: Veil of Summer), as its words named the colors.
                EffectKind::PlayerHexproofFrom(qualities) if e.controller == p => format!("{you} have {}", hexproof_from_text(qualities).replacen("Hexproof", "hexproof", 1)),
                EffectKind::ManaKept(mana) if e.controller == p => format!("{you} don't lose unspent {} mana as steps and phases end", mana.color().map_or("colorless", |c| c.name()).to_lowercase()),
                EffectKind::CantActivatePowerUp => "Power-up abilities can't be activated".to_string(),
                EffectKind::CreaturesAssignDamageByToughness if e.controller == p => {
                    format!("{} creatures with toughness greater than power assign combat damage equal to toughness", if p == self.viewer { "Your" } else { "Their" })
                }
                EffectKind::LifeTotalCantChange(q) if q == p => {
                    format!("{} life total can't change", if p == self.viewer { "Your" } else { "Their" })
                }
                // "You may cast [sorcery] spells as though they had flash" (CR 702.8a, 611.2c): a permission about the player, on no
                // object (Borne Upon a Wind, Teferi, Time Raveler's +1).
                EffectKind::CastAsThoughFlash(types) if e.controller == p => format!("{you} may cast {} as though they had flash", flash_spells_text(types)),
                _ => continue,
            };
            summary.pending_effects.push(format!("{text}{}.", self.effect_until_text(e)));
        }
        // "You have shroud" (CR 702.18a) and hexproof (CR 702.11c) from a static ability of a permanent, as it applies now.
        for (keyword, word) in [(Keyword::Shroud, "shroud"), (Keyword::Hexproof, "hexproof")] {
            if game.player_has(p, keyword) {
                summary.pending_effects.push(format!("{} have {word}.", if p == self.viewer { "You" } else { "They" }));
            }
        }
        // Protection (CR 702.16) from a static ability of a permanent, as it applies now: from qualities, worded as a permanent's
        // (Serra's Emissary's chosen card type), then from players (CR 702.16k) - "each of your opponents" when it covers every
        // one of them (Absolute Virtue), else the players by name.
        let protection = game.player_static_protection(p);
        if let Some(text) = protection.and_then(|given| self.protection_text(&Chars { protection_players: 0, ..given })) {
            let you = if p == self.viewer { "You" } else { "They" };
            summary.pending_effects.push(format!("{you} have {}.", text.replacen("Protection", "protection", 1)));
        }
        let opponents: Vec<PlayerId> = s.opponents(p).collect();
        let from: Vec<PlayerId> =
            opponents.iter().copied().filter(|&o| protection.is_some_and(|given| given.protection_players & (1 << o.0) != 0)).collect();
        if !from.is_empty() {
            let you = if p == self.viewer { "You" } else { "They" };
            let whom = if from.len() == opponents.len() && from.len() > 1 {
                format!("each of {} opponents", if p == self.viewer { "your" } else { "their" })
            } else {
                let names: Vec<String> =
                    from.iter().map(|o| self.names.get(o.0 as usize).cloned().unwrap_or_else(|| format!("player {}", o.0 + 1))).collect();
                names.join(" and from ")
            };
            summary.pending_effects.push(format!("{you} have protection from {whom}."));
        }
        // "Players can't gain life" (CR 119.7): from a permanent's static ability while it is on the battlefield, or a resolved
        // effect about the player (Screaming Nemesis's "for the rest of the game"), as it applies now.
        // "Can't lose life" (CR 119.8) likewise, from a static ability; both at once are a life total that can't change
        // (Platinum Emperion).
        let you = p == self.viewer;
        match (game.cant_gain_life(p), game.cant_lose_life(p)) {
            (true, true) => summary.pending_effects.push(format!("{} life total can't change.", if you { "Your" } else { "Their" })),
            (true, false) => summary.pending_effects.push(format!("{} can't gain life.", if you { "You" } else { "They" })),
            (false, true) => summary.pending_effects.push(format!("{} can't lose life.", if you { "You" } else { "They" })),
            (false, false) => {}
        }
        // "Damage can't be prevented this turn" (CR 615.12: Skullcrack, Stomp): a rule of the game for the turn, true of the
        // damage dealt to either player and their permanents, so shown beside each.
        if s.turn.no_prevention_turn == s.turn.number {
            summary.pending_effects.push("Damage can't be prevented this turn.".to_string());
        }
        // What keeps the player in the game, or out of winning it (CR 104.2b, 104.3), and how damage and counters reach them
        // (CR 702.90b, 122.1), from the static abilities that apply now: Platinum Angel, Phyrexian Unlife, Melira.
        let (they, them) = if p == self.viewer { ("You", "you") } else { ("They", "them") };
        let reasons = [LossReason::Life, LossReason::EmptyLibrary, LossReason::Poison, LossReason::CommanderDamage, LossReason::Effect];
        if reasons.iter().all(|&r| game.doesnt_lose(p, r)) {
            summary.pending_effects.push(format!("{they} can't lose the game."));
        } else if game.doesnt_lose(p, LossReason::Life) {
            summary.pending_effects.push(format!("{they} don't lose the game for having 0 or less life."));
        }
        if game.cant_win(p) {
            summary.pending_effects.push(format!("{they} can't win the game."));
        }
        if game.damage_as_though_infect(p) {
            summary.pending_effects.push(format!("Damage is dealt to {them} as though its source had infect."));
        }
        if game.player_counters_banned(p, PlayerCounter::Poison) {
            summary.pending_effects.push(format!("{they} can't get poison counters."));
        }
        if player.room != 0
            && let Some(dungeon) = game.cards.undercity
        {
            let label = label_text(&Label::Card(dungeon, player.room - 1));
            summary.dungeon = "Undercity".into();
            summary.dungeon_room = label.split(" \u{2014} ").next().unwrap_or(&label).to_string();
        }
        summary
    }

    /// A delayed ability waiting for a step of `player`'s next turn (`DelayedWhen::NextTurnStep`, made on turn `after`), its
    /// printed words ("At the beginning of the end step on your next turn, sacrifice that token.") said for where things stand:
    /// once that turn has begun it is "this turn's end step", not the turn after it; before then the other seat reads it as
    /// "their next turn", not its own.
    fn next_turn_step_text(&self, printed: &str, player: PlayerId, after: u32) -> String {
        let Some((head, body)) = printed.split_once(" on your next turn") else { return printed.to_string() };
        let s = &self.game.state;
        if s.turn.active == player && s.player(player).turn_began > after {
            match head.split_once(" of the ") {
                Some((at, step)) => format!("{at} of this turn's {step}{body}"),
                None => printed.to_string(),
            }
        } else {
            format!("{head} on {} next turn{body}", if player == self.viewer { "your" } else { "their" })
        }
    }

    /// "You can't cast spells from anywhere other than your hand until Bot1's next turn", as `viewer` reads a restriction on
    /// `p` (CR 101.2), read of `p`'s own zones.
    fn cant_cast_text(&self, p: PlayerId, zones: CastZones, duration: Duration) -> String {
        let (who, whose) = if p == self.viewer { ("You", "your") } else { ("They", "their") };
        let barred = |kind: ZoneKind| zones.contains(p, Zone::new(kind, p));
        let open: Vec<ZoneKind> = ZoneKinds::CAST_FROM.into_iter().filter(|&z| !barred(z)).collect();
        let from = match open.as_slice() {
            [] => String::new(),
            [only] => format!(" from anywhere other than {whose} {}", only.name().to_lowercase()),
            _ => {
                let names: Vec<String> =
                    ZoneKinds::CAST_FROM.into_iter().filter(|&z| barred(z)).map(|z| z.name().to_lowercase()).collect();
                format!(" from {whose} {}", names.join(" or "))
            }
        };
        let until = match duration {
            Duration::UntilNextTurnOf(q) if q == p && q != self.viewer => format!(" until {whose} next turn"),
            _ => self.until_text(duration),
        };
        format!("{who} can't cast spells{from}{until}.")
    }

    /// A prevention effect a spell or ability made (CR 615, 611.2), as the object or player it is about shows it: "Prevent the
    /// next 3 damage that would be dealt to it this turn (Healing Salve)." `whom` is "it", "you", "them" or empty for damage
    /// to anyone.
    fn prevention_text(&self, e: &ContinuousEffect, whom: &str) -> Option<String> {
        let EffectKind::Prevention { card, index, shield, .. } = e.kind else { return None };
        let card = self.game.cards.get(card);
        let def = card.granted_preventions.get(index as usize)?;
        let damage = def.damage;
        // Part of it (CR 615.1): "Prevent half, rounded down, of the next damage ...".
        let part = def.portion.map(|p| format!("{} ", p.words)).unwrap_or_default();
        let how = match shield {
            Shield::All => format!("Prevent {part}all {damage}"),
            Shield::Next(n) => format!("Prevent {part}the next {n} {damage}"),
            // CR 615.8: the next time it would be dealt, all of it (or the part of it the effect says).
            Shield::NextTime => format!("Prevent {part}the next {damage}"),
        };
        let to = match card.granted_preventions.get(index as usize)?.of_it {
            Some(of_it) if whom == "it" => format!(" {of_it}"),
            _ if whom.is_empty() => String::new(),
            _ => format!(" to {whom}"),
        };
        // The damage in its card's words, as the effect was made with them (CR 611.2c, 612.1): Surge of Salvation's "damage
        // from black and/or red sources".
        let what = crate::text::changed_text(&format!("{how} that would be dealt{to}"), card, self.game.cards, e.words);
        Some(format!("{what}{} ({}).", self.effect_until_text(e), card.name))
    }

    /// How long an effect lasts, as `viewer` reads it: " this turn", " until your next turn", " until Bot1's next turn", or
    /// nothing for one that lasts as long as its object.

    /// Source-dependent effects carry their source and controller; the affected object alone cannot name their duration.
    fn effect_until_text(&self, e: &ContinuousEffect) -> String {
        let from = self.game.name(e.source);
        match e.duration {
            Duration::WhileSourceTapped => format!(" for as long as {from} remains tapped"),
            Duration::WhileSourceTappedAndControlled => {
                let whose = if e.controller == self.viewer { "your".to_string() }
                    else { format!("{}'s", self.player_name(e.controller)) };
                format!(" for as long as {from} remains tapped and under {whose} control")
            }
            Duration::WhileSourceControlled => {
                let whose = if e.controller == self.viewer { "your".to_string() }
                    else { format!("{}'s", self.player_name(e.controller)) };
                format!(" for as long as {from} remains under {whose} control")
            }
            Duration::WhileSourceOnBattlefield => format!(" for as long as {from} remains on the battlefield"),
            Duration::AsLongAs(card, index) => self.game.cards.get(card).lasting.get(index as usize)
                .map_or(String::new(), |l| format!(" for as long as {}", l.text.replace("{source}", from))),
            other => self.until_text(other),
        }
    }

    fn until_text(&self, duration: Duration) -> String {
        match duration {
            Duration::EndOfTurn => " this turn".to_string(),
            Duration::EndOfCombat => " this combat".to_string(),
            Duration::EndOfStep => " until this step ends".to_string(),
            Duration::UntilNextStepOf { step, player } | Duration::UntilEndOfNextStepOf { step, player } => {
                let whose = player.map_or_else(|| "the".to_string(), |p| if p == self.viewer { "your".to_string() } else { format!("{}'s", self.player_name(p)) });
                let end = if matches!(duration, Duration::UntilEndOfNextStepOf { .. }) { "end of " } else { "beginning of " };
                format!(" until the {end}{whose} next {}", step.name())
            }
            Duration::DuringControllersNextUntapSteps(n) => format!(" during its controller's next {n} untap steps"),
            Duration::UntilNextTurnOf(q) if q == self.viewer => " until your next turn".to_string(),
            Duration::UntilNextTurnOf(q) => format!(" until {}'s next turn", self.names.get(q.index()).cloned().unwrap_or_default()),
            Duration::DuringControllersNextTurn(_) => " during its controller's next turn".to_string(),
            Duration::DuringItsControllersNextUntapStep => " during its controller's next untap step".to_string(),
            Duration::UntilItsControllersNextUntapStep => " until its controller's next untap step".to_string(),
            Duration::DuringNextUntapStepOf(q) if q == self.viewer => " during your next untap step".to_string(),
            Duration::DuringNextUntapStepOf(q) => format!(" during {}'s next untap step", self.names.get(q.index()).cloned().unwrap_or_default()),
            Duration::EndOfExtraTurn(_) => " during the extra turn".to_string(),
            Duration::WhileTapped => " for as long as it remains tapped".to_string(),
            Duration::WhileCounter(kind) => format!(" for as long as it has a {} counter on it", kind.name()),
            _ => String::new(),
        }
    }

    fn zone_view(&self, kind: ZoneKind, owner: PlayerId, handles: &mut HandleSpace, visible: &HashSet<ObjectId>) -> ZoneView {
        let s = &self.game.state;
        let mut contents: Vec<ObjectId> = match kind {
            ZoneKind::Library => s.zone(Zone::library(owner)).to_vec(),
            ZoneKind::Hand => s.zone(Zone::hand(owner)).to_vec(),
            ZoneKind::Graveyard => s.zone(Zone::graveyard(owner)).to_vec(),
            // The phased-out permanents too: players know of them though the game treats them as though they don't exist (CR
            // 702.26b), each shown as phased out.
            ZoneKind::Battlefield => s.battlefield().iter().chain(s.zone(Zone::PHASED_OUT)).copied().collect(),
            ZoneKind::Stack => stack_entries(s).iter().map(StackEntry::key).collect(),
            ZoneKind::Exile => s.seats().flat_map(|p| s.zone(Zone::exile(p)).to_vec()).collect(),
            ZoneKind::Command => s.zone(Zone::COMMAND).iter().copied().filter(|&id| s.obj(id).owner == owner).collect(),
            ZoneKind::Sideboard => s.zone(Zone::sideboard(owner)).to_vec(),
            ZoneKind::Gone | ZoneKind::PhasedOut => Vec::new(),
        };
        let count = contents.len() as i32;
        let zone = Zone::new(kind, owner);
        let contents_visible = sees_into(self.game, self.viewer, zone);
        let mut view = ZoneView {
            kind: Some(zone_kind_view(kind)),
            owner: if kind == ZoneKind::Command { seat(owner) } else { zone_owner(zone) },
            count,
            contents_visible,
            ..Default::default()
        };
        if contents_visible {
            contents.retain(|id| visible.contains(id));
            view.contents = contents.into_iter().map(|id| handles.handle(id)).collect();
        } else if kind == ZoneKind::Sideboard {
            // Another player's sideboard is closed, but the companion they revealed is in it for everyone to see (CR 103.2b):
            // its contents are that card alone, the count still the whole of it.
            view.contents = revealed_companion(s, owner).into_iter().map(|id| handles.handle(id)).collect();
        }
        view
    }

    fn combat(&self, handles: &mut HandleSpace) -> CombatView {
        let s = &self.game.state;
        let mut view = CombatView::default();
        for a in &s.attackers {
            let (target_kind, target_player, target_permanent) = match a.target {
                Target::Player(p) => (AttackTargetKindView::Player, seat(p), ViewHandle::NONE),
                Target::Object(id) => {
                    let kind = if self.game.chars(id).is(CardType::Battle) {
                        AttackTargetKindView::Battle
                    } else {
                        AttackTargetKindView::Planeswalker
                    };
                    (kind, 0, handles.handle(id))
                }
                _ => (AttackTargetKindView::Player, 0, ViewHandle::NONE),
            };
            view.attackers.push(AttackerView {
                attacker: handles.handle(a.id),
                target_kind,
                target_player,
                target_permanent,
                was_blocked: a.blocked,
                band: crate::prompt::wire(a.band),
            });
        }
        for a in &s.attackers {
            let blockers: Vec<ViewHandle> = s.blocks.iter().filter(|b| b.attacker == a.id).map(|b| handles.handle(b.blocker)).collect();
            if !blockers.is_empty() {
                view.blocks.push(BlockView { attacker: handles.handle(a.id), blockers });
            }
        }
        view
    }

    /// An ability on the stack, as a client draws it: the source's name and the ability's text.
    fn describe_ability(&self, item: &StackItem, handle: ViewHandle, handles: &mut HandleSpace) -> ObjectView {
        let game = self.game;
        let source = game.state.obj(item.object);
        let def = game.cards.get(game.chars(item.object).card);
        // The words it kept as it was put on the stack, whatever has changed its source's text since (CR 113.7a, 612.1).
        let text = crate::text::changed_text(game.cards.ability(item.ability).text(), def, game.cards, item.words);
        let mut view = ObjectView {
            handle,
            zone: Some(ZoneKindView::Stack),
            kind: ObjectKindView::AbilityOnStack,
            owner: seat(source.owner),
            controller: seat(item.controller),
            known: true,
            card_id: def.name.to_string(),
            name: def.name.to_string(),
            oracle_text: text,
            ..Default::default()
        };
        // The creature type revealed as its cost was paid (`pay::source::REVEAL_SECRET_TYPE`, CR 601.2h) is public, as the one a spell's
        // cost announced is (`describe`): it decides what the ability does, and the permanent that chose it may be gone.
        if let Some(sub) = item.announced_type() {
            view.choices.push(ChoiceView { key: "creature type".into(), value: sub.name().to_string(), ..Default::default() });
        }
        for t in self.game.state.targets(item) {
            if let Some(message) = target_view(game, handles, *t) {
                view.targets.push(SpellTargetView {
                    player: message.player,
                    object: message.object,
                    text: String::new(),
                    still_legal: true,
                });
            }
        }
        view
    }

    /// What the layers gave an object's abilities and took from them (CR 613.1f), against the abilities it started with: the
    /// card's own, or a copy's. A keyword or ability it has that it did not start with is granted, and one it started with
    /// and has not is lost. The abilities a land has from its basic land types are the rules' and are neither. Nothing is
    /// allocated for an object the layers left alone, which is nearly every one.
    fn ability_changes(&self, view: &mut ObjectView, id: ObjectId, c: &Chars, copy: Option<Copiable>) {
        let cards = self.game.cards;
        let def = cards.get(c.card);
        let base = Keywords(def.printed_keywords().0 | copy.map_or(0, |copy| copy.extra_keywords.0));
        if c.keywords != base {
            for (keyword, words) in KEYWORD_WORDS {
                if c.keywords.has(keyword) && !base.has(keyword) {
                    view.granted_abilities.push(AbilityTextView { text: words.to_string(), spent: false });
                } else if base.has(keyword) && !c.keywords.has(keyword) {
                    view.lost_abilities.push(words.to_string());
                }
            }
        }
        // Toxic N (CR 702.164): its printed toxic is on its text, so what it has beyond that is granted, as one line of its
        // total (CR 702.164b), and printed toxic it has no more is lost - unless it lost all its abilities, which the walk of
        // its text below says, and after which all the toxic it has was granted.
        let printed_toxic = if c.lost_all { 0 } else { def.toxic };
        if c.toxic > printed_toxic {
            view.granted_abilities.push(AbilityTextView { text: format!("Toxic {}", c.toxic - printed_toxic), spent: false });
        } else if c.toxic < printed_toxic {
            view.lost_abilities.push(format!("Toxic {printed_toxic}"));
        }
        // Riot (CR 702.136): as toxic, the instances beyond its printed one are granted, each its own line (CR 702.136b), and a
        // printed riot it has no more is lost.
        let printed_riot = if c.lost_all { 0 } else { u16::from(def.riot) };
        for _ in printed_riot..c.riot {
            view.granted_abilities.push(AbilityTextView { text: "Riot".to_string(), spent: false });
        }
        if c.riot < printed_riot {
            view.lost_abilities.push("Riot".to_string());
        }
        // "Hexproof from [quality]" (CR 702.11d): the qualities it has and did not start with are granted, those it started
        // with and has not are lost.
        if c.hexproof_from != def.hexproof_from {
            let granted = HexproofFrom(c.hexproof_from.0 & !def.hexproof_from.0);
            let lost = HexproofFrom(def.hexproof_from.0 & !c.hexproof_from.0);
            if !granted.is_empty() {
                view.granted_abilities.push(AbilityTextView { text: hexproof_from_text(granted), spent: false });
            }
            if !lost.is_empty() {
                view.lost_abilities.push(hexproof_from_text(lost));
            }
        }
        // Protection (CR 702.16) an effect or another permanent's static ability gave it (Mother of Runes, Akroma's Memorial):
        // no line of its own says so. One its own text prints (Progenitus, a leveled Hexdrinker, True-Name Nemesis) is that line.
        if !view.oracle_text.to_lowercase().contains("protection from") {
            if let Some(text) = self.protection_text(c) {
                view.granted_abilities.push(AbilityTextView { text, spent: false });
            }
        } else {
            // Its own text prints a protection: what resolved effects gave it besides (Mother of Runes on herself) is shown
            // on its own line, read from the effects. (A static ability of another permanent giving more is not told apart.)
            let mut given = *c;
            given.protection = ColorSet::NONE;
            given.protection_spared = SparedProtection::NONE;
            given.protection_colorless = false;
            given.protection_players = 0;
            given.protection_types = TypeSet::NONE;
            given.protection_subtypes = SubtypeSet::NONE;
            given.protection_mana_value = None;
            given.protection_colored_spells = false;
            given.protection_everything = false;
            for e in self.game.state.effects.iter().filter(|e| e.affected == id) {
                match e.kind {
                    EffectKind::Protection(colors) => given.protection = ColorSet(given.protection.0 | colors.0),
                    EffectKind::ProtectionFromColorless => given.protection_colorless = true,
                    EffectKind::ProtectionFromTypes(types) => given.protection_types = TypeSet(given.protection_types.0 | types.0),
                    EffectKind::ProtectionFromSubtype(t) => given.protection_subtypes = given.protection_subtypes.with(t),
                    EffectKind::ProtectionFromManaValueAtLeast(least) => given.protect_from_mana_value_at_least(least),
                    EffectKind::ProtectionFromColoredSpells => given.protection_colored_spells = true,
                    EffectKind::ProtectionFromEverything => given.protection_everything = true,
                    EffectKind::ProtectionFromPlayer(p) => given.protection_players |= 1 << p.0,
                    _ => {}
                }
            }
            if let Some(text) = self.protection_text(&given) {
                view.granted_abilities.push(AbilityTextView { text, spent: false });
            }
        }
        let printed = |ability: AbilityRef| {
            (ability.card == c.card && usize::from(ability.index) < def.abilities.len())
                // A Room's abilities are its doors' (CR 709.5): the layers give the unlocked ones.
                || cards.halves[c.card.0 as usize].is_some_and(|(left, right)| ability.card == left || ability.card == right)
                || copy.is_some_and(|copy| copy.adds_ability(ability))
        };
        for (nth, ability) in c.abilities.iter().flatten().copied().enumerate() {
            // What bestow gives a permanent that became a copy of something (CR 702.103b) is in no text the copy shows, but another
            // card's with bestow.
            if def.bestow.is_none() && cards.bestowed_aura(self.game.state.obj(id)).is_some_and(|aura| ability == AbilityRef::enchant(aura)) {
                view.granted_abilities.push(AbilityTextView { text: "Enchant creature".to_string(), spent: false });
            }
            // An enchant ability (CR 702.5a) is on the card's text, or in the words of the effect that gave it.
            if ability.card != cards.intrinsic && !ability.is_enchant() && !printed(ability) {
                // In the words of the text that gave it (CR 612.3).
                let text = crate::text::changed_text(cards.ability(ability).text(), cards.get(ability.card), cards, self.game.ability_words(id, nth));
                view.granted_abilities.push(AbilityTextView { text, spent: false });
            }
        }
        for index in 0..def.abilities.len().min(c.abilities.len()) {
            let ability = AbilityRef { card: c.card, index: index as u8 };
            if !c.abilities.contains(&Some(ability)) {
                view.lost_abilities.push(def.abilities[index].text().to_string());
            }
        }
        let lost_all = Query::lost_all_abilities(self.game, id);
        // Its printed enchant ability (CR 702.5a) is the card's `enchant`, not one of its `abilities`: lost alone - Animate
        // Dead's and Takklemaggot's "it loses 'enchant creature'" (`EffectKind::LoseEnchant`, CR 613.1f) - its line, "Enchant
        // ...", is lost. With all its abilities, the walk below names it.
        if !lost_all
            && def.enchant.is_some()
            && !c.abilities().any(|a| a == AbilityRef::enchant(c.card))
            && let Some(line) = view.oracle_text.split('\n').find(|line| line.starts_with("Enchant "))
        {
            view.lost_abilities.push(line.to_string());
        }
        // Lost all its abilities (CR 613.1f): its static abilities, cost changes, replacement effects and other rules lines
        // are gone too, which no keyword or ability above names. A line of keywords alone, or one of the abilities above, is
        // judged above, so a keyword or ability had again after the loss is not called lost.
        if lost_all {
            // A line that is reminder text alone ("({T}: Add {R} or {G}.)") reminds of the abilities of a basic land type
            // (CR 305.6): lost only if the land no longer has one, as under Humility, not under Blood Sun's "except mana
            // abilities", which keeps them.
            let intrinsic = c.abilities().any(|a| a.card == cards.intrinsic);
            let judged = |line: &str| {
                let words = without_reminder(line);
                if words.trim().is_empty() && intrinsic {
                    return true;
                }
                let keyword = |part: &str| {
                    KEYWORD_WORDS.iter().any(|(_, w)| w.trim_end_matches('.').eq_ignore_ascii_case(part.trim().trim_end_matches('.')))
                };
                // "Hexproof from [quality]" is judged with the qualities above.
                (!words.is_empty() && words.split(',').all(keyword))
                    || words.starts_with("Hexproof from")
                    || def.abilities.iter().any(|a| without_reminder(a.text()) == words)
            };
            let rest: Vec<String> =
                view.oracle_text.split('\n').filter(|line| !line.trim().is_empty() && !judged(line)).map(str::to_string).collect();
            view.lost_abilities.extend(rest);
        }
    }

    /// The qualities an object has protection from (CR 702.16a), worded as printed cards word them: "Protection from
    /// everything", "Protection from black and from red", "Protection from creatures", "Protection from <player>". None when
    /// it has none.
    fn protection_text(&self, c: &Chars) -> Option<String> {
        protection_words(c, self.names)
    }

    /// A standing permission to play a card, as the viewer reads it: who may, what, and until when.
    fn permission_text(&self, permission: &PlayPermission, card: ObjectId) -> String {
        let mine = permission.player == self.viewer;
        let (prefix, whose) = if mine {
            (String::new(), "your".to_string())
        } else {
            let name = self.names.get(permission.player.index()).cloned().unwrap_or_default();
            (format!("{name}: "), "their".to_string())
        };
        let grant = permission.grant;
        let window = match grant.expiry {
            Expiry::Never => "while it stays here".to_string(),
            Expiry::EndOfTurn => "this turn".to_string(),
            Expiry::EndOfYourNextTurn => format!("until {whose} next turn ends"),
            Expiry::UntilYourNextEndStep => format!("until {whose} next end step"),
            Expiry::UntilYourNextStep(step) => format!("until {whose} next {} begins", step.name()),
            Expiry::UntilNextTurnOf(player) => format!("until {} next turn", if player == self.viewer { "your".to_string() } else { format!("{}'s", self.names.get(player.index()).cloned().unwrap_or_default()) }),
            // Named as the permanent is now: a transformed one by its other face (CR 712.15).
            Expiry::WhileControls(source) => {
                let name = self.game.cards.get(self.game.chars(source).card).name;
                format!("for as long as {} control {name}", if mine { "you" } else { "they" })
            }
            Expiry::UntilAnotherExiledWith(source) => {
                let name = self.game.cards.get(self.game.chars(source).card).name;
                format!("until {} exile another card with {name}", if mine { "you" } else { "they" })
            }
        };
        let mut text = format!("{prefix}{} {window}", if grant.lands { "Playable" } else { "Castable" });
        // A condition the permission stands under is said, so one not met reads as the conditional it is.
        let who = if mine { "you" } else { "they" };
        match grant.when {
            Some(PlayCondition::AttackedWithThisTurn(subtype)) => text.push_str(&format!(", if {who} attacked with a {}", subtype.name())),
            Some(PlayCondition::ControlsSubtype(subtype)) => text.push_str(&format!(", if {who} control a {}", subtype.name())),
            // Named as the object is now, or as it last was if it has left (CR 400.7).
            Some(PlayCondition::PutCounterOnThisTurn(object, kind)) => {
                let name = self.game.cards.get(self.game.chars(object).card).name;
                text.push_str(&format!(", during any turn {who} put a {} counter on {name}", kind.name()))
            }
            Some(PlayCondition::DuringYourTurn) => text.push_str(&format!(", during {whose} turn")),
            None => {}
        }
        // "A card exiled with [it]" (CR 607.2a): one card of those it covers, then it is used up.
        if let Playable::ExiledWith { by, one: true } = permission.what {
            let name = self.game.cards.get(self.game.state.obj(by.object).card).name;
            text.push_str(&format!(", one card exiled with {name}"));
        }
        if grant.adventure_only {
            text.push_str(", as an Adventure");
        }
        if grant.sorcery_speed {
            text.push_str(", as a sorcery");
        }
        if grant.later_turns {
            text.push_str(", on a later turn");
        }
        if grant.flashback {
            text.push_str(", then exiled");
        }
        if grant.harmonize {
            text.push_str(", for its harmonize cost, then exiled");
        }
        match grant.exile_instead {
            ExileInstead::Never => {}
            ExileInstead::BottomOfLibrary => text.push_str(", put on the bottom of its owner's library instead of into the graveyard"),
            _ => text.push_str(", exiled instead of put into the graveyard"),
        }
        // What the permission adds to playing it, for what the card can be played as: a spell's extra cost (CR 601.2f), a land's
        // entering tapped (CR 614.1c). A modal double-faced card may be either (CR 712.3, 712.9), and so may a land
        // with an Adventure or a way to cast it face down (`CardDef::can_be_cast`).
        let chars = self.game.chars(card);
        let def = self.game.cards.get(chars.card);
        let land = chars.is(CardType::Land) || def.back_land;
        let spell = def.can_be_cast();
        if grant.more > 0 && spell {
            text.push_str(&format!(", a spell costs {{{}}} more", grant.more));
        }
        if grant.life_for_mana_value && spell {
            text.push_str(", a spell for life equal to its mana value");
        }
        // What a spell cast by it is waterbent for, where that is the cost it names instead of its mana cost (CR 701.67a, 118.9).
        // An {X} defined as the spell's mana value is read of the face cast (`PlayGrant::x_is_mana_value`): said so, since a
        // split or adventurer card's faces have their own.
        if let Some(instead) = grant.instead.filter(|_| grant.waterbend && spell) {
            if grant.x_is_mana_value {
                text.push_str(&format!(", a spell by waterbending {instead}, where X is its mana value"));
            } else {
                text.push_str(&format!(", a spell by waterbending {instead}"));
            }
        }
        if grant.lands && grant.enters_tapped && land {
            text.push_str(", a land enters tapped");
        }
        text
    }

    /// Each resolved rule about an open set that takes `id` in now (CR 611.2c), on its face in its card's words and named for
    /// it: no ability of the object says so. `spells` is for a spell on the stack, which shows only the rules about spells
    /// (`LastingRuleKind::about_spells`); no other object is taken in by one.
    fn lasting_rules(&self, view: &mut ObjectView, id: ObjectId, spells: bool) {
        let game = self.game;
        for e in game.state.effects.iter() {
            if let EffectKind::LastingRule { card, index, .. } = e.kind
                && let Some(rule) = game.cards.get(card).lasting_rules.get(index as usize)
                && rule.rule.about_spells() == spells
                && game.lasting_rule_applies(e, id)
            {
                let name = game.cards.get(card).name;
                let text = crate::text::changed_text(rule.text, game.cards.get(card), game.cards, e.words);
                view.granted_abilities.push(AbilityTextView { text: format!("{text} ({name})"), spent: false });
            }
        }
    }

    fn describe(&self, id: ObjectId, handle: ViewHandle, item: Option<StackItem>, handles: &mut HandleSpace) -> ObjectView {
        let game = self.game;
        let s = &game.state;
        let obj = s.obj(id);
        let c = game.chars(id);
        let def = game.cards.get(c.card);
        // A phased-out permanent is shown as the permanent it still is (CR 702.26d), marked phased out.
        let phased_out = obj.zone.is(ZoneKind::PhasedOut);
        let on_battlefield = obj.zone.is(ZoneKind::Battlefield) || phased_out;
        let zone = if item.is_some() { Zone::STACK } else { obj.zone };

        let mut counters: Vec<CounterView> = CounterKind::ALL
            .iter()
            .filter(|k| obj.counters(**k) > 0)
            .map(|k| CounterView { name: k.name().to_string(), count: i32::from(obj.counters(*k)) })
            .collect();
        counters.sort_by(|a, b| a.name.cmp(&b.name));

        // What was chosen for it that the text it has now refers to (CR 607.2d, 607.5): a choice made by a text it no longer
        // has as its own - before it became a copy of something else - is no part of the permanent shown.
        let mut choices = Vec::new();
        let text = game.cards.linked_to(s, id);
        if let Some(color) = s.chosen_color(text) {
            choices.push(ChoiceView { key: "color".into(), value: color.name().to_string(), ..Default::default() });
        }
        if let Some(sub) = s.chosen_subtype(text) {
            let key = crate::text::subtype_kind(sub);
            choices.push(ChoiceView { key: key.into(), value: sub.name().to_string(), ..Default::default() });
        }
        if let Some([first, second]) = s.chosen_subtype_pair(text) {
            for (ordinal, sub) in [("first", first), ("second", second)] {
                choices.push(ChoiceView { key: format!("{ordinal} {}", crate::text::subtype_kind(sub)), value: sub.name().to_string(), ..Default::default() });
            }
        }
        // A type chosen in secret is shown only to the player who chose it, until it is revealed as a cost (CR 607.2d): then it is
        // the announced type of the ability on the stack, below.
        if let Some((sub, chooser)) = s.secret_subtype(text)
            && chooser == self.viewer
        {
            choices.push(ChoiceView { key: "secret creature type".into(), value: sub.name().to_string(), ..Default::default() });
        }
        if let Some(p) = s.chosen_player(text) {
            choices.push(ChoiceView { key: "player".into(), value: seat(p).to_string(), ..Default::default() });
        }
        if let Some(card) = s.chosen_card(text) {
            choices.push(ChoiceView { key: "name".into(), value: game.cards.get(card).name.to_string(), ..Default::default() });
        }
        // One of the words its text offered to choose between as it entered (CR 607.2f), by the word: "Jeskai", "Odd" - or a card
        // type (CR 607.2d), said to be one.
        if let Some(chosen) = s.chosen_option(text) {
            let label = Label::Option(chosen.card, chosen.index).with_words(Query::words(game, id));
            let value = label_text_in(game.cards, &label).into_owned();
            let key = if CardType::WORDS.contains(&value.as_str()) { "card type" } else { "option" };
            choices.push(ChoiceView { key: key.into(), value, ..Default::default() });
        }
        if let Some(chosen) = s.chosen_number(text) {
            choices.push(ChoiceView { key: "number".into(), value: chosen.to_string(), ..Default::default() });
        }
        // The permanent chosen as it entered (CR 614.12a, 607.2d) or as an ability of it resolved (Zenos yae Galvus's), while it
        // is still that permanent on the battlefield: one that left, or came back as a new object (CR 400.7), is chosen no
        // longer. Named as it shows there, and pointed at.
        if let Some(chosen) = s.chosen_object(text)
            && s.obj(chosen).became.is_none()
            && s.obj(chosen).zone.is(ZoneKind::Battlefield)
        {
            let shown = game.chars(chosen);
            let key = if shown.is(CardType::Creature) { "creature" } else { "permanent" };
            let value = game.cards.get(shown.card).name.to_string();
            choices.push(ChoiceView { key: key.into(), value, object: handles.handle(chosen) });
        }
        // The creature type chosen as the spell's cost was announced (`PayRule::announces`, CR 601.2b) is public: it decides what
        // the spell does, and the creatures beheld may be of several types.
        if let Some(sub) = item.as_ref().and_then(StackItem::announced_type) {
            choices.push(ChoiceView { key: "creature type".into(), value: sub.name().to_string(), ..Default::default() });
        }
        choices.sort_by(|a, b| a.key.cmp(&b.key));

        let effect = |kind: EffectKind| s.effects.iter().any(|e| e.affected == id && e.kind == kind);
        // A noncreature permanent has no power or toughness (CR 208.3), but its face still prints the box (a Vehicle's): drawn
        // as printed. Never for a face-down permanent, whose face is hidden (CR 708.2a), nor for a bestowed Aura.
        let printed_pt = printed_box(on_battlefield && !obj.face_down && !obj.bestowed && !c.is(CardType::Creature), def);
        let mut view = ObjectView {
            handle,
            // An object that has become another is a former one (CR 400.7), whatever zone it is recorded in.
            zone: Some(if obj.became.is_some() { ZoneKindView::Gone } else { zone_kind_view(zone.kind()) }),
            zone_owner: if zone.is(ZoneKind::Command) { seat(obj.owner) } else { zone_owner(zone) },
            kind: if obj.card_copy {
                ObjectKindView::CardCopy
            } else if obj.token {
                ObjectKindView::Token
            } else if game.cards.is_emblem(obj) {
                ObjectKindView::Emblem
            } else {
                ObjectKindView::Card
            },
            owner: seat(obj.owner),
            controller: seat(obj.controller),
            commander: obj.commander,
            commander_cast_count: if obj.commander { game.commander_cast_count(obj.commander_id.unwrap_or(id)) as i32 } else { 0 },
            commander_damage: if obj.commander {
                s.seats().map(|p| CommanderDamageView {
                    player: seat(p),
                    damage: game.commander_damage(obj.commander_id.unwrap_or(id), p) as i32,
                }).collect()
            } else { Vec::new() },
            known: true,
            card_id: def.name.to_string(),
            name: def.name.to_string(),
            mana_cost: cost_text(def),
            mana_value: Query::mana_value(game, id) as i32,
            oracle_text: crate::text::changed_text(def.text, def, game.cards, if phased_out { current_words(game.cards, s, id) } else { Query::words(game, id) }),
            supertypes: supertypes_view(c.supertypes),
            card_types: types_view(c.types),
            subtypes: subtypes_view(c.subtypes),
            colors: colors_view(c.colors),
            power: c.power.map(i32::from),
            toughness: c.toughness.map(i32::from),
            tapped: obj.tapped,
            damage_marked: obj.damage as i32,
            counters,
            summoning_sick: on_battlefield && summoning_sick(game.cards, s, &game.log, id),
            produces_mana: c.abilities().any(|a| matches!(game.cards.ability(a), AbilityDef::Activated(d) if d.is_mana_ability())),
            monstrous: obj.marks.monstrous,
            solved: on_battlefield && obj.marks.solved,
            suspected: on_battlefield && effect(EffectKind::Suspected),
            ring_bearer: game.is_ring_bearer(id),
            phased_out,
            station_pt: cantrip_oracle::station_pt(def.name).unwrap_or_default().to_string(),
            printed_power: printed_pt.map(|(p, _)| p),
            printed_toughness: printed_pt.map(|(_, t)| t),
            exerted: obj.marks.exerted_by != 0,
            saddled: game.is_saddled(id),
            // By a resolved goad or a static ability that says it is goaded (CR 701.15a): every Tribble under Koloth.
            goaded: on_battlefield && !Query::goaders(game, id).is_empty(),
            band: s.attackers.iter().find(|a| a.id == id).map_or(0, |a| crate::prompt::wire(a.band)),
            harnessed: effect(EffectKind::Harnessed),
            choices,
            class_level: if on_battlefield { i32::from(obj.class_level) } else { 0 },
            // A token whose text was changed as it was made has copiable values of its own, and the name the changed text
            // gives it, and is no copy (CR 612.4, 111.4).
            // A prototyped spell or permanent has its own card's prototyped face as its copiable values (CR 719.2a, 719.3b),
            // and is no copy of anything.
            // A merged permanent is no copy for its merge (CR 731.2a): only a copy effect later than its latest merge makes it one.
            is_copy: if let Some(merge) = s.merge_of(id) {
                let latest = merge.parts.iter().map(|p| p.timestamp).max().unwrap_or(0);
                s.effects.iter().any(|e| e.affected == id && e.timestamp > latest && matches!(e.kind, EffectKind::RestoreCopy(_)))
            } else { obj.copiable().is_some_and(|c| {
                let name = if !c.words.is_printed() && c.name == game.cards.get(c.card).token_name_under(c.words) { None } else { c.name };
                // A mutating creature spell has its own card's mutating face as its values (CR 702.140a): no copy either.
                let own_prototype = prototyped_face(game.cards.get(obj.card)).is_some_and(|f| std::ptr::eq(f, game.cards.get(c.card)))
                    || mutating_face(game.cards.get(obj.card)).is_some_and(|f| std::ptr::eq(f, game.cards.get(c.card)));
                let values = Copiable { words: Words::NONE, name, ..c };
                values != Copiable::of(obj.card) && !(own_prototype && values == Copiable::of(c.card))
            }) } || obj.card_copy,
            // A copy's exception may state its loyalty (CR 707.9b: "has starting loyalty X").
            starting_counter: if on_battlefield { None } else { obj.copiable().and_then(|c| c.stated_loyalty()).or(def.loyalty).map(i32::from) },
            other_face: def.back.map(|back| Box::new(printed(back))),
            // A split card as it is printed, its halves side by side (CR 709.1). On the stack a half cast alone is that half
            // only, whose definition has no halves (CR 709.3b), and a fused split spell is both (CR 702.102b).
            halves: def.split.map_or_else(Vec::new, |(left, right)| vec![printed(left), printed(right)]),
            // Cast as its Adventure or Omen, it is that face alone (CR 716.3b, 721.3b), whose definition has no inset.
            inset_spell: inset_spell(def),
            // A preparation card's prepare spell is printed beside the creature (CR 723.2a): read with it, prepared or not.
            prepare_spell: prepare_spell(def),
            // The prototype line is part of the card, and of its prototyped face (CR 719.2a).
            prototype: def.prototype.map_or_else(String::new, |p| p.text.to_string()),
            prototyped: def.prototyped,
            ..Default::default()
        };

        // A merged permanent's other components (CR 731.2), topmost first: its own card, unless it is the topmost, and each
        // card that merged or melded with it, the last placed over first. A face-down one shows nothing of itself (CR 708.5, 731.2e).
        if let Some(merge) = s.merge_of(id) {
            let cards = self.game.cards;
            // A melded permanent's own component is its own card, not the meld card it is (CR 713.5c, 713.6), and while
            // nothing is placed over it the permanent shown is the meld card, none of its components.
            let melded = merge.parts.iter().any(|p| p.melded);
            let own = if melded { obj.card } else { merge.own_face };
            let mut stack: Vec<(CardId, bool)> = vec![(own, merge.own_face_down.is_some() || obj.face_down)];
            let mut shown = usize::from(!melded);
            for p in &merge.parts {
                if p.on_top {
                    stack.insert(0, (p.face, false));
                    shown = 1;
                } else {
                    stack.push((p.face, false))
                }
            }
            view.merged_with = stack
                .into_iter()
                .skip(shown)
                // The permanent's controller may look at a face-down component of it (CR 708.5).
                .map(|(card, hidden)| if hidden && self.viewer != obj.controller { ObjectView { known: false, ..Default::default() } } else { printed(cards.get(card)) })
                .collect();
        }
        // A name an effect set (CR 612.8) or a copy effect states (CR 707.9b) is the name it has.
        if c.name_set || obj.copiable().is_some_and(|copy| copy.name.is_some()) {
            view.name = c.name.to_string();
        }
        // A text a copy effect's exception adds (CR 707.9b) is the copy's own, after the copied card's: Firion, Wild Rose
        // Warrior's token's "This Equipment's equip abilities cost {2} less to activate."
        if let Some(copy) = obj.copiable() {
            for card in copy.extra_texts() {
                let text = crate::text::changed_text(self.game.cards.get(card).text, def, game.cards, Query::words(game, id));
                view.oracle_text = if view.oracle_text.is_empty() { text } else { format!("{}\n{text}", view.oracle_text) };
            }
        }
        if def.is_room() && on_battlefield && !c.name_set {
            // A Room on the battlefield (CR 709.5) is its unlocked doors: their names, costs and text; a locked door is
            // one the client can show as locked.
            let doors = obj.marks.doors;
            view.name = c.name.to_string();
            // With neither door unlocked there is no mana cost at all (CR 709.5), not {0}.
            view.mana_cost = if doors & (DOOR_LEFT | DOOR_RIGHT) == 0 { String::new() } else { def.room_cost(doors).to_string() };
            // The doors' text, read through the words it has now (CR 612).
            let text = def.unlocked_doors(doors).map(|half| half.text).collect::<Vec<_>>().join("
");
            view.oracle_text = crate::text::changed_text(&text, def, game.cards, Query::words(game, id));
            view.unlocked_doors = vec![doors & DOOR_LEFT != 0, doors & DOOR_RIGHT != 0];
        }

        // Every creature type (Changeling): the type line prints the types the card has of its own, and says the rest.
        if (c.is(CardType::Creature) || c.is(CardType::Kindred))
            && Subtype::CREATURE_TYPES.iter().all(|&t| c.subtypes.has(t))
        {
            view.every_creature_type = true;
            view.type_line_subtypes =
                c.subtypes.iter().filter(|t| !t.is_creature_type() || def.subtypes.has(*t)).map(|t| t.name().to_string()).collect();
        }
        view.cant_be_countered = obj.marks.cant_be_countered;
        // A Case's two keyword lines (CR 720.3): once it is solved its "To solve" ability can do nothing more (CR 720.3a), and
        // its "Solved" ability may affect the game only while it is (CR 720.3c), so the line that can't is greyed.
        if on_battlefield && c.subtypes.has(Subtype::Case) {
            for (i, line) in view.oracle_text.split('\n').enumerate() {
                let idle = if line.starts_with("To solve") {
                    obj.marks.solved
                } else {
                    line.starts_with("Solved") && !obj.marks.solved
                };
                if idle {
                    view.spent_lines.push(i as i32);
                }
            }
        }
        // The Ring (CR 701.54c): one line for each of its abilities in the order it gains them, one each time the Ring tempts
        // its owner; the lines it has not gained yet are greyed.
        if zone.is(ZoneKind::Command) && std::ptr::eq(def, &cantrip_mechanics::the_ring::THE_RING) {
            let gained = game.history().times_ring_tempted(obj.owner);
            for i in gained..view.oracle_text.split('\n').count() {
                view.spent_lines.push(i as i32);
            }
        }
        for permission in s.permissions.iter().filter(|p| s.permission_covers(p, id)) {
            view.play_permissions.push(PlayPermissionView {
                seat: seat(permission.player),
                text: self.permission_text(permission, id),
            });
        }
        // A permanent's permission to cast a card in exile (CR 601.3), while it would allow the cast: what it adds to the cost
        // ("Cast by removing three counters from among creatures you control").
        if zone.is(ZoneKind::Exile) && !s.battlefield().is_empty() {
            for (player, text) in exile_cast_texts(game, id) {
                let prefix = if player == self.viewer { String::new() } else { format!("{}: ", self.names.get(player.index()).cloned().unwrap_or_default()) };
                view.play_permissions.push(PlayPermissionView { seat: seat(player), text: format!("{prefix}{text}") });
            }
        }
        if (on_battlefield || zone.is(ZoneKind::Stack)) && !obj.face_down {
            self.ability_changes(&mut view, id, &c, obj.copy);
        }
        // A resolved rule about cards that takes in this card in a hand (CR 611.2c: Firestorm Phoenix's "that player plays with
        // that card revealed in their hand and can't play it"), in its card's words and named for it.
        if zone.is(ZoneKind::Hand) {
            self.lasting_rules(&mut view, id, false);
        }
        // A resolved rule about spells that takes in this spell (CR 611.2c: Veil of Summer's "spells you control can't be
        // countered this turn"), likewise; a rule about permanents a spell would match (Falter's "creatures") is not about it.
        if zone.is(ZoneKind::Stack) {
            self.lasting_rules(&mut view, id, true);
        }
        // "Can't attack", "can't block", "can't be blocked [except by ...]" and "blocks if able" from a resolved effect (CR 508.1c, 509.1b-c), with how long they last: no ability
        // of the creature says so, so its face does.
        if on_battlefield {
            // A delayed trigger can watch a particular permanent this turn or until a player's next turn (CR 603.7c);
            // identify that object, even when another permanent has the same name. The originating ability and its frozen
            // words remain public.
            for d in &s.delayed {
                if !d.when.watching() || d.watched() != id { continue; }
                let ability_card = game.cards.get(d.ability.card);
                let source = game.cards.get(game.chars(d.source).card).name;
                let words = d.words.unwrap_or_else(|| Query::words(game, d.source));
                let text = crate::text::changed_text(game.cards.ability(d.ability).text(), ability_card, game.cards, words);
                let lasts = match d.when.until_next_turn_of() {
                    Some(p) => self.until_text(Duration::UntilNextTurnOf(p)).trim_start().to_string(),
                    None => "this turn".to_string(),
                };
                view.granted_abilities.push(AbilityTextView {
                    text: format!("Pending delayed ability from {source} ({lasts}): {text}"), spent: false,
                });
            }
            // A step-delayed ability can carry particular objects for its later instructions (CR 603.7c): show it on
            // each still-identical permanent, so two objects with the same name remain distinguishable. Glyph of
            // Destruction and Old Hob, Alleycat Blues both carry objects to be destroyed at the next end step.
            for d in &s.delayed {
                let DelayedWhen::Step { step, on_turn_of } = d.when else { continue };
                if d.subject != Target::Object(id) && !s.members(d.members).contains(&id) { continue; }
                let ability_card = game.cards.get(d.ability.card);
                let source = game.cards.get(game.chars(d.source).card).name;
                let text = game.cards.ability(d.ability).text();
                let words = d.words.unwrap_or_else(|| Query::words(game, d.source));
                let text = crate::text::changed_text(text, ability_card, game.cards, words);
                let turn = match on_turn_of {
                    Some(p) if p == self.viewer => " during your turn".to_string(),
                    Some(p) => format!(" during {}'s turn", self.player_name(p)),
                    None => String::new(),
                };
                view.granted_abilities.push(AbilityTextView {
                    text: format!("Pending delayed ability from {source} (next {}{turn}): {text}", step_name(step)),
                    spent: false,
                });
            }
            // Once such an ability triggers, its captured objects move to its stack item; keep the association visible
            // while players can respond, rather than dropping it before the ability resolves (CR 603.3, 603.7c).
            for item in &s.stack {
                if item.kind != StackKind::Triggered || !item.ability.is_delayed()
                    || (item.subject != Target::Object(id) && !s.members(item.members).contains(&id)) { continue; }
                let ability_card = game.cards.get(item.ability.card);
                // Some stack items use sentinel ability indices; only a listed delayed ability has text here.
                if ability_card.delayed.get((item.ability.index - AbilityRef::DELAYED) as usize).is_none() { continue; }
                let source = game.cards.get(game.chars(item.object).card).name;
                let text = crate::text::changed_text(game.cards.ability(item.ability).text(), ability_card, game.cards, item.words);
                view.granted_abilities.push(AbilityTextView {
                    text: format!("Delayed ability on the stack from {source}: {text}"),
                    spent: false,
                });
            }
            // A replacement about a chosen source of damage is shown on the recipient it names too (Jade Monolith's creature),
            // and on the one it redirects the damage to (Nova Pentacle's creature).
            for e in s.effects.iter().filter(|e| e.affected == id
                || matches!(e.kind, EffectKind::Replacement { to, into, .. } if to == Target::Object(id) || into == Target::Object(id))) {
                let what = match e.kind {
                    EffectKind::CantAttack => "Can't attack",
                    EffectKind::CantBlock => "Can't block",
                    EffectKind::CantBeBlocked => "Can't be blocked",
                    // CR 510.1: a resolved effect that has it assign no combat damage (Cloak of Confusion).
                    EffectKind::NoCombatDamageAssignment => "Assigns no combat damage",
                    // A resolved restriction on blocking it, in its card's words: "Can't be blocked except by creatures with
                    // haste this turn."
                    EffectKind::BlockRestriction { card, index } => {
                        if let Some(rule) = game.cards.get(card).lasting_block_rules.get(index as usize) {
                            let text = crate::text::changed_text(rule.text, game.cards.get(card), game.cards, e.words);
                            view.granted_abilities.push(AbilityTextView { text: format!("{text}{}.", self.effect_until_text(e)), spent: false });
                        }
                        continue;
                    },
                    // A requirement to block (CR 509.1c): "Blocks this turn if able."
                    EffectKind::MustBlock => {
                        let until = match self.effect_until_text(e) {
                            when if when.is_empty() => " each combat".to_string(),
                            when => when,
                        };
                        view.granted_abilities.push(AbilityTextView { text: format!("Blocks{until} if able."), spent: false });
                        continue;
                    }
                    // A requirement to block one creature (CR 509.1c, 702.39a): "Blocks Goblin Grappler this combat if able."
                    EffectKind::MustBlockAttacker(attacker) => {
                        let until = self.effect_until_text(e);
                        view.granted_abilities.push(AbilityTextView { text: format!("Blocks {}{until} if able.", game.name(attacker)), spent: false });
                        continue;
                    }
                    // A requirement to block every attacker (CR 509.1c): "Blocks each attacking creature this turn if able."
                    EffectKind::MustBlockEach => {
                        let until = self.until_text(e.duration);
                        view.granted_abilities.push(AbilityTextView { text: format!("Blocks each attacking creature{until} if able."), spent: false });
                        continue;
                    }
                    // How many it can block (CR 509.1a): "Can block any number of creatures this turn."
                    EffectKind::BlockCapacity(capacity) => {
                        let what = match capacity {
                            BlockCapacity::AnyNumber => "any number of creatures".to_string(),
                            BlockCapacity::Additional(1) => "an additional creature".to_string(),
                            BlockCapacity::Additional(n) => format!("an additional {n} creatures"),
                        };
                        view.granted_abilities.push(AbilityTextView { text: format!("Can block {what}{}.", self.until_text(e.duration)), spent: false });
                        continue;
                    }
                    // A requirement to attack (CR 508.1d), and what: "Attacks Gideon, Battle-Forged during its controller's next
                    // turn if able."
                    EffectKind::MustAttackAt(at) => {
                        let whom = match at {
                            Target::Player(p) if p == self.viewer => "you".to_string(),
                            Target::Player(p) => self.names.get(p.index()).cloned().unwrap_or_default(),
                            Target::Object(o) => game.name(o).to_string(),
                            _ => continue,
                        };
                        view.granted_abilities.push(AbilityTextView { text: format!("Attacks {whom}{} if able.", self.effect_until_text(e)), spent: false });
                        continue;
                    }
                    EffectKind::CantActivateAbilities => "Its activated abilities can't be activated",
                    EffectKind::CantBeSacrificed => "Can't be sacrificed",
                    EffectKind::CantBecomeUntapped => "Can't become untapped",
                    EffectKind::CantBeRegenerated => "Can't be regenerated",
                    EffectKind::RegenerationShield => "Regenerate instead of the next destruction",
                    // "Doesn't untap during its controller's next untap step." (CR 502.3); for another duration, "during its
                    // controller's untap step" and how long.
                    EffectKind::DoesntUntap => match e.duration {
                        Duration::DuringItsControllersNextUntapStep | Duration::DuringNextUntapStepOf(_) => "Doesn't untap",
                        _ => "Doesn't untap during its controller's untap step",
                    },
                    // A resolved control-changing effect (CR 613.1b): who has it and for how long, named for where it came
                    // from, as nothing else on the permanent says so. A permanent given for good says nothing.
                    EffectKind::Control(p) if e.duration != Duration::Indefinite => {
                        let who = if p == self.viewer { "You control".to_string() } else { format!("{} controls", self.names.get(p.index()).cloned().unwrap_or_default()) };
                        let from = game.cards.get(game.chars(e.source).card).name;
                        let until = self.effect_until_text(e);
                        view.granted_abilities.push(AbilityTextView { text: format!("{who} it{until} ({from})."), spent: false });
                        continue;
                    }
                    // A resolved replacement about this permanent remains relevant after its source leaves or changes.
                    // Use the creating card and captured words, just as the rules do, rather than its source's current text.
                    EffectKind::Replacement { card, index, .. } => {
                        let def = game.cards.get(card);
                        let Some(rule) = def.granted_replacements.get(index as usize) else { continue };
                        let text = if rule.text.is_empty() {
                            format!("{}{}", crate::text::changed_text(rule.hint, def, game.cards, e.words), self.effect_until_text(e))
                        } else {
                            crate::text::changed_text(rule.text, def, game.cards, e.words)
                        };
                        view.granted_abilities.push(AbilityTextView {
                            text: format!("{} ({}).", text.trim_end_matches('.'), def.name), spent: false,
                        });
                        continue;
                    }
                    // A prevention shield on it (CR 615.7), or all damage to it prevented: no ability of its own says so.
                    // Or one about it that names more than the damage dealt to it (Maze of Ith's "to and dealt by").
                    EffectKind::Prevention { to, card, index, .. }
                        if to == Target::Object(id)
                            || (to == Target::None
                                && game.cards.get(card).granted_preventions.get(index as usize).is_some_and(|d| d.of_it.is_some())) =>
                    {
                        if let Some(text) = self.prevention_text(e, "it") {
                            view.granted_abilities.push(AbilityTextView { text, spent: false });
                        }
                        continue;
                    }
                    _ => continue,
                };
                view.granted_abilities.push(AbilityTextView { text: format!("{what}{}.", self.effect_until_text(e)), spent: false });
            }
            // A resolved rule about an open set that takes it in now (CR 611.2c: Falter's "creatures without flying can't block
            // this turn"), in its card's words and named for it: no ability of the permanent says so.
            self.lasting_rules(&mut view, id, false);
            // "Can't attack" from a static ability while its condition holds (CR 508.1c: Patchwork Beastie without delirium).
            if c.is(CardType::Creature) && !game.attack_rules_allow(id) {
                view.granted_abilities.push(AbilityTextView { text: "Can't attack.".to_string(), spent: false });
            }
            // A creature with defender that may attack as though it didn't have it right now (CR 702.3b, 609.4): by a resolved
            // effect, with how long it lasts (Assault Formation), or while a static ability's condition holds (Demon Wall with a
            // counter on it). It still has defender, so its face says both. A permission that names only some of what its
            // controller could attack (Weathered Sentinels' "players who attacked you during their last turn") names them.
            if c.has(Keyword::Defender) && c.is(CardType::Creature) {
                const TEXT: &str = "as though it didn't have defender";
                if let Some(e) = s.effects.iter().find(|e| e.affected == id && e.kind == EffectKind::CanAttackDespiteDefender) {
                    view.granted_abilities.push(AbilityTextView { text: format!("Can attack {TEXT}{}.", self.effect_until_text(e)), spent: false });
                } else {
                    let (whom, every) = game.attackable_despite_defender(id);
                    if every && !whom.is_empty() {
                        view.granted_abilities.push(AbilityTextView { text: format!("Can attack {TEXT}."), spent: false });
                    } else if !whom.is_empty() {
                        let names: Vec<String> = whom
                            .iter()
                            .map(|&at| match at {
                                Target::Player(p) if p == self.viewer => "you".to_string(),
                                Target::Player(p) => self.names.get(p.index()).cloned().unwrap_or_else(|| format!("Player {}", p.0 + 1)),
                                Target::Object(o) => game.name(o).to_string(),
                                _ => String::new(),
                            })
                            .collect();
                        let whom = match names.split_last() {
                            Some((last, [])) => last.clone(),
                            Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
                            None => String::new(),
                        };
                        view.granted_abilities.push(AbilityTextView { text: format!("Can attack {whom} {TEXT}."), spent: false });
                    }
                }
            }
        }

        if obj.face_down {
            // Face down (CR 708.2a, 406.3): what it is face down goes to every seat, a nameless 2/2 on the battlefield and on
            // the stack (a spell cast face down by morph or disguise, CR 708.4) and no characteristics at all in exile; what it
            // really is only to a seat that may look at it, its controller for a permanent or a spell (CR 708.5) and those who
            // saw it go there for a card (CR 406.3), and to a seat it is being shown to (a reveal, CR 701.20a, 701.40g).
            let looks = knows_face(game, self.viewer, id) || self.faces.contains(&id);
            if !on_battlefield && !zone.is(ZoneKind::Stack) {
                view.name = String::new();
                view.mana_cost = String::new();
                view.mana_value = 0;
                view.oracle_text = String::new();
                view.supertypes.clear();
                view.card_types.clear();
                view.subtypes.clear();
                view.colors.clear();
                view.power = None;
                view.toughness = None;
                view.produces_mana = false;
                view.other_face = None;
                view.inset_spell = None;
                view.prepare_spell = None;
                view.starting_counter = None;
                view.station_pt = String::new();
                // Nothing the layers or the printed card say about it crosses either (CR 406.3): not that it is every creature
                // type, nor what it was granted or has lost.
                view.every_creature_type = false;
                view.type_line_subtypes.clear();
                view.granted_abilities.clear();
                view.lost_abilities.clear();
                view.cant_be_countered = false;
                view.halves.clear();
            }
            let real = game.cards.get(obj.card).name;
            view.face_down = true;
            view.is_copy = obj.card_copy;
            view.known = looks;
            view.card_id = if looks { real.to_string() } else { String::new() };
            view.face_down_name = if looks { real.to_string() } else { String::new() };
        }
        if on_battlefield && let Some(host) = game.attached_to(id) {
            view.attached_to = handles.handle(host);
        }
        // The creature it is paired with by soulbond (CR 702.95b): public, as the pair was made in front of everyone.
        if on_battlefield && let Some(partner) = game.paired_with(id) {
            view.paired_with = handles.handle(partner);
        }
        // An Aura or Equipment that phased out with what it is attached to is still attached to it (CR 702.26g).
        if phased_out
            && let Some(host) = obj.attached_to
            && live(s, host)
            && s.obj(host).zone.is(ZoneKind::PhasedOut)
        {
            view.attached_to = handles.handle(host);
        }
        if obj.zone.is(ZoneKind::Exile)
            && let Some(link) = obj.exiled
            && live(s, link.by)
            && s.obj(link.by).zone.is(ZoneKind::Battlefield)
        {
            view.exiled_with = handles.handle(link.by);
            view.exiled_until_leaves = link.until_leaves;
        }
        if let Some(item) = item {
            // A fused split spell's targets each say whose half they are (CR 702.102b): its left half's specs come first.
            let half_of = |slot: usize| -> &'static str {
                match def.split {
                    Some((left, right)) if item.way == WAY_FUSED => {
                        if (s.spec(&item, slot) as usize) < left.spell_targets().len() { left.name } else { right.name }
                    }
                    _ => "",
                }
            };
            for (slot, t) in s.targets(&item).iter().enumerate() {
                if let Some(message) = target_view(game, handles, *t) {
                    view.targets.push(SpellTargetView {
                        player: message.player,
                        object: message.object,
                        text: half_of(slot).to_string(),
                        still_legal: true,
                    });
                }
            }
            if let Some(modal) = def.modal {
                // Each in the words the spell has now, as its text reads (CR 612.1): a spell reads its own, which a text change
                // on the stack changes (Sleight of Mind on Pyroblast). A mode's name before its dash is kept (CR 207.2c-d).
                let words = if item.modes != 0 { Query::words(game, id) } else { Words::NONE };
                for (i, mode) in modal.modes.iter().enumerate() {
                    if modal.times(item.modes, i) > 0 {
                        view.chosen_modes.push(crate::text::changed_text(mode.text, def, game.cards, words));
                    }
                }
            }
        }
        view
    }
}

/// A count of mana in a pool, which has no limit (CR 106.4), as the protocol's `int`: past `i32::MAX` it shows that.
fn count(n: u32) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// The words of an object's protection (CR 702.16a), `names` being the seats' names.
fn protection_words(c: &Chars, names: &[String]) -> Option<String> {
    if c.protection_everything {
        return Some("Protection from everything".to_string());
    }
    let mut words: Vec<String> = c.protection_colors().iter().map(|color| color.name().to_lowercase()).collect();
    if c.protection_colorless {
        words.push("colorless".to_string());
    }
    if c.protection_colored_spells {
        words.push("colored spells".to_string());
    }
    // Plural, as cards print it: "from instants", "from sorceries". Kindred, no noun in a card's text, stays as it is.
    words.extend(c.protection_card_types().iter().map(|t| {
        let name = t.name().to_lowercase();
        match name.strip_suffix('y') {
            _ if t == CardType::Kindred => name,
            Some(stem) => format!("{stem}ies"),
            None => format!("{name}s"),
        }
    }));
    // A creature type keeps its capital, as printed: "from Dragons", "from Elves".
    words.extend(c.protection_subtypes.iter().map(|t| crate::text::plural(t.name())));
    if let Some(least) = c.protection_mana_value {
        words.push(format!("mana value {least} or greater"));
    }
    for p in 0..8u8 {
        if c.protection_players & (1 << p) != 0 {
            words.push(names.get(p as usize).cloned().unwrap_or_else(|| format!("player {}", p + 1)));
        }
    }
    match words.len() {
        0 => None,
        1 => Some(format!("Protection from {}", words[0])),
        2 => Some(format!("Protection from {} and from {}", words[0], words[1])),
        n => Some(format!("Protection from {}, and from {}", words[..n - 1].join(", from "), words[n - 1])),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn captured_group_departure_is_shown_as_pending_for_its_controller() {
        fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> { Ok(()) }
        static SOURCE: CardDef = CardDef {
            name: "Group departure source",
            delayed: &[delayed_trigger(nothing, "When that token leaves, do something.")],
            ..CardDef::BLANK
        };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let source = game.state.push_obj(Obj::new(cards.id_of(&SOURCE), PlayerId(0), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        let members = game.state.members_push(&[source]);
        game.state.delayed_push(cantrip_state::Delayed { chosen: None, when: DelayedWhen::AnyOfObjectsLeaves, source, controller: PlayerId(0),
            ability: AbilityRef::delayed(cards.id_of(&SOURCE), 0), subject: Target::None, members, since: 0,
            acquired: Acquired::OWN, words: None, unless: None });
        let names = vec!["A".to_string(), "B".to_string()]; let faces = HashSet::new();
        for viewer in [PlayerId(0), PlayerId(1), PUBLIC] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let summary = projector.summarise(PlayerId(0), &mut handles);
            assert!(summary.pending_effects.iter().any(|s| s.contains("When that token leaves, do something.")));
        }
    }

    fn captured_projection_game() -> (Game, ObjectId, ObjectId, ObjectId) {
        fn applies(q: &dyn Query, asker: &Asker, _: Target, id: ObjectId) -> bool {
            let land = q.words(asker.source).subtype(Subtype::Island);
            let walk = Keyword::LANDWALKS.iter().find(|(_, ty)| *ty == land).map(|(walk, _)| *walk);
            q.chars(id).is(CardType::Creature) && walk.is_none_or(|walk| !q.chars(id).has(walk))
        }
        static SOURCE: CardDef = CardDef {
            name: "Captured Projection Source", types: TypeSet::of(&[CardType::Artifact]),
            lasting_rules: &[LastingRule { text: "Creatures without islandwalk can't attack you.", rule: LastingRuleKind::CantAttackYou, applies }],
            lasting_block_rules: &[LastingBlockRule { text: "Can't be blocked by Walls", allows: |_, _, _, _| true }],
            ..CardDef::BLANK
        };
        static ISLAND: CardDef = CardDef {
            name: "Projection Islandwalker", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2),
            keywords: Keywords::of(&[Keyword::Islandwalk]), ..CardDef::BLANK
        };
        static SWAMP: CardDef = CardDef { name: "Projection Swampwalker", keywords: Keywords::of(&[Keyword::Swampwalk]), ..ISLAND };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &ISLAND, &SWAMP])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let mut put = |card| {
            let id = game.state.push_obj(Obj::new(cards.id_of(card), PlayerId(0), Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id); id
        };
        let source = put(&SOURCE); let island = put(&ISLAND); let swamp = put(&SWAMP);
        for (affected, kind, words) in [
            (source, EffectKind::LastingRule { card: cards.id_of(&SOURCE), index: 0, about: Target::Player(PlayerId(0)) }, Words::NONE.changed(Word::Subtype(Subtype::Island), Word::Subtype(Subtype::Swamp))),
            (island, EffectKind::BlockRestriction { card: cards.id_of(&SOURCE), index: 0 }, Words::NONE.changed(Word::Subtype(Subtype::Wall), Word::Subtype(Subtype::Elf))),
            (source, EffectKind::ChangeText { from: Word::Subtype(Subtype::Island), to: Word::Subtype(Subtype::Forest) }, Words::NONE),
        ] {
            let timestamp = game.state.timestamp();
            game.state.effect_push(ContinuousEffect { source, controller: PlayerId(0), timestamp, affected, kind, duration: Duration::EndOfTurn, words });
        }
        (game, source, island, swamp)
    }

    #[test]
    fn lasting_rule_projection_uses_captured_words_for_text_and_membership() {
        let (game, source, island, swamp) = captured_projection_game();
        assert_eq!(Query::words(&game, source).subtype(Subtype::Island), Subtype::Forest);
        let dump = cantrip_script::dump::StateDump::of(&game);
        assert_eq!(dump.values.get("Bot1.Battlefield.Projection Islandwalker.LastingRules").map(String::as_str), Some("Creatures without swampwalk can't attack you."));
        assert!(!dump.values.contains_key("Bot1.Battlefield.Projection Swampwalker.LastingRules"));
        let names = vec!["A".to_string(), "B".to_string()]; let faces = HashSet::new();
        for viewer in [PlayerId(0), PlayerId(1), PUBLIC] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let summary = projector.summarise(PlayerId(0), &mut handles);
            assert!(summary.pending_effects.iter().any(|s| s.contains("without swampwalk")), "{:?}", summary.pending_effects);
            assert!(!summary.pending_effects.iter().any(|s| s.contains("islandwalk") || s.contains("forestwalk")));
            for (id, restricted) in [(island, true), (swamp, false)] {
                let handle = handles.handle(id);
                let shown = projector.describe(id, handle, None, &mut handles);
                let decoded: ObjectView = serde_json::from_str(&serde_json::to_string(&shown).unwrap()).unwrap();
                let rules = decoded.granted_abilities.iter().filter(|a| a.text.contains("can't attack you")).collect::<Vec<_>>();
                assert_eq!(rules.len(), usize::from(restricted));
                if restricted { assert!(rules[0].text.contains("without swampwalk")); }
            }
        }
    }

    /// A resolved rule about spells (Veil of Summer's "spells you control can't be countered this turn") is on the face of each
    /// spell it takes in and beside its controller's life, and on no permanent; a rule about creatures (Falter's) is on no
    /// creature spell, though its set's words would take one in.
    #[test]
    fn a_rule_about_spells_is_shown_on_the_spells_it_takes_in() {
        fn yours(q: &dyn Query, asker: &Asker, _: Target, id: ObjectId) -> bool {
            q.obj(id).controller == asker.controller
        }
        fn creatures(q: &dyn Query, _: &Asker, _: Target, id: ObjectId) -> bool {
            q.chars(id).is(CardType::Creature)
        }
        static SOURCE: CardDef = CardDef {
            name: "Uncounterable Projection Source",
            types: TypeSet::of(&[CardType::Instant]),
            lasting_rules: &[
                LastingRule { text: "Spells you control can't be countered this turn.", rule: LastingRuleKind::CantBeCountered, applies: yours },
                LastingRule { text: "Creatures can't block this turn.", rule: LastingRuleKind::CantBlock, applies: creatures },
            ],
            ..CardDef::BLANK
        };
        static BEAR: CardDef = CardDef { name: "Uncounterable Projection Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &BEAR])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let permanent = game.state.push_obj(Obj::new(cards.id_of(&BEAR), PlayerId(0), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, permanent);
        let spell = game.state.push_obj(Obj::new(cards.id_of(&BEAR), PlayerId(0), Zone::STACK));
        game.state.zone_push(Zone::STACK, spell);
        for index in 0..2 {
            let timestamp = game.state.timestamp();
            let kind = EffectKind::LastingRule { card: cards.id_of(&SOURCE), index, about: Target::None };
            game.state.effect_push(ContinuousEffect { source: spell, controller: PlayerId(0), timestamp, affected: spell, kind, duration: Duration::EndOfTurn, words: Words::NONE });
        }
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        let projector = Projector { game: &game, viewer: PlayerId(0), names: &names, conceded: &[false, false], faces: &faces };
        let mut handles = HandleSpace::new();
        let summary = projector.summarise(PlayerId(0), &mut handles);
        assert!(summary.pending_effects.iter().any(|s| s == "Uncounterable Projection Source: Spells you control can't be countered this turn."), "{:?}", summary.pending_effects);
        let handle = handles.handle(spell);
        let on_spell: Vec<String> = projector.describe(spell, handle, None, &mut handles).granted_abilities.into_iter().map(|a| a.text).collect();
        assert_eq!(on_spell, vec!["Spells you control can't be countered this turn. (Uncounterable Projection Source)".to_string()]);
        let handle = handles.handle(permanent);
        let on_permanent: Vec<String> = projector.describe(permanent, handle, None, &mut handles).granted_abilities.into_iter().map(|a| a.text).collect();
        assert_eq!(on_permanent, vec!["Creatures can't block this turn. (Uncounterable Projection Source)".to_string()]);
    }

    /// A resolved rule made once for each player (Memory Vessel's "they can't play cards from their hand") is said once beside
    /// its controller's life, and on each card only by the rule about that card's owner.
    #[test]
    fn a_rule_made_for_each_player_is_said_once() {
        fn in_their_hand(q: &dyn Query, _: &Asker, about: Target, id: ObjectId) -> bool {
            matches!(about, Target::Player(p) if q.obj(id).zone == Zone::hand(p))
        }
        static SOURCE: CardDef = CardDef {
            name: "Each Player Projection Source",
            types: TypeSet::of(&[CardType::Artifact]),
            lasting_rules: &[LastingRule { text: "Players can't play cards from their hand.", rule: LastingRuleKind::CantBePlayed, applies: in_their_hand }],
            ..CardDef::BLANK
        };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let source = game.state.push_obj(Obj::new(cards.id_of(&SOURCE), PlayerId(0), Zone::exile(PlayerId(0))));
        game.state.zone_push(Zone::exile(PlayerId(0)), source);
        let card = game.state.push_obj(Obj::new(cards.id_of(&SOURCE), PlayerId(0), Zone::hand(PlayerId(0))));
        game.state.zone_push(Zone::hand(PlayerId(0)), card);
        for p in [PlayerId(0), PlayerId(1)] {
            let timestamp = game.state.timestamp();
            let kind = EffectKind::LastingRule { card: cards.id_of(&SOURCE), index: 0, about: Target::Player(p) };
            game.state.effect_push(ContinuousEffect { source, controller: PlayerId(0), timestamp, affected: source, kind, duration: Duration::UntilNextTurnOf(PlayerId(0)), words: Words::NONE });
        }
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        let projector = Projector { game: &game, viewer: PlayerId(0), names: &names, conceded: &[false, false], faces: &faces };
        let mut handles = HandleSpace::new();
        let summary = projector.summarise(PlayerId(0), &mut handles);
        let said = summary.pending_effects.iter().filter(|s| s.as_str() == "Each Player Projection Source: Players can't play cards from their hand.").count();
        assert_eq!(said, 1, "{:?}", summary.pending_effects);
        let handle = handles.handle(card);
        let on_card: Vec<String> = projector.describe(card, handle, None, &mut handles).granted_abilities.into_iter().map(|a| a.text).collect();
        assert_eq!(on_card, vec!["Players can't play cards from their hand. (Each Player Projection Source)".to_string()]);
        // Made again for each player (a second resolution): two effects, said twice.
        for p in [PlayerId(0), PlayerId(1)] {
            let timestamp = game.state.timestamp();
            let kind = EffectKind::LastingRule { card: cards.id_of(&SOURCE), index: 0, about: Target::Player(p) };
            game.state.effect_push(ContinuousEffect { source, controller: PlayerId(0), timestamp, affected: source, kind, duration: Duration::UntilNextTurnOf(PlayerId(0)), words: Words::NONE });
        }
        let projector = Projector { game: &game, viewer: PlayerId(0), names: &names, conceded: &[false, false], faces: &faces };
        let summary = projector.summarise(PlayerId(0), &mut handles);
        let said = summary.pending_effects.iter().filter(|s| s.as_str() == "Each Player Projection Source: Players can't play cards from their hand.").count();
        assert_eq!(said, 2, "{:?}", summary.pending_effects);
    }

    /// A resolved rule made twice about the same player (Summon: Yojimbo's chapters II and III, whose costs to attack add up,
    /// CR 508.1h) is two effects, said twice beside its controller's life.
    #[test]
    fn a_rule_made_twice_about_one_player_is_said_twice() {
        fn creatures(q: &dyn Query, _: &Asker, _: Target, id: ObjectId) -> bool {
            q.chars(id).is(CardType::Creature)
        }
        static SOURCE: CardDef = CardDef {
            name: "Toll Projection Source",
            types: TypeSet::of(&[CardType::Enchantment]),
            lasting_rules: &[LastingRule {
                text: "Until your next turn, creatures can't attack you unless their controller pays {2} for each of those creatures.",
                rule: LastingRuleKind::AttackingYouCosts(mana("{2}")),
                applies: creatures,
            }],
            ..CardDef::BLANK
        };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let source = game.state.push_obj(Obj::new(cards.id_of(&SOURCE), PlayerId(0), Zone::graveyard(PlayerId(0))));
        game.state.zone_push(Zone::graveyard(PlayerId(0)), source);
        for _ in 0..2 {
            let timestamp = game.state.timestamp();
            let kind = EffectKind::LastingRule { card: cards.id_of(&SOURCE), index: 0, about: Target::Player(PlayerId(0)) };
            game.state.effect_push(ContinuousEffect { source, controller: PlayerId(0), timestamp, affected: source, kind, duration: Duration::UntilNextTurnOf(PlayerId(0)), words: Words::NONE });
        }
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for (viewer, said) in [(PlayerId(0), "Toll Projection Source: "), (PlayerId(1), "Their Toll Projection Source's effect: ")] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let summary = projector.summarise(PlayerId(0), &mut HandleSpace::new());
            let line = format!("{said}Until your next turn, creatures can't attack you unless their controller pays {{2}} for each of those creatures.");
            assert_eq!(summary.pending_effects.iter().filter(|s| **s == line).count(), 2, "{:?}", summary.pending_effects);
        }
    }

    /// A player's hexproof from qualities a resolved effect gave them (CR 702.11d: Veil of Summer) is said beside their life,
    /// to each seat.
    #[test]
    fn a_players_hexproof_from_colors_is_shown_beside_them() {
        static VEIL: CardDef = CardDef { name: "Hexproof From Projection Veil", types: TypeSet::of(&[CardType::Instant]), ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&VEIL])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let veil = game.state.push_obj(Obj::new(cards.id_of(&VEIL), PlayerId(0), Zone::graveyard(PlayerId(0))));
        game.state.zone_push(Zone::graveyard(PlayerId(0)), veil);
        let timestamp = game.state.timestamp();
        let kind = EffectKind::PlayerHexproofFrom(HexproofFrom::color(Color::Blue).and(HexproofFrom::color(Color::Black)));
        game.state.effect_push(ContinuousEffect { source: veil, controller: PlayerId(0), timestamp, affected: veil, kind, duration: Duration::EndOfTurn, words: Words::NONE });
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for (viewer, line) in [(PlayerId(0), "You have hexproof from blue and from black"), (PlayerId(1), "They have hexproof from blue and from black")] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let mine = projector.summarise(PlayerId(0), &mut handles).pending_effects;
            assert!(mine.iter().any(|s| s.starts_with(line)), "{mine:?}");
            let theirs = projector.summarise(PlayerId(1), &mut handles).pending_effects;
            assert!(!theirs.iter().any(|s| s.contains("hexproof")), "{theirs:?}");
        }
    }

    #[test]
    fn blocking_rule_projection_uses_its_captured_creature_type() {
        let (game, _, island, _) = captured_projection_game();
        let dump = cantrip_script::dump::StateDump::of(&game);
        assert_eq!(dump.values.get("Bot1.Battlefield.Projection Islandwalker.BlockRestriction").map(String::as_str), Some("Can't be blocked by Elves"));
        let names = vec!["A".to_string(), "B".to_string()]; let faces = HashSet::new();
        for viewer in [PlayerId(0), PlayerId(1), PUBLIC] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new(); let handle = handles.handle(island);
            let shown = projector.describe(island, handle, None, &mut handles);
            assert!(shown.granted_abilities.iter().any(|a| a.text == "Can't be blocked by Elves this turn."), "{:?}", shown.granted_abilities);
        }
    }

    #[test]
    fn uncrewed_vehicle_projects_its_printed_stats_without_creature_characteristics() {
        let cards = cantrip_engine::cards();
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let card = cards.find("Smuggler's Copter").expect("the printed Vehicle");
        let id = game.state.push_obj(Obj::new(card, owner, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for viewer in [owner, PlayerId(1), PUBLIC] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let handle = handles.handle(id);
            let shown = projector.describe(id, handle, None, &mut handles);
            assert_eq!((shown.power, shown.toughness), (None, None), "an uncrewed Vehicle is not a creature");
            assert_eq!((shown.printed_power, shown.printed_toughness), (Some(3), Some(3)));
            let json = serde_json::to_string(&shown).unwrap();
            let roundtrip: ObjectView = serde_json::from_str(&json).unwrap();
            assert_eq!((roundtrip.power, roundtrip.toughness), (None, None));
            assert_eq!((roundtrip.printed_power, roundtrip.printed_toughness), (Some(3), Some(3)));
        }
    }

    #[test]
    fn landwalk_and_toughness_assignment_are_visible_when_granted_and_lost() {
        let cards = cantrip_engine::cards();
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let id = game.state.push_obj(Obj::new(cards.find("Grizzly Bears").unwrap(), owner, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for (walk, words) in [
            (Keyword::Plainswalk, "Plainswalk"), (Keyword::Islandwalk, "Islandwalk"),
            (Keyword::Swampwalk, "Swampwalk"), (Keyword::Mountainwalk, "Mountainwalk"), (Keyword::Forestwalk, "Forestwalk"),
            (Keyword::NonbasicLandwalk, "Nonbasic landwalk"), (Keyword::LegendaryLandwalk, "Legendary landwalk"),
            (Keyword::SnowPlainswalk, "Snow plainswalk"), (Keyword::SnowIslandwalk, "Snow islandwalk"),
            (Keyword::SnowSwampwalk, "Snow swampwalk"), (Keyword::SnowMountainwalk, "Snow mountainwalk"),
            (Keyword::SnowForestwalk, "Snow forestwalk"), (Keyword::SnowLandwalk, "Snow landwalk"), (Keyword::Desertwalk, "Desertwalk"),
            (Keyword::AssignsDamageByToughness, "This creature assigns combat damage equal to its toughness rather than its power."),
        ] {
            game.state.effects_retain(|_| false);
            let timestamp = game.state.timestamp();
            game.state.effect_push(ContinuousEffect { source: id, controller: owner, timestamp, affected: id,
                kind: EffectKind::AddKeywords(Keywords::of(&[walk])), duration: Duration::EndOfTurn, words: Words::NONE });
            for viewer in [owner, PlayerId(1), PUBLIC] {
                let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
                let mut handles = HandleSpace::new();
                let handle = handles.handle(id);
                let shown = projector.describe(id, handle, None, &mut handles);
                assert_eq!(shown.granted_abilities.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), [words]);
                let json = serde_json::to_string(&shown).unwrap();
                assert_eq!(serde_json::from_str::<ObjectView>(&json).unwrap().granted_abilities[0].text, words);
            }
        }
        // A printed high-bit keyword is also named when an effect removes it.
        let def: &'static CardDef = Box::leak(Box::new(CardDef { name: "Snow walker", types: TypeSet::of(&[CardType::Creature]),
            keywords: Keywords::of(&[Keyword::SnowForestwalk]), text: "Snow forestwalk", ..CardDef::BLANK }));
        let cards = Box::leak(Box::new(CardTable::new([def])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let id = game.state.push_obj(Obj::new(cards.id_of(def), owner, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
        let timestamp = game.state.timestamp();
        game.state.effect_push(ContinuousEffect { source: id, controller: owner, timestamp, affected: id,
            kind: EffectKind::LoseKeywords(Keywords::of(&[Keyword::Forestwalk])), duration: Duration::EndOfTurn, words: Words::NONE });
        let projector = Projector { game: &game, viewer: owner, names: &names, conceded: &[false, false], faces: &faces };
        let mut handles = HandleSpace::new();
        let handle = handles.handle(id);
        assert_eq!(projector.describe(id, handle, None, &mut handles).lost_abilities, ["Snow forestwalk"]);
    }

    /// A printed enchant ability lost alone (`EffectKind::LoseEnchant`, CR 613.1f) is named lost, as any printed ability is:
    /// Takklemaggot returned as a non-Aura enchantment and Animate Dead once its enters ability resolved. While it has it,
    /// nothing is lost.
    #[test]
    fn a_lost_printed_enchant_ability_is_named_lost() {
        let cards = cantrip_engine::cards();
        let owner = PlayerId(0);
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for (name, line) in [("Takklemaggot", "Enchant creature"), ("Animate Dead", "Enchant creature card in a graveyard")] {
            let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
            let card = cards.find(name).unwrap();
            let id = game.state.push_obj(Obj::new(card, owner, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id);
            let lost = |game: &Game| {
                let projector = Projector { game, viewer: owner, names: &names, conceded: &[false, false], faces: &faces };
                let mut handles = HandleSpace::new();
                let handle = handles.handle(id);
                projector.describe(id, handle, None, &mut handles).lost_abilities
            };
            assert!(lost(&game).is_empty(), "{name}: with its enchant ability, nothing is lost");
            let timestamp = game.state.timestamp();
            game.state.effect_push(ContinuousEffect { source: id, controller: owner, timestamp, affected: id,
                kind: EffectKind::LoseEnchant(card), duration: Duration::Indefinite, words: Words::NONE });
            assert_eq!(lost(&game), [line], "{name}");
            // Then all its abilities lost too: the walk of its text names the line, once.
            let timestamp = game.state.timestamp();
            game.state.effect_push(ContinuousEffect { source: id, controller: owner, timestamp, affected: id,
                kind: EffectKind::LoseAllAbilities, duration: Duration::Indefinite, words: Words::NONE });
            assert_eq!(lost(&game).iter().filter(|l| *l == line).count(), 1, "{name}: all lost, named once");
        }
    }

    /// A bestowed permanent that becomes a copy of something without bestow still has "enchant creature" (CR 702.103b), which the
    /// copied card's text doesn't say: it is named granted. On its own text, or a copied card's with bestow, nothing is.
    #[test]
    fn the_enchant_ability_bestow_gives_a_copy_is_named_granted() {
        let cards = cantrip_engine::cards();
        let owner = PlayerId(0);
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for (copied, granted) in [(None, &[][..]), (Some("Ornithopter"), &["Enchant creature"][..]), (Some("Detective's Phoenix"), &[][..])] {
            let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
            let mut aura = Obj::new(cards.find("Springheart Nantuko").unwrap(), owner, Zone::BATTLEFIELD);
            aura.bestowed = true;
            aura.copy = copied.map(|name| Copiable::of(cards.find(name).unwrap()));
            let id = game.state.push_obj(aura);
            game.state.zone_push(Zone::BATTLEFIELD, id);
            let projector = Projector { game: &game, viewer: owner, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let handle = handles.handle(id);
            let view = projector.describe(id, handle, None, &mut handles);
            assert_eq!(view.granted_abilities.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), granted, "{copied:?}");
            assert!(view.lost_abilities.is_empty(), "{copied:?}: {:?}", view.lost_abilities);
            assert_eq!((view.power, view.printed_power), (None, None), "{copied:?}: an Aura, with no power and no box to show one (CR 208.3)");
        }
    }

    /// An effect lasting until its controller's next untap step (Orcish Farmer) shows that duration.
    #[test]
    fn until_its_controllers_next_untap_step_is_named() {
        let cards = cantrip_engine::cards();
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let id = game.state.push_obj(Obj::new(cards.find("Grizzly Bears").unwrap(), owner, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
        let timestamp = game.state.timestamp();
        game.state.effect_push(ContinuousEffect { source: id, controller: owner, timestamp, affected: id,
            kind: EffectKind::MustBlockEach, duration: Duration::UntilItsControllersNextUntapStep, words: Words::NONE });
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        let projector = Projector { game: &game, viewer: owner, names: &names, conceded: &[false, false], faces: &faces };
        let mut handles = HandleSpace::new();
        let handle = handles.handle(id);
        let view = projector.describe(id, handle, None, &mut handles);
        let lines: Vec<_> = view.granted_abilities.iter().map(|a| a.text.as_str()).collect();
        assert_eq!(lines, ["Blocks each attacking creature until its controller's next untap step if able."]);
    }

    /// Source-dependent durations must tell every seat which permanent must remain tapped,
    /// and whose control must persist. These are distinct from the affected creature's tap state.
    #[test]
    fn source_dependent_untap_restrictions_name_the_source_and_its_duration() {
        let cards = cantrip_engine::cards();
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let mut obj = Obj::new(cards.find("Icy Manipulator").unwrap(), owner, Zone::BATTLEFIELD);
        obj.tapped = true;
        let source = game.state.push_obj(obj);
        let target = game.state.push_obj(Obj::new(cards.find("Grizzly Bears").unwrap(), owner, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        game.state.zone_push(Zone::BATTLEFIELD, target);
        let timestamp = game.state.timestamp();
        game.state.effect_push(ContinuousEffect { source, controller: owner, timestamp, affected: target,
            kind: EffectKind::DoesntUntap, duration: Duration::WhileSourceTapped, words: Words::NONE });
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for viewer in [owner, PlayerId(1), PUBLIC] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let handle = handles.handle(target);
            let view = projector.describe(target, handle, None, &mut handles);
            let lines: Vec<_> = view.granted_abilities.iter().map(|a| a.text.as_str()).collect();
            assert_eq!(lines, ["Doesn't untap during its controller's untap step for as long as Icy Manipulator remains tapped."]);
            let json = serde_json::to_string(&view).unwrap();
            let decoded: ObjectView = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded.granted_abilities[0].text, lines[0]);
        }
        game.state.effects_retain(|_| false);
        let projector = Projector { game: &game, viewer: owner, names: &names, conceded: &[false, false], faces: &faces };
        let mut handles = HandleSpace::new();
        let handle = handles.handle(target);
        assert!(projector.describe(target, handle, None, &mut handles).granted_abilities.is_empty());
    }

    #[test]
    fn source_dependent_control_names_the_original_effect_controller() {
        for duration in [Duration::WhileSourceTappedAndControlled, Duration::WhileSourceControlled] {
            let cards = cantrip_engine::cards();
            let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
            let owner = PlayerId(0);
            let mut obj = Obj::new(cards.find("Icy Manipulator").unwrap(), owner, Zone::BATTLEFIELD);
            obj.tapped = true;
            let source = game.state.push_obj(obj);
            let target = game.state.push_obj(Obj::new(cards.find("Grizzly Bears").unwrap(), owner, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, source);
            game.state.zone_push(Zone::BATTLEFIELD, target);
            let timestamp = game.state.timestamp();
            game.state.effect_push(ContinuousEffect { source, controller: owner, timestamp, affected: target,
                kind: EffectKind::Control(owner), duration, words: Words::NONE });
            let names = vec!["A".to_string(), "B".to_string()];
            let faces = HashSet::new();
            for viewer in [owner, PlayerId(1), PUBLIC] {
                let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
                let mut handles = HandleSpace::new();
                let handle = handles.handle(target);
                let shown = projector.describe(target, handle, None, &mut handles);
                let expected = if viewer == owner {
                    "You control it for as long as Icy Manipulator remains tapped and under your control (Icy Manipulator)."
                } else {
                    "A controls it for as long as Icy Manipulator remains tapped and under A's control (Icy Manipulator)."
                };
                let expected = if duration == Duration::WhileSourceControlled { expected.replace("tapped and under", "under") } else { expected.to_string() };
                assert_eq!(shown.granted_abilities.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), [expected.as_str()]);
            }
        }
    }

    #[test]
    fn a_resolved_replacement_is_visible_on_its_affected_permanent() {
        let cards = cantrip_engine::cards();
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let card = cards.find("Chandra, Awakened Inferno").unwrap();
        let source = game.state.push_obj(Obj::new(card, owner, Zone::BATTLEFIELD));
        let target = game.state.push_obj(Obj::new(cards.find("Grizzly Bears").unwrap(), owner, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        game.state.zone_push(Zone::BATTLEFIELD, target);
        let timestamp = game.state.timestamp();
        game.state.effect_push(ContinuousEffect { source, controller: owner, timestamp, affected: target,
            kind: EffectKind::Replacement { card, index: 0, to: Target::None, into: Target::None, value: 0 }, duration: Duration::EndOfTurn, words: Words::NONE });
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for viewer in [owner, PlayerId(1), PUBLIC] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let handle = handles.handle(target);
            let shown = projector.describe(target, handle, None, &mut handles);
            assert_eq!(shown.granted_abilities.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(),
                ["If a permanent dealt damage this way would die this turn, exile it instead (Chandra, Awakened Inferno)."]);
            let mut handles = HandleSpace::new();
            let handle = handles.handle(source);
            assert!(!projector.describe(source, handle, None, &mut handles).granted_abilities.iter()
                .any(|a| a.text.contains("exile it instead")), "an object-bound effect belongs on its recipient");
        }
        game.state.effects_retain(|_| false);
        let projector = Projector { game: &game, viewer: owner, names: &names, conceded: &[false, false], faces: &faces };
        let mut handles = HandleSpace::new();
        let handle = handles.handle(target);
        assert!(projector.describe(target, handle, None, &mut handles).granted_abilities.is_empty());
    }

    /// Jade Monolith's effect is about the chosen source and names the creature damage to which it replaces: it is shown on
    /// both, and on nothing else.
    #[test]
    fn a_resolved_replacement_naming_a_recipient_is_visible_on_the_source_and_the_recipient() {
        let cards = cantrip_engine::cards();
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let card = cards.find("Jade Monolith").unwrap();
        let mut put = |name: &str, controller: PlayerId| {
            let id = game.state.push_obj(Obj::new(cards.find(name).unwrap(), controller, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id);
            id
        };
        let (monolith, chosen, creature, other) = (put("Jade Monolith", owner), put("Fencing Ace", PlayerId(1)), put("Grizzly Bears", owner), put("Yoked Ox", owner));
        let timestamp = game.state.timestamp();
        game.state.effect_push(ContinuousEffect { source: monolith, controller: owner, timestamp, affected: chosen,
            kind: EffectKind::Replacement { card, index: 0, to: Target::Object(creature), into: Target::None, value: 0 }, duration: Duration::EndOfTurn, words: Words::NONE });
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        let projector = Projector { game: &game, viewer: owner, names: &names, conceded: &[false, false], faces: &faces };
        let shown = |id: ObjectId| {
            let mut handles = HandleSpace::new();
            let handle = handles.handle(id);
            projector.describe(id, handle, None, &mut handles).granted_abilities.into_iter().map(|a| a.text).collect::<Vec<_>>()
        };
        let text = "The next time a source of your choice would deal damage to target creature this turn, that source deals that damage to you instead (Jade Monolith).";
        assert_eq!(shown(chosen), [text]);
        assert_eq!(shown(creature), [text]);
        assert!(shown(other).is_empty());
        assert!(shown(monolith).is_empty());
    }

    #[test]
    fn resolved_regeneration_shields_and_bans_are_visible_until_removed() {
        let cards = cantrip_engine::cards();
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let card = cards.find("Grizzly Bears").expect("printed creature");
        let id = game.state.push_obj(Obj::new(card, owner, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        let lines = |game: &Game, viewer| {
            let projector = Projector { game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let handle = handles.handle(id);
            projector.describe(id, handle, None, &mut handles).granted_abilities
                .into_iter().map(|a| a.text).collect::<Vec<_>>()
        };
        assert!(lines(&game, owner).is_empty());
        for (kind, duration) in [
            (EffectKind::RegenerationShield, Duration::EndOfTurn),
            (EffectKind::CantBeRegenerated, Duration::EndOfCombat),
        ] {
            let timestamp = game.state.timestamp();
            game.state.effect_push(ContinuousEffect {
                source: id, controller: owner, timestamp, affected: id,
                kind, duration, words: Words::NONE,
            });
        }
        for viewer in [owner, PlayerId(1), PUBLIC] {
            assert_eq!(lines(&game, viewer), [
                "Regenerate instead of the next destruction this turn.",
                "Can't be regenerated this combat.",
            ]);
        }
        game.state.effects_retain(|e| e.kind != EffectKind::RegenerationShield);
        for viewer in [owner, PlayerId(1), PUBLIC] {
            assert_eq!(lines(&game, viewer), ["Can't be regenerated this combat."]);
        }
        game.state.effects_retain(|_| false);
        assert!(lines(&game, owner).is_empty());
    }

    use super::*;

    /// A restriction the wire has a word for reads back as it was sent, a union of restrictions (`AnyOf`) among them: Purple
    /// Dragon Punks' mana is the same restriction when the client answers with it (CR 106.6).
    #[test]
    fn a_mana_restriction_reads_back_from_the_wire_as_it_was_sent() {
        for restriction in ManaRestriction::NAMED.into_iter().map(|(r, _)| r).chain(ManaRestriction::ANY_OF.into_iter().map(ManaRestriction::AnyOf)) {
            let (filter, effect, subtypes, mana_value) = restriction_view(restriction);
            assert_eq!(restriction_of(filter, effect, &subtypes, mana_value, ObjectId::NONE), Some(restriction), "{}", restriction.name());
        }
        // The same filter, and only the effect says whether the mana also makes the spell uncounterable.
        let (filter, effect, ..) = restriction_view(ManaRestriction::LegendarySpells);
        assert_eq!((filter, effect), (ManaSpendFilterView::LegendarySpells, ManaSpendEffectView::None));
        let (filter, effect, ..) = restriction_view(ManaRestriction::LegendaryUncounterable);
        assert_eq!((filter, effect), (ManaSpendFilterView::LegendarySpells, ManaSpendEffectView::CantBeCountered));
        let (filter, ..) = restriction_view(ManaRestriction::ARTIFACT_SPELLS_OR_ANY_ABILITY);
        assert_eq!(filter, ManaSpendFilterView::ArtifactSpellsOrAnyAbility);
        // Ronin, Shadow Stalker's: Equipment spells or equip abilities, the subtype beside the filter.
        let ronin = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Equipment).or_equip_abilities());
        let (filter, effect, subtypes, mana_value) = restriction_view(ronin);
        assert_eq!((filter, subtypes.as_slice()), (ManaSpendFilterView::SubtypeSpellsOrEquipAbilities, ["Equipment".to_string()].as_slice()));
        assert_eq!(restriction_of(filter, effect, &subtypes, mana_value, ObjectId::NONE), Some(ronin));
        // Ice Cauldron's: one card, which goes beside the filter (`restriction_card`) and comes back as the card
        // (`tests/scenarios_at_a_table.rs` plays it at a table).
        let cauldron = ManaRestriction::Card(ObjectId(7));
        let (filter, effect, subtypes, mana_value) = restriction_view(cauldron);
        assert_eq!(filter, ManaSpendFilterView::Card);
        assert_eq!(restriction_of(filter, effect, &subtypes, mana_value, ObjectId(7)), Some(cauldron));
        // Carnelian Orb of Dragonkind's: no limit, haste, and the subtype it gives haste for beside them.
        let carnelian = ManaRestriction::SubtypeGainsHaste(SubtypeSet::of(&[Subtype::Dragon]));
        let (filter, effect, subtypes, mana_value) = restriction_view(carnelian);
        assert_eq!((filter, effect, subtypes.as_slice()), (ManaSpendFilterView::None, ManaSpendEffectView::GainsHaste, ["Dragon".to_string()].as_slice()));
        assert_eq!(restriction_of(filter, effect, &subtypes, mana_value, ObjectId::NONE), Some(carnelian));
        // Smoky Lounge's: Room spells and unlocking doors.
        let lounge = ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Room).or_unlocking_doors());
        let (filter, effect, subtypes, mana_value) = restriction_view(lounge);
        assert_eq!((filter, subtypes.as_slice()), (ManaSpendFilterView::SubtypeSpellsOrUnlockingDoors, ["Room".to_string()].as_slice()));
        assert_eq!(restriction_of(filter, effect, &subtypes, mana_value, ObjectId::NONE), Some(lounge));
    }

    /// A power and toughness printed as stars are not a number on the printed card: the goyfs' sizes are their abilities'
    /// (CR 208.2a), and what the stars are worth once that is lost is the ability's (`StaticDef::lost_pt`), so the card as read
    /// in a deck builder or a booster shows none.
    #[test]
    fn a_printed_card_with_stars_for_power_and_toughness_shows_neither() {
        let cards = cantrip_engine::cards();
        for name in ["Tarmogoyf", "Nethergoyf", "Barrowgoyf", "Pyrogoyf"] {
            let view = printed(cards.get(cards.find(name).expect("the card")));
            assert_eq!((view.power, view.toughness), (None, None), "{name}");
        }
    }

    /// Every card type an object has is sent (CR 205.2a), a dungeon's with the rest (CR 309.1, 205.3p); a permission naming
    /// every card type is still "spells".
    #[test]
    fn every_card_type_is_shown_a_dungeons_too() {
        for t in CardType::ALL {
            assert_eq!(types_view(TypeSet::of(&[t])).len(), 1, "{}", t.name());
        }
        let cards = cantrip_engine::cards();
        let undercity = printed(cards.get(cards.find("Undercity").expect("the dungeon")));
        assert_eq!((undercity.card_types, undercity.subtypes), (vec![CardTypeView::Dungeon], vec!["Undercity".to_string()]));
        assert_eq!(flash_spells_text(TypeSet::of(&CardType::ALL)), "spells");
    }

    #[test]
    fn commanders_are_card_objects_in_owner_partitioned_command_zones_with_status_metadata() {
        let cards = cantrip_engine::cards();
        let first = cards.find("Hakoda, Selfless Commander").expect("commander card");
        let second = cards.find("Griselbrand").expect("commander card");
        let lands = vec![cards.find("Forest").expect("Forest"); 20];
        let game = cantrip_engine::Game::new(cards, &Setup {
            decks: vec![lands.clone(), lands],
            commanders: vec![vec![first], vec![second]],
            commander: true,
            shuffle: false,
            ..Default::default()
        });
        let mut handles = HandleSpace::new();
        let view = player_view(&game, PlayerId(0), &mut handles, &["Alice".into(), "Bob".into()], &[false, false], &HashSet::new(), &HashSet::new(), &HashSet::new());

        let alice_command = view.zones.iter().find(|zone| zone.kind == Some(ZoneKindView::Command) && zone.owner == 1).expect("Alice command zone");
        let bob_command = view.zones.iter().find(|zone| zone.kind == Some(ZoneKindView::Command) && zone.owner == 2).expect("Bob command zone");
        assert_eq!((alice_command.count, alice_command.contents.len()), (1, 1));
        assert_eq!((bob_command.count, bob_command.contents.len()), (1, 1));
        for commander in view.objects.iter().filter(|object| object.zone == Some(ZoneKindView::Command)) {
            assert_eq!(commander.kind, ObjectKindView::Card);
            assert!(commander.commander);
            assert_eq!(commander.commander_cast_count, 0);
            assert_eq!(commander.commander_damage.len(), 2);
            assert!(commander.commander_damage.iter().any(|damage| damage.player == commander.owner), "damage to the commander's owner is tracked too");
            assert_eq!(commander.commander_damage[0].damage, 0);
        }
    }

    /// The dungeon a player is in is a card in their command zone, not an emblem, of the colors it has there (CR 309.2b, 309.1),
    /// shown to every viewer; the room their venture marker is on is in their summary.
    #[test]
    fn a_dungeon_is_shown_as_a_card_in_its_owners_command_zone() {
        let cards = cantrip_engine::cards();
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(1);
        let dungeon = game.state.push_obj(Obj::new(cards.undercity.expect("the Undercity"), owner, Zone::COMMAND));
        game.state.zone_push(Zone::COMMAND, dungeon);
        game.state.update_player(owner, |p| p.room = 1);
        for viewer in [PlayerId(0), owner] {
            let view = player_view(&game, viewer, &mut HandleSpace::new(), &["Alice".into(), "Bob".into()], &[false, false], &HashSet::new(), &HashSet::new(), &HashSet::new());
            let shown: Vec<_> = view.objects.iter().filter(|object| object.zone == Some(ZoneKindView::Command)).collect();
            let [card] = shown[..] else { panic!("one object in the command zone: {}", shown.len()) };
            assert_eq!((card.kind, card.name.as_str(), card.owner), (ObjectKindView::Card, "Undercity", 2));
            assert_eq!(card.card_types, [CardTypeView::Dungeon]);
            assert!(!card.commander && card.colors.is_empty());
            let summary = view.players.iter().find(|p| p.seat == 2).expect("Bob");
            assert_eq!((summary.dungeon.as_str(), summary.dungeon_room.as_str()), ("Undercity", "Secret Entrance"));
        }
    }

    /// A creature a static ability says is goaded is shown goaded as one a resolved goad is (CR 701.15a): Koloth, Tribble
    /// Hunter's "All Tribbles ... are goaded" reaches the other player's Tribble while Koloth is on the battlefield.
    #[test]
    fn a_creature_goaded_by_a_static_ability_is_shown_goaded() {
        let cards = cantrip_engine::cards();
        let deck = vec![cards.find("Plains").expect("the card"); 20];
        let mut game = cantrip_engine::Game::new(cards, &Setup { decks: vec![deck.clone(), deck], ..Default::default() });
        let mut put = |name: &str, owner: PlayerId| {
            let id = game.state.push_obj(Obj::new(cards.find(name).expect("the card"), owner, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id);
            id
        };
        let tribble = put("Tribble Cluster", PlayerId(1));
        let goaded = |game: &cantrip_engine::Game| {
            let mut handles = HandleSpace::new();
            let view = player_view(game, PlayerId(0), &mut handles, &["Alice".into(), "Bob".into()], &[false, false], &HashSet::new(), &HashSet::new(), &HashSet::new());
            view.objects.iter().find(|o| o.handle == handles.handle(tribble)).expect("the Tribble").goaded
        };
        assert!(!goaded(&game), "no Koloth, no goad");
        let koloth = game.state.push_obj(Obj::new(cards.find("Koloth, Tribble Hunter").expect("the card"), PlayerId(0), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, koloth);
        assert!(goaded(&game), "Koloth's static ability goads every Tribble");
    }

    /// A permission whose spell would go to the bottom of its owner's library instead of the graveyard says so, not "exiled"
    /// (CR 614.1a, 401.4: `ExileInstead::BottomOfLibrary`, the rider of Kylox's Voltstrider's cast).
    #[test]
    fn a_bottom_of_library_rider_is_not_worded_as_an_exile() {
        let cards = cantrip_engine::cards();
        let mut game = cantrip_engine::Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let you = PlayerId(0);
        let bolt = game.state.push_obj(Obj::new(cards.find("Lightning Bolt").expect("the card"), you, Zone::exile(you)));
        game.state.zone_push(Zone::exile(you), bolt);
        let text = |game: &cantrip_engine::Game| {
            let mut handles = HandleSpace::new();
            let view = player_view(game, you, &mut handles, &["Alice".into(), "Bob".into()], &[false, false], &HashSet::new(), &HashSet::new(), &HashSet::new());
            let bolt = view.objects.iter().find(|o| o.handle == handles.handle(bolt)).expect("the Bolt");
            bolt.play_permissions.iter().map(|p| p.text.clone()).collect::<Vec<_>>()
        };
        for (exile_instead, words) in [
            (ExileInstead::BottomOfLibrary, ", put on the bottom of its owner's library instead of into the graveyard"),
            (ExileInstead::Spell, ", exiled instead of put into the graveyard"),
        ] {
            game.state.permissions.clear();
            let grant = PlayGrant { exile_instead, expiry: Expiry::EndOfTurn, ..PlayGrant::CAST };
            game.state.permission_push(PlayPermission { what: Playable::Card(bolt), player: you, grant, by: Grant { object: bolt, ability: AbilityRef::default() }, turn: 0 });
            let lines = text(&game);
            assert_eq!(lines.len(), 1, "{lines:?}");
            assert!(lines[0].contains(words), "{lines:?}");
            assert_eq!(lines[0].contains("exiled"), exile_instead == ExileInstead::Spell, "{lines:?}");
        }
    }

    /// What a permission has a spell cost more (CR 601.2f: Lightstall Inquisitor's) is said of every card something of which can
    /// be cast, a land cast face down (CR 702.168b) or as its Adventure (CR 716.3) among them, and of no other land.
    #[test]
    fn a_permissions_added_cost_is_said_of_a_land_that_can_be_cast() {
        let cards = cantrip_engine::cards();
        for (name, said) in [("Branch of Vitu-Ghazi", true), ("Lindblum, Industrial Regency", true), ("Lightning Bolt", true), ("Forest", false)] {
            let mut game = cantrip_engine::Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
            let you = PlayerId(0);
            let card = game.state.push_obj(Obj::new(cards.find(name).expect("the card"), you, Zone::exile(you)));
            game.state.zone_push(Zone::exile(you), card);
            let grant = PlayGrant { more: 1, lands: true, expiry: Expiry::EndOfTurn, ..PlayGrant::CAST };
            game.state.permission_push(PlayPermission { what: Playable::Card(card), player: you, grant, by: Grant { object: card, ability: AbilityRef::default() }, turn: 0 });
            let mut handles = HandleSpace::new();
            let view = player_view(&game, you, &mut handles, &["Alice".into(), "Bob".into()], &[false, false], &HashSet::new(), &HashSet::new(), &HashSet::new());
            let seen = view.objects.iter().find(|o| o.handle == handles.handle(card)).expect("the card");
            assert_eq!(seen.play_permissions[0].text.contains("a spell costs {1} more"), said, "{name}: {}", seen.play_permissions[0].text);
        }
    }

    /// "Hexproof from [quality]" granted to a card is worded as printed cards word it (CR 702.11d, 702.11f-g).
    #[test]
    fn hexproof_from_is_worded_as_cards_print_it() {
        let black = HexproofFrom::color(Color::Black);
        let white = HexproofFrom::color(Color::White);
        assert_eq!(hexproof_from_text(HexproofFrom::MONOCOLORED), "Hexproof from monocolored");
        assert_eq!(hexproof_from_text(white.and(black)), "Hexproof from white and from black");
        assert_eq!(hexproof_from_text(HexproofFrom::EACH_COLOR), "Hexproof from each color");
        let types = HexproofFrom::card_type(CardType::Artifact)
            .and(HexproofFrom::card_type(CardType::Creature))
            .and(HexproofFrom::card_type(CardType::Enchantment));
        assert_eq!(hexproof_from_text(types), "Hexproof from artifacts, creatures, and enchantments");
    }

    /// Protection from a creature type or a mana value, granted, is shown as it is printed (CR 702.16a).
    #[test]
    fn protection_from_creature_types_and_a_mana_value_is_worded() {
        let cards = cantrip_engine::cards();
        let deck = vec![cards.find("Plains").expect("the card"); 20];
        let game = cantrip_engine::Game::new(cards, &Setup { decks: vec![deck.clone(), deck], ..Default::default() });
        let id = game.state.zone(Zone::library(PlayerId(0)))[0];
        let mut c = game.chars(id);
        c.protection_subtypes = SubtypeSet::of(&[Subtype::Dragon]);
        assert_eq!(protection_words(&c, &[]).as_deref(), Some("Protection from Dragons"));
        c.protection_subtypes = SubtypeSet::of(&[Subtype::Elf, Subtype::Dragon]);
        c.protection_mana_value = Some(3);
        let text = protection_words(&c, &[]).expect("protection");
        assert!(text.contains("Dragons") && text.contains("Elves") && text.ends_with("and from mana value 3 or greater"), "{text}");
        c.protection_subtypes = SubtypeSet::NONE;
        assert_eq!(protection_words(&c, &[]).as_deref(), Some("Protection from mana value 3 or greater"));
    }

    /// The creature type chosen at cast (Celestial Reunion's behold) is shown on the spell on the stack, so the opponent can
    /// tell which of a beheld creature's types was chosen (CR 601.2b).
    #[test]
    fn a_creature_type_chosen_at_cast_is_shown_on_the_spell() {
        let cards = cantrip_engine::cards();
        let deck = vec![cards.find("Celestial Reunion").expect("the card"); 20];
        let game = cantrip_engine::Game::new(cards, &Setup { decks: vec![deck.clone(), deck], ..Default::default() });
        let id = game.state.zone(Zone::library(PlayerId(0)))[0];
        let item = StackItem { chosen: None, event_amount: None,
            kind: StackKind::Spell,
            object: id,
            ability: AbilityRef { card: game.chars(id).card, index: 0 },
            controller: PlayerId(0),
            inline_targets: [Target::None; 16],
            target_count: 0,
            inline_spec_of: [0; 16],
            x: 0,
            kicked: 0,
            counted: 0,
            paid: 0,
            way: 0,
            modes: 0,
            choice: StackItem::announce_type(Subtype::Druid),
            subject: Target::None,
            data: [0; 2],
            members: Default::default(),
            serial: 0,
            gift: None,
            shares: StackItem::NO_SHARES,
            opponent_choosing: None,
            spill: 0,
            exile_instead: ExileInsteads::NONE,
            flashback: false,
            attacking: false,
            since: 0, tapped_since: 0,
            copied: false,
            cast_known: u32::MAX,
            acquired: Acquired::OWN,
            instance: AbilityAcquisition::OWN,
            words: Words::NONE,
        };
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        let projector = Projector { game: &game, viewer: PlayerId(1), names: &names, conceded: &[false, false], faces: &faces };
        let mut handles = HandleSpace::new();
        let handle = handles.handle(id);
        let view = projector.describe(id, handle, Some(item), &mut handles);
        let chosen: Vec<_> = view.choices.iter().map(|c| (c.key.as_str(), c.value.as_str())).collect();
        assert_eq!(chosen, [("creature type", "Druid")]);
    }

    /// #3851: a modal spell's chosen modes are shown on the stack in the words the spell has now (CR 612.1): Sleight of Mind
    /// changing Pyroblast's blue to green on the stack changes the mode it shows, as it changes what the spell does.
    #[test]
    fn a_spells_chosen_modes_read_through_its_words_on_the_stack() {
        let cards = cantrip_engine::cards();
        let deck = vec![cards.find("Pyroblast").expect("the card"); 20];
        let mut game = cantrip_engine::Game::new(cards, &Setup { decks: vec![deck.clone(), deck], ..Default::default() });
        let id = game.state.zone(Zone::library(PlayerId(0)))[0];
        let card = game.chars(id).card;
        let modal = game.cards.get(card).modal.expect("a modal spell");
        let item = StackItem { chosen: None, event_amount: None, kind: StackKind::Spell, object: id, ability: AbilityRef::spell(card),
            controller: PlayerId(0), inline_targets: [Target::None; 16], target_count: 0, inline_spec_of: [0; 16], x: 0, kicked: 0,
            counted: 0, paid: 0, way: 0, modes: modal.with(0, 1), choice: 0, subject: Target::None, data: [0; 2],
            members: Default::default(), serial: 0, gift: None, shares: StackItem::NO_SHARES, opponent_choosing: None, spill: 0,
            exile_instead: ExileInsteads::NONE, flashback: false, attacking: false, since: 0, tapped_since: 0, copied: false,
            cast_known: u32::MAX, acquired: Acquired::OWN, instance: AbilityAcquisition::OWN, words: Words::NONE };
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        let shown = |game: &cantrip_engine::Game| {
            let projector = Projector { game, viewer: PlayerId(1), names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let handle = handles.handle(id);
            projector.describe(id, handle, Some(item), &mut handles).chosen_modes
        };
        assert_eq!(shown(&game), ["Destroy target permanent if it's blue."]);
        let timestamp = game.state.timestamp();
        game.state.effect_push(ContinuousEffect {
            source: id, controller: PlayerId(1), timestamp, affected: id,
            kind: EffectKind::ChangeText { from: Word::Color(Color::Blue), to: Word::Color(Color::Green) },
            duration: Duration::Indefinite, words: Words::NONE,
        });
        assert_eq!(shown(&game), ["Destroy target permanent if it's green."]);
    }

    /// A token has no mana cost unless the effect that creates it says so (CR 111.3, 202.1b): Stangg Twin shows none,
    /// not "{0}".
    #[test]
    fn stangg_twin_shows_no_mana_cost() {
        let twin = cantrip_engine::cards().get(cantrip_engine::card("Stangg Twin").unwrap());
        assert_eq!(cost_text(twin), "");
    }

    /// The Ring-bearer is shown as one (CR 701.54b), to every viewer, and its owner's Ring greys the abilities it has not gained
    /// yet: one for each time the Ring has tempted them (CR 701.54c).
    #[test]
    fn the_ring_bearer_and_the_abilities_the_ring_has_gained_are_shown() {
        static BEAR: CardDef =
            CardDef { name: "Ring view bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
        let ring_def = &cantrip_mechanics::the_ring::THE_RING;
        let cards = Box::leak(Box::new(CardTable::new([&BEAR, ring_def])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let bear = game.state.push_obj(Obj::new(cards.id_of(&BEAR), owner, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, bear);
        let ring = game.state.push_obj(Obj::new(cards.id_of(ring_def), owner, Zone::COMMAND));
        game.state.zone_push(Zone::COMMAND, ring);
        game.state.update_obj(bear, |o| o.marks.ring_bearer = true);
        for _ in 0..2 {
            let serial = game.log.len() as u32;
            game.log.push(Record { serial, turn: 1, step: Step::PrecombatMain, active: owner, cause: Cause::Rules,
                event: Event::RingTempted { player: owner, bearer: Some(bear) } });
        }
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for viewer in [owner, PlayerId(1), PUBLIC] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let handle = handles.handle(bear);
            assert!(projector.describe(bear, handle, None, &mut handles).ring_bearer);
            let handle = handles.handle(ring);
            let shown = projector.describe(ring, handle, None, &mut handles);
            assert_eq!(shown.oracle_text.split('\n').count(), 4);
            assert_eq!(shown.spent_lines, vec![2, 3], "two temptations, two abilities");
        }
    }

    /// A chosen card type (CR 607.2d) is shown on the permanent as one, and the protection it gives a player (CR 702.16a) beside
    /// that player, to every viewer (CR 400.2, public); a type that nothing has protects from nothing, and says nothing.
    #[test]
    fn a_chosen_card_type_and_the_protection_from_it_are_shown_to_everyone() {
        static WARD: CardDef = CardDef {
            name: "Type view ward",
            types: TypeSet::of(&[CardType::Enchantment]),
            labels: CardType::WORDS,
            player_protection: &[cantrip_mechanics::protection::YOU_HAVE_PROTECTION_FROM_THE_CHOSEN_CARD_TYPE],
            ..CardDef::BLANK
        };
        let cards = Box::leak(Box::new(CardTable::new([&WARD])));
        let card = cards.id_of(&WARD);
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for (word, quality) in [("Creature", Some("creatures")), ("Sorcery", Some("sorceries")), ("Kindred", Some("kindred")), ("Dungeon", Some("dungeons")), ("Plane", None)] {
            let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
            game.state.update_turn(|t| t.number = 1);
            let index = CardType::WORDS.iter().position(|&w| w == word).expect("a card type") as u8;
            let entered = cantrip_state::Entered { option: Some(cantrip_state::ChosenOption { card, index }), ..Default::default() };
            let choices = <cantrip_state::Choices as cantrip_state::ChoiceRecord>::entered(card, entered);
            let ward = game.state.push_obj(Obj::new(card, PlayerId(0), Zone::BATTLEFIELD));
            game.state.update_obj(ward, |o| o.marks.choices = choices);
            game.state.zone_push(Zone::BATTLEFIELD, ward);
            for (viewer, who) in [(PlayerId(0), "You"), (PlayerId(1), "They"), (PUBLIC, "They")] {
                let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
                let mut handles = HandleSpace::new();
                let handle = handles.handle(ward);
                let shown = projector.describe(ward, handle, None, &mut handles);
                assert_eq!(shown.choices.iter().map(|c| (c.key.as_str(), c.value.as_str())).collect::<Vec<_>>(), [("card type", word)]);
                let expected: Vec<String> = quality.iter().map(|q| format!("{who} have protection from {q}.")).collect();
                assert_eq!(projector.summarise(PlayerId(0), &mut handles).pending_effects, expected);
                assert!(projector.summarise(PlayerId(1), &mut handles).pending_effects.is_empty());
            }
        }
    }

    /// Two creatures paired by soulbond (CR 702.95b) each name the other, to every viewer; an unpaired one names none.
    #[test]
    fn paired_creatures_each_name_the_other() {
        static BEAR: CardDef =
            CardDef { name: "Pair view bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&BEAR])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let owner = PlayerId(0);
        let bears: Vec<ObjectId> = (0..3)
            .map(|_| {
                let id = game.state.push_obj(Obj::new(cards.id_of(&BEAR), owner, Zone::BATTLEFIELD));
                game.state.zone_push(Zone::BATTLEFIELD, id);
                id
            })
            .collect();
        game.state.set_pairs(vec![[bears[0], bears[1]]]);
        let names = vec!["A".to_string(), "B".to_string()];
        let faces = HashSet::new();
        for viewer in [owner, PlayerId(1), PUBLIC] {
            let projector = Projector { game: &game, viewer, names: &names, conceded: &[false, false], faces: &faces };
            let mut handles = HandleSpace::new();
            let shown: Vec<ObjectView> = bears
                .iter()
                .map(|&id| {
                    let handle = handles.handle(id);
                    projector.describe(id, handle, None, &mut handles)
                })
                .collect();
            assert_eq!(shown[0].paired_with, shown[1].handle);
            assert_eq!(shown[1].paired_with, shown[0].handle);
            assert_eq!(shown[2].paired_with, ViewHandle::NONE, "unpaired");
        }
    }
}
