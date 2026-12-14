//! Land templates: the lands of a printed cycle differ in their colors and little else (CR 305). A land's file names its
//! colors and uses these. The colors are numbered as `Color` and `Mana` number them (`W`..`G` below), the basic land
//! types as `Subtype`'s discriminant (`sub(Subtype::Plains)`), because a function pointer cannot capture them.
//!
//! The "enters tapped" part of a land is `mana::enters_tapped`, `mana::enters_tapped_unless_pay_two_life` (shock lands) or
//! `enters_tapped_unless_you_control`, `enters_tapped_unless_you_control_three_or_more_other`,
//! `enters_tapped_unless_you_control_either`, `enters_tapped_unless_you_reveal`,
//! `enters_tapped_unless_opponents_control`, `enters_tapped_unless_a_player_has_life_at_most` or `enters_tapped_unless_two_or_more_opponents` below; the card sets it in `enters`.

use crate::library::{ask_may_search, find_to_battlefield, find_to_hand, find_to_top, search_to_battlefield, Find};
use crate::select;
use crate::{choose, effects, mana, targets, tokens, triggers};
use cantrip_api::*;

/// "A basic land card" (CR 205.4a, 305.6): a land card with the basic supertype, as the library search of every fetch below
/// asks it of the cards in the library.
pub fn is_basic_land_card(q: &dyn Query, card: ObjectId) -> bool {
    let chars = q.chars(card);
    chars.is(CardType::Land) && chars.supertypes.basic
}

/// A subtype as the number the generic land templates take: `sub(Subtype::Island)`.
pub const fn sub(subtype: Subtype) -> u16 {
    subtype as u16
}

/// The subtype a template's number names, as `source`'s text has that word now (CR 612.2).
pub fn word(q: &dyn Query, source: ObjectId, n: u16) -> Subtype {
    q.words(source).subtype(printed(n))
}

/// The printed subtype a template's number names (`sub`), before any text change reads it (CR 612.2).
pub fn printed(n: u16) -> Subtype {
    Subtype::ALL.into_iter().find(|&s| s as u16 == n).expect("a subtype's number")
}

/// "Creatures with [landwalk] can be blocked as though they didn't have [landwalk]" (CR 702.14, 509.1b).
/// Deadfall names forestwalk and Crevasse names mountainwalk. `TYPE` is `sub(Subtype::Forest)` or the
/// other printed land type, read through the rule source's text (CR 612.2). Matching includes snow landwalk.
pub fn named_landwalk_exception<const TYPE: u16>(q: &dyn Query, asker: &Asker, _: ObjectId, attacker: ObjectId) -> Keywords {
    let chars = q.chars(attacker);
    if !chars.is(CardType::Creature) { return Keywords::NONE; }
    match Keyword::landwalk(word(q, asker.source, TYPE)) {
        Some(walk) if chars.keywords.matches(walk) => Keywords::of(&[walk]),
        _ => Keywords::NONE,
    }
}

/// Whether `controller` controls a permanent with the land type `land_type`, through the layers (CR 305.6, 613). Arena of
/// Glory, Castle Locthwain and Shifting Woodland's "unless you control a [land type]" and Cori Mountain Monastery's "unless
/// you control a Plains or an Island" ask it.
pub fn controls_land_type(q: &dyn Query, controller: PlayerId, land_type: Subtype) -> bool {
    q.state().battlefield().iter().any(|&id| q.controller(id) == controller && q.chars(id).has_subtype(land_type))
}

/// Whether `player` controls a snow land (CR 205.4g), through the layers. Arctic Foxes and Arcum's Sleigh ask it of the defending
/// player.
pub fn controls_snow_land(q: &dyn Query, player: PlayerId) -> bool {
    q.state().battlefield().iter().any(|&id| q.controller(id) == player && q.chars(id).supertypes.snow && q.types(id).has(CardType::Land))
}

/// "This creature can't attack unless defending player controls a [land type]" (CR 508.5, 509.1b): the attack rule of the creature
/// itself, the defending player (including a battle's protector) read through the layers and the creature's words (CR 612.2).
/// `LAND` is `sub(Subtype::Island)` for Island Fish Jasconius, Merchant Ship, Pirate Ship, Dandân and Sea Serpent, and
/// `sub(Subtype::Mountain)` for Goblin Rock Sled.
pub fn attack_rule_defender_controls<const LAND: u16>(q: &dyn Query, asker: &Asker, attacker: ObjectId, defender: Target) -> bool {
    attacker != asker.source || defending_player_of(q.state(), defender)
        .is_none_or(|player| controls_land_type(q, player, word(q, asker.source, LAND)))
}

/// "A snow Mountain" (CR 205.4g, 205.3i), read through the words of the card whose text says it (CR 612.2): a permanent with
/// the snow supertype and the land type Mountain. Glacial Crevasses and Goblin Ski Patrol ask it.
pub fn snow_mountain(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).supertypes.snow && q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Mountain))
}

/// "When you control no Islands, sacrifice this creature" (CR 603.8): the state trigger's condition, read through the layers and
/// the creature's words (CR 612.2). Island Fish Jasconius, Merchant Ship, Pirate Ship, Dandân and Sea Serpent print it.
pub fn you_control_no_islands(q: &dyn Query, asker: &Asker) -> bool {
    !controls_land_type(q, asker.controller, q.words(asker.source).subtype(Subtype::Island))
}

/// "This land enters tapped. As it enters, choose a color." (CR 614.1c-d, 614.12a): both as it enters, the color kept on the
/// permanent (CR 607.2d). Sunken Citadel and Valgavoth's Lair print it.
pub fn enters_tapped_choosing_a_color(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.tapped = true;
    entering.chosen_color = Some(crate::choose_color_for(g, entering.controller, entering.object, ColorUse::Benefit)?);
    Ok(())
}

/// "Mana of the chosen color" (CR 106.5): the one color chosen as it entered by the text this ability is of (CR 607.2d,
/// 607.5), none if none was (a land that became a copy of it without entering), and then the ability adds no mana. "The chosen color" is no color word, so a text-changing effect leaves it
/// as it is (CR 612.2). The colors for a mana ability's `colors_from`: Sunken Citadel, Valgavoth's Lair, Heraldic Banner and Room of Refuge.
pub fn chosen_color(q: &dyn Query, asker: &Asker) -> ColorSet {
    q.state().chosen_color(q.linked_to(asker)).map_or(ColorSet::NONE, ColorSet::of)
}

/// "{T}: Add one mana of the chosen color." (CR 605.1a, 106.5): the mana ability of every permanent that chooses a color as it
/// enters (`chosen_color`). Crossroads Village, Heraldic Banner, Mirage Mesa, Night Market, Room of Refuge, Sunken Citadel,
/// Tarnation Vista, Uncharted Haven and Valgavoth's Lair print it.
pub const TAP_FOR_THE_CHOSEN_COLOR: AbilityDef = mana_ability(TAP, add_any_color(1), "{T}: Add one mana of the chosen color.").colors_from(chosen_color);

