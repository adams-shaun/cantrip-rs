//! Abilities the rules give an object because of what it is rather than what it prints: a basic land type's mana
//! ability (CR 305.6). Held as a card of their own in every `CardTable`, so an `AbilityRef` names them as it names
//! any other ability.

use cantrip_state::*;

use crate::ability::*;
use crate::card::*;
use crate::game::{Game, Query, Suspend, Wording};
use crate::{Event, EventMask};

fn draw_one(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.draw(item.controller, 1);
    Ok(())
}

fn crown_subject(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Player(p) = item.subject {
        g.become_monarch(p);
    }
    Ok(())
}

fn venture(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.venture(item.controller)
}

fn initiative_subject(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Player(p) = item.subject {
        g.take_initiative(p);
    }
    Ok(())
}

const fn inherent(text: &'static str, effect: Effect) -> AbilityDef {
    delayed_trigger(effect, text)
}

/// The rules' own triggered abilities, which no object has and which the rules themselves put on the stack
/// (CR 726.2, 727.2). The first five abilities are the basic land types' mana abilities.
pub const MONARCH_DRAW: u8 = 5;
pub const MONARCH_TAKEN: u8 = 6;
pub const INITIATIVE_VENTURE: u8 = 7;
pub const INITIATIVE_TAKEN: u8 = 8;
/// A Siege's defeat ability (CR 310.12b), which the layers give every Siege as layer 6 begins.
pub const SIEGE_DEFEAT: u8 = 9;
/// Suspend's two triggered abilities (CR 702.62a): the upkeep one and the one for the last counter removed, which the layers
/// give an object that has suspend once layer 6 is done (`Keyword::Suspend`) and which function in exile.
pub const SUSPEND_UPKEEP: u8 = 10;
pub const SUSPEND_CAST: u8 = 11;
/// The unlock special actions of a Room's locked doors (CR 709.5e): the rules give one for each locked door.
pub const UNLOCK_LEFT: u8 = 12;
pub const UNLOCK_RIGHT: u8 = 13;
/// Decayed's triggered ability (CR 702.147a), which the layers give a creature that has decayed once layer 6 is done, and
/// the delayed one it sets up.
pub const DECAYED: u8 = 14;
pub const DECAYED_SACRIFICE: u8 = 15;
/// The triggered ability a player with speed has (CR 702.179d).
pub const SPEED_UP: u8 = 16;
/// "The controller of the permanent it becomes sacrifices it at the beginning of the next cleanup step": the delayed
/// triggered ability `CardDef::untimely_cleanup_rider` creates (Necromancy's cycle).
pub const UNTIMELY_SACRIFICE: u8 = 17;
/// Plot (CR 702.170a, 116.2k) as a rule gives it to a card in a library (`PlayRule::LibraryTopPlot`): a special action whose
/// cost is the card's mana cost, read off the card by the rules (`special::special_action_printed_cost`).
pub const PLOT_FROM_LIBRARY: u8 = 18;
/// The triggered ability associated with rad counters (CR 729.1): no source, controlled by the active player, whose
/// precombat main phase it is.
pub const RADIATION: u8 = 19;
/// The highest speed, max speed (CR 702.179e): "once your speed reaches 4 ... [you] can't increase it any higher" (the
/// Aetherdrift release notes).
pub const MAX_SPEED: u8 = 4;

/// "If your speed is less than 4" (CR 702.179d): the intervening "if" (CR 603.4), asked as it triggers and again as it
/// resolves. "You" is the ability's controller, the player whose speed it is.
fn speed_below_max(q: &dyn Query, asker: &Asker) -> bool {
    q.state().player(asker.controller).speed.is_some_and(|s| s < MAX_SPEED)
}

/// "Your speed increases by 1" (CR 702.179d).
fn speed_up(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.increase_speed(item.controller, 1);
    Ok(())
}

/// "When this creature attacks" (CR 508.3a).
fn this_attacks(_: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::Attacks { attacker, .. } if *attacker == source => Fired::PLAIN,
        _ => None,
    }
}