/// "This land enters tapped. As it enters, choose a color other than [`OTHER`]." (CR 614.1c-d, 614.12a): the color kept on the
/// permanent (CR 607.2d). `OTHER` is the printed color word as `Color as u8`, read in the text the land enters with (CR 614.12,
/// 612.2, `words_as_enters`): a text-changed Clone entering as a copy of the land has another. Thriving Bluff, Grove, Heath, Isle
/// and Moor print it.
pub fn enters_tapped_choosing_a_color_other_than<const OTHER: u8>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.tapped = true;
    let excluded = g.words_as_enters(entering).color(Color::ALL[usize::from(OTHER)]);
    let choices = Color::ALL.into_iter().filter(|&c| c != excluded).fold(ColorSet::NONE, ColorSet::with);
    entering.chosen_color = Some(crate::choose_color_among(g, entering.controller, entering.object, choices, ColorUse::Benefit)?);
    Ok(())
}

/// "This land enters tapped unless you control a [land type]" (CR 614.12, 614.1d): read on the battlefield as it is while the land
/// enters, so the land itself is not counted, through the layers (a land of any kind may have the type). Arena of Glory
/// (Mountain), Castle Locthwain (Swamp) and Shifting Woodland (Forest) print it.
pub fn enters_tapped_unless_you_control<const TYPE: u16>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let land_type = word(g, entering.object, TYPE);
    if !controls_land_type(g, entering.controller, land_type) {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless you control three or more other [land type]s" (CR 614.12, 614.1d): read on the battlefield as
/// it is while the land enters, through the layers, so the land itself is not counted, and only `entering.controller`'s
/// permanents are (the land may be played or put onto the battlefield by a player who does not own it). Dwarven Mine
/// (Mountains), Mystic Sanctuary (Islands) and Witch's Cottage (Swamps) print it.
pub fn enters_tapped_unless_you_control_three_or_more_other<const TYPE: u16>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let land_type = word(g, entering.object, TYPE);
    let others = g
        .permanents_of(entering.controller)
        .into_iter()
        .filter(|&id| g.obj(id).became.is_none() && g.chars(id).has_subtype(land_type))
        .count();
    if others < 3 {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless you control a planeswalker" (CR 614.12, 614.1d): read on the battlefield as it is while the land
/// enters, through the layers; a planeswalker entering simultaneously is not counted, and only the controller's own
/// planeswalkers count. The ten lands in the Annex and Commons cycle print it.
pub fn enters_tapped_unless_you_control_a_planeswalker(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let controls_planeswalker = g
        .permanents_of(entering.controller)
        .into_iter()
        .any(|id| g.obj(id).became.is_none() && g.chars(id).is(CardType::Planeswalker));
    if !controls_planeswalker {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless you control a legendary creature" (CR 614.12, 614.1d): read on the battlefield as it is while
/// the land enters, through the layers; a legendary creature entering at the same time is not counted (the rulings), and only
/// the controller's own creatures count, never an opponent's. The five legendary lands of The Lord of the Rings: Tales of
/// Middle-earth print it (Minas Tirith, Rivendell, Barad-dûr, Mines of Moria, The Shire).
pub fn enters_tapped_unless_you_control_a_legendary_creature(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let controls_legendary_creature = g
        .permanents_of(entering.controller)
        .into_iter()
        .any(|id| g.obj(id).became.is_none() && g.chars(id).is(CardType::Creature) && g.chars(id).supertypes.legendary);
    if !controls_legendary_creature {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless you control a basic land" (CR 614.1d, 205.4a): the supertype, not a land type, read
/// on the battlefield as it is while the land enters, so the land itself is not counted. Abandoned Air Temple and Agna
/// Qel'a print it.
pub fn enters_tapped_unless_you_control_basic_land(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let controls_basic = g
        .permanents_of(entering.controller)
        .into_iter()
        .any(|id| g.obj(id).became.is_none() && g.chars(id).is(CardType::Land) && g.chars(id).supertypes.basic);
    if !controls_basic {
        entering.tapped = true;
    }
    Ok(())
}

/// A Roads land's two abilities: "{T}: Add {A}." (`add_text` is its full text) and "{1}{A}, {T}, Sacrifice this land: Create a 1/1
/// colorless Pilot creature token with \"This token saddles Mounts and crews Vehicles as though its power were 2 greater.\"
/// Activate only as a sorcery." (CR 602.5d; `cost` is the mana part, `text` the full text). With `enters:
/// Some(enters_tapped_unless_you_control_either::<{ sub(Subtype::Mount) }, { sub(Subtype::Vehicle) }>)` it is Country Roads,
/// Foul Roads, Reef Roads, Rocky Roads and Wild Roads. The card file lists the Pilot in its `EXTRA`.
pub const fn roads_land(a: Mana, add_text: &'static str, cost: Cost, text: &'static str) -> [AbilityDef; 2] {
    [
        mana_ability(TAP, add(a), add_text),
        ability(cost.and(TAP).and(SACRIFICE_THIS), tokens::create_a_pilot, text).sorcery_speed(),
    ]
}

/// "This land enters tapped unless you control two or more basic lands" (CR 614.12, 614.1d, 205.4c): the supertype, not a land
/// type, read on the battlefield as it is while the land enters, so the land itself - and any land entering at the same time,
/// which the core leaves out as not yet on the battlefield - is not counted; `became.is_none()` drops the objects that already
/// moved. The five battle lands print it (Prairie Stream, Sunken Hollow, Smoldering Marsh, Cinder Glade, Canopy Vista), and so
/// does the enemy-color cycle that completes them (Radiant Summit, Scorched Geyser, Sodden Verdure, Eclipsed Steppe, Vernal Fen).
pub fn enters_tapped_unless_two_or_more_basic_lands(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let basics = g
        .permanents_of(entering.controller)
        .into_iter()
        .filter(|&id| g.obj(id).became.is_none() && g.chars(id).is(CardType::Land) && g.chars(id).supertypes.basic)
        .count();
    if basics < 2 {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless your opponents control [N] or more lands" (CR 614.1d): judged as the land enters,
/// against the game as it is before any permanent entering at the same time moves (CR 614.12, 101.4), so a land an
/// opponent controls that enters alongside it is not counted, and across every opponent's lands, never its controller's
/// own. The eight Turbulent lands print it with N = 8 (Turbulent Crater, Shore, Wetlands, Fen, Moor, Springs, Steppe
/// and Wilderness).
pub fn enters_tapped_unless_opponents_control<const N: usize>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let opponents: Vec<PlayerId> = g.state().opponents(entering.controller).collect();
    let lands = opponents
        .into_iter()
        .flat_map(|player| g.permanents_of(player))
        .filter(|&id| g.obj(id).became.is_none() && g.chars(id).is(CardType::Land))
        .count();
    if lands < N {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless a player has N or less life" (CR 614.1d, 614.12): any player still in the game, its own
/// controller included, at the life total each has as the land enters (CR 119.1). The ten Duskmourn dual lands print it with
/// N = 13 (Abandoned Campground, Bleeding Woods, Etched Cornfield, Lakeside Shack, Murky Sewer, Neglected Manor, Peculiar
/// Lighthouse, Raucous Carnival, Razortrap Gorge, Strangled Cemetery).
pub fn enters_tapped_unless_a_player_has_life_at_most<const N: i32>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    if !g.state().apnap().any(|player| g.state().player(player).life <= N) {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless you have two or more opponents" (CR 614.1d): judged as the land enters, so in a duel it
/// is tapped and in a multiplayer game it is not; a player eliminated before it enters is no longer an opponent. Morphic
/// Pool, Rejuvenating Springs, Sea of Clouds, Training Center and Vault of Champions print it.
pub fn enters_tapped_unless_two_or_more_opponents(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    if g.state().opponents(entering.controller).count() < 2 {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless you control a [land type] or a [land type]" (CR 614.1d, 614.12): as `enters_tapped_unless_you_control`
/// with two subtypes, each read through the layers and the land's words (CR 612.2). Cori Mountain Monastery (Plains or
/// Island) and Mistrise Village (Mountain or Forest) print it, and the five Roads lands with a creature type and an artifact
/// type ("unless you control a Mount or Vehicle").
pub fn enters_tapped_unless_you_control_either<const A: u16, const B: u16>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let (a, b) = (word(g, entering.object, A), word(g, entering.object, B));
    if !controls_land_type(g, entering.controller, a) && !controls_land_type(g, entering.controller, b) {
        entering.tapped = true;
    }
    Ok(())
}

/// "As this land enters, you may reveal a [land type] or [land type] card from your hand. If you don't, this land enters
/// tapped" (CR 614.1d, 701.20a): the player is asked whether to reveal, then which matching card, each type read through the
/// land's words (CR 612.2). Choked Estuary, Foreboding Ruins, Fortified Village, Game Trail, Port Town and the Snarl cycle
/// (Shineshadow, Frostboil, Furycalm, Vineglimmer) print it.
pub fn enters_tapped_unless_you_reveal<const A: u16, const B: u16>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let (a, b) = (word(g, entering.object, A), word(g, entering.object, B));
    if !may_reveal_from_hand(g, entering, &[a, b])? {
        entering.tapped = true;
    }
    Ok(())
}

/// "As this land enters, you may reveal a [type] card from your hand" (CR 614.12, 701.20a): always asked, whatever the hand
/// holds (CR 400.2); accepting with no such card to show reveals nothing. Whether a card was revealed. Used by
/// `enters_tapped_unless_you_reveal` and `enters_tapped_unless_you_reveal_or_control`.
fn may_reveal_from_hand(g: &mut dyn Game, entering: &Entering, types: &[Subtype]) -> Result<bool, Suspend> {
    let controller = entering.controller;
    if !effects::ask_may(g, controller, entering.object, Purpose::Optional)? {
        return Ok(false);
    }
    let candidates: Vec<ObjectId> = {
        let q: &dyn Query = g;
        q.state()
            .zone(Zone::hand(controller))
            .iter()
            .copied()
            .filter(|&id| !q.state().obj(id).token && !q.state().obj(id).card_copy && types.iter().any(|&t| q.chars(id).has_subtype(t)))
            .collect()
    };
    let chosen = choose::select(g, controller, entering.object, Purpose::Reveal, candidates, select::Selection::of(select::Count::AsManyAsCan(1), &[]))?;
    g.reveal(controller, &chosen);
    Ok(!chosen.is_empty())
}

/// "As this land enters, you may reveal a [creature type] card from your hand. This land enters tapped unless you revealed a
/// [creature type] card this way or you control a [creature type]" (CR 614.12, 614.1d, 701.20a): the reveal is asked first and
/// always; the control is read on the battlefield through the layers as the land enters, so the land itself is not counted and
/// only `entering.controller`'s permanents are. The type is read through the land's words (CR 612.2). Fortified Beachhead
/// (Soldier) and Temple of the Dragon Queen (Dragon) print it.
pub fn enters_tapped_unless_you_reveal_or_control<const TYPE: u16>(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let creature_type = word(g, entering.object, TYPE);
    let revealed = may_reveal_from_hand(g, entering, &[creature_type])?;
    if !revealed && !controls_land_type(g, entering.controller, creature_type) {
        entering.tapped = true;
    }
    Ok(())
}

/// "Destroy target [permanent]. Its controller may search their library for a basic land card, put it onto the battlefield
/// [tapped], then shuffle": the permanent `item` targeted in `slot`, if it is still a legal target (CR 608.2b). Its controller
/// is the one it last had (CR 608.2h), asked to search after the destruction and even when the permanent was not destroyed
/// (indestructible, regenerated); declining skips the search and the shuffle. Erode (tapped), Ghost Quarter (untapped) and
/// Avengers Disassembled (tapped) print it.
pub fn destroy_target_its_controller_may_fetch_basic(g: &mut dyn Game, item: &StackItem, slot: usize, tapped: bool) -> Result<(), Suspend> {
    let Some(permanent) = crate::targets::object(g, item, slot) else { return Ok(()) };
    let owner = g.controller(permanent);
    g.destroy(permanent);
    // The search is a later instruction, even if the destruction was replaced or brought a phased-out permanent back.
    g.end_sentence();
    may_fetch_basic(g, owner, item.object, tapped)
}

/// "[Player] may search their library for a basic land card, put it onto the battlefield [tapped], then shuffle": asked
/// first whether to, and declining skips the search and the shuffle (CR 701.23). Ghost Quarter, Erode and Avengers
/// Disassembled (through `destroy_target_its_controller_may_fetch_basic`) and Demolition Field's own search print it.
pub fn may_fetch_basic(g: &mut dyn Game, player: PlayerId, source: ObjectId, tapped: bool) -> Result<(), Suspend> {
    if !ask_may_search(g, player, source, if tapped { &FETCH_BASIC_TAPPED } else { &FETCH_BASIC })? {
        return Ok(());
    }
    search_basic_land_to_battlefield(g, player, source, tapped)
}

/// "Search your library for a basic land card, put it onto the battlefield [tapped], then shuffle" (CR 701.23): the search
/// of a Ghost Quarter, a Prismatic Vista and a Lander token (Biotech Specialist), the player finding one or none.
pub fn search_basic_land_to_battlefield(g: &mut dyn Game, player: PlayerId, source: ObjectId, tapped: bool) -> Result<(), Suspend> {
    fetch_basic_land_to_battlefield(g, player, source, tapped)?;
    Ok(())
}

/// "{T}, Sacrifice this land: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle."
/// (CR 701.23, 701.21a): the land's own ability, the sacrifice being a cost. Escape Tunnel, Evolving Wilds and Hobbit Hole print it.
pub const SACRIFICE_TO_FETCH_BASIC_TAPPED: AbilityDef = ability(
    TAP.and(SACRIFICE_THIS),
    |g, item| search_basic_land_to_battlefield(g, item.controller, item.object, true),
    "{T}, Sacrifice this land: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
);

/// "Each of these players searches their library for up to N basic land cards, puts them onto the battlefield [tapped], then
/// shuffles", done by the players together (CR 101.4, 701.23i): `searchers` are the players and how many basic lands each
/// looks for, asked in turn order starting with the active player; every land found enters in one event, and only then does
/// each player shuffle. A player who has left the game by their turn to choose does not search (CR 800.4a). Winds of Abandon
/// (the players who lost creatures) and Field of Ruin (each player) print it.
pub fn each_searches_basic_lands_together(g: &mut dyn Game, searchers: &[(PlayerId, u32)], source: ObjectId, tapped: bool) -> Result<(), Suspend> {
    searches_together(g, searchers, source, tapped, None)
}

/// `each_searches_basic_lands_together` for "may search": each player in turn order is asked whether to first and then
/// chooses, all of one player's choices before the next player's (CR 101.4, 101.4c). A player who declines neither searches
/// nor shuffles; the lands found still enter in one event. Krenko's Buzzcrusher (each destroyed land's controller
/// may search, tapped), Old-Growth Dryads (each opponent may search, tapped) and New Frontiers (each player may search,
/// tapped) print it; it is kept beside `each_searches_basic_lands_together` so the order of the players' choices is decided
/// in one place.
pub fn each_may_search_basic_lands_together(g: &mut dyn Game, searchers: &[(PlayerId, u32)], source: ObjectId, tapped: bool) -> Result<(), Suspend> {
    searches_together(g, searchers, source, tapped, Some(if tapped { &FETCH_BASIC_TAPPED } else { &FETCH_BASIC }))
}

fn searches_together(g: &mut dyn Game, searchers: &[(PlayerId, u32)], source: ObjectId, tapped: bool, ask: Option<&'static Question>) -> Result<(), Suspend> {
    let order: Vec<PlayerId> = g.state().apnap().filter(|p| searchers.iter().any(|&(s, _)| s == *p)).collect();
    let destination = if tapped { SearchDestination::BattlefieldTapped } else { SearchDestination::Battlefield };
    let mut lands: Vec<(ObjectId, PlayerId, bool)> = Vec::new();
    let mut searched: Vec<PlayerId> = Vec::new();
    // Each finds theirs in turn knowing what those before found, face down (CR 101.4a-b, 701.23i), and the lands enter together.
    crate::players::each_in_turn(g, &order, |g, player| {
        if let Some(question) = ask {
            if !ask_may_search(g, player, source, question)? {
                return Ok(());
            }
        }
        let count: u32 = searchers.iter().filter(|&&(s, _)| s == player).map(|&(_, n)| n).sum();
        let found = crate::library::search(g, player, player, source, destination, select::basic_land_cards(select::up_to(count)))?;
        lands.extend(found.into_iter().map(|land| (land, player, tapped)));
        searched.push(player);
        Ok(())
    })?;
    g.put_all_onto_battlefield_as(&lands)?;
    for &player in &searched {
        g.shuffle(player);
    }
    Ok(())
}

/// `search_basic_land_to_battlefield`, giving the land that arrived (none if the player found none) for an ability that goes
/// on to do something to it: Elven Passage's "untap that land".
pub fn fetch_basic_land_to_battlefield(g: &mut dyn Game, player: PlayerId, source: ObjectId, tapped: bool) -> Result<Vec<ObjectId>, Suspend> {
    find_to_battlefield(g, player, source, select::BASIC_LAND_CARD, tapped)
}

/// What "you may search your library for a basic land card, reveal it, put it into your hand, then shuffle" asks.
pub const FETCH_BASIC_TO_HAND: Question = Question::new(
    "SearchLibrary",
    "search your library for a basic land card?",
    "Reveal it and put it into your hand, then shuffle",
    "Search",
    "Don't search",
);

/// "Search your library for a basic land card, reveal it, put it into your hand, then shuffle" (CR 701.23): the player
/// finding one or none, and the library shuffled either way. Bushwhack's first mode and Environmental Scientist print it.
pub fn search_basic_land_to_hand(g: &mut dyn Game, player: PlayerId, source: ObjectId) -> Result<(), Suspend> {
    find_to_hand(g, player, source, select::BASIC_LAND_CARD, true)?;
    Ok(())
}

/// "You may search your library for a basic land card, reveal it, put it into your hand, then shuffle": asked first
/// whether to, and declining skips the search and the shuffle (CR 701.23). Environmental Scientist's enters trigger
/// (`search_basic_land_to_hand` is Bushwhack's, which does not say "may"); `ENTERS_MAY_FETCH_BASIC_TO_HAND` below is its whole ability.
pub fn may_search_basic_land_to_hand(g: &mut dyn Game, player: PlayerId, source: ObjectId) -> Result<(), Suspend> {
    if !ask_may_search(g, player, source, &FETCH_BASIC_TO_HAND)? {
        return Ok(());
    }
    search_basic_land_to_hand(g, player, source)
}

/// "When this creature enters, you may search your library for a basic land card, reveal it, put it into your hand, then
/// shuffle." (CR 603.6a, 701.23): the creature's own trigger. Environmental Scientist and Changeling Wayfinder print it.
pub const ENTERS_MAY_FETCH_BASIC_TO_HAND: AbilityDef = triggered(
    triggers::THIS_ENTERS,
    |g, item| may_search_basic_land_to_hand(g, item.controller, item.object),
    "When this creature enters, you may search your library for a basic land card, reveal it, put it into your hand, then shuffle.",
);

/// What "you may search your library for a basic land card, reveal it, then shuffle and put that card on top" asks.
pub const FETCH_BASIC_TO_TOP: Question = Question::new(
    "SearchLibrary",
    "search your library for a basic land card?",
    "Reveal it, then shuffle and put that card on top of your library",
    "Search",
    "Don't search",
);

/// "Search your library for a basic land card, reveal it, then shuffle and put that card on top" (CR 701.23, 701.20): the
/// player finding one or none; the card is revealed while it is still in the library and, the library shuffled, placed on top
/// (it never changes zones). Fountainport Bell and Old Thrush print this exact recipe; it is kept beside its
/// hand and battlefield siblings (`search_basic_land_to_hand`, `search_basic_land_to_battlefield`) so the basic-land predicate and
/// the question wording are the shared ones, and `library::search_to_top` is shared with Enlightened Tutor and Mystical Tutor.
pub fn search_basic_land_to_top(g: &mut dyn Game, player: PlayerId, source: ObjectId) -> Result<(), Suspend> {
    find_to_top(g, player, source, select::BASIC_LAND_CARD, true)?;
    Ok(())
}

/// "You may search your library for a basic land card, reveal it, then shuffle and put that card on top": asked first whether
/// to, and declining skips the search and the shuffle (CR 701.23). Fountainport Bell's and Old Thrush's enters triggers.
pub fn may_search_basic_land_to_top(g: &mut dyn Game, player: PlayerId, source: ObjectId) -> Result<(), Suspend> {
    if !ask_may_search(g, player, source, &FETCH_BASIC_TO_TOP)? {
        return Ok(());
    }
    search_basic_land_to_top(g, player, source)
}

/// "Return a land you control to its owner's hand" (CR 603.6a): the land the controller chooses as the ability resolves, not
/// targeted, asked whenever there is a land to choose; the ability's own source may be the one. The bounce lands return it
/// at once (`bounce_land`); Arid Archway looks at it first, to see whether it is another Desert.
pub fn choose_a_land_to_return(g: &mut dyn Game, item: &StackItem) -> Result<Option<ObjectId>, Suspend> {
    let player = item.controller;
    let lands: Vec<ObjectId> = g.permanents_of(player).into_iter().filter(|&id| g.chars(id).is(CardType::Land)).collect();
    choose::card(g, player, item.object, Purpose::ReturnToHand, lands)
}

/// The whole ability effect: choose a land you control as it resolves and return it to its owner's hand.
pub fn return_a_land(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(land) = choose_a_land_to_return(g, item)? {
        g.return_to_hand(&[land]);
    }
    Ok(())
}

/// The bounce lands' (karoos') two abilities, mana ability first: "{T}: Add {A}{B}." (`text` is its full text) and "When
/// this land enters, return a land you control to its owner's hand" (CR 603.6a): chosen as the ability resolves, not
/// targeted, and the land itself may be the one; asked whenever there is a land to choose. With `enters:
/// Some(mana::enters_tapped)` it is Azorius Chancery, Orzhov Basilica and the rest of the cycle.
pub const fn bounce_land(a: Mana, b: Mana, text: &'static str) -> [AbilityDef; 2] {
    [
        mana_ability(TAP, add_each(&[a, b]), text),
        triggered(triggers::THIS_ENTERS, return_a_land, "When this land enters, return a land you control to its owner's hand."),
    ]
}

/// A gain land's two abilities, mana ability last: "When this land enters, you gain 1 life" (CR 603.6a) and "{T}: Add {A} or
/// {B}." (`text` is its full text), the color chosen as it resolves (CR 608.2d). With `enters: Some(mana::enters_tapped)`
/// it is Andoria, Bajor, Cardassia Prime, Earth, Sector 001, Wind-Scarred Crag, A.I.M. Labs, Asgardian Citadel, Avengers Hangar, Birnin Zana Plaza, Fisk Tower,
/// Hell's Kitchen, Los Diablos Missile Base, Pym Technologies, Stark Industries and Subterranean Cavern.
pub const fn gain_land(a: Color, b: Color, text: &'static str) -> [AbilityDef; 2] {
    [
        triggered(triggers::THIS_ENTERS, effects::gain_one_life, "When this land enters, you gain 1 life."),
        mana_ability(TAP, add_one_of(&[a, b]), text),
    ]
}

/// A ping land's two abilities, damage trigger first: "When this land enters, it deals 1 damage to target opponent" (CR 603.6a,
/// 120.3) and "{T}: Add {A} or {B}." (`text` is its full text), the color chosen as it resolves (CR 608.2d). With `enters:
/// Some(mana::enters_tapped)` it is Abraded Bluffs, Bristling Backwoods, Creosote Heath, Eroded Canyon, Festering Gulch,
/// Forlorn Flats, Jagged Barrens, Lonely Arroyo, Lush Oasis and Soured Springs, the Desert cycle of Outlaws of Thunder Junction.
pub const fn ping_land(a: Color, b: Color, text: &'static str) -> [AbilityDef; 2] {
    [
        triggered(triggers::THIS_ENTERS, effects::damage_first_target::<1>, "When this land enters, it deals 1 damage to target opponent.")
            .targets(&[targets::OPPONENT]),
        mana_ability(TAP, add_one_of(&[a, b]), text),
    ]
}

/// "This land doesn't untap during your untap step if it has a depletion counter on it." (CR 502.3, 122.1): the card's
/// `untap_bans` entry. Land Cap, Lava Tubes, River Delta, Timberline Ridge and Veldt print it.
pub fn depletion_prevents_untap(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    id == asker.source && q.obj(id).counters(CounterKind::Depletion) > 0
}

fn add_chosen_color_and_depletion(g: &mut dyn Game, asker: &Asker, chosen: Option<Color>) -> Result<(), Suspend> {
    let Some(color) = chosen else { return Ok(()) };
    g.add_mana(asker.controller, color.mana(), 1);
    g.end_sentence();
    g.add_counters(asker.source, CounterKind::Depletion, 1);
    Ok(())
}

/// A depletion land's two abilities (CR 603.2, 605.1a, 122.1), with `depletion_prevents_untap` in the card's `untap_bans`:
/// "At the beginning of your upkeep, remove a depletion counter from this land." and "{T}: Add {A} or {B}. Put a depletion
/// counter on this land." (`text` is the mana ability's full text), the color chosen as it resolves (CR 608.2d), the
/// counter put on after it (a separate sentence, CR 608.2c). Land Cap, Lava Tubes, River Delta, Timberline Ridge and Veldt
/// print it.
pub const fn depletion_land(a: Color, b: Color, text: &'static str) -> [AbilityDef; 2] {
    [
        triggered(
            triggers::YOUR_UPKEEP,
            effects::remove_a_counter_from_this::<{ CounterKind::Depletion as usize }>,
            "At the beginning of your upkeep, remove a depletion counter from this land.",
        ),
        mana_ability(TAP, add_by(add_chosen_color_and_depletion).choose_color().colors(ColorSet(ColorSet::of(a).0 | ColorSet::of(b).0)).yields_any(1), text),
    ]
}

fn fetch_two_types<const A: u16, const B2: u16>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let (a, b) = (word(g, item.object, A), word(g, item.object, B2));
    search_to_battlefield(g, item.controller, item.object, Find::ONE, false, move |q, c| {
        let chars = q.chars(c);
        chars.has_subtype(a) || chars.has_subtype(b)
    })?;
    Ok(())
}

/// A fetch land's ability (CR 701.23): "{T}, Pay 1 life, Sacrifice this land: Search your library for a [type A] or [type B]
/// card, put it onto the battlefield, then shuffle." `text` is the full text. The types are the ones the land's text named
/// as it was sacrificed (CR 612.2, 113.7a). Flooded Strand and Arid Mesa print it.
pub const fn fetch_land<const A: u16, const B2: u16>(text: &'static str) -> AbilityDef {
    ability(TAP.and(life(1)).and(SACRIFICE_THIS), fetch_two_types::<A, B2>, text)
}

fn fetch_basic(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    search_basic_land_to_battlefield(g, item.controller, item.object, false)
}

fn search_three_basic_types<const A: u16, const B2: u16, const C: u16>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let (a, b, c) = (word(g, item.object, A), word(g, item.object, B2), word(g, item.object, C));
    search_to_battlefield(g, item.controller, item.object, Find::ONE, true, move |q, card| {
        let chars = q.chars(card);
        is_basic_land_card(q, card) && (chars.has_subtype(a) || chars.has_subtype(b) || chars.has_subtype(c))
    })?;
    Ok(())
}

/// A landscape's ability (CR 701.23): "{T}, Sacrifice this land: Search your library for a basic [type A], [type B], or
/// [type C] card, put it onto the battlefield tapped, then shuffle." `text` is the full text. A card that is basic (CR
/// 205.4a, 305.6) and has one of the three land types, as the land's text named them when it was sacrificed (CR 612.2,
/// 113.7a). The Landscape cycle prints it: Bountiful, Contaminated, Deceptive, Foreboding, Perilous, Seething, Shattered,
/// Sheltering, Tranquil and Twisted Landscape.
pub const fn fetch_three_basic_types<const A: u16, const B2: u16, const C: u16>(text: &'static str) -> AbilityDef {
    ability(TAP.and(SACRIFICE_THIS), search_three_basic_types::<A, B2, C>, text)
}

/// A fetch land that finds any basic land: "{T}, Pay 1 life, Sacrifice this land: Search your library for a basic land
/// card, put it onto the battlefield, then shuffle." Prismatic Vista prints it, and so does every land that borrows its
/// text.
pub const fn fetch_basic_land(text: &'static str) -> AbilityDef {
    ability(TAP.and(SACRIFICE_THIS).and(life(1)), fetch_basic, text)
}

/// The Hobbit cycle's second ability: "{2}{A}{B}, {T}, Sacrifice this land: Put two +1/+1 counters on target [creature type] you
/// control. Activate only as a sorcery." (CR 602.5d, 122.1): `cost` is "{2}{A}{B}, {T}" and `target` the one target slot (the
/// creature types the land names, read through its words, CR 612). The counters go on the target if it is still legal as the
/// ability resolves, the sacrifice being a cost. Elvenking's Halls, Goblin-town, Iron Hills, Lake-town and Mirkwood print it.
pub const fn sacrifice_for_two_counters(cost_text: &'static str, target: &'static [TargetSpec], text: &'static str) -> AbilityDef {
    ability(cost(cost_text).and(SACRIFICE_THIS), effects::two_plus_one_counters_on_target, text).sorcery_speed().targets(target)
}

/// The triomes' "Cycling {3}" (CR 702.29): with `enters: Some(mana::enters_tapped)` and its three basic land types, a
/// triome. Raffine's Tower and Savai Triome print it.
pub const TRIOME_CYCLING: AbilityDef = triggers::cycling(mana("{3}"), "Cycling {3} ({3}, Discard this card: Draw a card.)");

fn discover_4(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    crate::discover::discover(g, item.controller, 4)?;
    Ok(())
}

/// A Hidden land's two abilities, mana ability first (CR 605.1a, 602.5d, 701.57a): "{T}: Add {A}." (`mana_text` is its full
/// text) and "{4}{A}, {T}, Sacrifice this land: Discover 4. Activate only as a sorcery." (`text` is its full text, `cost_text` "{4}{A}, {T}"
/// with its mana and the tap, the sacrifice added here). With `enters: Some(mana::enters_tapped)` it is Hidden Cataract, Hidden Courtyard, Hidden Necropolis, Hidden
/// Nursery and Hidden Volcano.
pub const fn discover_land(a: Mana, mana_text: &'static str, cost_text: &'static str, text: &'static str) -> [AbilityDef; 2] {
    [
        mana_ability(TAP, add(a), mana_text),
        ability(cost(cost_text).and(SACRIFICE_THIS), discover_4, text).sorcery_speed(),
    ]
}

/// The surveil lands' "When this land enters, surveil 1" (CR 701.25): with `enters: Some(mana::enters_tapped)`, Meticulous
/// Archive and Undercity Sewers.
pub const SURVEIL_LAND: AbilityDef = triggered(triggers::THIS_ENTERS, |g, item| effects::surveil(g, item, 1), "When this land enters, surveil 1.");

/// The Secrets of Strixhaven surveil lands' "{2}{A}{B}, {T}: Surveil 1" (CR 701.25, 602.1): with `enters: Some(mana::enters_tapped)` and
/// its "{T}: Add {A} or {B}.", Fields of Strife, Forum of Amity, Paradox Gardens, Spectacle Summit and Titan's Grave. `cost` and `text`
/// are the card's own.
pub const fn surveil_ability(cost: Cost, text: &'static str) -> AbilityDef {
    ability(cost, |g, item| effects::surveil(g, item, 1), text)
}

/// The scry lands' "When this land enters, scry 1" (CR 701.22): Crystal Grotto (untapped) and, with
/// `enters: Some(mana::enters_tapped)`, Temple of Deceit.
pub const SCRY_LAND: AbilityDef = triggered(triggers::THIS_ENTERS, |g, item| effects::scry(g, item, 1), "When this land enters, scry 1.");

/// "{1}, {T}: Add one mana of any color." (CR 605.1a): the filter ability of Crystal Grotto, Giant's Boulder, Capital City and
/// Conduit Pylons, beside their "{T}: Add {C}.".
pub const ANY_COLOR_FOR_ONE: AbilityDef = mana_ability(cost("{1}, {T}"), add_any_color(1), "{1}, {T}: Add one mana of any color.");

/// A horizon land's mana ability: "{T}, Pay 1 life: Add {A} or {B}." (`text` is its full text), the color named as it is
/// activated (CR 106.5). Horizon Canopy and Fiery Islet print it.
pub const fn pay_life_for_either(a: Color, b: Color, text: &'static str) -> AbilityDef {
    mana_ability(TAP.and(life(1)), add_any_color(1).colors(ColorSet(ColorSet::of(a).0 | ColorSet::of(b).0)), text)
}

/// A filter land's "{A/B}, {T}: Add {A}{A}, {A}{B}, or {B}{B}" (CR 106.1b, 605.3b, 608.2d): two mana, each a color of its
/// own choosing from the two, chosen as the mana is added. `COLORS` is the two colors as a `ColorSet` numbers them, `cost`
/// and `text` the card's own. Every Shadowmoor and Eventide filter land prints it: Fetid Heath, Mystic Gate, Sunken Ruins, Cascade Bluffs,
/// Fire-Lit Thicket, Flooded Grove, Graven Cairns, Rugged Prairie, Twilight Mire and Wooded Bastion.
pub const fn filter_two<const COLORS: u8>(cost: Cost, text: &'static str) -> AbilityDef {
    mana_ability(cost, add_by(add_two_of::<COLORS>), text)
}

fn add_two_of<const COLORS: u8>(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    for color in crate::choose_colors(g, asker.controller, asker.source, ColorSet(COLORS), 2)? {
        g.add_mana(asker.controller, color.mana(), 1);
    }
    Ok(())
}

/// A land's "{N}, {T}, Sacrifice this land: Draw a card." (CR 602.2, 118.3): `mana_and_tap` is the cost before the sacrifice,
/// `text` the full text, with the land's name when it prints one. The horizon lands (`{1}`: Horizon Canopy, Fiery Islet, Cryptic
/// Caves with its own restriction) and the lands of `sacrifice_draw_land` (`{4}`) print it.
pub const fn sacrifice_to_draw(mana_and_tap: Cost, text: &'static str) -> AbilityDef {
    ability(mana_and_tap.and(SACRIFICE_THIS), |g, item| effects::draw(g, item, 1), text)
}

/// A sacrifice-draw land's two abilities: "{T}: Add {A} or {B}." (`text` is its full text) and "{4}, {T}, Sacrifice this land:
/// Draw a card.". With `enters: Some(mana::enters_tapped)` it is Sun-Blessed Peak, Airship Engine Room, Boiling Rock Prison,
/// Foggy Bottom Swamp, Kyoshi Village, Meditation Pools, Misty Palms Oasis, North Pole Gates, Omashu City and Serpent's Pass.
pub const fn sacrifice_draw_land(a: Color, b: Color, text: &'static str) -> [AbilityDef; 2] {
    [
        mana_ability(TAP, add_one_of(&[a, b]), text),
        sacrifice_to_draw(cost("{4}, {T}"), "{4}, {T}, Sacrifice this land: Draw a card."),
    ]
}

fn controls_either<const A: u16, const B2: u16>(q: &dyn Query, asker: &Asker) -> bool {
    controls_land_type(q, asker.controller, word(q, asker.source, A)) || controls_land_type(q, asker.controller, word(q, asker.source, B2))
}

/// A verge's two mana abilities (CR 602.5b): "{T}: Add {PRIMARY}." and "{T}: Add {SECOND}. Activate only if you control a
/// [type A] or a [type B]", read through the layers, the types as the verge's text names them (CR 612.2). Blazemire Verge and Thornspire Verge print it.
pub const fn verge<const A: u16, const B2: u16>(
    primary: Mana,
    second: Mana,
    primary_text: &'static str,
    second_text: &'static str,
) -> [AbilityDef; 2] {
    [
        mana_ability(TAP, add(primary), primary_text),
        mana_ability(TAP, add(second), second_text).condition(controls_either::<A, B2>),
    ]
}

/// A manland's animation (CR 613.1d, 613.4b): "Until end of turn, this land becomes a P/T [colors] [subtype] creature
/// [with keywords]. It's still a land." The colors and the creature type are the ones the land's own text has now (CR 612),
/// read through its words; the base power and toughness, the keywords and the type are laid over the land (see
/// `animate`). Restless Anchorage, Restless Reef, Restless Vinestalk, Creeping Tar Pit and Celestial Colonnade print it.
pub fn becomes_creature_until_end_of_turn(
    g: &mut dyn Game,
    item: &StackItem,
    (power, toughness): (i32, i32),
    colors: ColorSet,
    subtype: Subtype,
    keywords: Keywords,
) {
    becomes_creature_with_ability_until_end_of_turn(g, item, (power, toughness), colors, subtype, keywords, None);
}

/// A manland's animation that also gives the land one of the card's own abilities for the turn (CR 613.1f): "Until end of turn,
/// this land becomes a P/T [colors] [subtype] creature with \"[ability]\". It's still a land." `ability` is that ability, a
/// `CardDef::delayed` entry of the card (`AbilityRef::delayed`). Restless Spire, Hall of Storm Giants, Hive of the Eye Tyrant and Den
/// of the Bugbear print it.
pub fn becomes_creature_with_ability_until_end_of_turn(
    g: &mut dyn Game,
    item: &StackItem,
    (power, toughness): (i32, i32),
    colors: ColorSet,
    subtype: Subtype,
    keywords: Keywords,
    ability: Option<AbilityRef>,
) {
    let words = g.words(item.object);
    let animation = crate::Animation {
        power,
        toughness,
        colors: Some(words.colors(colors)),
        types: TypeSet::NONE,
        subtypes: &[words.subtype(subtype)],
        all_creature_types: false,
        replaces_creature_types: false,
        keywords,
        ability,
    };
    crate::animate(g, item.object, item.object, &animation, Duration::EndOfTurn);
}

/// What "[player] may search their library for a basic land card, put it onto the battlefield, then shuffle" asks.
pub const FETCH_BASIC: Question = Question::new(
    "SearchLibrary",
    "search your library for a basic land card?",
    "It goes onto the battlefield, then you shuffle",
    "Search",
    "Don't search",
);

/// "Activate only if this land entered this turn or if you control a basic land" (CR 602.5b): checked as the ability is
/// activated. Entering is asked of the event history (CR 400.7: a land that left and came back is a new object that entered
/// this turn); a basic land is a land with the basic supertype (CR 205.4a), read through the layers. The land itself is not
/// basic, so it never counts itself. Gleaming Bastion, Training Compound, Hidden Lair and Gathering Place print it.
pub fn entered_this_turn_or_you_control_a_basic_land(q: &dyn Query, asker: &Asker) -> bool {
    crate::history::entered_this_turn(q.history(), asker.source)
        || q.permanents_of(asker.controller).into_iter().any(|id| {
            let chars = q.chars(id);
            chars.is(CardType::Land) && chars.supertypes.basic
        })
}

/// The land's two mana abilities: "{T}: Add {C}." and "{T}: Add {A} or {B}. Activate only if this land entered this turn or
/// if you control a basic land." (`text` is the second's full text). Gleaming Bastion, Training Compound, Hidden Lair,
/// Gathering Place and Dark Fortress print them.
pub const fn basic_land_dual(a: Color, b: Color, text: &'static str) -> [AbilityDef; 2] {
    [
        mana_ability(TAP, add(Mana::C), "{T}: Add {C}."),
        mana_ability(TAP, add_one_of(&[a, b]), text).condition(entered_this_turn_or_you_control_a_basic_land),
    ]
}

/// The same search, the land put onto the battlefield tapped (Path to Exile, Erode).
pub const FETCH_BASIC_TAPPED: Question = Question::new(
    "SearchLibrary",
    "search your library for a basic land card?",
    "It enters tapped, then you shuffle",
    "Search",
    "Don't search",
);

/// "The number of [lands] you control", the value of a characteristic-defining ability (CR 604.3, 613.1): the permanents on the
/// battlefield `counts` accepts, read through the layers before the one being applied (so a land made an Island in layer 4 is
/// counted by a layer 7a ability). "You" is the controller of `source` (CR 108.4: the engine keeps the owner as controller off the
/// battlefield and stack, CR 108.4a, and the caster on the stack): Lumbering Worldwagon's power and Sandman's power and toughness ("works in all zones")
/// count lands; `counts` is `|c| c.is(CardType::Land)` for them, and Desert Were-Worm's "for each Mountain you control" counts the permanents with the Mountain
/// subtype. The controller of the source and of each counted permanent is read through the view (`LayerQuery::controller`, CR
/// 613.1b): in layer 2 as the control-changing effects applied so far leave it, so a control-changing ability may use it too.
pub fn count_you_control(q: &dyn LayerQuery, source: ObjectId, counts: &dyn Fn(&Chars) -> bool) -> i32 {
    let controller = q.controller(source);
    q.state().battlefield().iter().filter(|&&id| q.controller(id) == controller && counts(&q.chars(id))).count() as i32
}

/// Power and toughness each equal the number of a land subtype you control (CR 604.3, 613.4a).
/// Nightmare counts Swamps and Eluge, the Shoreless Sea counts Islands; the subtype is read through the source's text.
pub fn power_and_toughness_are_subtype_you_control<const SUBTYPE: u16>(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let subtype = q.words(source).subtype(printed(SUBTYPE));
    let n = count_you_control(q, source, &|c| c.has_subtype(subtype));
    chars.power = Some(n);
    chars.toughness = Some(n);
}

/// "This creature gets +P/+T for each [basic] [land subtype] you control" (CR 613.4c, layer 7c): the permanents the source's
/// controller has with the subtype (and, when `BASIC`, the basic supertype) as the earlier layers made them, the subtype being a
/// word of the source's own text (CR 612). Desert Were-Worm counts Mountains for +2/+0, Molten Man Mountains for +1/+1 and Tempest
/// Djinn basic Islands for +1/+0.
pub fn plus_per_subtype_you_control<const SUBTYPE: u16, const BASIC: bool, const P: i32, const T: i32>(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let subtype = q.words(source).subtype(printed(SUBTYPE));
    let n = count_you_control(q, source, &|c| c.has_subtype(subtype) && (!BASIC || c.supertypes.basic));
    chars.power = chars.power.map(|v| v + P * n);
    chars.toughness = chars.toughness.map(|v| v + T * n);
}

/// "The number of differently named lands you control" (CR 201.2a-b): count the largest set of lands whose names do not
/// overlap, including split cards and Rooms with multiple names, so the count is the true largest set whatever the order of the
/// lands. Emil, Vastlands Roamer, Astute Terraformer, Branching Timeline, Cloak and Phaser and Deep Space Scan print it.
pub fn differently_named_lands(q: &dyn Query, player: PlayerId) -> usize {
    let names: Vec<Vec<&'static str>> = q
        .state()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| q.obj(id).controller == player && q.types(id).has(CardType::Land))
        .map(|id| crate::library::object_names(q, id))
        .collect();
    crate::select::largest_name_set(&names).len()
}

/// `differently_named_lands` read during the layer pass, where a land's names come through the layers themselves
/// (`library::object_names_in_layers`) rather than the printed ones (CR 201.2a-b, 613.4a): Captain Pike, Fullness of Time
/// and The Traveler define their power with it.
pub fn differently_named_lands_in_layers(q: &dyn LayerQuery, player: PlayerId) -> usize {
    let names: Vec<Vec<&'static str>> = q
        .state()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| q.controller(id) == player && q.chars(id).is(CardType::Land))
        .map(|id| crate::library::object_names_in_layers(q, id))
        .collect();
    crate::select::largest_name_set(&names).len()
}

/// "This creature's power and toughness are each equal to the number of differently named lands you control" (CR 604.3,
/// 613.4a), as the `StaticDef::apply` of the ability: characteristic-defining, so it applies in every zone and reads
/// current land names through the layers. Captain Pike, Fullness of Time and Colossal Clone Master's copy exception print it.
pub fn power_and_toughness_are_differently_named_lands_you_control(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let count = differently_named_lands_in_layers(q, q.controller(source)) as i32;
    chars.power = Some(count);
    chars.toughness = Some(count);
}

/// "[This creature]'s power and toughness are each equal to the number of lands you control" as the `StaticDef::apply` of the
/// ability (CR 613.4a for a characteristic-defining one, CR 604.3; layer 7b for one an effect gave, CR 613.4b), read live
/// (CR 611.3a). "You" is the controller of `source` (see `count_you_control`). Beorn's Hospitality (given), Lumra, Bellow of the
/// Woods, Mirkwood Pathmaker and Sandman, Shifting Scoundrel print it.
pub fn power_and_toughness_are_lands_you_control(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let lands = count_you_control(q, source, &|c| c.is(CardType::Land));
    chars.power = Some(lands);
    chars.toughness = Some(lands);
}

/// "[This creature]'s power and toughness are each equal to the number of creatures you control" as the `StaticDef::apply` of
/// the ability (CR 604.3, 613.4a): characteristic-defining, so it applies in every zone, and it counts every creature its
/// controller controls through the layers before the one being applied, the source itself included when it is one (see
/// `count_you_control`). Crusader of Odric and the Elemental token of Voice of Resurgence print it; Porcelain Gallery's
/// "creatures you control have base power and toughness each equal to the number of creatures you control" sets it in
/// layer 7b (CR 613.4b).
pub fn power_and_toughness_are_creatures_you_control(q: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let creatures = count_you_control(q, source, &|c| c.is(CardType::Creature));
    chars.power = Some(creatures);
    chars.toughness = Some(creatures);
}

/// "Return target land card from your graveyard to the battlefield tapped" (Primal Witchstalker, Altanak, the Thrice-Called):
/// the target at `slot`, if it is still a legal target (CR 608.2b), put onto the battlefield tapped (CR 110.5b) under its
/// owner's control (CR 110.2a) - a card in your graveyard is your own.
pub fn return_target_land_card_from_graveyard_tapped(g: &mut dyn Game, item: &StackItem, slot: usize) -> Result<(), Suspend> {
    let Some(card) = crate::targets::object(g, item, slot) else { return Ok(()) };
    let owner = g.obj(card).owner;
    g.put_onto_battlefield(card, owner, true)?;
    Ok(())
}

/// "Return all land cards from your graveyard to the battlefield tapped" (Aftermath Analyst, Lumra, Bellow of the Woods,
/// Splendid Reclamation): every land card in `player`'s graveyard as this is done, put onto the battlefield together
/// (CR 603.6a), tapped (CR 110.5b), under that player's control (CR 110.2a). Only that player's own graveyard is looked at.
pub fn return_all_land_cards_from_graveyard_tapped(g: &mut dyn Game, player: PlayerId) -> Result<(), Suspend> {
    let lands: Vec<(ObjectId, PlayerId, bool)> = g
        .state()
        .zone(Zone::graveyard(player))
        .iter()
        .copied()
        .filter(|&card| g.chars(card).is(CardType::Land))
        .map(|card| (card, player, true))
        .collect();
    g.put_all_onto_battlefield_as(&lands)?;
    Ok(())
}

fn put_storage_counter(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_counters(item.object, CounterKind::Storage, 1);
    Ok(())
}

fn add_for_each_storage_counter_removed<const M: u8>(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::ALL[M as usize], g.mana_ability_x().unwrap_or(0));
    Ok(())
}

/// An Ice Age storage land's two abilities (CR 603.4, 122.1, 605.1a, 106.3), with `enters: Some(mana::enters_tapped)` and
/// `may_not_untap: true` on the card: "At the beginning of your upkeep, if this land is tapped, put a storage counter on it."
/// and "{T}, Remove any number of storage counters from this land: Add [`M`] for each storage counter removed this way."
/// (`text` is the mana ability's full text; `M` is `Mana::X as u8`). Hollow Trees, Dwarven Hold, Bottomless Vault, Icatian
/// Store and Sand Silos print it.
pub const fn storage_land<const M: u8>(text: &'static str) -> [AbilityDef; 2] {
    [
        triggered(
            triggers::YOUR_UPKEEP,
            put_storage_counter,
            "At the beginning of your upkeep, if this land is tapped, put a storage counter on it.",
        )
        .condition(triggers::this_is_tapped),
        mana_ability(
            TAP.and(Cost { variable: Some(VariableCost::RemoveAnyNumberOfCounters(CounterKind::Storage)), ..Cost::NONE }),
            add_by(add_for_each_storage_counter_removed::<M>),
            text,
        )
        .x_is_mana_amount(),
    ]
}