/// "When this creature attacks, sacrifice it at end of combat" (CR 702.147a): "at end of combat" is at the beginning of the
/// end of combat step (CR 511.2), the next one, which is this combat's.
fn decayed_attacks(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let ability = AbilityRef { card: g.card_id(&INTRINSIC), index: DECAYED_SACRIFICE };
    g.delayed_trigger(DelayedWhen::Step { step: Step::EndOfCombat, on_turn_of: None }, item.object, item.controller, ability, Target::None);
    Ok(())
}

/// "Sacrifice it": the creature that attacked, if it is still that permanent (CR 400.7) and this delayed ability's
/// controller (CR 603.7e: the attack trigger's) still controls it (CR 701.21a).
fn decayed_sacrifice(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.sacrifice(item.controller, &[item.object]);
    Ok(())
}

/// "The controller of the permanent it becomes sacrifices it": the permanent the delayed ability is about, if it is still that
/// object on the battlefield (CR 603.7c, 400.7), sacrificed by whoever controls it as the ability resolves (CR 701.21a), not
/// by the ability's controller.
fn untimely_sacrifice(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Object(it) = item.subject
        && crate::game::is_live(g, it)
        && g.is_on_battlefield(it)
    {
        let controller = g.controller(it);
        g.sacrifice(controller, &[it]);
    }
    Ok(())
}

/// "A player who controls a permanent that has one or more locked halves may pay the mana cost of a locked half of that
/// permanent to give that permanent the appropriate unlocked designation" (CR 709.5e). The cost is the door's own, which
/// the rules read off the permanent (`special::special_action`), not off this ability.
fn unlock_left(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.unlock_door(item.object, DOOR_LEFT, item.controller);
    Ok(())
}

fn unlock_right(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.unlock_door(item.object, DOOR_RIGHT, item.controller);
    Ok(())
}

fn left_is_locked(q: &dyn Query, asker: &Asker) -> bool {
    q.obj(asker.source).marks.doors & DOOR_LEFT == 0
}

fn right_is_locked(q: &dyn Query, asker: &Asker) -> bool {
    q.obj(asker.source).marks.doors & DOOR_RIGHT == 0
}

/// Exile the card plotted from a library and let its owner cast it later (CR 702.170a, 702.170d): plot's own effect.
fn plot_from_library(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let exiled = g.exile(item.object);
    g.become_plotted(exiled);
    Ok(())
}

const fn unlock(text: &'static str, effect: Effect, condition: Condition) -> AbilityDef {
    ability(Cost::NONE, effect, text)
        .sorcery_speed()
        .condition(condition)
        .special_action()
}

/// Suspend's two triggered abilities function in the exile zone (CR 702.62a, 113.6b), where a card's controller is its owner
/// (CR 108.4a): "you" is its owner.
const IN_EXILE: ZoneKinds = ZoneKinds::of(&[ZoneKind::Exile]);

/// "At the beginning of your upkeep" (CR 702.62a), for a card in exile: its owner's upkeep.
fn owners_upkeep(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::StepBegan { step: Step::Upkeep } if q.state().turn.active == q.obj(source).owner => Fired::PLAIN,
        _ => None,
    }
}

/// "If this card is suspended" (CR 702.62b): in exile, with suspend, and with a time counter on it - the intervening "if"
/// (CR 603.4), asked as it triggers and again as it resolves.
fn suspended(q: &dyn Query, asker: &Asker) -> bool {
    let obj = q.obj(asker.source);
    crate::game::is_live(q, asker.source)
        && obj.zone.is(ZoneKind::Exile)
        && obj.counters(CounterKind::Time) > 0
        && q.chars(asker.source).has(Keyword::Suspend)
}

/// "When the last time counter is removed from this card" (CR 702.62a): time counters came off it and none is left, however
/// they came off - suspend's upkeep ability, or any effect (Timecrafting, Clockspinning, Rift Elemental) - once however many
/// came off together (CR 603.2c).
fn last_time_counter_removed(_: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match *event {
        Event::CountersRemoved { object, kind: CounterKind::Time, amount, total: 0, .. } if object == source && amount > 0 => Fired::PLAIN,
        _ => None,
    }
}

/// "If it's exiled" (CR 702.62a): the intervening "if" (CR 603.4), asked as it triggers and again as it resolves. The card is
/// the object the ability came from (CR 400.7): one that left exile and came back is a new object.
fn exiled(q: &dyn Query, asker: &Asker) -> bool {
    crate::game::is_live(q, asker.source) && q.obj(asker.source).zone.is(ZoneKind::Exile)
}

/// "At the beginning of your upkeep, if this card is suspended, remove a time counter from it." (CR 702.62a) Removing the
/// last is what triggers "when the last time counter is removed", an ability of its own (`last_time_counter_removed`).
fn suspend_upkeep(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.remove_counters(item.object, CounterKind::Time, 1);
    Ok(())
}

/// "When the last time counter is removed from this card, if it's exiled, you may play it without paying its mana cost if
/// able. If you don't, it remains exiled." (CR 702.62a)
fn suspend_cast(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let card = item.object;
    if !g.could_cast_during_resolution(card) {
        return Ok(());
    }
    if g.ask(item.controller, RequestKind::May { source: card, purpose: Purpose::CastFree })? == Answer::Yes
        && g.cast_during_resolution(card, Some(ManaCost::ZERO))?
        && let Some(spell) = g.obj(card).became
        && g.obj(spell).zone.is(ZoneKind::Stack)
        && g.chars(spell).is(CardType::Creature)
    {
        // "If you cast a creature spell this way, it gains haste until you lose control of the spell or the permanent it
        // becomes" (CR 702.62a): an effect on the spell, which goes on applying to the permanent it becomes (CR 400.7a,
        // `ops::carry_effects`), for as long as its caster controls it (`SUSPEND_HASTE`).
        let lasting = Duration::AsLongAs(g.card_id(&INTRINSIC), SUSPEND_HASTE);
        g.add_effect(spell, spell, EffectKind::AddKeywords(Keywords::of(&[Keyword::Haste])), lasting);
    }
    Ok(())
}

/// The `lasting` condition of suspend's haste (CR 702.62a): the effect's controller - the spell's caster - still controls
/// the spell or the permanent it became. Once they don't, it is over for good, though control come back (CR 611.2b). The
/// spell becoming the permanent is no loss of control: the effect is carried to it as it resolves (`carry_effects`), and an
/// effect on an object that has left for anywhere else applies to nothing (CR 400.7).
pub const SUSPEND_HASTE: u8 = 0;

fn caster_controls(q: &dyn Query, e: &ContinuousEffect) -> bool {
    q.obj(e.affected).controller == e.controller
}

/// "When the last defense counter is removed from this permanent" (CR 310.12b): defense counters came off it and none is
/// left, however they came off, once however many came off together (CR 603.2c).
fn last_defense_counter_removed(_: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match *event {
        Event::CountersRemoved { object, kind: CounterKind::Defense, amount, total: 0, .. } if object == source && amount > 0 => Fired::PLAIN,
        _ => None,
    }
}

/// "When the last defense counter is removed from this permanent, exile it, then you may cast it transformed without
/// paying its mana cost" (CR 310.12b): the layers give it to every Siege at the start of layer 6, so one that loses its
/// abilities has none to trigger. "It" is the permanent the ability came from; if that has left the battlefield
/// since, it is a new object and nothing is exiled. Declined, or impossible to cast, the card stays in exile.
fn siege_defeated(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if !crate::game::is_live(g, item.object) || !g.is_on_battlefield(item.object) {
        return Ok(());
    }
    let card = g.exile(item.object);
    if !g.obj(card).zone.is(ZoneKind::Exile) || !g.could_cast_transformed_during_resolution(card) {
        return Ok(());
    }
    if g.ask(item.controller, RequestKind::May { source: card, purpose: Purpose::CastTransformedFree })? == Answer::Yes {
        g.cast_transformed_during_resolution(card)?;
    }
    Ok(())
}

/// "If that player has one or more rad counters" (CR 729.1): the intervening "if" (CR 603.4), asked as it triggers
/// (`cantrip_rules::designations::inherent_triggers`) and again as it resolves. "That player" is the player whose precombat
/// main phase it is, the active player, who controls the ability.
fn has_rad_counters(q: &dyn Query, asker: &Asker) -> bool {
    q.state().player(asker.controller).rad() > 0
}

/// "That player mills a number of cards equal to the number of rad counters they have. For each nonland card milled this
/// way, that player loses 1 life and removes one rad counter from themselves." (CR 729.1) The number is read as it resolves,
/// and the mill is the rules' mill (CR 701.17), so what replaces a mill or triggers on one sees it; a library with fewer cards
/// mills them all (CR 701.17b). "Milled this way" are the cards the mill put into a graveyard, or into exile instead by a
/// replacement effect (CR 701.17c: a milled card is found in the public zone it moved to), each judged there; a land among
/// them counts for nothing. The life loss is one loss of that much, "from radiation" (CR 729.1a), and with it the counters
/// come off - as many as there are, should a replacement have milled more nonland cards than the player had counters.
fn radiation(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let player = item.controller;
    let count = g.state().player(player).rad();
    let milled = g.mill(player, count);
    let nonland = milled.iter().filter(|&&card| !g.chars(card).is(CardType::Land)).count() as u32;
    if nonland > 0 {
        g.lose_life(player, nonland as i32);
        g.remove_player_counters(player, PlayerCounter::Rad, nonland);
    }
    Ok(())
}

/// Index `Mana::W as u8` and on: "{T}: Add {W}." for Plains, and so on (CR 305.6).
pub static INTRINSIC: CardDef = CardDef {
    name: "(rules)",
    has_cost: false,
    abilities: &[
        mana_ability(TAP, add(Mana::W), "{T}: Add {W}."),
        mana_ability(TAP, add(Mana::U), "{T}: Add {U}."),
        mana_ability(TAP, add(Mana::B), "{T}: Add {B}."),
        mana_ability(TAP, add(Mana::R), "{T}: Add {R}."),
        mana_ability(TAP, add(Mana::G), "{T}: Add {G}."),
        inherent("At the beginning of the monarch's end step, that player draws a card.", draw_one),
        inherent("Whenever a creature deals combat damage to the monarch, its controller becomes the monarch.", crown_subject),
        inherent("Whenever a player takes the initiative, that player ventures into Undercity.", venture),
        inherent(
            "Whenever one or more creatures a player controls deal combat damage to the player who has the initiative, the controller of those creatures takes the initiative.",
            initiative_subject,
        ),
        triggered(
            when(EventMask::COUNTERS, last_defense_counter_removed),
            siege_defeated,
            "When the last defense counter is removed from this permanent, exile it. Then you may cast it transformed without paying its mana cost.",
        ),
        triggered(
            when(EventMask::STEP_BEGAN, owners_upkeep).functions_in(IN_EXILE),
            suspend_upkeep,
            "Suspend: at the beginning of your upkeep, if this card is suspended, remove a time counter from it.",
        )
        .condition(suspended),
        triggered(
            when(EventMask::COUNTERS, last_time_counter_removed).functions_in(IN_EXILE),
            suspend_cast,
            "Suspend: when the last time counter is removed from this card, if it's exiled, you may cast it without paying its mana cost.",
        )
        .condition(exiled),
        unlock("Unlock the left door by paying its mana cost.", unlock_left, left_is_locked),
        unlock("Unlock the right door by paying its mana cost.", unlock_right, right_is_locked),
        triggered(when(EventMask::ATTACKS, this_attacks), decayed_attacks, "When this creature attacks, sacrifice it at end of combat."),
        inherent("Decayed: sacrifice this creature at end of combat.", decayed_sacrifice),
        inherent(
            "Whenever one or more opponents lose life during your turn, if your speed is less than 4, your speed increases by 1. This ability triggers only once each turn.",
            speed_up,
        )
        .condition(speed_below_max),
        inherent("At the beginning of the next cleanup step, the controller of the permanent it became sacrifices it.", untimely_sacrifice),
        ability(Cost::NONE, plot_from_library, "Plot. The plot cost is equal to this card's mana cost.").sorcery_speed().from(ZoneKind::Library).plot(),
        inherent(
            "At the beginning of each player's precombat main phase, if that player has one or more rad counters, that player mills a number of cards equal to the number of rad counters they have. For each nonland card milled this way, that player loses 1 life and removes one rad counter from themselves.",
            radiation,
        )
        .condition(has_rad_counters),
    ],
    lasting: &[Lasting { text: "you control {source}", holds: caster_controls }],
    labels: &["+1/+1 counter", "Haste"],
    ..CardDef::BLANK
};

/// The choice each instance of riot makes as its permanent enters (CR 702.136a), by index into `INTRINSIC`'s `labels`.
pub const RIOT_COUNTER: u8 = 0;
pub const RIOT_HASTE: u8 = 1;

/// "Turn it face up" (CR 701.40b, 701.58b, 708.7): a face-down permanent that is a creature card may be turned face up any
/// time its controller has priority, by paying its mana cost. A special action (CR 116.2): no stack. The cost is the card's
/// own, which the rules read off the permanent (`special::special_action`), not off this ability.
fn turn_face_up(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.turn_face_up(item.object, item.controller);
    Ok(())
}

/// Whether the face-down permanent is a manifested or cloaked creature card with a mana cost that can be paid to turn it face
/// up (CR 701.40b, 701.58b).
fn can_turn_face_up(q: &dyn Query, asker: &Asker) -> bool {
    let obj = q.obj(asker.source);
    let def = q.card(obj.card);
    obj.face_down && def.types.has(CardType::Creature) && def.has_cost
}

/// "Turn it face up for its morph cost" (CR 702.37e, 116.2b): the special action any face-down permanent its controller would
/// have a morph ability on if it were face up may be turned up by - cast face down by morph, or manifested, cloaked or turned
/// face down otherwise (CR 701.40c, 701.58c). The cost is the morph cost it would have face up (`Query::turn_up_way`),
/// which the rules read off the permanent (`special::special_action`). A megamorph cost is a morph cost; turned up for it, the
/// permanent gets a +1/+1 counter as it is turned face up (CR 702.37b, 708.11).
fn turn_face_up_for_morph(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let megamorph = g.turn_up_way(item.object, TurnUp::Morph).is_some_and(|w| w.kind == WayKind::Megamorph);
    g.turn_face_up_as(item.object, item.controller, megamorph);
    Ok(())
}

/// "Turn it face up for its disguise cost" (CR 702.168d, 116.2b), as morph's (CR 701.40d, 701.58d).
fn turn_face_up_for_disguise(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.turn_face_up_as(item.object, item.controller, false);
    Ok(())
}

/// Whether the face-down permanent would have a morph ability if it were face up (CR 702.37e: "if the permanent wouldn't have
/// a morph cost if it were face up, it can't be turned face up this way").
fn has_morph(q: &dyn Query, asker: &Asker) -> bool {
    q.obj(asker.source).face_down && q.turn_up_way(asker.source, TurnUp::Morph).is_some()
}

/// Whether the face-down permanent would have a disguise ability if it were face up (CR 702.168d).
fn has_disguise(q: &dyn Query, asker: &Asker) -> bool {
    q.obj(asker.source).face_down && q.turn_up_way(asker.source, TurnUp::Disguise).is_some()
}

/// The index of "turn this permanent face up" by its mana cost among the abilities of the manifested and cloaked values
/// (`FACE_DOWN`, `CLOAKED`).
pub const TURN_FACE_UP: u8 = 0;

/// The text of the special action to turn a manifested or cloaked permanent face up for its mana cost, by which
/// `CardTable::turn_up` knows it.
pub const TURN_UP_TEXT: &str = "Turn this permanent face up by paying its mana cost.";

/// The text of the special action to turn a face-down permanent face up for its morph cost (CR 702.37e).
pub const TURN_UP_MORPH_TEXT: &str = "Turn this permanent face up by paying its morph cost.";

/// The text of the special action to turn a face-down permanent face up for its disguise cost (CR 702.168d).
pub const TURN_UP_DISGUISE_TEXT: &str = "Turn this permanent face up by paying its disguise cost.";

const TURN_UP: AbilityDef = ability(Cost::NONE, turn_face_up, TURN_UP_TEXT)
    .condition(can_turn_face_up)
    .special_action();

const TURN_UP_MORPH: AbilityDef = ability(Cost::NONE, turn_face_up_for_morph, TURN_UP_MORPH_TEXT)
    .condition(has_morph)
    .special_action();

const TURN_UP_DISGUISE: AbilityDef = ability(Cost::NONE, turn_face_up_for_disguise, TURN_UP_DISGUISE_TEXT)
    .condition(has_disguise)
    .special_action();

/// What a manifested face-down permanent is (CR 701.40a, 708.2a): a 2/2 creature with no name, no mana cost, no color and no
/// subtypes. A face-down permanent has this as its copiable values (CR 707.2). It has no abilities: the special actions the
/// rules give it to turn it face up are listed here (CR 116.2b; for its mana cost, CR 701.40b, and for its morph or disguise
/// cost, CR 701.40c-d), and the layers give them back where an effect took its abilities (`layers::turn_face_up_actions`).
pub static FACE_DOWN: CardDef = CardDef {
    name: "",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[TURN_UP, TURN_UP_MORPH, TURN_UP_DISGUISE],
    face_down: true,
    ..CardDef::BLANK
};

/// What a cloaked permanent is (CR 701.58a): a 2/2 creature with ward {2}, no name, no mana cost, no color and no
/// subtypes, turned face up as a manifested one is (CR 701.58b-d).
pub static CLOAKED: CardDef = CardDef {
    name: "",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    text: "Ward {2}",
    abilities: &[TURN_UP, TURN_UP_MORPH, TURN_UP_DISGUISE, ward::<2>("Ward {2}")],
    face_down: true,
    ..CardDef::BLANK
};

/// What a card cast face down by morph is (CR 702.37a, 702.37c, 708.2): a 2/2 creature with no text, no name, no subtypes
/// and no mana cost, as a spell and as the permanent it becomes. Turned face up for its morph cost, or its disguise cost
/// (CR 702.37e, 702.168d), never for its mana cost: it was not manifested. What a permanent an effect puts onto the
/// battlefield face down without manifesting or cloaking it is too (CR 708.2a, `FaceDown::Bare`: Yarus, Roar of the Old Gods).
pub static MORPHED: CardDef = CardDef {
    name: "",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    abilities: &[TURN_UP_MORPH, TURN_UP_DISGUISE],
    face_down: true,
    ..CardDef::BLANK
};

/// What a card cast face down by disguise is (CR 702.168a-b): a 2/2 creature with ward {2}, no name, no subtypes and no mana
/// cost, as a spell and as the permanent it becomes; turned face up for its disguise cost, or its morph cost (CR 702.168d,
/// 702.37e).
pub static DISGUISED: CardDef = CardDef {
    name: "",
    has_cost: false,
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    text: "Ward {2}",
    abilities: &[TURN_UP_MORPH, TURN_UP_DISGUISE, ward::<2>("Ward {2}")],
    face_down: true,
    ..CardDef::BLANK
};

/// "Pay {cost}, or it is countered?": the question a "counter it unless that player pays" asks (CR 118.12) of a spell that
/// can be countered, chosen by `countered_unless_paid`.
pub const COUNTERED_UNLESS_PAID: Question =
    Question::new("Countered", "pay {cost}, or {subject} is countered?", "", "Pay {cost}", "Let it be countered");

/// `COUNTERED_UNLESS_PAID` of an ability that can be countered (ward's, CR 702.21a): the ability, named by its source.
pub const ABILITY_COUNTERED_UNLESS_PAID: Question =
    Question::new("Countered", "pay {cost}, or {subject}'s ability is countered?", "", "Pay {cost}", "Let it be countered");

/// `COUNTERED_UNLESS_PAID` of a spell that can't be countered (CR 101.2): the payment is still offered (CR 118.12a), and
/// declining counters nothing.
pub const UNCOUNTERABLE_UNLESS_PAID: Question =
    Question::new("Countered", "pay {cost}? {subject} can't be countered", "Declining counters nothing", "Pay {cost}", "Don't pay");

/// `UNCOUNTERABLE_UNLESS_PAID` of an ability that can't be countered (CR 101.2, Spider-Punk's).
pub const UNCOUNTERABLE_ABILITY_UNLESS_PAID: Question =
    Question::new("Countered", "pay {cost}? {subject}'s ability can't be countered", "Declining counters nothing", "Pay {cost}", "Don't pay");

/// `COUNTERED_UNLESS_PAID` once what it would counter has left the stack (a second ward on a spell the first countered, a
/// trigger's spell countered in response): the payment is still offered (CR 118.12a), and there is nothing to counter.
pub const NOTHING_TO_COUNTER_UNLESS_PAID: Question =
    Question::new("Countered", "pay {cost}? There is nothing left to counter", "Declining counters nothing", "Pay {cost}", "Don't pay");

/// The question "counter [it] unless [that player] pays [cost]" asks (CR 118.12a) of what `countered` names - a spell by its
/// object, an ability by its stack serial (ward's subject) - worded for what declining does as it is asked:
/// `COUNTERED_UNLESS_PAID`, its ability's words for an ability, the can't-be-countered words for one the engine says can't
/// be (`Game::can_be_countered`, CR 101.2), and the nothing-left words once it has left the stack. The payment is offered
/// all the same; only its words change. They are chosen at every ask (`Wording`, `Game::may_pay_worded`): a mana ability
/// activated while it is paid may change them (Frenzied Baloth sacrificed to Ashnod's Altar).
pub fn countered_unless_paid(countered: Target) -> Wording {
    counter_unless_wording(countered, &COUNTERED_UNLESS_PAID)
}

/// `countered_unless_paid` with `spell`, the counterspell's own words, for a spell that can be countered: "pay {cost}, or
/// {subject} is countered and exiled?" (No More Lies, Syncopate). Its words for an ability, a spell that can't be countered
/// or one that has left the stack are `countered_unless_paid`'s - nothing is countered, so nothing goes anywhere instead.
pub fn counter_unless_wording(countered: Target, spell: &'static Question) -> Wording {
    Wording::chosen(spell, countered, counter_unless_question)
}

/// The words a `counter_unless_wording` payment asks with now, `spell` its words for a spell that can be countered.
pub fn counter_unless_question(g: &dyn Game, countered: Target, spell: &'static Question) -> &'static Question {
    match Declined::now(g, countered) {
        Declined::Countered => spell,
        Declined::AbilityCountered => &ABILITY_COUNTERED_UNLESS_PAID,
        Declined::CantBeCountered => &UNCOUNTERABLE_UNLESS_PAID,
        Declined::AbilityCantBeCountered => &UNCOUNTERABLE_ABILITY_UNLESS_PAID,
        Declined::NothingLeft => &NOTHING_TO_COUNTER_UNLESS_PAID,
    }
}

/// What declining a "counter it unless" payment (CR 118.12a) would do if it were declined now, which every such question's
/// words say: the payment is offered all the same, and only what the refusal does differs. Judged afresh at every ask - a
/// mana ability activated while paying, or a choice made while the payment is asked, may change it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Declined {
    /// A spell on the stack that can be countered is countered.
    Countered,
    /// An ability on the stack that can be countered is countered (ward's subject may be one, CR 702.21a).
    AbilityCountered,
    /// A spell on the stack that can't be countered stays (CR 101.2): printed, given by a static ability, marked as it was
    /// cast or taken in by a resolved rule (`Game::can_be_countered`).
    CantBeCountered,
    /// An ability on the stack a static ability keeps from being countered stays (CR 101.2, Spider-Punk's).
    AbilityCantBeCountered,
    /// What it would counter has left the stack (a second ward on a spell the first countered, a trigger's spell countered in
    /// response): there is nothing to counter.
    NothingLeft,
}

impl Declined {
    /// What declining would do now to what `countered` names: a spell by its object, an ability by its stack serial.
    pub fn now(g: &dyn Game, countered: Target) -> Declined {
        let on_stack = g.state().stack.iter().any(|i| match countered {
            Target::Object(object) => i.kind == StackKind::Spell && i.object == object,
            Target::Ability(serial) => i.kind != StackKind::Spell && i.serial == serial,
            _ => false,
        });
        if !on_stack {
            return Declined::NothingLeft;
        }
        match (countered, g.can_be_countered(countered)) {
            (Target::Ability(_), true) => Declined::AbilityCountered,
            (Target::Ability(_), false) => Declined::AbilityCantBeCountered,
            (_, true) => Declined::Countered,
            (_, false) => Declined::CantBeCountered,
        }
    }
}

/// Ward's trigger event (CR 702.21a): this permanent became the target of a spell or ability an opponent controls. Its
/// subject is "that spell or ability", the very one that targeted it: a spell by its object, an ability by its stack serial
/// (`Target::Ability`), never by its source - a source can have several abilities on the stack, and one whose target was
/// changed to this permanent (CR 115.7) need not be the top one. Its data is who controls that spell or ability, and the
/// spell or the ability's source, which the payment is asked about (`ward_targeted_by`).
pub fn ward_matches(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::BecameTarget { target: Target::Object(t), by, controller, ability, serial } if *t == source && *controller != q.controller(source) => {
            Some(Fired {
                subject: if *ability { Target::Ability(*serial) } else { Target::Object(*by) },
                data: [controller.0 as u32, by.0],
            })
        }
        _ => None,
    }
}

/// The spell, or the source of the ability, that a ward ability (`ward_matches`) triggered on: what its "unless that player
/// pays" is asked about.
pub fn ward_targeted_by(item: &StackItem) -> ObjectId {
    ObjectId(item.data[1])
}

/// Ward's "counter that spell or ability" (CR 702.21a, 701.6): the very spell or ability its trigger names (`ward_matches`),
/// wherever it now is on the stack. One that has left the stack is not there to counter - a spell that returns to it is a
/// new object (CR 400.7), an ability that left has ceased to exist (CR 608.2n, 701.6a) - and nothing is countered in its
/// place. The payment is still offered: "unless that player pays" is "that player may pay; if they don't, counter it" (CR
/// 118.12a), whatever there is left to counter.
pub fn ward_counter(g: &mut dyn Game, item: &StackItem) {
    match item.subject {
        Target::Object(spell) => g.counter(spell),
        Target::Ability(serial) => {
            if let Some(at) = g.state().stack.iter().position(|i| i.kind != StackKind::Spell && i.serial == serial) {
                let object = g.state().stack[at].object;
                g.counter_item(object, at);
            }
        }
        _ => {}
    }
}

fn ward_effect<const N: u8>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let payer = PlayerId(item.data[0] as u8);
    let wording = countered_unless_paid(item.subject);
    if !g.may_pay_worded(g.item_asker(item, payer), ward_targeted_by(item), Cost { mana: generic(N as u32), ..Cost::NONE }, wording)? {
        ward_counter(g, item);
    }
    Ok(())
}

/// Ward {N} (CR 702.21a): "Whenever this becomes the target of a spell or ability an opponent controls, counter it
/// unless that player pays {N}." Here because a cloaked permanent has it by the rules (CR 701.58a); the cards that print
/// or grant it reach it as `cantrip_mechanics::triggers::ward`.
pub const fn ward<const N: u8>(text: &'static str) -> AbilityDef {
    triggered(when(EventMask::BECAME_TARGET, ward_matches), ward_effect::<N>, text).ward()
}

/// What a face-down card in a zone other than the battlefield and the stack is (CR 406.3a): no characteristics at all - no
/// name, no mana cost, no color, no types, no abilities, no power or toughness. Who may look at it sees the card itself
/// (CR 406.3), which is a matter of what they know, not of what it is.
pub static NO_CHARACTERISTICS: CardDef = CardDef { name: "", has_cost: false, ..CardDef::BLANK };

/// "Target non-Human creature with the same owner as this spell" (CR 702.140a): the target a mutating creature spell has (its
/// mutating face's, `CardDef::spell_targets`). The word "target" is the rule's, not the card's (CR 115.1e), so no
/// text-changing effect reaches "Human".
pub static MUTATE_TARGET: TargetSpec = TargetSpec { label: "Non-Human creature with the same owner to mutate onto", ..target(mutate_target) };

fn mutate_target(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    let Target::Object(id) = t else { return false };
    if !q.is_on_battlefield(id) || q.obj(id).became.is_some() || q.obj(id).owner != q.obj(asker.source).owner {
        return false;
    }
    let chars = q.chars(id);
    chars.is(CardType::Creature) && !chars.has_subtype(Subtype::Human)
}
