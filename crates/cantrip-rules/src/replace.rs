//! Replacement effects (CR 614, 616): finding the ones that apply to a proposed event, having the affected player
//! order them when there are several, and applying them one at a time until none is left.
//!
//! The effects belong to cards (`CardDef::replacements`): the core knows no card. An event that nothing on the board
//! could replace costs one scan of the battlefield for a flag per card, and nothing is built. One keyword's replacement
//! is the core's own and is ordered with the cards' like any other: madness (CR 702.35a), of a card being discarded.
//!
//! Prevention effects (CR 615) are ordered with them (CR 616.1): a static ability's (`CardDef::preventions`), one a
//! resolved spell or ability made (`EffectKind::Prevention`) and protection's (CR 702.16e). Each that prevents damage
//! records it (`Event::DamagePrevented`, CR 615.6), and none applies to damage that can't be prevented (CR 615.12): such
//! a prevention effect would prevent nothing, and a shield is not reduced by it.

use cantrip_api::*;

use crate::layers::live;
use crate::cast::as_cast::WithWords;
use crate::Cx;

/// Where a replacement effect is defined.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Origin {
    /// One of its source card's `replacements`.
    Printed,
    /// One a spell or ability made (CR 611.2, `EffectKind::Replacement`), named by that effect's timestamp: one of the
    /// `granted_replacements` of the card the effect names.
    Granted(u32),
    /// Madness's static ability (CR 702.35a), the core's own keyword replacement, of the discarded card itself.
    Madness,
    /// Commander owner's replacement of a move into hand or library (CR 903.9b).
    Commander,
    /// A spell's own "exile this card instead of putting it anywhere else any time it would leave the stack": flashback's,
    /// harmonize's or aftermath's (CR 702.34a, 702.180a, 702.127a; `ZoneChange::flashback`), of the spell leaving.
    Flashback,
    /// "If that spell would be put into your graveyard, exile it instead" (CR 614.1a; `ZoneChange::exile_instead`): the
    /// replacement the effect that had the spell cast made, of the spell leaving the stack for its graveyard.
    ExileInstead,
    /// A counterspell's "if that spell is countered this way, put it [there] instead of into that player's graveyard" (CR
    /// 701.6a, 614.1a; `ZoneChange::countered_to`): of the countered spell leaving the stack for its graveyard.
    CounteredTo,
    /// An Adventure spell's exile as it resolves (CR 716.3d; `ZoneChange::adventure`).
    Adventure,
    /// An Omen spell's shuffle into its owner's library as it resolves (CR 721.3d; `ZoneChange::omen`).
    Omen,
    /// Rebound's exile as the spell resolves (CR 702.88a; `ZoneChange::rebound`).
    Rebound,
    /// "If it would leave the battlefield, exile it instead of putting it anywhere else": unearth's (CR 702.84a) and the
    /// effects worded as it is (From the Catacombs), of a permanent marked so (`Obj::exile_on_leave`).
    Unearth,
    /// Finality counters' "if this permanent would be put into a graveyard from the battlefield, exile it instead" (CR 122.1h).
    Finality,
    /// A regeneration shield (CR 701.19a, 614.8): of a permanent that would be destroyed (`ZoneChange::destroy`).
    Regeneration,
    /// Shield counters' replacement of a destruction and prevention of damage (CR 122.1c): of the permanent they are on.
    ShieldCounter,
    /// Protection's prevention of damage (CR 702.16e, 702.16j), a prevention effect ordered with the replacement effects that
    /// would change the same damage (CR 616.1): of the protected permanent, or the source of a player's protection.
    Protection,
    /// One of its source card's `preventions`, a static ability's prevention effect (CR 615, 604).
    Prevention,
    /// A prevention effect a spell or ability made (CR 611.2, 615, `EffectKind::Prevention`), named by that effect's
    /// timestamp: one of its source card's `granted_preventions`.
    GrantedPrevention(u32),
    /// "Each land played this way enters tapped" (CR 305.1, 614.1d, `PlayGrant::enters_tapped`): the replacement the effect
    /// that gave a permission to play the land made, of the land played by it.
    PlayedTapped,
    /// The entering permanent's own "enters tapped", "enters with" or "as it enters" (CR 614.1c-d, 614.12): this card's
    /// `CardDef::enters`, the one in `Entering::own` at the candidate's index. Ordered with the others that modify how it
    /// enters (CR 616.1): a land's own "enters tapped" and Spelunking's "lands you control enter untapped" in either order.
    Enters(CardId),
    /// An instance of riot the entering permanent would have (CR 702.136a-b, `ops::apply_riot`): each is applied separately,
    /// offered while it would have more instances than have applied, and ordered with the others that modify how it enters
    /// (CR 616.1).
    Riot,
    /// "It enters with ... counters on it if it's a ..." of the effect putting the entering permanent onto the battlefield
    /// (CR 614.1c, `Entering::counters_if`): of the permanent itself, offered while it would be one of what it names, and
    /// ordered with the others that modify how it enters (CR 616.1).
    CountersIf,
    /// "This permanent enters with a number of loyalty counters on it equal to its printed loyalty number" (CR 306.5b), a battle's
    /// defense counters (CR 310.4b) and a Saga's lore counters (CR 715.3a-b): the intrinsic ability of the entering permanent,
    /// offered while it would be one of those and have it (`ops::intrinsic_counters`), and ordered with the others that modify how
    /// it enters (CR 616.1) where that can make a difference (`intrinsic_order_matters`).
    Intrinsic,
    /// Stun counters' "if a permanent with a stun counter on it would become untapped, instead remove a stun counter from it"
    /// (CR 122.1d): one effect however many it has, of the permanent they are on.
    Stun,
}

/// One effect that applies to the event: its source, and which of the source's replacements it is.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Candidate {
    source: ObjectId,
    index: u8,
    origin: Origin,
}

/// An effect already applied to the event (CR 614.5): its source, its index and where it is defined.
pub(crate) type Applied = (ObjectId, u8, Origin);

/// What madness's replacement says it does, for the player who orders it with others (CR 616.1).
const MADNESS_HINT: &str = "madness discards it into exile, then it may be cast for its madness cost";

/// What a spell's flashback (or harmonize, or aftermath) says it does, for the player who orders it with others (CR 616.1).
const FLASHBACK_HINT: &str = "exile it instead of putting it anywhere else, as it was cast with flashback";

/// What the "exile it instead" of the effect a spell was cast by says it does, for the player who orders it (CR 616.1).
const EXILE_INSTEAD_HINT: &str = "exile it instead of putting it into the graveyard, as the effect it was cast by says";

/// What the dream-counter exile of a spell says it does (Goliath Daydreamer's trigger; CR 616.1).
const DREAM_EXILE_HINT: &str = "exile it with a dream counter on it instead of putting it into the graveyard";

/// What the plotting exile of a spell says it does (Lilah, Undefeated Slickshot's trigger; CR 616.1).
const PLOT_EXILE_HINT: &str = "exile it instead of putting it into the graveyard, and it becomes plotted";

/// What the bottom-of-library rider of a spell says it does (Kylox's Voltstrider's cast; CR 616.1).
const BOTTOM_OF_LIBRARY_HINT: &str = "put it on the bottom of its owner's library instead of the graveyard";

/// What a counterspell's "put it [there] instead of into that player's graveyard" says it does (Remand, Memory Lapse, Force of
/// Negation; CR 616.1), by where it puts the spell.
fn countered_to_hint(to: Option<CounterTo>) -> &'static str {
    match to {
        Some(CounterTo::Hand) => "put it into its owner's hand instead of the graveyard, as the spell countering it says",
        Some(CounterTo::LibraryTop) => "put it on top of its owner's library instead of the graveyard, as the spell countering it says",
        Some(CounterTo::LibraryBottom) => "put it on the bottom of its owner's library instead of the graveyard, as the spell countering it says",
        Some(CounterTo::Exile) | None => "exile it instead of putting it into the graveyard, as the spell countering it says",
    }
}

/// What the rules' replacements of a spell resolving, a permanent leaving and a destruction say they do, for the player who
/// orders them with others (CR 616.1).
const ADVENTURE_HINT: &str = "exile it on an Adventure, to be cast later as itself";
const OMEN_HINT: &str = "shuffle it into its owner's library, as an Omen";
const REBOUND_HINT: &str = "exile it with rebound, to be cast again at the next upkeep";
const UNEARTH_HINT: &str = "exile it instead of putting it anywhere else";
const FINALITY_HINT: &str = "exile it, as it has a finality counter";
const REGENERATION_HINT: &str = "regenerate it instead of destroying it";
const SHIELD_DESTROY_HINT: &str = "remove a shield counter from it instead of destroying it";
const SHIELD_DAMAGE_HINT: &str = "prevent the damage and remove a shield counter from it";
const STUN_HINT: &str = "remove a stun counter from it instead of untapping it";

/// What protection's prevention says it does, for the player who orders it with others (CR 616.1).
const PROTECTION_HINT: &str = "protection prevents the damage";

/// What a permission's "enters tapped" says it does, for the player who orders it with others (CR 616.1).
const PLAYED_TAPPED_HINT: &str = "a land played this way enters tapped";

/// What a permanent's own entering replacement says it does where its text has no line for it (CR 616.1).
const ENTERS_HINT: &str = "its own replacement as it enters";

/// What an instance of riot says it does, for the player who orders it with others (CR 616.1, 702.136a).
const RIOT_HINT: &str = "riot: it enters with an additional +1/+1 counter, or gains haste";

/// What the "it enters with ... counters on it if it's a ..." of the effect putting it onto the battlefield says it does
/// (CR 616.1, `Entering::counters_if`).
const COUNTERS_IF_HINT: &str = "it enters with the additional counters the effect putting it onto the battlefield gives it";

/// What the intrinsic ability of a planeswalker, a battle or a Saga (`Origin::Intrinsic`) says it does, for the player who orders
/// it with others (CR 616.1, 306.5b, 310.4b, 715.3a).
fn intrinsic_hint(def: &CardDef) -> &'static str {
    if def.loyalty.is_some() {
        "it enters with its loyalty counters"
    } else if def.defense.is_some() {
        "it enters with its defense counters"
    } else {
        "it enters with its lore counters"
    }
}

/// What a permanent's own entering replacement (`CardDef::enters`) says it does, for the player who orders it with others
/// (CR 616.1): the line of its card's rules text that says how it enters ("This land enters tapped.", "As this creature
/// enters, choose a color.") - not reminder text ("(As this Saga enters ...)"), nor a triggered ability's line ("When this
/// creature enters, ...", "Landfall — Whenever a land you control enters, ...").
fn enters_hint(def: &CardDef) -> &'static str {
    let text: &'static str = def.text;
    text.lines().map(str::trim).find(|line| says_how_it_enters(line)).unwrap_or(ENTERS_HINT)
}

/// Whether a line of rules text is a static ability's that speaks of entering: "enter" outside its reminder text, and no
/// trigger word starting the ability, after an ability word if it has one (CR 207.2c).
pub(crate) fn says_how_it_enters(line: &str) -> bool {
    let mut words = String::with_capacity(line.len());
    let mut depth = 0u32;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => words.push(c),
            _ => {}
        }
    }
    let words = words.trim();
    let ability = match words.split_once(" — ") {
        Some((word, rest)) if !word.contains(['.', ',', ':']) => rest,
        _ => words,
    };
    words.contains("enter") && !["When ", "Whenever ", "At "].iter().any(|t| ability.starts_with(t))
}

/// Whether some replacement effect could apply to `change`, other than an entering permanent's own (`Entering::own`): the
/// guard that keeps an entry with nothing to order free of the ordering.
pub(crate) fn zone_change_possible(cx: &Cx, change: &ZoneChange) -> bool {
    possible(cx, Some(change.object)) || madness_applies(cx, change) || played_tapped_applies(cx, change) || flashback_applies(change) || change.exile_instead.iter().any(|e| exile_instead_applies(cx, change, e))
        || countered_to_applies(change)
        || resolving_applies(change)
        || leaving_applies(cx, change)
}

/// `change` sent to `instead` by the entering permanent's own replacement (`Entering::instead`, CR 614.12): no entry any more,
/// but a move there of the object as it is, under its controller (Mox Diamond's "put it into its owner's graveyard").
pub(crate) fn sent_instead(cx: &Cx, mut change: ZoneChange, instead: Zone) -> ZoneChange {
    change.to = instead;
    change.put_by = None;
    change.tapped = false;
    change.controller = cx.s().obj(change.object).controller;
    change.counters_by = change.controller;
    change
}

/// The replacement effects that modify how a permanent enters (CR 614.12) applied to its entry: its own still to apply
/// (`Entering::own`), which change `entering`, among the others, in the order its controller chooses (CR 616.1). Called by
/// `ops::entry_replacements` with the permanent judged as it would exist (`Cx::entering`).
pub(crate) fn entry(cx: &mut Cx, change: ZoneChange, entering: &mut Entering) -> ZoneChange {
    let mut proposal = Proposal::ZoneChange(change);
    apply_to(cx, &mut proposal, Some(entering));
    match proposal {
        Proposal::ZoneChange(change) => change,
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// "Each land played this way enters tapped" (CR 305.1, 614.1d): a land played by a permission that says so, entering
/// untapped as the proposal stands. Judged before the land moves, while it is still where it was played from and the
/// permission is there to read: the land play keeps only the permission it was made by (`actions::act`).
fn played_tapped_applies(cx: &Cx, z: &ZoneChange) -> bool {
    z.reason == ZoneReason::PlayLand
        && z.to.is(ZoneKind::Battlefield)
        && !z.tapped
        && cx.s().permissions.iter().any(|p| p.what == Playable::Card(z.object) && p.grant.enters_tapped)
}

/// Madness (CR 702.35a): "If a player would discard this card, that player discards it, but exiles it instead of putting
/// it into their graveyard." A static ability of the card itself, functioning while it is in a hand; once another
/// effect has sent the card elsewhere than the graveyard it no longer applies (CR 616.1f).
fn madness_applies(cx: &Cx, z: &ZoneChange) -> bool {
    z.reason == ZoneReason::Discard
        && z.from.is(ZoneKind::Hand)
        && z.to.is(ZoneKind::Graveyard)
        && cx.cards().get(card_of(cx, z.object)).madness.is_some()
        && !cx.lost_all_abilities(z.object)
}

/// Flashback's, harmonize's or aftermath's replacement (CR 702.34a, 702.180a, 702.127a): "exile this card instead of putting it
/// anywhere else any time it would leave the stack" - so of a card (a copy of a spell, or of a card, is no card, CR 707.10)
/// that would leave the stack for any zone but exile. Once another effect has exiled it, it no longer applies (CR 616.1f).
fn flashback_applies(z: &ZoneChange) -> bool {
    z.flashback && z.is_card && z.from.is(ZoneKind::Stack) && !z.to.is(ZoneKind::Exile)
}

/// "If that spell would be put into your graveyard, exile it instead" (CR 614.1a, `ExileInstead`): of the spell leaving the
/// stack for its owner's graveyard and nowhere else, and for `ExileInstead::InstantOrSorcery` only while it is an instant
/// or a sorcery spell, as it now is (CR 709.3b, 716.3b: a half, an Adventure or a face cast is judged by its own types).
/// Each of the spell's is its own effect (`ExileInsteads`).
fn exile_instead_applies(cx: &Cx, z: &ZoneChange, e: ExileInstead) -> bool {
    if !z.is_card || !z.from.is(ZoneKind::Stack) || !z.to.is(ZoneKind::Graveyard) || !z.exile_instead.contains(e) {
        return false;
    }
    match e {
        ExileInstead::Never => false,
        ExileInstead::Spell | ExileInstead::Dream | ExileInstead::Plot | ExileInstead::BottomOfLibrary => true,
        ExileInstead::InstantOrSorcery => {
            let chars = cx.chars(z.object);
            chars.is(CardType::Instant) || chars.is(CardType::Sorcery)
        }
    }
}

/// A counterspell's "if that spell is countered this way, put it [there] instead of into that player's graveyard" (CR 701.6a,
/// 614.1a): of the countered spell's move off the stack to its graveyard and nowhere else - once another effect has sent it
/// elsewhere (its own "exile it instead", Rest in Peace's), it no longer applies (CR 616.1f).
fn countered_to_applies(z: &ZoneChange) -> bool {
    z.countered_to.is_some() && z.from.is(ZoneKind::Stack) && z.to.is(ZoneKind::Graveyard)
}

/// The rules' "instead of putting it into its owner's graveyard as it resolves" for the way a spell was cast: an Adventure's
/// exile (CR 716.3d), an Omen's shuffle (CR 721.3d), rebound's exile (CR 702.88a) - of a card, as it would be put into its
/// graveyard from the stack. Once another effect has sent it elsewhere, none of them applies any more (CR 616.1f).
fn resolving_to_graveyard(z: &ZoneChange) -> bool {
    z.is_card && z.from.is(ZoneKind::Stack) && z.to.is(ZoneKind::Graveyard)
}

fn resolving_applies(z: &ZoneChange) -> bool {
    (z.adventure || z.omen || z.rebound) && resolving_to_graveyard(z)
}

/// "Exile it instead of putting it anywhere else" (CR 702.84a): a permanent marked so leaving the battlefield for any zone
/// but exile.
fn unearth_applies(cx: &Cx, z: &ZoneChange) -> bool {
    z.from.is(ZoneKind::Battlefield) && !z.to.is(ZoneKind::Exile) && cx.s().obj(z.object).exile_on_leave
}

/// CR 122.1h: a permanent with a finality counter that would be put into a graveyard from the battlefield.
fn finality_applies(cx: &Cx, z: &ZoneChange) -> bool {
    z.from.is(ZoneKind::Battlefield) && z.to.is(ZoneKind::Graveyard) && cx.s().obj(z.object).counters(CounterKind::Finality) > 0
}

/// CR 701.19a, 614.8: "the next time [it] would be destroyed", a permanent with a regeneration shield that would be destroyed
/// (CR 701.8a: moved from the battlefield to its owner's graveyard). Once another effect has sent it elsewhere, the event is
/// no destruction any more (CR 614.6), and the shield does not apply.
fn regeneration_applies(cx: &Cx, z: &ZoneChange) -> bool {
    z.destroy
        && !z.regenerated
        && !z.shielded
        && z.from.is(ZoneKind::Battlefield)
        && z.to.is(ZoneKind::Graveyard)
        && cx.s().effects.iter().any(|e| e.kind == EffectKind::RegenerationShield && e.affected == z.object)
        && !crate::static_rules::cant_be_regenerated(cx, cx.cards(), z.object)
}

/// CR 122.1c: "if this permanent would be destroyed as the result of an effect, instead remove a shield counter from it": a
/// permanent with a shield counter that an effect that says "destroy" would put into its owner's graveyard (CR 701.8a-b). Not a
/// sacrifice, and not a destruction by lethal damage or deathtouch (state-based actions, CR 704.5g-h): the rulings. Once another
/// effect has sent it elsewhere, the event is no destruction any more (CR 614.6), and the counter does not apply.
fn shield_destroy_applies(cx: &Cx, z: &ZoneChange) -> bool {
    matches!(z.reason, ZoneReason::Destroy | ZoneReason::DestroyNoRegen)
        && !z.regenerated
        && !z.shielded
        && z.from.is(ZoneKind::Battlefield)
        && z.to.is(ZoneKind::Graveyard)
        && cx.s().obj(z.object).counters(CounterKind::Shield) > 0
}

/// CR 122.1c: "if damage would be dealt to this permanent, prevent that damage and remove a shield counter from it": damage
/// to a permanent with a shield counter, or to one whose counter has applied to this damage event already (`DamageEvent::shielded`:
/// one replacement for the simultaneous event, CR 120.4). Unpreventable damage is still dealt and the counter still removed
/// (the rulings).
fn shield_damage_applies(cx: &Cx, d: &DamageEvent) -> Option<ObjectId> {
    let Target::Object(id) = d.target else { return None };
    (d.amount > 0 && live(cx.s(), id) && (d.shielded == Some(id) || cx.s().obj(id).counters(CounterKind::Shield) > 0)).then_some(id)
}

fn leaving_applies(cx: &Cx, z: &ZoneChange) -> bool {
    z.from.is(ZoneKind::Battlefield) && (unearth_applies(cx, z) || finality_applies(cx, z) || regeneration_applies(cx, z) || shield_destroy_applies(cx, z))
}

/// The card whose replacement effects `id` has: `card_of`, but for a permanent about to enter, judged as it would exist on
/// the battlefield (CR 614.12), the card it would have there (a copy's), as whether it would have lost its abilities is
/// (`Query::lost_all_abilities`).
fn source_card(cx: &Cx, id: ObjectId) -> CardId {
    match cx.entering {
        Some(w) if w.object == id => w.chars.card,
        _ => card_of(cx, id),
    }
}

/// The card whose definition a permanent's abilities come from: the card it copies, if it copies one, or the face that is up
/// (CR 712.6c-e: a double-faced permanent with its back face up has only that face's abilities).
fn card_of(cx: &Cx, id: ObjectId) -> CardId {
    cx.cards().current(cx.s().obj(id))
}

/// The definitions `id`'s printed replacement and prevention effects come from (`source_card`), and, for a merged permanent,
/// each of its other components' (CR 702.140e, `CardTable::texts`): a printed effect's index counts through them all, in
/// this order.
fn source_text_ids<'a>(cx: &'a Cx, id: ObjectId) -> impl Iterator<Item = CardId> + 'a {
    let entering = matches!(cx.entering, Some(w) if w.object == id);
    let first = source_card(cx, id);
    let obj = cx.s().obj(id);
    let rest = if entering || obj.copy.is_none() { None } else { Some(cx.cards().texts(cx.s(), obj).skip(1)) };
    std::iter::once(first).chain(rest.into_iter().flatten())
}

/// The cards of `source_text_ids`, each with the link an effect printed on it is asked with (CR 607.1): none for the text the
/// object has, a merged permanent's other component's own (`CardTable::component_link`), so that component's effect reads
/// what its own card exiled or chose.
fn source_texts_linked<'a>(cx: &'a Cx, id: ObjectId) -> impl Iterator<Item = (CardId, Option<Linked>)> + 'a {
    let entering = matches!(cx.entering, Some(w) if w.object == id);
    let first = (source_card(cx, id), None);
    // An object with no copiable values of its own (nearly every one) has no text but its card's: nothing more to walk.
    let rest = if entering || cx.s().obj(id).copy.is_none() { None } else { Some(cx.cards().texts_linked(cx.s(), id).skip(1)) };
    std::iter::once(first).chain(rest.into_iter().flatten())
}

/// A source's printed replacement or prevention effect (`printed_replacements`, `printed_preventions`): its definition, the
/// link it is asked with, and its place in the text of the card it is printed on, the `k`th of that card's of its kind.
#[derive(Clone, Copy)]
struct Printed<T: 'static> {
    def: &'static T,
    by: Option<Linked>,
    card: CardId,
    k: usize,
}

impl<T> Printed<T> {
    /// What it is asked as, of `source` under `controller`: the static ability it is (CR 614.1, 615.1), by its place in its
    /// card's text (`RuleList` `kind`), and its link.
    fn asker(&self, cx: &Cx, source: ObjectId, controller: PlayerId, kind: RuleList) -> Asker {
        Asker::rule(cx.cards(), cx.s(), source, controller, self.by, self.card, kind, self.k)
    }
}

/// `id`'s printed replacement effects (`source_texts`), numbered as `Candidate::index` names them.
fn printed_replacements<'a>(cx: &'a Cx, id: ObjectId) -> impl Iterator<Item = Printed<ReplacementDef>> + 'a {
    source_texts_linked(cx, id)
        .flat_map(|(card, by)| cx.cards().get(card).replacements.iter().enumerate().map(move |(k, def)| Printed { def, by, card, k }))
}

/// `id`'s printed prevention effects, numbered through its definitions as `printed_replacements` are.
fn printed_preventions<'a>(cx: &'a Cx, id: ObjectId) -> impl Iterator<Item = Printed<PreventionDef>> + 'a {
    source_texts_linked(cx, id)
        .flat_map(|(card, by)| cx.cards().get(card).preventions.iter().enumerate().map(move |(k, def)| Printed { def, by, card, k }))
}

fn nothing_applies(_: &dyn Query, _: &Asker, _: &Proposal) -> bool {
    false
}

fn nothing_done(_: &dyn Query, _: &Asker, _: &mut Proposal) {}

fn nothing_prevented(_: &dyn Query, _: &Asker, _: &DamageEvent) -> bool {
    false
}

/// What a printed effect a candidate named is, once its source no longer has it - one of a merged permanent's components
/// whose text an earlier part of the event changed: it applies to nothing and does nothing.
static NO_REPLACEMENT: ReplacementDef = ReplacementDef {
    fixed_mana: None,
    mana_types: None,
    hint: "",
    kind: ReplacementKind::ZoneChange,
    own_everywhere: false,
    applies: nothing_applies,
    apply: nothing_done,
    then: None,
    draws: 0,
    proliferates: 0,
    wins: false,
    damage: None,
    plus: None,
    optional: None,
    in_graveyard: false,
    by_rule: false,
};

static NO_PREVENTION: PreventionDef = PreventionDef { hint: "", applies: nothing_prevented, amount: PreventionAmount::All, then: None };

/// `id`'s printed replacement effect `index` (`printed_replacements`), and the link it is asked with.
fn printed_replacement(cx: &Cx, id: ObjectId, index: u8) -> &'static ReplacementDef {
    printed_replacements(cx, id).nth(index as usize).map_or(&NO_REPLACEMENT, |p| p.def)
}

/// The link `id`'s printed replacement effect `index` is asked with (`printed_replacements`).
fn printed_link(cx: &Cx, id: ObjectId, index: u8) -> Option<Linked> {
    printed_replacements(cx, id).nth(index as usize).and_then(|p| p.by)
}

/// What `id`'s printed replacement effect `index` is asked as under `controller` (`Printed::asker`): None where `id` no longer
/// has it (`NO_REPLACEMENT`, which does nothing).
fn printed_asker(cx: &Cx, id: ObjectId, index: u8, controller: PlayerId) -> Option<Asker> {
    printed_replacements(cx, id).nth(index as usize).map(|p| p.asker(cx, id, controller, RuleList::Replacements))
}

/// `id`'s printed prevention effect `index` (`printed_preventions`).
fn printed_prevention(cx: &Cx, id: ObjectId, index: u8) -> &'static PreventionDef {
    printed_preventions(cx, id).nth(index as usize).map_or(&NO_PREVENTION, |p| p.def)
}

/// What a lasting replacement effect `e` (`EffectKind::Replacement`, `ReplacementRule`) is asked as, of `source`: the effect
/// of its card's `granted_replacements` it is (`static_rules::lasting_instance`). None for any other effect.
fn granted_asker(cx: &Cx, source: ObjectId, e: &ContinuousEffect) -> Option<Asker> {
    let (EffectKind::Replacement { card, index, .. } | EffectKind::ReplacementRule { card, index, .. }) = e.kind else { return None };
    let instance = crate::static_rules::lasting_instance(cx, RuleList::GrantedReplacements, card, usize::from(index));
    Some(Asker::ability(source, e.controller, instance, None))
}

/// What a lasting prevention effect of `card`'s `granted_preventions` (`EffectKind::Prevention`) is asked as.
fn granted_prevention_asker(cx: &Cx, e: &ContinuousEffect, card: CardId, index: u8) -> Asker {
    crate::static_rules::lasting_asker(cx, e, RuleList::GrantedPreventions, card, usize::from(index))
}

/// Whether any effect could apply to an event about `subject`: a permanent with replacements, or the subject's own
/// card, which has some that function from every zone. The guard that keeps the hot path free of replacement work.
pub(crate) fn possible(cx: &Cx, subject: Option<ObjectId>) -> bool {
    if cx.s().commander && subject.is_some_and(|id| cx.s().obj(id).commander) {
        return true;
    }
    // An effect a spell or ability made, which lasts (CR 611.2).
    if cx.s().effects.iter().any(|e| matches!(e.kind, EffectKind::Replacement { .. } | EffectKind::ReplacementRule { .. } | EffectKind::Prevention { .. })) {
        return true;
    }
    let cards = cx.cards();
    if !cards.any_replaces {
        return false;
    }
    subject.is_some_and(|id| cards.replaces[source_card(cx, id).0 as usize])
        || cx.s().battlefield().iter().any(|&id| cards.texts(cx.s(), cx.s().obj(id)).any(|c| cards.replaces[c.0 as usize]))
}

/// The sources of the effects that would apply to `player` paying `amount` life now (CR 119.4, 614.1a): judged on the payment
/// as it would be made, nothing applied. None where nothing would replace it.
pub(crate) fn paying_life_replacers(cx: &Cx, player: PlayerId, amount: u32) -> Vec<ObjectId> {
    let amount = -i32::try_from(amount).unwrap_or(i32::MAX);
    if !possible(cx, None) {
        return Vec::new();
    }
    candidates(cx, &Proposal::LifeChange(LifeChange::paying(player, amount)), &[], None, [None; 8]).into_iter().map(|c| c.source).collect()
}

/// Whether a card in `player`'s graveyard has an ability that replaces their draws there (CR 702.52a: dredge).
fn graveyard_replaces_draws(cx: &Cx, player: PlayerId) -> bool {
    let cards = cx.cards();
    cards.any_replaces
        && cx.s().zone(Zone::graveyard(player)).iter().any(|&id| {
            let card = card_of(cx, id);
            cards.replaces[card.0 as usize] && cards.get(card).replacements.iter().any(|r| r.in_graveyard)
        })
}

/// Whether every draw `player` has left of the instruction under way changes nothing (CR 121.4, 121.6): the library has no
/// cards in it (CR 108.2b: a token there is none), and each effect that would replace the next draw (CR 121.6a), one of the
/// effects not yet applied to the event these draws are part of (`Cx::lineage`, CR 614.5), does nothing but turn it into
/// draws of this same player's, or into none (`only_redraws`) - an unrelated replacement effect in the game does not
/// defeat the stop, only one that applies to this draw does (Hullbreacher, Laboratory Maniac; never dredge, which needs
/// cards in the library, CR 702.52b). Then, with the game
/// otherwise just as it is (nothing those effects do changes it), every draw left and every draw those effects make of it
/// is replaced by more of the same or attempted from the empty library, which draws nothing, triggers nothing (no card
/// is drawn: "whenever you draw a card" and the history's count of cards drawn see none, CR 614.6) and changes nothing
/// once an attempt has been made: the player has attempted to draw from it (CR 704.5b) - or no draw can happen at all
/// (CR 121.2b, 614.17c). Nor does any if one of the effects replaces the draw with nothing (Living Conundrum's "skip that
/// draw", or Laboratory Maniac's "you win the game instead" while the win can't happen - Platinum Angel's "your opponents
/// can't win the game" - which still replaces the draw, the ruling): it applies to every one of those draws in turn until
/// it has replaced it, so none is ever attempted. K "draw two cards instead" make one draw 2^K (CR 614.5); from an empty
/// library all but the first attempt are these, and Mathemagics's 2^X draws from one under Platinum Angel all but the first.
/// Only where those effects are one, or one set of identical effects (`identical_sets`, RX-12): not making a draw skips the
/// questions that would order them at it (CR 616.1), which the owner's ruling lets go unasked between identical effects
/// alone - with different ones (a doubler and the skip) the draws are made and every order asked. Once the game has ended no
/// draw is made at all (CR 104.1, `ops::draw_cards`).
pub fn draws_only_repeat_an_attempt_from_an_empty_library(cx: &Cx, player: PlayerId) -> bool {
    if cx.s().library_top(player).is_some() {
        return false;
    }
    let attempted = cx.s().player(player).drew_from_empty || crate::static_rules::cant_draw(cx, cx.cards(), player, 1);
    // A card in the graveyard whose ability replaces draws (dredge) is judged with the rest, by `candidates`: dredge needs
    // cards in the library to mill (CR 702.52b), so it never replaces a draw from an empty one.
    if !graveyard_replaces_draws(cx, player) && !possible(cx, None) {
        return attempted;
    }
    let draw = Proposal::Draw(CardDraw { player, replaced: false });
    let found = candidates(cx, &draw, &cx.lineage, None, [None; 8]);
    // Not making the draws left skips the questions that order the effects at each of them (CR 616.1). The owner's ruling
    // (2026-11-29, RX-12): identical replacement effects with no choice in them are ordered without asking - the question's
    // own judgment (`identical_sets`), so a draw it would ask nothing at is the only one left unmade. Different effects -
    // Thought Reflection's and Alhammarret's Archive's, a doubler and Living Conundrum's skip - are the player's to order at
    // each draw, so the draws are made and the questions asked.
    if found.len() > 1 && identical_sets(cx, std::slice::from_ref(&draw), &found, &|_, _, _| true).len() > 1 {
        return false;
    }
    let mut skips = false;
    for c in found {
        match only_redraws(cx, &c, &draw) {
            Some(skip) => skips |= skip,
            None => return false,
        }
    }
    attempted || skips
}

/// What an effect that would replace `draw` makes of it, where that is only draws of the same player's: `Some(true)` where
/// it replaces the draw with none (Living Conundrum's, and Laboratory Maniac's `ReplacementDef::wins` while its controller
/// can't win, `ops::can_win`), `Some(false)` where with draws of that player's (Thought Reflection's `ReplacementDef::draws`);
/// `None` where it does anything else or may (a "you may", a `then`, a win that can happen, a lasting effect a spell or
/// ability made, any of the rules' own). A printed effect does nothing to the game but reshape the event (a query) and what
/// its `then`, `draws` and `wins` say.
fn only_redraws(cx: &Cx, c: &Candidate, draw: &Proposal) -> Option<bool> {
    let Proposal::Draw(CardDraw { player, .. }) = *draw else { return None };
    let _others = cx.others_text();
    if c.origin != Origin::Printed {
        return None;
    }
    let def = printed_replacement(cx, c.source, c.index);
    if def.then.is_some() || def.optional.is_some() || printed_controller(cx, c.source, c.index, draw) != player {
        return None;
    }
    // A win that would happen ends the game; one that can't does nothing (`ops::win_game`), and nothing the draws left do
    // changes whether it can.
    if def.wins && crate::ops::can_win(cx, player) {
        return None;
    }
    let asker = printed_asker(cx, c.source, c.index, player)?;
    let mut after = *draw;
    def.reshape(cx, &asker, &mut after);
    match after {
        Proposal::Draw(d) if d.player == player => Some(d.replaced && def.draws == 0),
        _ => None,
    }
}

fn subject_of(proposal: &Proposal) -> Option<ObjectId> {
    match proposal {
        Proposal::ZoneChange(z) => Some(z.object),
        Proposal::Counters(c) => Some(c.object),
        // The permanent tapped for mana. Its own `own_everywhere` effects are looked at where a cost has moved it (a
        // sacrificed Treasure's): no printed card has one of this kind, which would function from its new zone here.
        Proposal::ManaProduction(m) => Some(m.permanent),
        Proposal::Connive(c) => Some(c.creature),
        Proposal::Explore(e) => Some(e.creature),
        Proposal::Untap(u) => Some(u.permanent),
        Proposal::Tap(t) => Some(t.permanent),
        Proposal::CombatDamageAssignment(a) => Some(a.creature),
        Proposal::DrawInstruction(_)
        | Proposal::Draw(_)
        | Proposal::Proliferate(_)
        | Proposal::Mill(_)
        | Proposal::TokenCreation(_)
        | Proposal::PlayerCounters(_)
        | Proposal::LifeChange(_) => None,
        Proposal::Damage(d) => match d.target {
            Target::Object(id) => Some(id),
            _ => None,
        },
    }
}

/// "You" for an effect: its controller; for an effect of the very permanent entering, the player it enters under
/// (CR 110.2a, 614.12).
fn controller_of(cx: &Cx, source: ObjectId, proposal: &Proposal) -> PlayerId {
    match proposal {
        Proposal::ZoneChange(z) if z.object == source => z.controller,
        Proposal::Counters(c) if c.object == source && c.entering => c.controller,
        _ => cx.s().obj(source).controller,
    }
}

/// The player CR 616.1 gives the choice to: whose permanent it is (the player it enters under), or who would draw.
fn affected(cx: &Cx, proposal: &Proposal) -> PlayerId {
    match proposal {
        Proposal::Damage(d) => match d.target {
            Target::Player(p) => p,
            Target::Object(id) => cx.s().obj(id).controller,
            _ => cx.s().turn.active,
        },
        Proposal::ZoneChange(z) => z.controller,
        Proposal::Counters(c) => c.controller,
        Proposal::PlayerCounters(c) => c.player,
        Proposal::DrawInstruction(d) => d.player,
        Proposal::Draw(d) => d.player,
        Proposal::Mill(m) => m.player,
        // Whoever controls the conniving creature (last controlled, CR 701.50b), who is the one that draws and discards.
        Proposal::Connive(c) => cx.s().obj(c.creature).controller,
        // Whoever controls the exploring creature (last controlled, CR 701.44c), who is the one that reveals and decides.
        Proposal::Explore(e) => cx.s().obj(e.creature).controller,
        // The player who would proliferate, the one whose action it is.
        Proposal::Proliferate(p) => p.player,
        Proposal::TokenCreation(t) => t.controller,
        Proposal::LifeChange(l) => l.player,
        // "If multiple replacement effects would modify the mana an ability you control produces, choose one to apply"
        // (Damping Sphere's ruling): the player who tapped the permanent for it.
        Proposal::ManaProduction(m) => m.player,
        Proposal::Untap(u) => u.controller,
        Proposal::Tap(t) => t.controller,
        Proposal::CombatDamageAssignment(a) => a.controller,
    }
}

/// Every effect that applies to the event and has not been applied to it yet (CR 614.5), in a deterministic order:
/// by source, then by the order the card lists them.
fn candidates(cx: &Cx, proposal: &Proposal, applied: &[Applied], entry: Option<&Entering>, commander_declined_to: [Option<Zone>; 8]) -> Vec<Candidate> {
    let mut found = candidates_for(cx, proposal, applied, entry, commander_declined_to, &|_| Some(*proposal));
    // The card components of a merged permanent that is a token, moved as cards (`ops::move_together`): only an effect that
    // applies to a "card" put into a zone without also including tokens moves them (CR 731.3e). One that applies to the
    // permanent's move applies to it, and so to all its components (CR 731.3d) - never a second time, to them alone.
    if let Proposal::ZoneChange(z) = *proposal
        && z.is_card
        && !found.is_empty()
        && cx.s().obj(z.object).token
    {
        let permanent = Proposal::ZoneChange(ZoneChange { is_card: false, ..z });
        let its = candidates_for(cx, &permanent, applied, entry, commander_declined_to, &|_| Some(permanent));
        found.retain(|c| !its.contains(c));
    }
    found
}

/// Formation may retain independent replacement histories within one source/recipient event (CR 614.5, 700.1).
/// Each effect is tested against exactly the quantity whose lineage still permits that effect. Other proposal kinds
/// use the original proposal unchanged; availability, source text, redirection legality and candidate order stay here.
fn candidates_for(cx: &Cx, proposal: &Proposal, applied: &[Applied], entry: Option<&Entering>, commander_declined_to: [Option<Zone>; 8], select: &dyn Fn(Applied) -> Option<Proposal>) -> Vec<Candidate> {
    // Each effect's own text, its source's now (`Cx::own_text`).
    let _others = cx.others_text();
    // Damage that has been prevented in full is no event any more: nothing is left to replace (CR 615.1); nor is a draw that
    // an effect has replaced, which never happens (CR 614.6).
    if let Proposal::Damage(d) = proposal
        && d.amount == 0
    {
        return Vec::new();
    }
    if let Proposal::Draw(d) = proposal
        && d.replaced
    {
        return Vec::new();
    }
    // Nor is a proliferate an effect has replaced (CR 614.6): the proliferates it makes instead are events of their own.
    if let Proposal::Proliferate(p) = proposal
        && p.replaced
    {
        return Vec::new();
    }
    // Nor is an untap an effect has replaced with something else (CR 614.6).
    if let Proposal::Untap(u) = proposal
        && !u.untaps
    {
        return Vec::new();
    }
    // Nor is a move a regeneration shield, a shield counter or another replacement effect replaced by nothing (CR 614.6).
    if let Proposal::ZoneChange(z) = proposal
        && (z.regenerated || z.shielded || z.replaced)
    {
        return Vec::new();
    }
    let cards = cx.cards();
    let kind = proposal.kind();
    let subject = subject_of(proposal);
    // Damage a prevention effect may prevent (CR 615.12): where it can't be, none of them applies.
    let preventable = match proposal {
        Proposal::Damage(d) => crate::ops::damage_can_be_prevented(cx, d.source, d.target, d.combat),
        _ => false,
    };
    let mut found = Vec::new();
    // Where the object is: on the battlefield (`Field`), its own card elsewhere (`Own`), or a card in a graveyard whose
    // abilities function there (`Graveyard`, CR 702.52a).
    #[derive(PartialEq)]
    enum At {
        Field,
        Own,
        Graveyard,
    }
    let mut consider = |id: ObjectId, at: At| {
        // A permanent about to enter is judged as it would exist on the battlefield (CR 614.12): the card its replacements
        // of its own are read from is the one it would have there (a copy's), as its abilities are whether it would have
        // lost them (`Query::lost_all_abilities`).
        // A permanent that has lost all its abilities has no replacement effects (CR 613.1f).
        if !source_text_ids(cx, id).any(|c| cards.replaces[c.0 as usize]) || cx.lost_all_abilities(id) {
            return;
        }
        // "You" for an ability of a card in a graveyard is its owner (CR 108.4a: it has no controller).
        let controller = if at == At::Graveyard { cx.s().obj(id).owner } else { controller_of(cx, id, proposal) };
        for (index, printed) in printed_replacements(cx, id).enumerate() {
            let (index, def) = (index as u8, printed.def);
            let functions = match at {
                At::Field => !def.in_graveyard,
                At::Own => def.own_everywhere,
                At::Graveyard => def.in_graveyard,
            };
            if def.kind != kind || !functions || applied.contains(&(id, index, Origin::Printed)) {
                continue;
            }
            let Some(selected) = select((id, index, Origin::Printed)) else { continue };
            let asker = printed.asker(cx, id, controller, RuleList::Replacements);
            if def.applies_to(cx, &asker, &selected)
                && valid_redirection(cx, &selected, |after| def.reshape(cx, &asker, after))
            {
                found.push(Candidate { source: id, index, origin: Origin::Printed });
            }
        }
        // Its static abilities' prevention effects function only while it is on the battlefield (CR 604.1). Damage that can't
        // be prevented meets only those with more to do, which still applies (CR 615.12).
        if let Proposal::Damage(_) = proposal
            && at == At::Field
        {
            for (index, printed) in printed_preventions(cx, id).enumerate() {
                let (index, def) = (index as u8, printed.def);
                // One that uses up a counter for each 1 damage has one left for this damage.
                let spends = match def.amount {
                    PreventionAmount::CounterForEach(kind) => Some(counters_left(cx, id, kind) > 0),
                    _ => None,
                };
                if spends.unwrap_or(preventable || def.then.is_some())
                    && !applied.contains(&(id, index, Origin::Prevention))
                    && let Some(Proposal::Damage(selected)) = select((id, index, Origin::Prevention))
                    && (def.applies)(cx, &printed.asker(cx, id, controller, RuleList::Preventions), &selected) {
                    found.push(Candidate { source: id, index, origin: Origin::Prevention });
                }
            }
        }
    };
    for &id in cx.s().battlefield() {
        if live(cx.s(), id) {
            consider(id, At::Field);
        }
    }
    // The subject's own effects that function in every zone (CR 113.6b), when it is not on the battlefield already.
    if let Some(id) = subject
        && !cx.s().obj(id).zone.is(ZoneKind::Battlefield)
    {
        consider(id, At::Own);
    }
    // The drawing player's graveyard, whose cards' dredge replaces their draws (CR 702.52a).
    if let Proposal::Draw(d) = proposal
        && graveyard_replaces_draws(cx, d.player)
    {
        for &id in cx.s().zone(Zone::graveyard(d.player)) {
            consider(id, At::Graveyard);
        }
    }
    // The replacement effects spells and abilities made, still lasting (CR 611.2): one about an object ends with it.
    for e in &cx.s().effects {
        // One about a source of damage, of damage to whom it names (`to`), outlives that source (CR 609.7a).
        let (card, index, outlives, to) = match e.kind {
            EffectKind::Replacement { card, index, to, .. } => (card, index, to != Target::None, to),
            EffectKind::ReplacementRule { card, index, .. } => (card, index, true, Target::None),
            // A prevention effect a spell or ability made (CR 615.3): of damage to whom it names, if it names anyone, and of
            // the damage its definition describes. One about an object ends with it (CR 400.7).
            EffectKind::Prevention { card, index, to, .. } => {
                if let Proposal::Damage(d) = proposal
                    && preventable
                    && (to == Target::None || to == d.target)
                    && (to.object().is_none() || live(cx.s(), e.affected))
                    && !applied.contains(&(e.source, index, Origin::GrantedPrevention(e.timestamp)))
                {
                    let def = &cards.get(card).granted_preventions[index as usize];
                    let asker = granted_prevention_asker(cx, &e, card, index);
                    let reads = WithWords::effect(cx, &e);
                    if let Some(Proposal::Damage(selected)) = select((e.source, index, Origin::GrantedPrevention(e.timestamp)))
                        && (def.applies)(&reads, &asker, e.affected, &selected) {
                        found.push(Candidate { source: e.source, index, origin: Origin::GrantedPrevention(e.timestamp) });
                    }
                }
                continue;
            }
            _ => continue,
        };
        if !outlives && !live(cx.s(), e.affected) {
            continue;
        }
        let def = &cards.get(card).granted_replacements[index as usize];
        if def.kind != kind || applied.contains(&(e.source, index, Origin::Granted(e.timestamp))) {
            continue;
        }
        let asker = crate::static_rules::lasting_asker(cx, &e, RuleList::GrantedReplacements, card, usize::from(index));
        let reads = WithWords::effect(cx, &e);
        let Some(selected) = select((e.source, index, Origin::Granted(e.timestamp))) else { continue };
        // Damage to whom it names, as the effects applied so far have left it (CR 616.1f).
        if to != Target::None && !matches!(selected, Proposal::Damage(d) if d.target == to) {
            continue;
        }
        if (def.applies)(&reads, &asker, e.affected, &selected)
            && valid_redirection(cx, &selected, |after| (def.apply)(&reads, &asker, e.affected, after))
        {
            // An optional partial redirect cannot be offered when its destination has left (CR 614.9).
            // Preview only this combination; `apply_granted` checks the same components when applying it.
            if let (Some(_), Some(damage), Proposal::Damage(before)) = (def.optional, def.damage, selected) {
                let mut after = selected;
                (def.apply)(&reads, &asker, e.affected, &mut after);
                normalize(&mut after);
                if let Proposal::Damage(after) = after {
                    let components = damage(&reads, &asker, e.affected, &before, &after);
                    if !valid_damage_components(cx, &selected, &components) { continue; }
                }
            }
            found.push(Candidate { source: e.source, index, origin: Origin::Granted(e.timestamp) });
        }
    }
    found.sort_by_key(|c| (c.source, c.index, c.origin));
    // The entering permanent's own replacements still to apply (CR 614.12), ordered with the rest (CR 616.1), while it still
    // enters - judged as it would exist with those applied so far, which may have taken its abilities (CR 613.1f). Offered
    // first, as they were printed on it.
    if let (Some(e), Proposal::ZoneChange(z)) = (entry, proposal)
        && z.object == e.object
        && z.to.is(ZoneKind::Battlefield)
        && !cx.entering.is_some_and(|w| w.object == e.object && w.lost)
    {
        let own = e.own.map(|card| Candidate { source: e.object, index: 0, origin: Origin::Enters(card) });
        let after_own = usize::from(own.is_some());
        found.splice(0..0, own);
        // An instance of riot it would have and that has not applied yet (CR 702.136b), judged as it would exist with those
        // applied so far (CR 616.1f): one its own "as this enters" gives it applies after that one. Offered after its own.
        if let Some(w) = cx.entering.filter(|w| w.object == e.object) {
            let applied_riot = applied.iter().filter(|&&(source, _, origin)| source == e.object && origin == Origin::Riot).count();
            if usize::from(w.chars.riot) > applied_riot {
                found.insert(after_own, Candidate { source: e.object, index: 0, origin: Origin::Riot });
            }
        }
    }
    // The counters the effect putting it onto the battlefield gives it if it's one of what that effect names (CR 614.1c,
    // `Entering::counters_if`), ordered with the rest (CR 616.1): offered while, as it would exist with those applied so far
    // (CR 614.12, 616.1f), it would get some - a copy effect it enters with already over it (CR 616.1c). Not an ability of
    // its own, so one it would have lost its abilities there still has it.
    if let (Some(e), Proposal::ZoneChange(z)) = (entry, proposal)
        && z.object == e.object
        && z.to.is(ZoneKind::Battlefield)
        && let Some(counters) = e.counters_if
        && let Some(w) = cx.entering.filter(|w| w.object == e.object)
        && counters.counters(&w.chars).iter().any(|&n| n > 0)
    {
        found.push(Candidate { source: e.object, index: 0, origin: Origin::CountersIf });
    }
    // The counters it enters with because of what it is (CR 306.5b, 310.4b, 715.3a), ordered with the rest (CR 616.1): offered
    // while, as it would exist with those applied so far (CR 614.12, 616.1f), it has the ability that gives them. Offered first,
    // as that is the order its controller almost always wants: one that makes it something else takes them.
    if let (Some(e), Proposal::ZoneChange(z)) = (entry, proposal)
        && z.object == e.object
        && z.to.is(ZoneKind::Battlefield)
        && !applied.contains(&(e.object, 0, Origin::Intrinsic))
        && let Some(w) = cx.entering.filter(|w| w.object == e.object)
        && crate::ops::intrinsic_counters(cx, &w.entering, Some(&w.chars)).iter().any(|&n| n > 0)
    {
        found.insert(0, Candidate { source: e.object, index: 0, origin: Origin::Intrinsic });
    }
    // The discarded card's own madness (CR 702.35a), ordered with the rest (CR 616.1). It is offered first, as the
    // order its owner almost always wants: declining the cast still puts the card into the graveyard, where the other
    // effects meet it again. A player or bot who takes the first offer keeps the madness.
    if let Proposal::ZoneChange(z) = proposal
        && !applied.contains(&(z.object, 0, Origin::Madness))
        && madness_applies(cx, z)
    {
        found.insert(0, Candidate { source: z.object, index: 0, origin: Origin::Madness });
    }
    // A spell's own replacements of its leaving the stack (CR 702.34a, 614.1a), ordered with the rest (CR 616.1): of the spell
    // itself, which is what the player ordering them is shown. Offered first, as the order its controller almost always wants.
    if let Proposal::ZoneChange(z) = proposal {
        if cx.s().commander && (z.to.is(ZoneKind::Hand) || z.to.is(ZoneKind::Library)) {
            for (index, (identity, _)) in commander_components(cx, z.object).into_iter().enumerate().take(8) {
                if commander_declined_to[index] != Some(z.to)
                    && !z.commander_components.contains(&identity)
                {
                    found.insert(0, Candidate { source: z.object, index: index as u8, origin: Origin::Commander });
                }
            }
        }
        // The counterspell's "instead of into that player's graveyard" (CR 614.1a), of the spell itself, offered after the
        // spell's own.
        if !applied.contains(&(z.object, 0, Origin::CounteredTo)) && countered_to_applies(z) {
            found.insert(0, Candidate { source: z.object, index: 0, origin: Origin::CounteredTo });
        }
        // Each "exile it instead" its own (CR 616.1): Goliath Daydreamer's and Lilah's on one spell are both offered.
        for (index, &e) in ExileInsteads::ALL.iter().enumerate().rev() {
            if !applied.contains(&(z.object, index as u8, Origin::ExileInstead)) && exile_instead_applies(cx, z, e) {
                found.insert(0, Candidate { source: z.object, index: index as u8, origin: Origin::ExileInstead });
            }
        }
        if !applied.contains(&(z.object, 0, Origin::Flashback)) && flashback_applies(z) {
            found.insert(0, Candidate { source: z.object, index: 0, origin: Origin::Flashback });
        }
        // The rules' own for how it was cast, as it resolves (CR 716.3d, 721.3d, 702.88a), and for a permanent leaving the
        // battlefield (CR 702.84a, 122.1h, 701.19a): of the object itself, offered first.
        let own = [
            (resolving_to_graveyard(z) && z.adventure, Origin::Adventure),
            (resolving_to_graveyard(z) && z.omen, Origin::Omen),
            (resolving_to_graveyard(z) && z.rebound, Origin::Rebound),
            (unearth_applies(cx, z), Origin::Unearth),
            (finality_applies(cx, z), Origin::Finality),
            (regeneration_applies(cx, z), Origin::Regeneration),
            (shield_destroy_applies(cx, z), Origin::ShieldCounter),
        ];
        for (applies, origin) in own {
            if applies && !applied.contains(&(z.object, 0, origin)) {
                found.insert(0, Candidate { source: z.object, index: 0, origin });
            }
        }
    }
    // A permission's "each land played this way enters tapped" (CR 614.1d), ordered with the rest (CR 616.1): it is of the
    // land itself, which is what the player ordering them is shown.
    if let Proposal::ZoneChange(z) = proposal
        && !applied.contains(&(z.object, 0, Origin::PlayedTapped))
        && played_tapped_applies(cx, z)
    {
        found.push(Candidate { source: z.object, index: 0, origin: Origin::PlayedTapped });
    }
    // A shield counter of the permanent the damage would now be dealt to (CR 122.1c), ordered with the effects that would change
    // it (CR 616.1): of the permanent itself, which is what the player ordering them is shown.
    if let Proposal::Damage(d) = proposal
        && let Some(id) = shield_damage_applies(cx, d)
        && !applied.contains(&(id, 0, Origin::ShieldCounter))
        && select((id, 0, Origin::ShieldCounter)).is_some()
    {
        found.insert(0, Candidate { source: id, index: 0, origin: Origin::ShieldCounter });
    }
    // Protection of whoever the damage would now be dealt to (CR 702.16e), ordered with the effects that would change it
    // (CR 616.1): prevented first, nothing is redirected; redirected first, it is judged again at its new recipient. It is
    // offered first, as the order the protected player almost always wants. Only asked about where some other effect
    // applies too: alone, `ops::deal_damage_with` prevents the damage itself.
    if let Proposal::Damage(d) = proposal
        && !found.is_empty()
        && let Some(by) = crate::ops::protection_prevents(cx, d.source, d.target, d.combat)
        && !applied.contains(&(by, 0, Origin::Protection))
        && select((by, 0, Origin::Protection)).is_some()
    {
        found.insert(0, Candidate { source: by, index: 0, origin: Origin::Protection });
    }
    // Stun counters' replacement of the untap (CR 122.1d), ordered with the effects that would change it (CR 616.1): of the
    // permanent itself, which is what the player ordering them is shown.
    if let Proposal::Untap(u) = proposal
        && !applied.contains(&(u.permanent, 0, Origin::Stun))
        && cx.s().obj(u.permanent).counters(CounterKind::Stun) > 0
    {
        found.insert(0, Candidate { source: u.permanent, index: 0, origin: Origin::Stun });
    }
    // A card discarded to pay a cost that specifies a characteristic of it can't pay it from a hidden zone it was put into
    // unrevealed (CR 701.9c): an effect that would put it there is not offered, and it goes where the others leave it.
    if let Proposal::ZoneChange(z) = proposal
        && z.pays_characteristic
    {
        found.retain(|c| {
            let mut after = *proposal;
            reshape(cx, c, &mut after);
            !matches!(after, Proposal::ZoneChange(a) if matches!(a.to.kind(), ZoneKind::Hand | ZoneKind::Library) && !a.reveal)
        });
    }
    found
}

/// The physical commander cards among a permanent's components, in component order. Replacement choices index this
/// filtered list, so any number of ordinary components before them cannot hide a commander from the replacement queue.
fn commander_components(cx: &Cx, object: ObjectId) -> Vec<(ObjectId, bool)> {
    match crate::merge::components(cx, object) {
        Some(parts) => parts.into_iter().filter_map(|part| part.commander_id.map(|id| (id, part.top))).collect(),
        None => cx.s().obj(object).commander_id.map(|id| vec![(id, true)]).unwrap_or_default(),
    }
}

/// The lasting replacement effect a spell or ability made (CR 611.2) that has this timestamp, with its definition: one of
/// the `granted_replacements` of the card the effect names, whatever its source has become since.
fn granted<'a>(cx: &'a Cx, timestamp: u32) -> Option<(&'a ContinuousEffect, &'static GrantedReplacementDef)> {
    let e = cx.s().effects.iter().find(|e| e.timestamp == timestamp)?;
    let (EffectKind::Replacement { card, index, .. } | EffectKind::ReplacementRule { card, index, .. }) = e.kind else { return None };
    Some((e, &cx.cards().get(card).granted_replacements[index as usize]))
}

/// The card among `id`'s definitions (`source_text_ids`) whose printed effect is number `index`, each definition holding
/// `count` of them: what `printed_replacement` and `printed_prevention` number through.
fn printed_card(cx: &Cx, id: ObjectId, index: u8, count: fn(&CardDef) -> usize) -> Option<CardId> {
    let mut left = usize::from(index);
    for card in source_text_ids(cx, id) {
        let n = count(cx.cards().get(card));
        if left < n {
            return Some(card);
        }
        left -= n;
    }
    None
}

/// The card and the words of the text an effect's hint is written in, as the effect reads them (CR 612.1,
/// `RequestKind::ChooseReplacement::hint_words`): a static ability's, its source's words, in the card whose text has it;
/// a resolved effect's, the words it was made with (CR 611.2c), in its card; an entering permanent's own, its words. None
/// for a hint in a rule's own words - the core's, and a keyword's (`ReplacementDef::by_rule`).
fn hint_text(cx: &Cx, c: &Candidate) -> Option<(CardId, Words)> {
    match c.origin {
        Origin::Printed if !printed_replacement(cx, c.source, c.index).by_rule => {
            Some((printed_card(cx, c.source, c.index, |d| d.replacements.len())?, Query::words(cx, c.source)))
        }
        Origin::Prevention => Some((printed_card(cx, c.source, c.index, |d| d.preventions.len())?, Query::words(cx, c.source))),
        Origin::Granted(timestamp) | Origin::GrantedPrevention(timestamp) => {
            let e = cx.s().effects.iter().find(|e| e.timestamp == timestamp)?;
            match e.kind {
                EffectKind::Replacement { card, .. } | EffectKind::ReplacementRule { card, .. } | EffectKind::Prevention { card, .. } => {
                    Some((card, e.words))
                }
                _ => None,
            }
        }
        Origin::Enters(card) => Some((card, Query::words(cx, c.source))),
        _ => None,
    }
}

/// What an effect says it does, for the player who orders several (CR 616.1).
fn hint_of(cx: &Cx, proposal: &Proposal, c: &Candidate) -> &'static str {
    match c.origin {
        Origin::Printed => printed_replacement(cx, c.source, c.index).hint,
        Origin::Granted(timestamp) => granted(cx, timestamp).map_or("", |(_, def)| def.hint),
        Origin::Madness => MADNESS_HINT,
        Origin::Commander => "put this commander into the command zone instead",
        Origin::Flashback => FLASHBACK_HINT,
        Origin::ExileInstead => match ExileInsteads::ALL.get(c.index as usize) {
            Some(ExileInstead::Dream) => DREAM_EXILE_HINT,
            Some(ExileInstead::Plot) => PLOT_EXILE_HINT,
            Some(ExileInstead::BottomOfLibrary) => BOTTOM_OF_LIBRARY_HINT,
            _ => EXILE_INSTEAD_HINT,
        },
        Origin::CounteredTo => countered_to_hint(match proposal {
            Proposal::ZoneChange(z) => z.countered_to,
            _ => None,
        }),
        Origin::Adventure => ADVENTURE_HINT,
        Origin::Omen => OMEN_HINT,
        Origin::Rebound => REBOUND_HINT,
        Origin::Unearth => UNEARTH_HINT,
        Origin::Finality => FINALITY_HINT,
        Origin::Regeneration => REGENERATION_HINT,
        Origin::ShieldCounter if matches!(proposal, Proposal::Damage(_)) => SHIELD_DAMAGE_HINT,
        Origin::ShieldCounter => SHIELD_DESTROY_HINT,
        Origin::Protection => PROTECTION_HINT,
        Origin::Prevention => printed_prevention(cx, c.source, c.index).hint,
        Origin::GrantedPrevention(timestamp) => match cx.s().effects.iter().find(|e| e.timestamp == timestamp).map(|e| e.kind) {
            Some(EffectKind::Prevention { card, index, .. }) => cx.cards().get(card).granted_preventions[index as usize].hint,
            _ => "",
        },
        Origin::PlayedTapped => PLAYED_TAPPED_HINT,
        Origin::Enters(card) => enters_hint(cx.cards().get(card)),
        Origin::Riot => RIOT_HINT,
        Origin::CountersIf => COUNTERS_IF_HINT,
        Origin::Intrinsic => cx.entering.map_or("", |w| intrinsic_hint(cx.card(crate::ops::entering_card(cx, &w.entering)))),
        Origin::Stun => STUN_HINT,
    }
}

/// Whether the effect prevents all the damage it applies to, uses nothing up and does nothing else: a static ability's
/// prevention of all of it, protection's, or a resolved effect that prevents all of it. Which of several such effects applies
/// first changes nothing but which one is recorded as having prevented it, so the affected player is not asked to order only
/// these (CR 616.1). One with more to do (CR 615.5) does it only if it is the one to prevent the damage.
fn prevents_all(cx: &Cx, c: &Candidate) -> bool {
    match c.origin {
        Origin::Protection => true,
        Origin::Prevention => {
            let def = printed_prevention(cx, c.source, c.index);
            matches!(def.amount, PreventionAmount::All) && def.then.is_none()
        }
        Origin::GrantedPrevention(timestamp) => cx.s().effects.iter().any(|e| {
            e.timestamp == timestamp
                && matches!(e.kind, EffectKind::Prevention { card, index, shield: Shield::All, .. }
                    if cx.cards().get(card).granted_preventions[index as usize].then.is_none()
                        && !cx.cards().get(card).granted_preventions[index as usize].gain_prevented
                        && cx.cards().get(card).granted_preventions[index as usize].portion.is_none())
        }),
        _ => false,
    }
}

/// What a printed replacement effect would make of the event, as `apply_printed` and `apply_each` would leave it, where it is
/// one that may be stacked with copies of itself without asking (`identical_sets`, RX-12): the effect of a static ability
/// of a permanent on the battlefield that does nothing but reshape the event and what its definition says it does as it
/// applies - no "you may" (`optional`), no choice of mana (`mana_types`), no card code run on the game as it applies or
/// after (`then`), no damage or tokens added beside the event (`damage`, `plus`), not functioning from a
/// graveyard - and whose source is not what the event is about (nor the permanent entering), so the effect cannot be
/// telling itself from its copies by the event. Its controller's draws ("draw two cards instead", `draws`), proliferates
/// ("proliferate twice instead", `proliferates`, about the event's own source) and win ("you win the game instead", `wins`),
/// made as it applies, depend on nothing but its definition, that controller and the event, which the effects of one set
/// share (`same_effect`). `None` for any other.
fn stackable_probe(cx: &Cx, parts: &[Proposal], c: Candidate) -> Option<Vec<Proposal>> {
    if c.origin != Origin::Printed
        || !cx.s().obj(c.source).zone.is(ZoneKind::Battlefield)
        || cx.entering.is_some_and(|w| w.object == c.source)
        || parts.iter().any(|p| subject_of(p) == Some(c.source))
    {
        return None;
    }
    let def = printed_replacement(cx, c.source, c.index);
    if def.optional.is_some() || def.mana_types.is_some() || def.then.is_some()
        || def.damage.is_some() || def.plus.is_some() || def.in_graveyard
    {
        return None;
    }
    let asker = printed_asker(cx, c.source, c.index, printed_controller(cx, c.source, c.index, &parts[0]))?;
    let mut out = Vec::with_capacity(parts.len());
    for &before in parts {
        let mut after = before;
        def.reshape(cx, &asker, &mut after);
        normalize(&mut after);
        // A redirection that can't be (CR 614.9) is the effect doing nothing: not one to stack unasked.
        if !valid_redirection(cx, &before, |p| *p = after) {
            return None;
        }
        note_counters_by(&before, &mut after, asker.controller);
        note_put_by(&before, &mut after, asker.controller);
        drop_replaced_arrival(&before, &mut after);
        note_sent_by(&before, &mut after, c.source);
        out.push(after);
    }
    Some(out)
}

/// Whether two printed replacement effects that may each be stacked unasked (`stackable_probe`) are the same effect, told
/// apart by nothing that effect can read (RX-12): the same ability (the same index through the same texts, so the same
/// definition, and asked with the same link, CR 607.1), with the same "you" (CR 109.5), of sources alike in every
/// characteristic (CR 613), in the words their text has (CR 612) and in everything else the permanents carry - counters,
/// choices made as they entered, the X and costs they were cast with, damage, tapped, attachments, designations - but what
/// only tells two objects apart: which object it is, its timestamp, whether it is a card or a token and what it copies
/// (its characteristics and its text are compared instead), when it came under its controller's control (summoning
/// sickness, CR 302.6) and the mana spent to cast it. Nor is anything of the sources kept outside their rows compared:
/// whether they are attacking or blocking, what is attached to them or exiled with them, the history of them. No
/// replacement effect `stackable_probe` lets through reads any of those of its own source; one that comes to must be told
/// apart here.
fn same_effect(cx: &Cx, parts: &[Proposal], a: Candidate, b: Candidate) -> bool {
    if a.index != b.index
        || !source_text_ids(cx, a.source).eq(source_text_ids(cx, b.source))
        || printed_link(cx, a.source, a.index) != printed_link(cx, b.source, b.index)
        || printed_controller(cx, a.source, a.index, &parts[0]) != printed_controller(cx, b.source, b.index, &parts[0])
    {
        return false;
    }
    let (x, mut y) = (*cx.s().obj(a.source), *cx.s().obj(b.source));
    y.card = x.card;
    y.copy = x.copy;
    y.token = x.token;
    y.timestamp = x.timestamp;
    y.controlled_since = x.controlled_since;
    y.spent = x.spent;
    x == y && cx.chars(a.source) == cx.chars(b.source) && cx.words(a.source) == cx.words(b.source)
}

/// The applicable effects as the affected player chooses among them (CR 616.1), each set of identical ones one choice
/// (RX-12, the owner's ruling of 2026-11-29, #3448): effects that are the same effect (`same_effect`), stack unasked
/// (`stackable_probe`), and make the same of the event as it now is - with whatever else the caller's event needs them to
/// share (`alike`): the same parts of it to apply to. Swapping any two of a set, in any order with anything else, changes
/// nothing any player can see, so which of them applies first is not asked; once one has applied the rest are judged again
/// (CR 616.1f). Each set as its first member's index in `found` and how many it holds, in `found`'s order. Asked only of
/// two or more effects.
fn identical_sets(cx: &Cx, parts: &[Proposal], found: &[Candidate], alike: &dyn Fn(&Cx, Candidate, Candidate) -> bool) -> Vec<(usize, usize)> {
    let mut sets: Vec<(usize, usize, Option<Vec<Proposal>>)> = Vec::new();
    for (i, &c) in found.iter().enumerate() {
        let probe = stackable_probe(cx, parts, c);
        if probe.is_some()
            && let Some(set) = sets.iter_mut().find(|(first, _, made)| *made == probe && alike(cx, found[*first], c) && same_effect(cx, parts, found[*first], c))
        {
            set.1 += 1;
            continue;
        }
        sets.push((i, 1, probe));
    }
    sets.into_iter().map(|(first, n, _)| (first, n)).collect()
}

/// Whether it can make a difference where the intrinsic counters of the entering permanent (`intrinsic`, `Origin::Intrinsic`)
/// come among `others`, the other effects that apply to its entry now (CR 616.1). It can't where they and each of the others make
/// the same of it in either order, and so do each of the others and one that applies only once it has them (Deanna Troi's, of a
/// Kaito they make a creature): then every order with them before one of `others` has the outcome of one with them after it, and
/// they can wait. Judged again at each step (CR 616.1f). What can't be told without doing it (`outcomes`) is taken to make one.
fn intrinsic_order_matters(cx: &mut Cx, entry: Entry, applied: &[Applied], intrinsic: Candidate, others: &[Candidate], declined: &[Option<Zone>; 8]) -> bool {
    let differs = |cx: &mut Cx, one: &[Candidate], other: &[Candidate]| {
        let made = in_turn(cx, entry, applied, one, declined);
        made.is_none() || made != in_turn(cx, entry, applied, other, declined)
    };
    others.iter().any(|&c| differs(cx, &[intrinsic, c], &[c, intrinsic]))
        || applying_after(cx, entry, applied, intrinsic, others, declined)
            .into_iter()
            .any(|new| others.iter().any(|&c| differs(cx, &[intrinsic, new, c], &[intrinsic, c, new])))
}

/// An entry as the effects applied so far have made it: the zone change, and the rest of how it enters.
type Entry = (ZoneChange, Entering);

/// The permanent `entry` describes, judged as it would exist on the battlefield (CR 614.12), where it still enters.
fn judge(cx: &mut Cx, (z, e): &Entry) {
    cx.entering = None;
    if z.to.is(ZoneKind::Battlefield) {
        let mut entering = Entering { controller: z.controller, tapped: z.tapped, ..*e };
        crate::ops::add_counters(&mut entering, &z.counters);
        cx.entering = Some(crate::ops::WouldExist { given: z.counters, ..crate::ops::as_it_would_exist(cx, &entering) });
    }
}

/// The effects that apply to `entry` once `first` has, and are none of `others`.
fn applying_after(cx: &mut Cx, entry: Entry, applied: &[Applied], first: Candidate, others: &[Candidate], declined: &[Option<Zone>; 8]) -> Vec<Candidate> {
    let now = cx.entering;
    let mut found = Vec::new();
    let mut applied = applied.to_vec();
    applied.push((first.source, first.index, first.origin));
    for made in outcomes(cx, &entry, first).unwrap_or_default() {
        judge(cx, &made);
        found.extend(candidates(cx, &Proposal::ZoneChange(made.0), &applied, Some(&made.1), *declined).into_iter().filter(|c| !others.contains(c)));
    }
    cx.entering = now;
    found
}

/// What `effects`, applied one after another, could make of `entry`, each where it still applies to what the ones before it made
/// of it (CR 616.1f): nothing is asked and nothing is done. `None` where that can't be told without doing it.
fn in_turn(cx: &mut Cx, entry: Entry, applied: &[Applied], effects: &[Candidate], declined: &[Option<Zone>; 8]) -> Option<Vec<Entry>> {
    let now = cx.entering;
    let mut applied = applied.to_vec();
    let mut made = Some(vec![entry]);
    for &c in effects {
        let mut next = Some(Vec::new());
        for entry in made.unwrap_or_default() {
            judge(cx, &entry);
            let applies = candidates(cx, &Proposal::ZoneChange(entry.0), &applied, Some(&entry.1), *declined).contains(&c);
            match if applies { outcomes(cx, &entry, c) } else { Some(vec![entry]) } {
                Some(more) => next.iter_mut().for_each(|all| all.extend(&more)),
                None => next = None,
            }
        }
        made = next;
        if made.is_none() {
            break;
        }
        applied.push((c.source, c.index, c.origin));
    }
    cx.entering = now;
    // Sent elsewhere, nothing of how it would have entered is left.
    made.map(|all| all.into_iter().map(|(z, e)| (z, if z.to.is(ZoneKind::Battlefield) { e } else { entry.1 })).collect())
}

/// What the effect `c` could make of an entry, judged already (`Cx::entering`), with nothing asked and nothing done: one outcome,
/// or one for each choice it has (riot's). `None` where that can't be told without doing it: an effect with more to do to the
/// game, or an "as this enters" of its own that could decide what it is.
fn outcomes(cx: &mut Cx, (z, e): &Entry, c: Candidate) -> Option<Vec<Entry>> {
    let mut entry = *e;
    let before = Proposal::ZoneChange(*z);
    let mut after = before;
    let mut optional = false;
    match c.origin {
        Origin::Intrinsic => {
            let would = cx.entering?;
            let counts = crate::ops::intrinsic_counters(cx, &would.entering, Some(&would.chars));
            crate::ops::add_counters(&mut entry, &counts);
        }
        Origin::Printed => {
            let def = printed_replacement(cx, c.source, c.index);
            if def.then.is_some() {
                return None;
            }
            optional = def.optional.is_some();
            let controller = printed_controller(cx, c.source, c.index, &before);
            let asker = printed_asker(cx, c.source, c.index, controller)?;
            def.reshape(cx, &asker, &mut after);
        }
        Origin::Granted(timestamp) => {
            let (effect, def) = granted(cx, timestamp)?;
            if def.then.is_some() {
                return None;
            }
            optional = def.optional.is_some();
            let asker = granted_asker(cx, c.source, effect)?;
            (def.apply)(&WithWords::effect(cx, effect), &asker, effect.affected, &mut after);
        }
        Origin::CountersIf => {
            let counters = entry.counters_if.take()?;
            crate::ops::add_counters(&mut entry, &counters.counters(&cx.entering?.chars));
        }
        Origin::Riot => {
            let mut counter = entry;
            counter.counters[CounterKind::PlusOne as usize] += 1;
            entry.riot_haste = true;
            return Some(vec![(*z, counter), (*z, entry)]);
        }
        Origin::PlayedTapped => return Some(vec![(ZoneChange { tapped: true, ..*z }, entry)]),
        // Its own changes only how it enters (Tibalt's emblem, a battle's "enters tapped"), the same whatever counters it has, so
        // it is left as still the same entry.
        Origin::Enters(_) if !own_decides_what_it_is(cx, (z, e)) => entry.own = None,
        _ => return None,
    }
    drop_replaced_arrival(&before, &mut after);
    let Proposal::ZoneChange(after) = after else { unreachable!("an effect cannot change the kind of the event") };
    Some(if optional { vec![(after, entry), (*z, entry)] } else { vec![(after, entry)] })
}

/// Whether the entering permanent's own "as this enters" could decide whether it is a planeswalker, a battle or a Saga there with
/// its abilities: one of its own static abilities changes such things, and may read what it chose, or what it would be depends on
/// whether it is tapped or on the counters on it.
fn own_decides_what_it_is(cx: &mut Cx, (z, e): (&ZoneChange, &Entering)) -> bool {
    if crate::layers::changes_kind(cx.card(crate::ops::entering_card(cx, e))) {
        return true;
    }
    if !crate::ops::may_differ_there(cx, e) {
        return false;
    }
    let mut counts = |tapped: bool, more: i32| {
        let mut entering = Entering { controller: z.controller, tapped, ..*e };
        crate::ops::add_counters(&mut entering, &z.counters.map(|n| n + more));
        let would = crate::ops::as_it_would_exist(cx, &entering);
        crate::ops::intrinsic_counters(cx, &entering, Some(&would.chars))
    };
    let as_is = counts(z.tapped, 0);
    [(!z.tapped, 0), (z.tapped, 1), (!z.tapped, 1)].into_iter().any(|(tapped, more)| counts(tapped, more) != as_is)
}

/// Asks the affected player which of several effects applies first (CR 616.1). When the question has no answer yet
/// the run is abandoned and replayed with it (see `Cx::ask_core`), so the first is taken to carry on to the end.
fn choose(cx: &mut Cx, proposal: &Proposal, found: &[Candidate]) -> Option<usize> {
    choose_among(cx, proposal, found, std::slice::from_ref(proposal), &|_, _, _| true)
}

/// `choose`, of effects judged on the event's `parts` (`identical_sets`): a set of identical effects is one choice, shown
/// once with how many it holds, and where every effect is in one set nothing is asked (RX-12).
fn choose_among(cx: &mut Cx, proposal: &Proposal, found: &[Candidate], parts: &[Proposal], alike: &dyn Fn(&Cx, Candidate, Candidate) -> bool) -> Option<usize> {
    // A concession at this question may remove its candidates (CR 104.3a, 611.3b); rebuild before asking.
    if cx.concessions_here() {
        return None;
    }
    let sets = identical_sets(cx, parts, found, alike);
    if let [(only, _)] = sets[..] {
        return Some(only);
    }
    let ask = RequestKind::ChooseReplacement {
        subject: subject_of(proposal),
        life: match proposal {
            Proposal::LifeChange(l) => Some(l.amount),
            _ => None,
        },
        sources: sets.iter().map(|&(i, _)| found[i].source).collect(),
        hints: sets.iter().map(|&(i, n)| {
            let c = &found[i];
            let hint = hint_of(cx, proposal, c);
            if let Origin::Granted(timestamp) = c.origin
                && let Some((effect, def)) = granted(cx, timestamp)
                && def.show_captured_value
            {
                return format!("{hint} (value: {})", effect.kind.replacement_value()).into();
            }
            if n > 1 {
                return format!("{hint} ({n} identical effects)").into();
            }
            hint.into()
        }).collect(),
        // The words each hint's text has (CR 612.1), for the hint to be shown in them: looked up only once a text-changing
        // effect has been made in the game (`GameState::text_changed`), and kept only where one reads other than printed.
        hint_words: if cx.s().text_changed {
            let words: Vec<Option<(CardId, Words)>> =
                sets.iter().map(|&(i, _)| hint_text(cx, &found[i]).filter(|(_, w)| !w.is_printed())).collect();
            if words.iter().any(Option::is_some) { words } else { Vec::new() }
        } else {
            Vec::new()
        },
        damage: match proposal {
            Proposal::Damage(d) => Some(DamageAbout { source: d.source, to: d.target, amount: d.amount }),
            _ => None,
        },
        turn: false,
        counters: match proposal {
            Proposal::Counters(c) => CounterKind::ALL.into_iter().zip(c.counts).filter(|&(_, n)| n > 0).collect(),
            _ => Vec::new(),
        },
        draw: matches!(proposal, Proposal::Draw(_)),
        mana: false,
    };
    match cx.ask_core(affected(cx, proposal), ask, false) {
        Ok(Answer::Index(i)) if (i as usize) < sets.len() => Some(sets[i as usize].0),
        _ => Some(0),
    }
}

/// Whether `you` take an optional effect ("you may ... instead", CR 614.1a) as it would apply: the effect's "you", the
/// controller of its source (CR 109.5) - or for one functioning from a graveyard, its owner - who need not be the affected
/// player who orders the effects (CR 616.1): "if a creature an opponent controls would die, you may exile it instead" is the
/// effect's controller's choice. When the question has no answer yet the run goes on as if they did and is replayed with the
/// answer (see `Cx::ask_core`).
/// A replacement of damage says which damage it is about (`Purpose::AskDamage`): a player asked once for each of several
/// creatures is told which one each question is for; a replacement of a move says which object it would move
/// (`Purpose::AskMove`), as each card of one discard is asked about on its own.
fn takes(cx: &mut Cx, you: PlayerId, source: ObjectId, question: &'static Question, about: Option<&Proposal>) -> bool {
    let purpose = match about {
        Some(Proposal::Damage(d)) => Purpose::AskDamage(question, DamageAbout { source: d.source, to: d.target, amount: d.amount }),
        Some(Proposal::ZoneChange(z)) => Purpose::AskMove(question, z.object),
        _ => Purpose::Ask(question),
    };
    !matches!(cx.ask_core(you, RequestKind::May { source, purpose }, false), Ok(Answer::No))
}

/// Runs what an effect does to the game besides reshaping the event (`ReplacementThen`): the modified event, every part of
/// which meets only the effects that have not yet had their opportunity at the event (CR 614.5), `applied`. What it does, the
/// effect's controller does (CR 609.1): the counters it puts are theirs (`Cx::doer`).
fn run_then<T>(cx: &mut Cx, applied: &[Applied], source: ObjectId, controller: PlayerId, then: impl FnOnce(&mut Cx) -> T) -> T {
    let outer = std::mem::replace(&mut cx.lineage, applied.to_vec());
    let result = callback_instructions(cx, source, |cx| cx.acting_as(controller, then));
    cx.lineage = outer;
    result
}

/// A replacement's additional instructions are its own card code (CR 614.6),
/// not extra instructions of the spell whose event is being changed. Check that
/// code at its own resolution depth: grouping a core event must not silently
/// permit arbitrary unannounced changes inside its callbacks. Carry pending
/// changes into it so an event or explicit sentence boundary judges the whole
/// game, then restore the enclosing core instruction's bookkeeping.
fn callback_instructions<T>(cx: &mut Cx, source: ObjectId, callback: impl FnOnce(&mut Cx) -> T) -> T {
    let outer = cx.g.check;
    cx.g.check = crate::StateCheck { depth: 1, resolving: Some(source), due: outer.due, open: false, done: outer.done, judged: false, replacement_callback: true };
    // Its instructions make continuous effects of their own, never parts of the one the event's instruction is making (CR
    // 613.6, `Game::effect_scope`).
    let outer_effect = cx.g.effect_scope.take();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| callback(cx)));
    cx.g.effect_scope = outer_effect;
    let checked = std::mem::replace(&mut cx.g.check, outer);
    let result = result.unwrap_or_else(|panic| std::panic::resume_unwind(panic));
    // A callback may judge the caller's pending change, then make another. Its
    // final `due` alone cannot tell whether that earlier change was judged.
    if checked.judged { cx.state_judged(); }
    if checked.due {
        cx.g.check.due = true;
        if checked.open || checked.done { cx.g.check.open = true; }
    }
    result
}

/// The counters a replacement effect gives a card arriving in a zone other than the battlefield (the void counter of
/// Dauthi Voidwalker) are put by the effect's controller (CR 609.1); those a permanent enters with stay its controller's
/// unless the effect names another (CR 122.6a).
fn note_counters_by(before: &Proposal, after: &mut Proposal, controller: PlayerId) {
    if let (Proposal::ZoneChange(b), Proposal::ZoneChange(a)) = (before, after)
        && a.counters != b.counters
        && !a.to.is(ZoneKind::Battlefield)
    {
        a.counters_by = controller;
    }
}

/// Redirecting a move onto the battlefield is that replacement's instruction (CR 609.1, 614.1a), unless it names
/// another player explicitly. Merely changing an entering permanent's controller does not change its putter.
fn note_put_by(before: &Proposal, after: &mut Proposal, controller: PlayerId) {
    if let (Proposal::ZoneChange(before), Proposal::ZoneChange(after)) = (before, after) {
        if !after.to.is(ZoneKind::Battlefield) {
            after.put_by = None;
        } else if !before.to.is(ZoneKind::Battlefield) && after.put_by.is_none() {
            after.put_by = Some(controller);
        }
    }
}

/// CR 614.9: an invalid redirection does nothing; it does not replace valid damage with no damage. Nor does one of damage
/// a static ability or a resolved rule says can't be dealt instead to another permanent or player
/// (`static_rules::damage_cant_be_redirected`).
/// Replacement functions are pure, so an invalid effect is neither offered nor consumed nor followed by its `then`.
fn valid_redirection(cx: &Cx, before: &Proposal, apply: impl FnOnce(&mut Proposal)) -> bool {
    let Proposal::Damage(original) = before else { return true };
    let mut after = *before;
    apply(&mut after);
    let Proposal::Damage(changed) = after else { unreachable!("a replacement cannot change the event kind") };
    original.target == changed.target || redirectable(cx, original) && damage_recipient(cx, changed.target)
}

/// Partial redirection obeys the same recipient authority as whole redirection
/// (CR 614.9). An impossible redirection neither reduces the original damage nor
/// consumes its once-only effect.
fn valid_damage_components(cx: &Cx, before: &Proposal, components: &[DamageComponent]) -> bool {
    let Proposal::Damage(original) = before else { return components.is_empty() };
    components.iter().all(|c| match *c {
        DamageComponent::Redirected { target, amount } if amount > 0 => redirectable(cx, original) && damage_recipient(cx, target),
        _ => true,
    })
}

/// Whether the damage may be dealt to another recipient than the one it would be dealt to now: that one is still a
/// recipient of damage (CR 614.9), and no static ability or resolved rule says the damage can't be dealt instead to another
/// permanent or player.
fn redirectable(cx: &Cx, d: &DamageEvent) -> bool {
    damage_recipient(cx, d.target) && !crate::static_rules::damage_cant_be_redirected(cx, d.source, d.target, d.combat)
}

fn damage_recipient(q: &dyn Query, target: Target) -> bool {
    match target {
        Target::Player(p) => q.state().players.get(p.index()).is_some_and(|p| !p.lost),
        Target::Object(id) if id.index() < q.state().objects.len() && live(q.state(), id) && q.is_on_battlefield(id) => {
            let chars = q.chars(id);
            chars.is(CardType::Creature) || chars.is(CardType::Planeswalker) || chars.is(CardType::Battle)
        }
        _ => false,
    }
}

/// Applies the effects to the proposal, one at a time: each is judged again after the one before it has changed the
/// event (CR 616.1f), and none applies twice (CR 614.5), nor to an event that is part of what one of them made of an event
/// it applied to already (`Cx::lineage`).
fn apply(cx: &mut Cx, proposal: &mut Proposal) {
    apply_to(cx, proposal, None);
}

/// `apply`, to a permanent's entry with its own replacements still to apply (`Entering::own`) where `entry` is given.
/// Each effect is its own text, its source's now, though a resolving ability's instructions made the event (`Cx::own_text`).
fn apply_to(cx: &mut Cx, proposal: &mut Proposal, entry: Option<&mut Entering>) {
    apply_to_observed(cx, proposal, entry, None);
}

/// An optional receipt of actual applications, not value comparisons: replacing an instruction with the same count
/// still replaces it (CR 121.6c), while declining an optional replacement leaves the instruction's own draws intact.
fn apply_to_observed(cx: &mut Cx, proposal: &mut Proposal, entry: Option<&mut Entering>, observed: Option<&mut bool>) {
    // Damage is formed with its whole event (`damage_event_inner`); what an effect adds to damage reaches here never.
    let _ = cx.instruction(|cx| cx.own_text(false, |cx| apply_each(cx, proposal, entry, false, None, &mut [None; 8], observed)), |_| true);
}

enum DamageProgress {
    Expanded { added: Vec<DamageComponent>, applied: Vec<Applied> },
}

/// Whether the event can still happen once a player has left the game as it was being replaced (CR 104.3a): not one that would
/// happen to them (CR 800.4a). A permanent about to become tapped or to assign combat damage is now who controls it's, who
/// chooses what applies (CR 616.1); what else is of an object is judged as its event is (`Cx::one_event`).
fn still_happens(cx: &Cx, proposal: &mut Proposal) -> bool {
    match proposal {
        Proposal::Tap(Tap { permanent, controller }) | Proposal::CombatDamageAssignment(CombatDamageAssignment { creature: permanent, controller }) => {
            *controller = cx.s().obj(*permanent).controller;
            true
        }
        Proposal::LifeChange(_) | Proposal::DrawInstruction(_) | Proposal::Draw(_) | Proposal::Mill(_) | Proposal::Proliferate(_)
        | Proposal::PlayerCounters(_) | Proposal::TokenCreation(_) | Proposal::ManaProduction(_) => cx.s().in_game(affected(cx, proposal)),
        _ => true,
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_each(cx: &mut Cx, proposal: &mut Proposal, mut entry: Option<&mut Entering>, group_once: bool, mut selected: Option<Candidate>, commander_declined_to: &mut [Option<Zone>; 8], mut observed: Option<&mut bool>) -> Option<DamageProgress> {
    let mut applied: Vec<Applied> = cx.lineage.clone();
    loop {
        if let Proposal::ZoneChange(z) = proposal && !z.to.is(ZoneKind::Battlefield) {
            z.put_by = None;
        }
        // A card's replacement can ask to regenerate directly (701.19b), as
        // Clergy of the Holy Nimbus does. "Can't" also defeats that request.
        // Clear it before looking for further replacements, so a shield counter
        // can still replace destruction and the event remains a destruction.
        if let Proposal::ZoneChange(z) = proposal {
            if z.regenerated && (!z.destroy || crate::static_rules::cant_be_regenerated(cx, cx.cards(), z.object)) {
                z.regenerated = false;
                z.regeneration_shield = false;
            }
        }
        // An entering permanent is judged as it would exist with the changes of the replacements applied so far (CR 614.12).
        if let Proposal::ZoneChange(z) = *proposal {
            crate::ops::rejudge_entering(cx, &z);
        }
        // An entry a static ability keeps from happening, judged on the permanent as the replacements applied so far left it
        // (CR 614.17d), can't happen: no other replacement effect modifies or replaces it (CR 614.17c), and nothing moves.
        if let Proposal::ZoneChange(z) = proposal
            && z.to.is(ZoneKind::Battlefield)
            && crate::ops::judged_entry_forbidden(cx, z.object)
        {
            z.replaced = true;
            return None;
        }
        if let Proposal::Counters(placement) = proposal {
            // A non-entering recipient's controller is live information, not the controller from when its first
            // replacement choice was built (CR 616.1, 611.3a). A concession, or what a question before it had paid, can change it here.
            // An entry instead keeps its prospective controller, even while its object is still in another zone
            // (CR 614.12). Neither case changes the damage/effect's putter.
            if !placement.entering {
                if !live(cx.s(), placement.object) || !cx.s().obj(placement.object).zone.is(ZoneKind::Battlefield) {
                    placement.counts = [0; CounterKind::COUNT];
                    return None;
                }
                placement.controller = cx.s().obj(placement.object).controller;
            }
            placement.counts = without_banned(cx, placement.object, placement.controller, placement.counts);
            if placement.counts.iter().all(|&n| n <= 0) {
                return None;
            }
        }
        let mut found = match selected.take() {
            // The effect chosen for the part it is still eligible for applies only if it still applies to it as that part
            // is now; otherwise it does nothing to it.
            Some(candidate) if candidates(cx, proposal, &applied, entry.as_deref(), *commander_declined_to).contains(&candidate) => vec![candidate],
            Some(_) => return None,
            None => candidates(cx, proposal, &applied, entry.as_deref(), *commander_declined_to),
        };
        // A planeswalker's loyalty, a battle's defense, a Saga's lore counter: nobody is asked where they come among the others
        // where that changes nothing, and they wait for those that remain (CR 616.1).
        if found.len() > 1
            && let Some(at) = found.iter().position(|c| c.origin == Origin::Intrinsic)
            && let (Some(e), Proposal::ZoneChange(z)) = (entry.as_deref(), *proposal)
        {
            let intrinsic = found.remove(at);
            if intrinsic_order_matters(cx, (z, *e), &applied, intrinsic, &found, commander_declined_to) {
                found.insert(at, intrinsic);
            }
        }
        if found.is_empty() {
            return None;
        }
        let pick = if found.len() > 1 && !found.iter().all(|c| prevents_all(cx, c)) {
            let Some(pick) = choose(cx, proposal, &found) else {
                if still_happens(cx, proposal) { continue } else { return None }
            };
            pick
        } else { 0 };
        let chosen = found[pick];
        if candidate_optional(cx, chosen)
            && cx.concessions_here()
        {
            // Re-enter the loop to refresh both the proposal and its candidates, even if the old candidate would
            // still match the stale proposal (for example, counters on a creature that just changed controller).
            if still_happens(cx, proposal) { continue } else { return None }
        }
        let Candidate { source, index, origin } = chosen;
        applied.push((source, index, origin));
        let start = *proposal;
        let mut added = Vec::new();
        match origin {
            Origin::Printed => {
                // Declined, it has had its opportunity, and the event goes on as it was (CR 614.5, 616.1).
                if !printed_taken(cx, source, index, proposal) {
                    if group_once { return Some(DamageProgress::Expanded { added, applied }); }
                    continue;
                }
                apply_printed(cx, proposal, source, index, &applied, &mut added);
            }
            Origin::Granted(timestamp) => {
                let Some((&e, def)) = granted(cx, timestamp) else { continue };
                if def.optional.is_some_and(|q| !takes(cx, e.controller, source, q, Some(&*proposal))) {
                    if group_once { return Some(DamageProgress::Expanded { added, applied }); }
                    continue;
                }
                apply_granted(cx, proposal, source, e, def, &applied, true, &mut added);
            }
            // "That player discards it, but exiles it instead of putting it into their graveyard" (CR 702.35a): the
            // graveyard is its owner's (CR 400.3), and so is the exile it goes to.
            Origin::Madness => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.to = Zone::exile(z.to.player);
                    z.madness = true;
                }
            }
            Origin::Commander => {
                // Its owner's to say, who is in the game: one who leaves at this very question leaves before the event and takes it
                // with them (`Cx::one_event`, CR 800.4a).
                if matches!(cx.ask_rule(cx.s().obj(source).owner, RequestKind::May { source, purpose: Purpose::Optional }), Ok(Some(Answer::No))) {
                    commander_declined_to[index as usize] = match *proposal { Proposal::ZoneChange(z) => Some(z.to), _ => None };
                } else if let Proposal::ZoneChange(z) = proposal {
                    if let Some((identity, top)) = commander_components(cx, source).get(index as usize).copied() {
                        if top {
                            z.to = Zone::COMMAND;
                        } else if let Some(slot) = z.commander_components.iter_mut().find(|slot| **slot == ObjectId::NONE) {
                            *slot = identity;
                        }
                    }
                }
            }
            // Its own (CR 614.1c-d), to the entry as it now is: whether it enters tapped, and under whom, are the event's;
            // the rest it changes is the entry's. It is judged again as it would exist with it applied (CR 614.12), or, sent
            // elsewhere instead, is no entry at all.
            Origin::Enters(_) => {
                if let (Some(e), Proposal::ZoneChange(z)) = (entry.as_deref_mut(), &mut *proposal) {
                    crate::ops::apply_own_entering(cx, e, z.controller, z.tapped);
                    z.controller = e.controller;
                    z.tapped = e.tapped;
                    if let Some(instead) = e.instead {
                        *z = sent_instead(cx, *z, instead);
                        cx.entering = None;
                    } else {
                        cx.entering = Some(crate::ops::as_it_would_exist(cx, e));
                    }
                }
            }
            // An instance of riot (CR 702.136a), its choice made by the player it now enters under (CR 614.12a): the counter
            // or the haste is the entry's. It is judged again as it would exist with it applied (CR 614.12).
            Origin::Riot => {
                if let (Some(e), Proposal::ZoneChange(z)) = (entry.as_deref_mut(), &mut *proposal) {
                    e.controller = z.controller;
                    e.tapped = z.tapped;
                    crate::ops::apply_riot(cx, e);
                    cx.entering = Some(crate::ops::as_it_would_exist(cx, e));
                }
            }
            // The counters the effect putting it there gives it for what it now would be (CR 614.1c, 614.12), each kind it
            // names, more it enters with (CR 122.6). Applied once: it is emptied. It is judged again as it would exist with
            // them (CR 614.12).
            Origin::CountersIf => {
                if let (Some(e), Proposal::ZoneChange(z)) = (entry.as_deref_mut(), &mut *proposal)
                    && let Some(counters) = e.counters_if.take()
                    && let Some(w) = cx.entering.filter(|w| w.object == e.object)
                {
                    e.controller = z.controller;
                    e.tapped = z.tapped;
                    for (n, with) in e.counters.iter_mut().zip(counters.counters(&w.chars)) {
                        *n += with;
                    }
                    cx.entering = Some(crate::ops::as_it_would_exist(cx, e));
                }
            }
            // Its loyalty, defense or lore counters (CR 306.5b, 310.4b, 715.3a), of what it now would be, more it enters with (CR
            // 122.6). It is judged again as it would exist with them (CR 614.12): Kaito, on his controller's turn, is a creature
            // from then on, which "other creatures you control enter with ..." applies to (CR 616.1f).
            Origin::Intrinsic => {
                if let (Some(e), Proposal::ZoneChange(z)) = (entry.as_deref_mut(), &mut *proposal)
                    && let Some(w) = cx.entering.filter(|w| w.object == e.object)
                {
                    e.controller = z.controller;
                    e.tapped = z.tapped;
                    let counts = crate::ops::intrinsic_counters(cx, &w.entering, Some(&w.chars));
                    crate::ops::add_counters(e, &counts);
                    cx.entering = Some(crate::ops::as_it_would_exist(cx, e));
                }
            }
            // CR 614.1a, 401.4: put on the bottom of its owner's library instead, where a spell's own rider says so.
            Origin::ExileInstead if matches!(ExileInsteads::ALL.get(index as usize), Some(ExileInstead::BottomOfLibrary)) => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.to = Zone::library(cx.s().obj(z.object).owner);
                    z.bottom = true;
                }
            }
            // CR 701.6a, 614.1a: put where the spell countering it says, its owner's (CR 400.3) - a library's top or bottom
            // (CR 401.4).
            Origin::CounteredTo => {
                if let Proposal::ZoneChange(z) = proposal
                    && let Some(to) = z.countered_to
                {
                    let owner = cx.s().obj(z.object).owner;
                    z.to = match to {
                        CounterTo::Hand => Zone::hand(owner),
                        CounterTo::LibraryTop | CounterTo::LibraryBottom => Zone::library(owner),
                        CounterTo::Exile => Zone::exile(owner),
                    };
                    z.bottom = to == CounterTo::LibraryBottom;
                }
            }
            // CR 702.34a, 614.1a: exiled instead, in its owner's exile (CR 400.3).
            Origin::Flashback | Origin::ExileInstead | Origin::Unearth | Origin::Finality => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.to = Zone::exile(cx.s().obj(z.object).owner);
                    // The dream counter goes on as the card arrives (CR 122.2: counters do not survive a zone change), put by the
                    // spell's controller whose ability had it exiled (CR 609.1).
                    let instead = if matches!(origin, Origin::ExileInstead) { ExileInsteads::ALL.get(index as usize).copied() } else { None };
                    if instead == Some(ExileInstead::Dream) {
                        z.counters[CounterKind::Dream as usize] += 1;
                        z.counters_by = cx.s().obj(z.object).controller;
                    }
                    // "If you do, it becomes plotted" (Lilah): only if this exile is the one that applied (CR 616.1).
                    if instead == Some(ExileInstead::Plot) {
                        z.plotted = true;
                    }
                }
            }
            // CR 716.3d: its controller exiles it, in its owner's exile, and may play the card from there.
            Origin::Adventure => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.to = Zone::exile(cx.s().obj(z.object).owner);
                    z.on_adventure = true;
                }
            }
            // CR 721.3d: shuffled into its owner's library.
            Origin::Omen => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.to = Zone::library(cx.s().obj(z.object).owner);
                    z.shuffle = true;
                }
            }
            // CR 702.88a: exiled, and cast again at its controller's next upkeep.
            Origin::Rebound => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.to = Zone::exile(cx.s().obj(z.object).owner);
                    z.rebounding = true;
                }
            }
            // CR 701.19a: the destruction never happens; the permanent is regenerated instead (`ops::move_together`).
            Origin::Regeneration => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.regenerated = true;
                    z.regeneration_shield = true;
                }
            }
            // CR 122.1c: the destruction never happens (CR 614.6); a shield counter is removed from the permanent instead
            // (`ops::move_together`). Or the damage to it is prevented, if it can be (CR 615.12), and a shield counter is
            // removed from it - once for the simultaneous damage event, however many sources deal it damage (CR 120.4).
            Origin::ShieldCounter => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.shielded = true;
                } else if let Proposal::Damage(d) = proposal {
                    if damage_can_be_prevented(cx, d) {
                        prevent(cx, d, d.amount, source);
                    }
                    if d.shielded != Some(source) {
                        d.shielded = Some(source);
                        after_the_event(cx, Afterward::CountersRemoved { object: source, kind: CounterKind::Shield, n: 1 });
                    }
                }
            }
            // CR 122.1d: it doesn't untap; a stun counter is removed from it instead, as the core carries out the event.
            Origin::Stun => {
                if let Proposal::Untap(u) = proposal {
                    u.untaps = false;
                    u.remove[CounterKind::Stun as usize] += 1;
                }
            }
            // CR 614.1d: it enters tapped.
            Origin::PlayedTapped => {
                if let Proposal::ZoneChange(z) = proposal {
                    z.tapped = true;
                }
            }
            // CR 702.16e, 615.1: the damage is prevented, all of it.
            Origin::Protection => {
                if let Proposal::Damage(d) = proposal {
                    prevent(cx, d, d.amount, source);
                }
            }
            // CR 615.1: a static ability's prevention, of all the damage or of as much as it says, of the damage as it now is
            // (CR 616.1f); none of damage that can't be prevented (CR 615.12). What it does besides is done once the damage has
            // been dealt, whether or not it prevented any (CR 615.5, 615.12).
            Origin::Prevention => {
                // One its source no longer has (`NO_PREVENTION`) does nothing.
                let printed = printed_preventions(cx, source).nth(index as usize);
                if let Some(printed) = printed {
                    let (def, asker) = (printed.def, printed.asker(cx, source, controller_of(cx, source, proposal), RuleList::Preventions));
                    if let PreventionAmount::CounterForEach(kind) = def.amount
                        && let Proposal::Damage(d) = proposal
                    {
                        let n = counters_left(cx, source, kind).min(d.amount);
                        if damage_can_be_prevented(cx, d) {
                            prevent(cx, d, n, source);
                        }
                        after_the_event(cx, Afterward::CountersRemoved { object: source, kind, n });
                    } else if let Proposal::Damage(d) = proposal
                        && damage_can_be_prevented(cx, d)
                    {
                        let scope = DamageScope::of(d);
                        let key = (source, index, origin);
                        let amount = match def.amount {
                            PreventionAmount::All | PreventionAmount::CounterForEach(_) => d.amount,
                            PreventionAmount::Relative(how_much) => how_much(&*cx, &asker, d),
                            PreventionAmount::Specific(how_much) => {
                                let previous = cx.damage.as_ref().and_then(|c| c.allowance(key, scope));
                                let (capacity, spent) =
                                    previous.unwrap_or_else(|| (how_much(&*cx, &asker, d).max(0), 0));
                                if let Some(context) = cx.damage.as_mut() {
                                    context.freeze(key, scope, capacity);
                                }
                                capacity - spent
                            }
                        };
                        prevent(cx, d, amount, source);
                    }
                    if let Some(then) = def.then {
                        let parts = vec![Replaced { before: start, after: *proposal }];
                        after_the_event(cx, Afterward::Printed { then, key: (source, index, origin), asker, parts, applied: applied.clone() });
                    }
                }
            }
            Origin::GrantedPrevention(timestamp) => {
                if let Proposal::Damage(d) = proposal {
                    let at = cx.s().effects.iter().position(|e| e.timestamp == timestamp).expect("the effect that applies");
                    let mut e = cx.s().effects[at];
                    let as_applied = e;
                    let EffectKind::Prevention { card, index, to, shield } = e.kind else { unreachable!("a prevention effect") };
                    // CR 615.1, 616.1f: all of the damage as it now is, or the part of it the effect's definition says.
                    let of_it = match cx.cards().get(card).granted_preventions[index as usize].portion {
                        None => d.amount,
                        Some(portion) => {
                            let asker = granted_prevention_asker(&*cx, &e, card, index);
                            let reads = WithWords::effect(&*cx, &e);
                            (portion.amount)(&reads, &asker, d).min(d.amount)
                        }
                    };
                    let prevented = match shield {
                        Shield::All | Shield::NextTime => of_it,
                        Shield::Next(left) => left.min(of_it),
                    };
                    let part = Prevented { source: d.source, target: d.target, amount: prevented, combat: d.combat };
                    prevent(cx, d, prevented, source);
                    match shield {
                        // CR 615.8: "the next time" prevents all of the one event, and is used up once the event has been
                        // dealt (`Afterward::Prevented`): the event's other parts it applies to are prevented too.
                        Shield::All | Shield::NextTime => {}
                        // CR 615.7: each 1 damage prevented reduces the shield by 1; once it is 0 the rest is dealt, and
                        // the effect is used up.
                        Shield::Next(left) => {
                            if prevented == left {
                                let effects_before = cx.s().effects.len();
                                cx.st().effects_retain(|f| f.timestamp != timestamp);
                                // An effect that ends changes the game with no event (CR 603.8).
                                if cx.s().effects.len() < effects_before {
                                    cx.state_changed();
                                }
                            } else {
                                e.kind = EffectKind::Prevention { card, index, to, shield: Shield::Next(left - prevented) };
                                cx.st().effect_set(at, e);
                            }
                        }
                    }
                    // CR 615.5: the rest of the effect, once the event has been dealt; the use of a "next time" (CR 615.8); and
                    // the life it gains as part of the event (CR 120.4, `prevention_gains`).
                    let def = &cx.cards().get(card).granted_preventions[index as usize];
                    if prevented > 0 && (def.then.is_some() || def.gain_prevented || shield == Shield::NextTime) {
                        after_the_event(cx, Afterward::Prevented { effect: as_applied, parts: vec![part] });
                    }
                }
            }
        }
        if let Some(applied) = observed.as_deref_mut() {
            *applied = true;
        }
        if is_prevention(origin)
            && let (Proposal::Damage(before), Proposal::Damage(after)) = (start, *proposal)
        {
            let spent = if origin == Origin::Prevention && matches!(printed_prevention(cx, source, index).amount, PreventionAmount::Specific(_)) { before.amount - after.amount.min(before.amount) } else { 0 };
            if spent > 0 && let Some(context) = cx.damage.as_mut() { context.applied((source, index, origin), DamageScope::of(&before), spent); }
        }
        drop_replaced_arrival(&start, proposal);
        note_sent_by(&start, proposal, source);
        if let Proposal::ZoneChange(z) = &mut *proposal {
            for declined in commander_declined_to.iter_mut() {
                if *declined != Some(z.to) {
                    *declined = None;
                }
            }
        }
        if group_once || !added.is_empty() { return Some(DamageProgress::Expanded { added, applied }); }
    }
}

/// A single pending mixed life or zone-change occurrence. Each keeps its own replacement history and declined
/// commander destinations across choices (CR 614.5, 616.1f).
struct MixedOccurrence {
    proposal: Proposal,
    applied: Vec<Applied>,
    declined: [Option<Zone>; 8],
    selected: Option<Candidate>,
    /// For the card components of a merged token's move (CR 731.3e), the occurrence of the permanent's move it is judged with.
    dependency: Option<usize>,
    /// The card components have been moved by an effect for cards alone, and no longer go as the permanent does.
    cards_moved: bool,
    done: bool,
}

/// The occurrence of the card components of the merged token whose move is at `at`, if it has cards among its components.
fn cards_of(pending: &[MixedOccurrence], at: usize) -> Option<usize> {
    pending.iter().position(|part| part.dependency == Some(at))
}

/// What applies to the occurrence at `at`, as the affected player chooses among it (CR 616.1): its own effects, and for a merged
/// token's move with cards among its components, those for cards alone that apply to them (CR 731.3e) - one choice over both,
/// since applying an effect to the permanent applies it to all its components (CR 731.3d) and can keep one for cards from
/// applying (CR 616.1f), as moving the cards by one leaves the permanent's own to apply to it. A move that doesn't happen
/// (regenerated, a shield counter, replaced by nothing) moves none of its components.
fn occurrence_candidates(cx: &Cx, pending: &[MixedOccurrence], at: usize) -> Vec<Candidate> {
    let part = &pending[at];
    let mut found = candidates(cx, &part.proposal, &part.applied, None, part.declined);
    if let Some(cards) = cards_of(pending, at)
        && !matches!(part.proposal, Proposal::ZoneChange(z) if z.regenerated || z.shielded || z.replaced)
    {
        let cards = &pending[cards];
        for c in candidates(cx, &cards.proposal, &cards.applied, None, cards.declined) {
            if !found.contains(&c) {
                found.push(c);
            }
        }
    }
    found
}

fn mixed_has_choice(cx: &Cx, proposal: &Proposal, found: &[Candidate]) -> bool {
    // A set of identical effects is one choice (RX-12): several of one alone are applied as one mandatory effect is.
    (found.len() > 1 && identical_sets(cx, std::slice::from_ref(proposal), found, &|_, _, _| true).len() > 1) || found.iter().any(|c| match c.origin {
        Origin::Printed => printed_replacement(cx, c.source, c.index).optional.is_some(),
        Origin::Commander => true,
        _ => false,
    }) || matches!(proposal, Proposal::Damage(_))
}

fn mixed_occurrence(cx: &Cx, proposal: Proposal, occurrence: usize) -> ReplacementOccurrence {
    match proposal {
        Proposal::LifeChange(l) => ReplacementOccurrence::Life { player: l.player, amount: l.amount, occurrence },
        Proposal::ZoneChange(z) => ReplacementOccurrence::Object { object: z.object, reason: z.reason, component: cx.s().obj(z.object).token && z.is_card, occurrence },
        _ => unreachable!("mixed resolution supports life and zone changes"),
    }
}

/// Prepare the replacements of simultaneous life and zone events together. Choose one replacement at a time and then
/// re-evaluate APNAP, so what it made of its occurrence, or a concession, can introduce an earlier player's next choice (CR 101.4d).
/// `applied` names, by its place, each one that is the doing of an effect on another event, with the effects that had their
/// opportunity at that one (CR 614.5, `Doing`).
pub(crate) fn mixed_life_and_zone(cx: &mut Cx, proposals: &mut [Proposal], dependencies: &[(usize, usize)], applied: &[(usize, &[Applied])]) -> bool {
    schedule(cx, proposals, dependencies, applied, false)
}

/// Prepare the life results of one damage event (CR 120.4c): the loss its damage causes a player (`LifeChange::damage`),
/// lifelink's gains and a prevention effect's gain, each its own occurrence. They are results of one event, so the
/// affected player chooses among every effect that would modify any of their results, one at a time (CR 616.1, 616.1f) -
/// even a single mandatory one on each of two results, since applying one can change whether the other applies - and
/// each result is judged with the others as they now stand (`LifeChange::alongside`). Whether any replacement was possible.
pub(crate) fn damage_life_results(cx: &mut Cx, proposals: &mut [Proposal]) -> bool {
    schedule(cx, proposals, &[], &[], true)
}

/// Each pending life change of a damage event sees the net of its player's other results (`LifeChange::alongside`).
fn see_alongside(pending: &mut [MixedOccurrence]) {
    for at in 0..pending.len() {
        let Proposal::LifeChange(l) = pending[at].proposal else { continue };
        let alongside = pending.iter().enumerate()
            .filter(|&(other, _)| other != at)
            .filter_map(|(_, o)| match o.proposal {
                Proposal::LifeChange(o) if o.player == l.player => Some(i64::from(o.amount)),
                _ => None,
            })
            .sum();
        if let Proposal::LifeChange(l) = &mut pending[at].proposal {
            l.alongside = alongside;
        }
    }
}

fn schedule(cx: &mut Cx, proposals: &mut [Proposal], dependencies: &[(usize, usize)], applied: &[(usize, &[Applied])], one_event: bool) -> bool {
    // In the common case with no applicable replacement machinery, avoid building or scanning pending lineages.
    if !proposals.iter().any(|p| match p {
        Proposal::ZoneChange(z) => zone_change_possible(cx, z),
        Proposal::LifeChange(_) => possible(cx, None),
        _ => false,
    }) { return false; }
    let mut pending: Vec<_> = proposals.iter().copied().enumerate().map(|(at, proposal)| MixedOccurrence {
        proposal, declined: [None; 8], selected: None,
        applied: applied.iter().find(|&&(its, _)| its == at).map_or_else(|| cx.lineage.clone(), |(_, applied)| applied.to_vec()),
        dependency: dependencies.iter().find_map(|&(child, parent)| (child == at).then_some(parent)), cards_moved: false, done: false,
    }).collect();
    loop {
        // A concession may remove a recipient or change who controls a pending permanent.
        for part in &mut pending {
            if part.done { continue; }
            match &mut part.proposal {
                Proposal::ZoneChange(z) => {
                    if !live(cx.s(), z.object) || cx.s().obj(z.object).zone != z.from {
                        z.replaced = true;
                    } else if z.from.is(ZoneKind::Battlefield) {
                        if z.regenerated && (!z.destroy || crate::static_rules::cant_be_regenerated(cx, cx.cards(), z.object)) {
                            z.regenerated = false;
                            z.regeneration_shield = false;
                        }
                        z.controller = cx.s().obj(z.object).controller;
                    }
                }
                Proposal::LifeChange(l) if !cx.s().in_game(l.player) => l.amount = 0,
                _ => {}
            }
        }
        if one_event {
            see_alongside(&mut pending);
        }
        let mut options = Vec::new();
        for at in 0..pending.len() {
            // Card components are judged with their permanent's move.
            if pending[at].done || pending[at].dependency.is_some() { continue; }
            let part = &pending[at];
            if matches!(part.proposal, Proposal::LifeChange(l) if l.amount == 0) { pending[at].done = true; continue; }
            let found = occurrence_candidates(cx, &pending, at);
            if found.is_empty() { pending[at].done = true; continue; }
            let chosen = part.selected.filter(|c| found.contains(c)).or_else(|| {
                (found.len() == 1 && (matches!(found[0].origin, Origin::Printed if printed_replacement(cx, found[0].source, found[0].index).optional.is_some())
                    || matches!(found[0].origin, Origin::Commander))).then_some(found[0])
            });
            pending[at].selected = chosen;
            let part = &pending[at];
            let actor = if let Some(c) = chosen {
                match c.origin {
                    Origin::Printed if printed_replacement(cx, c.source, c.index).optional.is_some() =>
                        printed_controller(cx, c.source, c.index, &part.proposal),
                    Origin::Commander => cx.s().obj(c.source).owner,
                    _ => affected(cx, &part.proposal),
                }
            } else { affected(cx, &part.proposal) };
            options.push((at, actor, mixed_has_choice(cx, &part.proposal, &found)));
        }
        if options.is_empty() { break; }
        // One event's results: a player with effects on two or more of their results chooses which applies first (CR 616.1).
        if one_event && options.len() > 1 {
            let affected: Vec<PlayerId> = options.iter().map(|&(at, _, _)| affected(cx, &pending[at].proposal)).collect();
            for i in 0..options.len() {
                if affected.iter().enumerate().any(|(j, &p)| j != i && p == affected[i]) {
                    options[i].2 = true;
                }
            }
        }
        // One mandatory replacement requires no outer choice. Apply it in full, including its contained
        // instructions, before returning to outer choices (CR 616.1f–g).
        let chosen_at = if let Some(&(at, _, _)) = options.iter().find(|(_, _, choice)| !choice) { at } else {
            let Some(player) = cx.s().apnap().find(|p| options.iter().any(|(_, actor, _)| actor == p)) else { break };
            let theirs: Vec<_> = options.iter().filter(|(_, actor, _)| *actor == player).map(|(at, _, _)| *at).collect();
            if theirs.len() == 1 { theirs[0] } else {
                let occurrences = theirs.iter().map(|&at| mixed_occurrence(cx, pending[at].proposal, at)).collect();
                let ask = RequestKind::OrderReplacementOccurrences { occurrences };
                match cx.ask_core(player, ask, false) {
                    Ok(Answer::CostPayment(index)) if index < theirs.len() => theirs[index],
                    _ => theirs[0],
                }
            }
        };
        let found = occurrence_candidates(cx, &pending, chosen_at);
        let cards = cards_of(&pending, chosen_at);
        // Which of the two a merged token's chosen effect applies to: the permanent's move if it applies to that.
        let to_cards = |cx: &Cx, pending: &[MixedOccurrence], c: Candidate| cards.is_some_and(|_| {
            let part = &pending[chosen_at];
            !candidates(cx, &part.proposal, &part.applied, None, part.declined).contains(&c)
        });
        let part = &mut pending[chosen_at];
        if found.is_empty() { part.selected = None; continue; }
        let previously_selected = part.selected.take().filter(|c| found.contains(c));
        let selected = if let Some(c) = previously_selected { c } else if found.len() > 1 {
            let Some(pick) = cx.instruction(|cx| cx.own_text(false, |cx| choose(cx, &part.proposal, &found)), |_| true) else { continue };
            found[pick]
        } else { found[0] };
        // Ordering the effects and an optional controller's decision are separate choices.
        if previously_selected.is_none()
            && (matches!(selected.origin, Origin::Printed if printed_replacement(cx, selected.source, selected.index).optional.is_some())
                || matches!(selected.origin, Origin::Commander))
        {
            part.selected = Some(selected);
            continue;
        }
        let at = match cards {
            Some(cards) if to_cards(cx, &pending, selected) => cards,
            _ => chosen_at,
        };
        let part = &mut pending[at];
        let before = part.proposal;
        let outer = std::mem::replace(&mut cx.lineage, part.applied.clone());
        let progress = cx.instruction(|cx| cx.own_text(false, |cx| apply_each(cx, &mut part.proposal, None, true, Some(selected), &mut part.declined, None)), |_| true);
        cx.lineage = outer;
        let applied_one = match progress {
            Some(DamageProgress::Expanded { added, applied }) => {
                debug_assert!(added.is_empty());
                part.applied = applied;
                true
            }
            // A concession removed it before application; it has not had its opportunity yet.
            None => false,
        };
        // A merged token's card components go as the permanent does (CR 731.3d) until an effect for cards alone moves them
        // (CR 731.3e).
        if applied_one && let Some(cards) = cards {
            if at == cards {
                pending[cards].cards_moved |= pending[cards].proposal != before;
            } else if !pending[cards].cards_moved
                && let Proposal::ZoneChange(permanent) = pending[chosen_at].proposal
            {
                pending[cards].proposal = Proposal::ZoneChange(ZoneChange { is_card: true, ..permanent });
            }
        }
        if applied_one {
            // What one occurrence has become, or a concession, can have an effect now apply to an occurrence whose
            // previous scan found none. Its own lineage still prevents already-applied effects from applying again.
            for part in &mut pending { part.done = false; }
        }
    }
    for (out, part) in proposals.iter_mut().zip(pending) { *out = part.proposal; }
    true
}

/// The player whose "you" a source's printed effect has: its controller - for the permanent entering, the player it enters
/// under - or, for one functioning from a graveyard, its owner (CR 108.4a).
fn printed_controller(cx: &Cx, source: ObjectId, index: u8, proposal: &Proposal) -> PlayerId {
    let def = printed_replacement(cx, source, index);
    if def.in_graveyard { cx.s().obj(source).owner } else { controller_of(cx, source, proposal) }
}

/// Whether a source's printed effect is taken as it applies: one that is not optional always is; an optional one ("you
/// may ... instead", CR 614.1a) is its controller's to take (`takes`).
fn printed_taken(cx: &mut Cx, source: ObjectId, index: u8, proposal: &Proposal) -> bool {
    let Some(question) = printed_replacement(cx, source, index).optional else { return true };
    let controller = printed_controller(cx, source, index, proposal);
    takes(cx, controller, source, question, Some(proposal))
}

/// Both standing and lasting effects use the same optional-choice procedure (CR 614.1a).
fn candidate_optional(cx: &Cx, c: Candidate) -> bool {
    match c.origin {
        Origin::Printed => printed_replacement(cx, c.source, c.index).optional.is_some(),
        Origin::Granted(timestamp) => granted(cx, timestamp).is_some_and(|(_, d)| d.optional.is_some()),
        _ => false,
    }
}

/// What an effect has just made of the event, before anything else reads it. Damage quantities are nonnegative
/// even though their expression domain is signed (CR 107.1b). A token count is held at the most tokens a creation makes a
/// player (`ops::MOST_TOKENS_A_PLAYER_CONTROLS`, RX-11, `token_batch`): every effect that applies next starts from no more
/// than that, so "twice that many" and "three times that many" stay plain arithmetic however many doublers there are.
fn normalize(proposal: &mut Proposal) {
    match proposal {
        Proposal::Damage(d) => d.amount = d.amount.max(0),
        Proposal::TokenCreation(t) => t.count = t.count.min(crate::ops::MOST_TOKENS_A_PLAYER_CONTROLS as u32),
        _ => {}
    }
}

/// A source's printed effect, taken, applied to the event: what it changes of it, unless that is a redirection that can't be
/// (CR 614.9), and what it does to the game besides, when an event of its kind has that happen (`ReplacementKind::more_done`).
fn apply_printed(cx: &mut Cx, proposal: &mut Proposal, source: ObjectId, index: u8, applied: &[Applied], added: &mut Vec<DamageComponent>) {
    let def = printed_replacement(cx, source, index);
    let then = def.then;
    let controller = printed_controller(cx, source, index, proposal);
    // One its source no longer has (`NO_REPLACEMENT`) does nothing.
    let Some(asker) = printed_asker(cx, source, index, controller) else { return };
    let before = *proposal;
    let mut after = before;
    if let (Some(types), Proposal::ManaProduction(m)) = (def.mana_types, &mut after) {
        let choices = types(&*cx, &asker, m.permanent, m.player);
        if !choices.is_empty() {
            let choice = if choices.len() == 1 { 0 } else {
                let ask = RequestKind::ChooseModes { source, modes: choices.iter().copied().map(Label::ManaType).collect(), eligible: (0..choices.len() as u8).collect(), count: 1, at_most: 1, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new() };
                match cx.ask_core(m.player, ask, false) { Ok(Answer::Modes(chosen)) => chosen.first().copied().unwrap_or(0) as usize, _ => 0 }
            };
            let total = m.total();
            m.mana = ManaPool::default();
            m.mana.0[choices[choice] as usize] = total;
        }
    } else {
        def.reshape(&*cx, &asker, &mut after);
    }
    normalize(&mut after);
    if !valid_redirection(&*cx, &before, |p| *p = after) { return; }
    let components = if let (Some(damage), Proposal::Damage(before), Proposal::Damage(after)) = (def.damage, before, after) {
        damage(&*cx, &asker, &before, &after)
    } else { Vec::new() };
    if !valid_damage_components(&*cx, &before, &components) { return; }
    *proposal = after;
    note_counters_by(&before, proposal, controller);
    note_put_by(&before, proposal, controller);
    added.extend(components);
    if let Some(then) = then {
        let parts = vec![Replaced { before, after: *proposal }];
        more_to_do(cx, def.kind, Afterward::Printed { then, key: (source, index, Origin::Printed), asker, parts, applied: applied.to_vec() });
    }
    // "Draw two cards instead" (CR 121.6): the effect's controller's draws, made as it applies, as a `then`'s are.
    if def.draws > 0 {
        run_then(cx, applied, source, controller, |cx| crate::ops::draw_cards(cx, controller, def.draws));
    }
    // "Proliferate twice instead" (CR 701.34a): the effect's controller's proliferates, one after another, each a whole
    // proliferate with its own choice about the replaced one's source, made as the effect applies, as a `then`'s are - each
    // meeting the effects that have not yet had their opportunity at the proliferate (CR 614.5). A question one of them asks
    // that has no answer yet leaves the run to be redone with it, as a `then`'s does (`Cx::asked_at`).
    if def.proliferates > 0
        && let Proposal::Proliferate(replaced) = before
    {
        run_then(cx, applied, source, controller, |cx| {
            for _ in 0..def.proliferates {
                if crate::ops::proliferate(cx, controller, replaced.source).is_err() {
                    break;
                }
            }
        });
    }
    // "You win the game instead" (CR 104.2b): the effect's controller wins, if they can, as a `then` would have them win.
    if def.wins {
        run_then(cx, applied, source, controller, |cx| crate::ops::win_game(cx, controller));
    }
}

/// What is left to do of an event once it has happened (`event`): of the modified event, what an effect that applied to it
/// does besides reshaping it (CR 614.6, 121.7, 615.5), as it applied. One entry for an effect, however many parts of the event
/// it applied to (`after_the_event`).
pub(crate) enum Afterward {
    /// The counters an effect the core carries out removes from a permanent whose damage it prevented (CR 615.5): a shield
    /// counter (CR 122.1c), or one for each 1 damage (`PreventionAmount::CounterForEach`). Spoken for from the moment the
    /// effect applies (`counters_left`), and still on the permanent until the damage has been dealt.
    CountersRemoved { object: ObjectId, kind: CounterKind, n: u32 },
    /// A printed replacement or prevention effect's `then`: the parts it applied to, and the effects that had applied to any
    /// of them by then (CR 614.5).
    Printed { then: ReplacementThen, key: Applied, asker: Asker, parts: Vec<Replaced>, applied: Vec<Applied> },
    /// A lasting replacement effect's, the effect as it was as it first applied.
    Granted { then: cantrip_api::GrantedThen, effect: ContinuousEffect, asker: Asker, parts: Vec<Replaced>, applied: Vec<Applied> },
    /// A lasting prevention effect's, the effect as it was when it first applied to the event, with what it prevented of each
    /// part: its `then` (CR 615.5), the use of a "next time" (CR 615.8), and the life it gains with the damage's
    /// results (`prevention_gains`).
    Prevented { effect: ContinuousEffect, parts: Vec<Prevented> },
}

impl Afterward {
    /// Takes in `more` where it is the same effect's, of another part of the same event. An effect whose "you" is not the same
    /// for two parts does what it does for each.
    fn joined(&mut self, more: &mut Afterward) -> bool {
        let (applied, by) = match (self, more) {
            (Afterward::Printed { key, asker, parts, applied, .. }, Afterward::Printed { key: same, asker: you, parts: more, applied: by, .. })
                if key == same && asker.controller == you.controller =>
            {
                parts.append(more);
                (applied, by)
            }
            (Afterward::Granted { effect, parts, applied, .. }, Afterward::Granted { effect: same, parts: more, applied: by, .. })
                if effect.timestamp == same.timestamp =>
            {
                parts.append(more);
                (applied, by)
            }
            (Afterward::Prevented { effect, parts }, Afterward::Prevented { effect: same, parts: more }) if effect.timestamp == same.timestamp => {
                parts.append(more);
                return true;
            }
            _ => return false,
        };
        by.retain(|a| !applied.contains(a));
        applied.append(by);
        true
    }
}

/// An effect doing what it does besides changing an event (`Together`): its source and controller, who does it (CR 609.1), the
/// words of its text (CR 612), and the effects that had their opportunity at the event (CR 614.5).
#[derive(Clone)]
pub(crate) struct Doing {
    pub source: ObjectId,
    pub controller: PlayerId,
    pub words: Words,
    pub applied: Vec<Applied>,
}

impl Doing {
    /// `f` as the effect's doing.
    pub fn run<T>(&self, cx: &mut Cx, f: impl FnOnce(&mut Cx) -> T) -> T {
        let outer = std::mem::replace(&mut cx.lineage, self.applied.clone());
        let result = cx.as_ability(self.source, self.words, |cx| cx.acting_as(self.controller, f));
        cx.lineage = outer;
        result
    }
}

/// An event under way (`event`): what is to be done once it has happened.
#[derive(Default)]
pub(crate) struct UnderWay {
    /// In the order the effects first applied.
    rest: Vec<Afterward>,
    /// A permanent left the battlefield in it: what was exiled or phased out until it left comes back once all of the event,
    /// the rest of it included, has happened (CR 610.3, 610.4).
    left_battlefield: bool,
}

/// Carries out an event: `f` works out every part of it, its replacement and prevention effects applied, makes it happen and
/// announces it - and then what those effects do besides (`Afterward`) is done, before the instruction or action that made
/// the event goes on, before state-based actions are checked and before triggered abilities are put on the stack (CR
/// 117.5). The one place that has it wait: "if there are any parts of the original event that haven't been replaced, those
/// parts occur first, then the card draws happen one at a time" (CR 121.7); "the rest of the effect takes place immediately
/// afterward" (CR 615.5).
///
/// Every verb that makes an event whose effects can have more to do (`ReplacementKind::more_done`) is carried out in one of
/// these, the outermost verb of the event opening it, so what happens at once waits for all that happens at once (damage with
/// the discards and sacrifices of one instruction, `ops::together`). An event made in the middle of another - what a
/// permanent costs to enter (CR 614.12a), a replaced draw's own instructions - is its own, done whole.
pub(crate) fn event<T>(cx: &mut Cx, f: impl FnOnce(&mut Cx) -> T) -> T {
    let outer = cx.g.afterward.replace(UnderWay::default());
    let happened = f(cx);
    let done = std::mem::replace(&mut cx.g.afterward, outer).unwrap_or_default();
    rest_of(cx, done.rest);
    if done.left_battlefield {
        crate::ops::return_until_left(cx);
    }
    happened
}

/// The event under way is not happening after all - its run stopped on a question, to be redone with the answer - and nothing
/// follows it.
pub(crate) fn event_stopped(cx: &mut Cx) {
    cx.g.afterward = Some(UnderWay::default());
}

/// A permanent left the battlefield in the event under way (`UnderWay::left_battlefield`).
pub(crate) fn left_battlefield(cx: &mut Cx) {
    match &mut cx.g.afterward {
        Some(event) => event.left_battlefield = true,
        None => crate::ops::return_until_left(cx),
    }
}

/// What an effect that has just applied to an event of `kind` does besides reshaping it, done when the kind of event has it
/// done (`ReplacementKind::more_done`).
fn more_to_do(cx: &mut Cx, kind: ReplacementKind, rest: Afterward) {
    match kind.more_done() {
        Some(MoreDone::AfterTheEvent) => after_the_event(cx, rest),
        Some(MoreDone::AsItApplies) | None => carry_out(cx, vec![rest]),
    }
}

/// Kept until the event under way has happened (`event`): with what the same effect does of the event's other parts, if it
/// has applied to any.
fn after_the_event(cx: &mut Cx, mut rest: Afterward) {
    match &mut cx.g.afterward {
        Some(event) => {
            if !event.rest.iter_mut().any(|same| same.joined(&mut rest)) {
                event.rest.push(rest);
            }
        }
        None => {
            debug_assert!(false, "an effect with more to do applied to an event no `replace::event` carries out");
            rest_of(cx, vec![rest]);
        }
    }
}

/// The counters of `kind` on `object` that no effect has spoken for in the event under way (`Afterward::CountersRemoved`).
fn counters_left(cx: &Cx, object: ObjectId, kind: CounterKind) -> u32 {
    let spoken_for: u32 = cx.g.afterward.iter().flat_map(|event| &event.rest).map(|rest| match rest {
        Afterward::CountersRemoved { object: of, kind: which, n } if (*of, *which) == (object, kind) => *n,
        _ => 0,
    }).sum();
    let on_it = cx.s().obj(object).counters(kind).max(0) as u32;
    on_it - spoken_for.min(on_it)
}

/// Does what is left to do of an event that has happened: what the replacement effects on it do instead, the rest of the
/// modified event (CR 614.6), and then what the prevention effects on it do, "immediately afterward" (CR 615.5).
fn rest_of(cx: &mut Cx, rest: Vec<Afterward>) {
    if rest.is_empty() {
        return;
    }
    // Each effect's rest is its own text, its source's now, though a resolving ability's instructions made the event
    // (`Cx::own_text`).
    cx.instruction(|cx| cx.own_text(false, |cx| {
        let (instead, prevented): (Vec<_>, Vec<_>) = rest.into_iter()
            .partition(|r| matches!(r, Afterward::Granted { .. } | Afterward::Printed { key: (_, _, Origin::Printed), .. }));
        carry_out(cx, instead);
        carry_out(cx, prevented);
    }), |_| true);
    // The event is over with it: what it changed with no event is judged now (CR 603.8), as the event's own changes were when
    // it was announced.
    cx.judge_if_due();
}

/// Runs the `then` of each effect of `rest`, those of the active player's effects first, then each other player's in turn order
/// (CR 101.4, 121.2c), in the order they first applied; and then has everything they returned, and the counters the core
/// takes off for what it carries out itself, happen as one event (`ops::together`).
fn carry_out(cx: &mut Cx, mut rest: Vec<Afterward>) {
    rest.sort_by_key(|r| match r {
        Afterward::CountersRemoved { .. } => None,
        Afterward::Printed { asker, .. } => cx.s().apnap().position(|p| p == asker.controller),
        Afterward::Granted { effect, .. } | Afterward::Prevented { effect, .. } => cx.s().apnap().position(|p| p == effect.controller),
    });
    let mut done: Vec<(Option<Doing>, Vec<Together>)> = Vec::with_capacity(rest.len());
    for rest in rest {
        done.push(match rest {
            Afterward::CountersRemoved { object, kind, n } => {
                let there = cx.s().obj(object).zone.is(ZoneKind::Battlefield);
                (None, if there { vec![Together::RemoveCounters { from: object, kind, count: n }] } else { Vec::new() })
            }
            Afterward::Printed { then, asker, parts, applied, .. } => {
                let words = Query::words(&*cx, asker.source);
                let with = run_then(cx, &applied, asker.source, asker.controller, |cx| then(cx, &asker, &parts));
                (Some(Doing { source: asker.source, controller: asker.controller, words, applied }), with)
            }
            Afterward::Granted { then, effect, asker, parts, applied } => {
                let with = cx.effect_text(&effect, |cx| {
                    run_then(cx, &applied, effect.source, effect.controller, |cx| then(cx, &asker, effect.affected, &parts))
                });
                (Some(Doing { source: effect.source, controller: effect.controller, words: effect.words, applied }), with)
            }
            Afterward::Prevented { effect, parts } => {
                let EffectKind::Prevention { card, index, shield, .. } = effect.kind else { continue };
                if shield == Shield::NextTime {
                    used_up(cx, effect.timestamp);
                }
                let Some(then) = cx.cards().get(card).granted_preventions[index as usize].then else { continue };
                let asker = granted_prevention_asker(&*cx, &effect, card, index);
                let applied = cx.lineage.clone();
                let with = cx.effect_text(&effect, |cx| {
                    run_then(cx, &applied, effect.source, effect.controller, |cx| then(cx, &asker, effect.affected, &parts))
                });
                (Some(Doing { source: effect.source, controller: effect.controller, words: effect.words, applied }), with)
            }
        });
    }
    let parts: Vec<(Option<&Doing>, Together)> = done.iter().flat_map(|(by, with)| with.iter().map(move |&part| (by.as_ref(), part))).collect();
    let source = match parts.first() {
        Some((Some(by), _)) => by.source,
        Some((None, Together::RemoveCounters { from, .. })) => *from,
        _ => return,
    };
    callback_instructions(cx, source, |cx| crate::ops::together(cx, &parts));
}

/// A lasting effect a spell or ability made (CR 611.2), `e` with its definition `def`, applied to the event as a printed one
/// is (`apply_printed`). One that applies "the next time" is used up by the event (CR 614.1a): here, where `use_up`; by the
/// caller once it has applied to every part of the event, where not. Whether it applied.
fn apply_granted(
    cx: &mut Cx,
    proposal: &mut Proposal,
    source: ObjectId,
    e: ContinuousEffect,
    def: &'static GrantedReplacementDef,
    applied: &[Applied],
    use_up: bool,
    added: &mut Vec<DamageComponent>,
) -> bool {
    let (apply, then) = (def.apply, def.then);
    let Some(asker) = granted_asker(&*cx, source, &e) else { return false };
    let before = *proposal;
    let reads = WithWords::effect(&*cx, &e);
    let mut after = before;
    apply(&reads, &asker, e.affected, &mut after);
    normalize(&mut after);
    if !valid_redirection(&*cx, &before, |p| *p = after) { return false; }
    let components = if let (Some(damage), Proposal::Damage(before), Proposal::Damage(after)) = (def.damage, before, after) {
        damage(&reads, &asker, e.affected, &before, &after)
    } else { Vec::new() };
    if !valid_damage_components(&*cx, &before, &components) { return false; }
    *proposal = after;
    if use_up && def.once { used_up(cx, e.timestamp); }
    note_counters_by(&before, proposal, e.controller);
    note_put_by(&before, proposal, e.controller);
    added.extend(components);
    // "Instead it's turned face up and ...": the event goes on with the object so (CR 708.8, 614.6).
    if def.turns_face_up {
        cx.effect_text(&e, |cx| run_then(cx, applied, e.source, e.controller, |cx| cantrip_api::Game::turn_face_up(cx, e.affected, e.controller)));
    }
    if let Some(then) = then {
        let parts = vec![Replaced { before, after: *proposal }];
        more_to_do(cx, def.kind, Afterward::Granted { then, effect: e, asker, parts, applied: applied.to_vec() });
    }
    true
}

/// A "the next time" effect, used up by the event it applied to (CR 614.1a), ends.
fn used_up(cx: &mut Cx, timestamp: u32) {
    let effects_before = cx.s().effects.len();
    cx.st().effects_retain(|f| f.timestamp != timestamp);
    // An effect that ends changes the game with no event (CR 603.8).
    if cx.s().effects.len() < effects_before {
        cx.state_changed();
    }
}

/// Applies the effects to one event that is several proposals - the groups of a token creation under one player, a
/// definition and copy each (`token_batch`) - as the one event it is (CR 614.1a). At each step the candidates are the effects
/// that apply to any of the groups and have not yet applied to the event; the affected player, the one whose tokens they
/// are, chooses one where there are several (CR 616.1); its "you may" is asked once; and it applies to every group it
/// applies to then, after which it has applied to the whole event and applies to none of it again (CR 614.5).
///
/// The tokens an effect adds to the event (`ReplacementDef::plus`) are groups of it from then on, after the others in
/// `parts`: the effects that have not yet applied to the event meet them (CR 616.1f), and those that have, the one that added
/// them among them, do not (CR 614.5). Beside each group, `made_for` holds the token asked for that its tokens are made for
/// (`token_batch`), which a group added for a group (`PlusCount::ForTheGroup`) takes from it; none for a token added for the
/// whole event.
fn apply_to_parts(cx: &mut Cx, parts: &mut Vec<Proposal>, made_for: &mut Vec<Option<usize>>) {
    cx.instruction(|cx| cx.own_text(false, |cx| apply_to_each_part(cx, parts, made_for)), |_| true);
}

/// What a printed effect that has just applied to a group of a token creation adds to the event (`ReplacementDef::plus`),
/// asked of the group as the effect left it, with the "you" `apply` had: a group for each `PlusCount::ForTheGroup`, made
/// for what this group is made for, into `added`; and the tokens for the event (`PlusCount::OneForTheEvent`) into `once`,
/// taken from the first group the effect names any for - the event gains them once, however many of its groups the effect
/// applied to.
fn plus_of(
    cx: &Cx,
    source: ObjectId,
    index: u8,
    part: &Proposal,
    made_for: Option<usize>,
    added: &mut Vec<(TokenCreation, Option<usize>)>,
    once: &mut Option<Vec<TokenCreation>>,
) {
    let def = printed_replacement(cx, source, index);
    let (Some(plus), Proposal::TokenCreation(t)) = (def.plus, part) else { return };
    let Some(asker) = printed_asker(cx, source, index, printed_controller(cx, source, index, part)) else { return };
    let mut for_the_event = Vec::new();
    for p in plus(cx, &asker, t) {
        let group = |count| TokenCreation { controller: t.controller, token: p.token, copy: p.copy, count };
        match p.count {
            PlusCount::OneForTheEvent => for_the_event.push(group(1)),
            PlusCount::ForTheGroup(0) => {}
            // Held as an effect's own count is (`normalize`).
            PlusCount::ForTheGroup(n) => added.push((group(n.min(crate::ops::MOST_TOKENS_A_PLAYER_CONTROLS as u32)), made_for)),
        }
    }
    if once.is_none() && !for_the_event.is_empty() {
        *once = Some(for_the_event);
    }
}

fn apply_to_each_part(cx: &mut Cx, parts: &mut Vec<Proposal>, made_for: &mut Vec<Option<usize>>) {
    let mut applied: Vec<Applied> = cx.lineage.clone();
    loop {
        let mut found: Vec<Vec<Candidate>> = parts.iter().map(|p| candidates(cx, p, &applied, None, [None; 8])).collect();
        let mut all: Vec<Candidate> = found.iter().flatten().copied().collect();
        all.sort_by_key(|c| (c.source, c.index, c.origin));
        all.dedup();
        let Some(&first) = all.first() else { return };
        let chosen = if all.len() > 1 && !all.iter().all(|c| prevents_all(cx, c)) {
            // Identical effects apply to the same groups of the event (RX-12).
            let alike = |_: &Cx, a: Candidate, b: Candidate| found.iter().all(|f| f.contains(&a) == f.contains(&b));
            let Some(pick) = choose_among(cx, &parts[0], &all, parts, &alike) else { continue };
            all[pick]
        } else { first };
        if candidate_optional(cx, chosen)
            && cx.concessions_here()
        {
            found = parts.iter().map(|p| candidates(cx, p, &applied, None, [None; 8])).collect();
            if !found.iter().flatten().any(|c| *c == chosen) {
                continue;
            }
        }
        let Candidate { source, index, origin } = chosen;
        applied.push((source, index, origin));
        let meets = |j: usize| found[j].iter().any(|c| (c.source, c.index, c.origin) == (source, index, origin));
        match origin {
            Origin::Printed => {
                let Some(at) = (0..parts.len()).find(|&j| meets(j)) else { continue };
                if !printed_taken(cx, source, index, &parts[at]) {
                    continue;
                }
                let (mut added, mut once) = (Vec::new(), None);
                for j in (0..parts.len()).filter(|&j| meets(j)) {
                    let mut damage = Vec::new();
                    // Only a damage replacement adds damage (`ReplacementDef::with_damage`); these are no damage.
                    apply_printed(cx, &mut parts[j], source, index, &applied, &mut damage);
                    plus_of(cx, source, index, &parts[j], made_for[j], &mut added, &mut once);
                }
                let added = added.into_iter().chain(once.into_iter().flatten().map(|t| (t, None)));
                for (t, from) in added {
                    parts.push(Proposal::TokenCreation(t));
                    made_for.push(from);
                }
            }
            Origin::Granted(timestamp) => {
                let Some((&e, def)) = granted(cx, timestamp) else { continue };
                // Only a damage replacement is about damage, and damage never comes here (`damage_event`).
                if def.optional.is_some_and(|q| !takes(cx, e.controller, source, q, None)) { continue; }
                let mut took = false;
                for j in (0..parts.len()).filter(|&j| meets(j)) {
                    let mut added = Vec::new();
                    took |= apply_granted(cx, &mut parts[j], source, e, def, &applied, false, &mut added);
                }
                // Only a static ability's effect adds tokens (`ReplacementDef::plus`).
                if took && def.once {
                    used_up(cx, timestamp);
                }
            }
            // Only a printed or a lasting effect replaces anything but a zone change or damage.
            _ => {}
        }
    }
}

/// Where a replacement effect changed where an object goes (CR 614.1a), the object whose effect it is
/// (`ZoneChange::sent_by`): the source of one printed on a permanent or made by a spell or ability, or the moving object
/// itself for its own (flashback, madness, a commander's move, an entry's own "instead").
fn note_sent_by(before: &Proposal, after: &mut Proposal, source: ObjectId) {
    if let (Proposal::ZoneChange(b), Proposal::ZoneChange(a)) = (before, after)
        && a.to != b.to
    {
        a.sent_by = source;
    }
}

/// An effect that sends an object elsewhere replaces its arrival where it was going, which never happens (CR 614.6): what the
/// effects before it made of that arrival goes with it, and only what this one gives the new arrival is left. The counters it
/// would have entered the battlefield with (Deanna Troi's, then exiled by Containment Priest) are not on the card in exile, and
/// the void counter Dauthi Voidwalker exiles it with is. So is a card exiled with a replacement effect's source only as the
/// direct result of that effect (CR 607.2b).
fn drop_replaced_arrival(before: &Proposal, after: &mut Proposal) {
    if let (Proposal::ZoneChange(b), Proposal::ZoneChange(a)) = (before, after)
        && a.to != b.to
    {
        if a.exiled_with == b.exiled_with {
            a.exiled_with = None;
        }
        for (n, replaced) in a.counters.iter_mut().zip(b.counters) {
            *n -= replaced;
        }
    }
}

/// What one effect does to the event, and nothing else: its `apply`, with the "you" it has (`apply` does this and the rest).
/// For the outcomes an event could have (`mana_outcomes`), which do nothing to the game.
fn reshape(cx: &Cx, c: &Candidate, proposal: &mut Proposal) {
    let _others = cx.others_text();
    match c.origin {
        Origin::Printed => {
            let def = printed_replacement(cx, c.source, c.index);
            let Some(asker) = printed_asker(cx, c.source, c.index, controller_of(cx, c.source, proposal)) else { return };
            def.reshape(cx, &asker, proposal);
        }
        Origin::Granted(timestamp) => {
            let Some((e, def)) = granted(cx, timestamp) else { return };
            let Some(asker) = granted_asker(cx, c.source, e) else { return };
            let reads = WithWords::effect(cx, &e);
            (def.apply)(&reads, &asker, e.affected, proposal);
        }
        // No other kind of effect applies to the mana a permanent produces.
        _ => {}
    }
}

/// Whether a replacement effect could apply to the mana a permanent tapped for mana produces (CR 106.12b): a permanent on the
/// battlefield whose card has one (`CardTable::mana_replaces`), or one a spell or ability made, still lasting. The guard that
/// keeps a tap for mana, and the advice on what one would produce, free of the production's proposal on nearly every board.
pub(crate) fn mana_may_be_replaced(cx: &Cx) -> bool {
    mana_may_be_replaced_in(cx.s(), cx.cards())
}

/// `mana_may_be_replaced`, of a position.
pub(crate) fn mana_may_be_replaced_in(s: &GameState, cards: &CardTable) -> bool {
    s.battlefield().iter().any(|&id| cards.texts(s, s.obj(id)).any(|c| cards.mana_replaces[c.0 as usize]))
        || s.effects.iter().any(|e| match e.kind {
            EffectKind::Replacement { card, index, .. } | EffectKind::ReplacementRule { card, index, .. } => {
                cards.get(card).granted_replacements[index as usize].kind == ReplacementKind::ManaProduction
            }
            _ => false,
        })
}

/// The mana a permanent tapped for mana produces (CR 106.12b): what is left of `production` once every replacement effect that
/// applies has, in the order its player chooses (CR 616.1), each once (CR 614.5).
pub(crate) fn mana_production(cx: &mut Cx, production: ManaProduction) -> ManaProduction {
    let mut proposal = Proposal::ManaProduction(production);
    apply(cx, &mut proposal);
    match proposal {
        Proposal::ManaProduction(production) => production,
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// Every outcome the replacement effects could leave of the mana a permanent tapped for mana would produce (CR 106.12b,
/// 616.1): each order its player could apply those that apply in, each judged again on the event as the one before left it
/// (CR 616.1f), and each "you may" taken or declined - `production` itself where none applies. "Taking into account any
/// applicable replacement effects in any possible order" is what a permanent could produce (CR 106.7). Judged on the board as
/// it is, as `mana_production` would judge it, and doing nothing: an effect's `then` is not run. What the player has to pay
/// with (`mana::available::available`), the types a permanent could produce, and what a mana ability's row says it adds are read from
/// it, so they agree with the mana the tap produces.
pub(crate) fn mana_outcomes(cx: &Cx, production: ManaProduction) -> Vec<ManaProduction> {
    fn walk(cx: &Cx, proposal: Proposal, applied: &mut Vec<Applied>, seen: &mut Vec<(Vec<Applied>, Proposal)>, out: &mut Vec<ManaProduction>) {
        // The same effects applied, whatever their order, to the same event: the same outcomes from here (doublers alike).
        let mut key = applied.clone();
        key.sort();
        if seen.iter().any(|(a, p)| *a == key && *p == proposal) {
            return;
        }
        seen.push((key, proposal));
        let found = candidates(cx, &proposal, applied, None, [None; 8]);
        if found.is_empty() {
            if let Proposal::ManaProduction(m) = proposal
                && !out.contains(&m)
            {
                out.push(m);
            }
            return;
        }
        for c in found {
            applied.push((c.source, c.index, c.origin));
            // Declined, it has had its opportunity, and the event goes on as it was (CR 614.5, 616.1).
            let optional = candidate_optional(cx, c);
            if optional {
                walk(cx, proposal, applied, seen, out);
            }
            let alternatives = if c.origin == Origin::Printed {
                let def = printed_replacement(cx, c.source, c.index);
                if let (Some(types), Proposal::ManaProduction(m)) = (def.mana_types, proposal)
                    && let Some(asker) = printed_asker(cx, c.source, c.index, controller_of(cx, c.source, &proposal)) {
                    let choices = { let _others = cx.others_text(); types(cx, &asker, m.permanent, m.player) };
                    choices.into_iter().map(|mana| {
                        let mut next = m;
                        next.mana = ManaPool::default();
                        next.mana.0[mana as usize] = m.total();
                        Proposal::ManaProduction(next)
                    }).collect::<Vec<_>>()
                } else { Vec::new() }
            } else { Vec::new() };
            if alternatives.is_empty() {
                let mut next = proposal;
                reshape(cx, &c, &mut next);
                walk(cx, next, applied, seen, out);
            } else {
                for next in alternatives { walk(cx, next, applied, seen, out); }
            }
            applied.pop();
        }
    }
    let mut out = Vec::new();
    walk(cx, Proposal::ManaProduction(production), &mut cx.lineage.clone(), &mut Vec::new(), &mut out);
    out
}

/// The types an announced-X color combination could produce through the replacement effects on its tap (CR 106.7):
/// each listed color, at the totals that can make a difference. A fixed-output replacement (`FixedManaReplacement`)
/// reads only whether the total reaches its threshold and the source, so [1, first threshold), [first, second), ...
/// each take one path - the color survives, or the first replacement leaves a fixed pool - and each interval's least
/// total stands for all of it, the last, unbounded one included. Any other mana replacement is tried at one mana and
/// at two: each printed one reads no amount (Ritual of Subdual's and Deep Water's "instead of any other type") or
/// multiplies it (Mana Reflection), and none reads more than whether there are two or more (Damping Sphere's). Mixed
/// colors add no distinct output type: every such replacement maps each unit, or the whole total, alike.
pub(crate) fn combination_types(cx: &Cx, permanent: ObjectId, player: PlayerId, colors: ColorSet,
    total: Option<u32>, restriction: Option<ManaRestriction>) -> u8 {
    if total == Some(0) { return 0; }
    let mut bounds = match total { Some(total) => vec![total], None => vec![1, 2] };
    if total.is_none() {
        for &id in cx.s().battlefield() {
            if !live(cx.s(), id) || cx.lost_all_abilities(id) { continue; }
            for (index, printed) in printed_replacements(cx, id).enumerate() {
                let def = printed.def;
                if def.kind != ReplacementKind::ManaProduction || def.in_graveyard
                    || cx.lineage.contains(&(id, index as u8, Origin::Printed)) { continue; }
                let Some(rule) = def.fixed_mana else { continue };
                let asker = printed.asker(cx, id, cx.controller(id), RuleList::Replacements);
                if (rule.source)(cx, &asker, permanent, player) && rule.minimum > 1 {
                    bounds.push(rule.minimum);
                }
            }
        }
    }
    bounds.sort_unstable();
    bounds.dedup();
    let mut types = 0;
    for total in bounds {
        for color in colors.iter() {
            let mut mana = ManaPool::default();
            mana.0[color.mana() as usize] = total;
            for outcome in mana_outcomes(cx, ManaProduction { permanent, player, to: player, mana, restriction, lasts: ManaLasts::Step }) {
                for m in Mana::ALL {
                    if outcome.mana.get(m) > 0 { types |= 1 << m as u8; }
                }
            }
        }
    }
    types
}

/// Whether a replacement effect might change damage about to be dealt ("it deals that much damage plus 1 instead"): one a
/// spell or ability made, or a permanent's on the battlefield with a damage replacement. Asked before the damage is
/// proposed, so it only says the amounts may not stay as they are.
pub(crate) fn damage_may_change(cx: &Cx) -> bool {
    let cards = cx.cards();
    cx.s().effects.iter().any(|e| match e.kind {
        EffectKind::Replacement { card, index, .. } | EffectKind::ReplacementRule { card, index, .. } => {
            cards.get(card).granted_replacements[index as usize].kind == ReplacementKind::Damage
        }
        _ => false,
    }) || cx.s().battlefield().iter().any(|&id| {
        live(cx.s(), id)
            && !cx.lost_all_abilities(id)
            && cards.texts(cx.s(), cx.s().obj(id)).any(|c| cards.get(c).replacements.iter().any(|r| r.kind == ReplacementKind::Damage))
    })
}

/// The prevention shields that would apply to this damage (CR 615.7), taken together: the source of the first, and how much
/// they have left to prevent between them, in the published bounded u32 domain. None where no
/// shield applies, or the damage can't be prevented (CR 615.12).
pub(crate) fn shields(cx: &Cx, d: &DamageEvent) -> Option<(ObjectId, u32)> {
    if !cx.s().effects.iter().any(|e| matches!(e.kind, EffectKind::Prevention { shield: Shield::Next(_), .. })) {
        return None;
    }
    if !crate::ops::damage_can_be_prevented(cx, d.source, d.target, d.combat) {
        return None;
    }
    let mut found: Option<(ObjectId, u32)> = None;
    for e in &cx.s().effects {
        let EffectKind::Prevention { card, index, to, shield: Shield::Next(left) } = e.kind else { continue };
        if !(to == Target::None || to == d.target) || (to.object().is_some() && !live(cx.s(), e.affected)) {
            continue;
        }
        let def = &cx.cards().get(card).granted_preventions[index as usize];
        let reads = WithWords::effect(cx, &e);
        if (def.applies)(&reads, &granted_prevention_asker(cx, &e, card, index), e.affected, d) {
            found = Some(found.map_or((e.source, u32::from(left)), |(s, n)| (s, n + u32::from(left))));
        }
    }
    found
}

/// Whether a prevention effect may prevent this damage (CR 615.12).
fn damage_can_be_prevented(cx: &Cx, d: &DamageEvent) -> bool {
    crate::ops::damage_can_be_prevented(cx, d.source, d.target, d.combat)
}

/// The life the prevention effects that prevented some of a damage event gain as part of it ("you gain life equal to the
/// damage prevented this way", `GrantedPreventionDef::gain_prevented`): one gain for each such effect, by its controller
/// (CR 609.1), of all it prevented of the event, in the order the effects first applied. CR 615.5 has the rest of a
/// prevention effect take place immediately after the prevention; CR 120.4's Worship and Awe Strike example places this
/// gain in the damage event itself ([5 damage is dealt to the defending player, the defending player gains 5 life]), so
/// it is one of the event's life results (CR 120.4c), replaced with the others and announced with them.
pub(crate) fn prevention_gains(cx: &Cx) -> Vec<(PlayerId, i64)> {
    cx.g.afterward.iter().flat_map(|event| &event.rest).filter_map(|rest| {
        let Afterward::Prevented { effect, parts } = rest else { return None };
        let EffectKind::Prevention { card, index, .. } = effect.kind else { return None };
        cx.cards().get(card).granted_preventions[index as usize].gain_prevented
            .then(|| (effect.controller, parts.iter().map(|p| i64::from(p.amount)).sum()))
    }).collect()
}

/// Prevents `amount` of the damage (CR 615.1) by the effect of `by`, and records it (CR 615.6, 615.13).
fn prevent(cx: &mut Cx, d: &mut DamageEvent, amount: u32, by: ObjectId) {
    let amount = amount.min(d.amount);
    if amount == 0 {
        return;
    }
    d.amount -= amount;
    cx.emit(Event::DamagePrevented { source: d.source, target: d.target, amount, combat: d.combat, by });
}

/// An object about to change zones (CR 614.1a, 614.1c): what remains of the move once every effect has applied.
pub fn zone_change(cx: &mut Cx, change: ZoneChange) -> ZoneChange {
    if !zone_change_possible(cx, &change) {
        return change;
    }
    let mut proposal = Proposal::ZoneChange(change);
    apply(cx, &mut proposal);
    match proposal {
        Proposal::ZoneChange(change) => change,
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// Counters that would be put on a permanent, or that one enters with (CR 122.6, 614.1a): how many of each kind
/// remain once every effect has applied. The permanent is judged as it is now, or as it would exist on the
/// battlefield if it is entering (CR 614.12). `putter` puts them (CR 122.6a). `effect` says an effect puts them, not a
/// cost or a turn-based action (`CounterPlacement::effect`). Called by the put path, `crate::counters`, alone.
pub(crate) fn counters(
    cx: &mut Cx,
    object: ObjectId,
    controller: PlayerId,
    putter: PlayerId,
    entering: bool,
    effect: bool,
    counts: [i32; CounterKind::COUNT],
) -> [i32; CounterKind::COUNT] {
    if counts.iter().all(|&n| n <= 0) {
        return counts;
    }
    // CR 101.2, 122.6: counters of a kind the permanent can't have put on it are not put on it (Melira, Sylvok Outcast's
    // "creatures you control can't have -1/-1 counters put on them"), entering with them included; no replacement effect sees
    // them, and none adds them back.
    let counts = without_banned(cx, object, controller, counts);
    if !possible(cx, Some(object)) || counts.iter().all(|&n| n <= 0) {
        return counts;
    }
    let mut proposal = Proposal::Counters(CounterPlacement { object, controller, entering, counts, putter, effect });
    apply(cx, &mut proposal);
    match proposal {
        Proposal::Counters(placement) => without_banned(cx, placement.object, placement.controller, placement.counts),
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// `counts` less every kind `object`, controlled by `controller`, can't have put on it (CR 101.2, 122.6).
pub(crate) fn without_banned(cx: &Cx, object: ObjectId, controller: PlayerId, mut counts: [i32; CounterKind::COUNT]) -> [i32; CounterKind::COUNT] {
    for (i, n) in counts.iter_mut().enumerate() {
        if *n > 0 && crate::static_rules::counters_banned(cx, cx.cards(), object, controller, CounterKind::ALL[i]) {
            *n = 0;
        }
    }
    counts
}

/// Counters `putter` would put on a player (CR 122.6, 122.6a): how many of each kind remain once every effect has applied.
/// Called by the put path, `crate::counters`, alone.
pub(crate) fn player_counters(cx: &mut Cx, player: PlayerId, putter: PlayerId, counts: crate::counters::PlayerCounts) -> crate::counters::PlayerCounts {
    if !possible(cx, None) {
        return counts;
    }
    let crate::counters::PlayerCounts { poison, energy, experience, rad } = counts;
    let mut proposal = Proposal::PlayerCounters(PlayerCounters { player, putter, poison, energy, experience, rad });
    apply(cx, &mut proposal);
    match proposal {
        Proposal::PlayerCounters(c) => crate::counters::PlayerCounts { poison: c.poison, energy: c.energy, experience: c.experience, rad: c.rad },
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// An instruction to draw cards (CR 121.2a): how many are drawn once every effect that changes the number has
/// applied, before any individual draw.
pub fn draw_count(cx: &mut Cx, player: PlayerId, count: u32) -> u32 {
    if !possible(cx, None) {
        return count;
    }
    let mut proposal = Proposal::DrawInstruction(DrawInstruction { player, count });
    apply(cx, &mut proposal);
    match proposal {
        Proposal::DrawInstruction(d) => d.count,
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// The instruction's modified count, and whether a replacement actually applied. Neither declining an optional
/// effect nor finding a replacement of a different event counts. No receipt is stored in the game state.
pub fn draw_count_with_receipt(cx: &mut Cx, player: PlayerId, count: u32) -> (u32, bool) {
    if !possible(cx, None) {
        return (count, false);
    }
    let mut proposal = Proposal::DrawInstruction(DrawInstruction { player, count });
    let mut replaced = false;
    apply_to_observed(cx, &mut proposal, None, Some(&mut replaced));
    match proposal {
        Proposal::DrawInstruction(d) => (d.count, replaced),
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// An instruction to mill cards (CR 701.17a): how many are milled once every effect that changes the number has applied
/// (CR 614.1a), before any card moves.
pub fn mill_count(cx: &mut Cx, player: PlayerId, count: u32) -> u32 {
    if !possible(cx, None) {
        return count;
    }
    let mut proposal = Proposal::Mill(MillInstruction { player, count });
    apply(cx, &mut proposal);
    match proposal {
        Proposal::Mill(m) => m.count,
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// A permanent about to connive (CR 701.50): the effects that replace it apply, each once (CR 614.5), doing what they do
/// in its place ("instead you draw a card", their `then`); the connive then goes on as it is. Two of them draw two cards.
pub fn would_connive(cx: &mut Cx, creature: ObjectId, count: u32) {
    if possible(cx, None) {
        apply(cx, &mut Proposal::Connive(Connive { creature, count }));
    }
}

/// A permanent about to explore (CR 701.44): the effects that replace it apply, each once (CR 614.5), doing what they do in
/// its place ("instead you scry 1", their `then`); the explore then goes on as it is. Two of them scry twice.
pub fn would_explore(cx: &mut Cx, creature: ObjectId) {
    if possible(cx, None) {
        apply(cx, &mut Proposal::Explore(Explore { creature }));
    }
}

/// A player about to proliferate (CR 701.34a), before anything is chosen: whether an effect has replaced the proliferate
/// (CR 614.1a), so that it does not happen (CR 614.6). What the effect does instead - "proliferate twice instead"
/// (`ReplacementDef::proliferates`), each of those a proliferate of its own that meets the effects not yet applied to this
/// one (CR 614.5, `Cx::lineage`) - is done as it applies. Nothing is looked at in a game where no replacement effect could
/// apply (`possible`).
pub fn would_proliferate(cx: &mut Cx, player: PlayerId, source: ObjectId) -> bool {
    if !possible(cx, None) {
        return false;
    }
    let mut proposal = Proposal::Proliferate(Proliferate { player, source, replaced: false });
    apply(cx, &mut proposal);
    matches!(proposal, Proposal::Proliferate(Proliferate { replaced: true, .. }))
}

/// Whether a lasting replacement effect a spell or ability made watches for events of `kind` (CR 611.2, 614.1): the guard of
/// the events only such an effect replaces - a permanent becoming tapped, a creature assigning combat damage - which no
/// static ability does.
pub(crate) fn lasting_replaces(cx: &Cx, kind: ReplacementKind) -> bool {
    let cards = cx.cards();
    cx.s().effects.iter().any(|e| match e.kind {
        EffectKind::Replacement { card, index, .. } | EffectKind::ReplacementRule { card, index, .. } => {
            cards.get(card).granted_replacements[index as usize].kind == kind
        }
        _ => false,
    })
}

/// An untapped permanent about to become tapped meets the effects that would replace it (CR 701.26a, 614.1, 616.1), each
/// doing what it does as it applies: Illusionary Mask's turns it face up. Whether it is still an untapped permanent to tap
/// (`ops::tap_quietly`, which then taps it). Out of line, reached only where some lasting effect is in the game.
#[cold]
#[inline(never)]
pub(crate) fn tap(cx: &mut Cx, permanent: ObjectId) -> bool {
    if !lasting_replaces(cx, ReplacementKind::Tap) {
        return true;
    }
    let mut proposal = Proposal::Tap(Tap { permanent, controller: cx.s().obj(permanent).controller });
    apply(cx, &mut proposal);
    live(cx.s(), permanent) && cx.s().obj(permanent).zone.is(ZoneKind::Battlefield) && !cx.s().obj(permanent).tapped
}

/// An attacking or blocking creature about to assign combat damage meets the effects that would replace it (CR 510.1, 614.1,
/// 616.1), each doing what it does as it applies: Illusionary Mask's turns it face up, and it then assigns as it is
/// (`turn::combat_damage`).
pub(crate) fn combat_damage_assignment(cx: &mut Cx, creature: ObjectId) {
    let mut proposal = Proposal::CombatDamageAssignment(CombatDamageAssignment { creature, controller: cx.s().obj(creature).controller });
    apply(cx, &mut proposal);
}

/// A permanent about to untap (CR 701.26b): the event once every effect that replaces it has applied, each once (CR 614.5),
/// its controller ordering several (CR 616.1) - stun counters' (CR 122.1d) among them. Nothing is changed here: the caller
/// carries out the untap, or what replaced it, with the event's other untaps (`ops::untap_together_in`, CR 614.6).
pub(crate) fn untap(cx: &mut Cx, untap: Untap) -> Untap {
    let mut proposal = Proposal::Untap(untap);
    apply(cx, &mut proposal);
    match proposal {
        Proposal::Untap(u) => u,
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// One card about to be drawn (CR 121.1, 121.6): whether an effect has replaced the draw, so that nothing is drawn. What
/// the effect does instead is done as it applies, before the draws of an instruction to draw several go on (CR 121.6b).
pub fn draw_replaced(cx: &mut Cx, player: PlayerId) -> bool {
    if !possible(cx, None) && !graveyard_replaces_draws(cx, player) {
        return false;
    }
    let mut proposal = Proposal::Draw(CardDraw { player, replaced: false });
    apply(cx, &mut proposal);
    matches!(proposal, Proposal::Draw(CardDraw { replaced: true, .. }))
}

/// Apply token-creation replacements to a creation, grouped by definition, copy and controller (CR 614.1a). Return the
/// resulting counts and token types. The creation is one event: the tokens each player would create are replaced together,
/// that player ordering the effects (CR 616.1), each asked once and applied once to all of them (`apply_to_parts`).
///
/// Beside each token made is the token asked for that it is one of "those tokens" for (CR 614.1a: an effect that changes how
/// many or what kind of tokens are made still makes those tokens), as its place in `tokens`: a run's tokens are dealt out
/// over the places of its run in turn, so under Doubling Season each place asked for has two. A token an effect added for a
/// group ("that many", "one of each": `PlusCount::ForTheGroup`) stands for the tokens asked for that the group stands for,
/// dealt out over them in the same way; one added for the whole event ("those tokens plus a [token]") stands for none.
///
/// A count is held at `ops::MOST_TOKENS_A_PLAYER_CONTROLS` as each effect applies (`normalize`), so doublers of doublers
/// never take one past what a `u32` holds, none of their arithmetic needs to saturate and no run is longer than that. How
/// many of them each player has room for is judged as they enter (`ops::token_room`, in `create_tokens_entering`), where a
/// token that is not created leaves its place to the next.
pub fn token_batch(cx: &mut Cx, tokens: &[(CardId, Option<Copiable>, PlayerId)]) -> Option<(Vec<(CardId, Option<Copiable>, PlayerId)>, Vec<Option<usize>>)> {
    if !possible(cx, None) {
        return None;
    }
    // The runs of one definition, copy and controller, in the order given, and where each starts.
    let mut groups: Vec<TokenCreation> = Vec::new();
    let mut starts: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let (token, copy, controller) = tokens[i];
        starts.push(i);
        let mut count = 0u32;
        while i < tokens.len() && tokens[i] == (token, copy, controller) {
            count += 1;
            i += 1;
        }
        groups.push(TokenCreation { controller, token, copy, count });
    }
    let mut after = groups.clone();
    // The groups an effect added to the event (`ReplacementDef::plus`), each with the run its tokens are made for, if any.
    let mut added: Vec<(TokenCreation, Option<usize>)> = Vec::new();
    // Each player's, the affected player's (CR 616.1), in the order they first appear.
    let mut done: Vec<PlayerId> = Vec::new();
    for g in &groups {
        if done.contains(&g.controller) {
            continue;
        }
        done.push(g.controller);
        let theirs: Vec<usize> = (0..groups.len()).filter(|&j| groups[j].controller == g.controller).collect();
        let mut parts: Vec<Proposal> = theirs.iter().map(|&j| Proposal::TokenCreation(groups[j])).collect();
        let mut made_for: Vec<Option<usize>> = theirs.iter().map(|&j| Some(j)).collect();
        apply_to_parts(cx, &mut parts, &mut made_for);
        let mut parts = parts.into_iter().zip(made_for).map(|(part, run)| match part {
            Proposal::TokenCreation(t) => (t, run),
            _ => unreachable!("an effect cannot change the kind of the event"),
        });
        for (&j, (t, _)) in theirs.iter().zip(parts.by_ref()) {
            after[j] = t;
        }
        added.extend(parts);
    }
    // Keep the final replacement’s token definition and copy values (CR 614.1a).
    let changed = !added.is_empty() || groups.iter().zip(&after).any(|(b, a)| a.count != b.count || a.token != b.token || a.copy != b.copy);
    if !changed {
        return None;
    }
    let mut out: Vec<(CardId, Option<Copiable>, PlayerId)> = Vec::with_capacity(tokens.len());
    let mut stands_for: Vec<Option<usize>> = Vec::with_capacity(tokens.len());
    for ((b, a), &start) in groups.iter().zip(&after).zip(&starts) {
        out.extend(std::iter::repeat((a.token, a.copy, b.controller)).take(a.count as usize));
        stands_for.extend((0..a.count as usize).map(|t| Some(start + t % b.count as usize)));
    }
    for &(a, run) in &added {
        out.extend(std::iter::repeat((a.token, a.copy, a.controller)).take(a.count as usize));
        stands_for.extend((0..a.count as usize).map(|t| run.map(|j| starts[j] + t % groups[j].count as usize)));
    }
    Some((out, stands_for))
}

/// Damage about to be dealt (CR 614.1a, 120.3): what remains of it once every effect has applied - how much, and whom it
/// is dealt to, which a redirection ("is dealt to this creature instead") changes, after which the effects not yet
/// applied are judged again against the new recipient and its controller orders them (CR 614.6, 616.1f).
#[cfg(test)]
pub(crate) fn damage(cx: &mut Cx, event: DamageEvent) -> DamageEvent {
    if !possible(cx, None) && shield_damage_applies(cx, &event).is_none() {
        return event;
    }
    let mut proposal = Proposal::Damage(event);
    apply_to(cx, &mut proposal, None);
    match proposal {
        Proposal::Damage(event) => event,
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

/// One source's damage to one recipient after the entire event is formed.
/// Private provenance retains original returns without fragmenting the damage
/// record seen by prevention, toxic or damage triggers.
pub(crate) struct DamagePart {
    pub event: DamageEvent,
    pub origins: Vec<(Option<usize>, i64)>,
}

impl DamagePart {
    fn original(event: DamageEvent, index: usize) -> Self {
        Self { event: DamageEvent { amount: event.amount.max(0), ..event }, origins: vec![(Some(index), i64::from(event.amount))] }
    }

    /// Reductions consume the caller's stable assignment order. Increases keep
    /// each assignment's proportional share; remainders stay in that same order.
    /// Attribution never creates separate native damage events.
    fn resize(&mut self, total: i64) {
        let total = total.max(0);
        let before: i64 = self.origins.iter().map(|(_, n)| *n).sum();
        if total <= before {
            let mut remove = before - total;
            for (_, n) in &mut self.origins {
                let take = (*n).min(remove);
                *n -= take;
                remove -= take;
            }
        } else if before > 0 {
            let mut assigned = 0;
            for (_, n) in &mut self.origins {
                *n = (i128::from(*n) * i128::from(total) / i128::from(before)) as i64;
                assigned += *n;
            }
            let mut remainder = total - assigned;
            for (_, n) in &mut self.origins {
                if remainder == 0 { break; }
                *n += 1;
                remainder -= 1;
            }
        } else if total > 0 {
            self.origins.push((None, total));
        }
    }

    fn take(&mut self, mut amount: i64) -> Vec<(Option<usize>, i64)> {
        let mut taken = Vec::new();
        for (origin, n) in &mut self.origins {
            let part = (*n).min(amount);
            if part > 0 { taken.push((*origin, part)); }
            *n -= part;
            amount -= part;
        }
        taken
    }
}

struct PendingDamage {
    part: DamagePart,
    applied: Vec<Applied>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DamageScope {
    source: ObjectId,
    target: Target,
    combat: bool,
}
impl DamageScope {
    fn of(d: &DamageEvent) -> Self {
        Self {
            source: d.source,
            target: d.target,
            combat: d.combat,
        }
    }
}
#[derive(Clone)]
struct PreventionReceipt {
    effect: Applied,
    scope: DamageScope,
    capacity: u32,
    spent: u32,
}
/// Ephemeral specific-allowance receipts for one native damage event. Pure replacement components share them;
/// nested damage calls are separate events at another time and save/restore an independent context (615.10).
/// No position, history, observation or per-card scratch field retains it.
#[derive(Clone, Default)]
pub(crate) struct DamageContext {
    receipts: Vec<PreventionReceipt>,
}
impl DamageContext {
    fn allowance(&self, effect: Applied, scope: DamageScope) -> Option<(u32, u32)> {
        self.receipts
            .iter()
            .find(|r| r.effect == effect && r.scope == scope)
            .map(|r| (r.capacity, r.spent))
    }
    fn freeze(&mut self, effect: Applied, scope: DamageScope, capacity: u32) {
        if self.allowance(effect, scope).is_none() {
            self.receipts.push(PreventionReceipt {
                effect,
                scope,
                capacity,
                spent: 0,
            });
        }
    }
    fn applied(&mut self, effect: Applied, scope: DamageScope, spent: u32) {
        // The allowance is frozen as the effect first applies to the event (`freeze`).
        let Some(r) = self.receipts.iter_mut().find(|r| r.effect == effect && r.scope == scope) else { return };
        r.spent += spent;
    }
}

fn same_damage(a: &DamageEvent, b: &DamageEvent) -> bool {
    DamageScope::of(a) == DamageScope::of(b)
}
fn is_prevention(origin: Origin) -> bool {
    matches!(
        origin,
        Origin::Protection
            | Origin::Prevention
            | Origin::GrantedPrevention(_)
            | Origin::ShieldCounter
    )
}
fn specific(cx: &Cx, key: Applied) -> Option<PreventionAmountFn> {
    if key.2 == Origin::Prevention
        && let PreventionAmount::Specific(amount) = printed_prevention(cx, key.0, key.1).amount
    {
        Some(amount)
    } else {
        None
    }
}
fn groups(parts: &[PendingDamage]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        if let Some(group) = out
            .iter_mut()
            .find(|g| same_damage(&parts[g[0]].part.event, &p.part.event))
        {
            group.push(i);
        } else {
            out.push(vec![i]);
        }
    }
    out
}
fn aggregate(parts: &[PendingDamage], indices: &[usize]) -> DamagePart {
    let mut event = parts[indices[0]].part.event;
    event.amount = 0;
    let mut origins = Vec::new();
    for &i in indices {
        event.amount += parts[i].part.event.amount;
        event.heal_marked |= parts[i].part.event.heal_marked;
        event.shielded = event.shielded.or(parts[i].part.event.shielded);
        origins.extend_from_slice(&parts[i].part.origins);
    }
    origins.sort_by_key(|(origin, _)| origin.unwrap_or(usize::MAX));
    DamagePart { event, origins }
}
fn eligibility(cx: &Cx, parts: &[PendingDamage], group: &[usize], key: Applied) -> Vec<usize> {
    if specific(cx, key).is_some() {
        let scope = DamageScope::of(&parts[group[0]].part.event);
        // Freeze only when chosen; a zero first application is still an explicit allowance of zero.
        match cx.damage.as_ref().and_then(|c| c.allowance(key, scope)) {
            Some((capacity, spent)) if capacity <= spent => Vec::new(),
            _ => group.to_vec(),
        }
    } else {
        group
            .iter()
            .copied()
            .filter(|&i| !parts[i].applied.contains(&key))
            .collect()
    }
}

fn formed_candidates(cx: &Cx, parts: &[PendingDamage], group: &[usize]) -> Vec<Candidate> {
    let event = aggregate(parts, group).event;
    candidates_for(cx, &Proposal::Damage(event), &[], None, [None; 8], &|key| {
        let eligible = eligibility(cx, parts, group, key);
        // The part an effect has not had its opportunity at may be damage already prevented to 0, which is no event to
        // replace any more (CR 615.1, 614.6), whatever else the group holds.
        if eligible.is_empty() {
            return None;
        }
        let part = aggregate(parts, &eligible).event;
        (part.amount > 0).then_some(Proposal::Damage(part))
    })
}
fn ancestors(parts: &[PendingDamage], selected: &[usize], key: Applied) -> Vec<Applied> {
    let mut out = Vec::new();
    for &i in selected {
        for &a in &parts[i].applied {
            if a != key && !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out
}
/// Use the established exact attribution policy over the selected quantity, without coalescing its effect histories.
fn resize_selected(parts: &mut [PendingDamage], selected: &[usize], total: i64) {
    let mut slots = Vec::new();
    for &i in selected {
        for (j, &(origin, n)) in parts[i].part.origins.iter().enumerate() {
            slots.push((origin.unwrap_or(usize::MAX), i, j, n));
        }
    }
    slots.sort_by_key(|&(origin, i, j, _)| (origin, i, j));
    let mut allocation = DamagePart {
        event: parts[selected[0]].part.event,
        origins: slots
            .iter()
            .enumerate()
            .map(|(k, s)| (Some(k), s.3))
            .collect(),
    };
    allocation.resize(total);
    for (slot, n) in allocation.origins {
        if let Some(slot) = slot {
            let (_, i, j, _) = slots[slot];
            parts[i].part.origins[j].1 = n;
        } else {
            parts[selected[0]].part.origins.push((None, n));
        }
    }
    for &i in selected {
        parts[i].part.event.amount = parts[i].part.origins.iter().map(|(_, n)| *n).sum::<i64>().max(0) as u32;
    }
}
fn distribute(
    parts: &mut Vec<PendingDamage>,
    selected: &[usize],
    after: DamageEvent,
    added: Vec<DamageComponent>,
    mut lineage: Vec<Applied>,
    key: Applied,
) {
    let redirected: i64 = added
        .iter()
        .map(|c| match c {
            DamageComponent::Redirected { amount, .. } => i64::from(*amount),
            _ => 0,
        })
        .sum();
    resize_selected(
        parts,
        selected,
        i64::from(after.amount) + redirected,
    );
    if !lineage.contains(&key) {
        lineage.push(key);
    }
    for &i in selected {
        let amount = parts[i].part.event.amount;
        parts[i].part.event = DamageEvent { amount, ..after };
        if !parts[i].applied.contains(&key) {
            parts[i].applied.push(key);
        }
    }
    for component in added {
        match component {
            DamageComponent::Additional(event) => {
                let event = DamageEvent {
                    amount: event.amount.max(0),
                    ..event
                };
                let applied = lineage.clone();
                parts.push(PendingDamage {
                    part: DamagePart {
                        event,
                        origins: vec![(None, i64::from(event.amount))],
                    },
                    applied,
                });
            }
            DamageComponent::Redirected { target, amount } => {
                let mut left = amount.max(0);
                let mut order = selected.to_vec();
                order.sort_by_key(|&i| {
                    (
                        parts[i]
                            .part
                            .origins
                            .iter()
                            .filter_map(|(o, n)| (*n > 0).then_some(*o).flatten())
                            .min()
                            .unwrap_or(usize::MAX),
                        i,
                    )
                });
                for i in order {
                    let take = left.min(parts[i].part.event.amount);
                    if take == 0 {
                        continue;
                    }
                    let origins = parts[i].part.take(i64::from(take));
                    parts[i].part.event.amount -= take;
                    let event = DamageEvent {
                        target,
                        amount: take,
                        heal_marked: false,
                        shielded: None,
                        ..after
                    };
                    // The redirected part is the same event modified (CR 614.5): every effect that has had its
                    // opportunity at it, a prevention effect among them, has had it at what it became.
                    let applied = parts[i].applied.clone();
                    parts.push(PendingDamage {
                        part: DamagePart { event, origins },
                        applied,
                    });
                    left -= take;
                }
            }
        }
    }
}
fn finish_damage(parts: &[PendingDamage]) -> Vec<DamagePart> {
    let mut out: Vec<_> = groups(parts).iter().map(|g| aggregate(parts, g)).collect();
    out.sort_by_key(|p| {
        p.origins
            .iter()
            .filter_map(|(origin, amount)| (*amount > 0).then_some(*origin).flatten())
            .min()
            .unwrap_or(usize::MAX)
    });
    out
}
struct DamagePlan {
    order: Vec<DamageScope>,
    established: Vec<DamageScope>,
    shields: Vec<u32>,
    choosers: Vec<(DamageScope, PlayerId)>,
    eligible: Vec<DamageScope>,
}
impl DamagePlan {
    fn new(cx: &mut Cx, events: &[DamageEvent]) -> Self {
        let plan = crate::ops::damage_source_order(cx, events);
        Self {
            order: plan
                .order
                .into_iter()
                .map(|i| DamageScope::of(&events[i]))
                .collect(),
            established: plan
                .established
                .into_iter()
                .map(|i| DamageScope::of(&events[i]))
                .collect(),
            shields: Self::shields(cx),
            choosers: events
                .iter()
                .map(|e| (DamageScope::of(e), affected(cx, &Proposal::Damage(*e))))
                .collect(),
            eligible: events
                .iter()
                .filter(|e| shields(cx, e).is_some())
                .map(DamageScope::of)
                .collect(),
        }
    }
    fn shields(cx: &Cx) -> Vec<u32> {
        cx.s()
            .effects
            .iter()
            .filter_map(|e| {
                matches!(
                    e.kind,
                    EffectKind::Prevention {
                        shield: Shield::Next(_),
                        ..
                    }
                )
                .then_some(e.timestamp)
            })
            .collect()
    }
    fn valid(&self, cx: &Cx, events: &[DamageEvent]) -> bool {
        events.iter().all(|e| {
            self.order.contains(&DamageScope::of(e))
                && self
                    .choosers
                    .contains(&(DamageScope::of(e), affected(cx, &Proposal::Damage(*e))))
        }) && Self::shields(cx).iter().all(|t| self.shields.contains(t))
            && events
                .iter()
                .filter(|e| shields(cx, e).is_some())
                .all(|e| self.eligible.contains(&DamageScope::of(e)))
    }
}
fn damage_event_inner(
    cx: &mut Cx,
    events: &[DamageEvent],
    shielded: &mut Vec<ObjectId>,
) -> Vec<DamagePart> {
    let mut parts: Vec<_> = events
        .iter()
        .enumerate()
        .map(|(i, &event)| {
            // A new native damage call is another event/time (615.10), even inside a replacement callback.
            // True replacement ancestor opportunities still inherit (614.5); prevention opportunities do not.
            let applied = cx
                .lineage
                .iter()
                .copied()
                .filter(|a| !is_prevention(a.2))
                .collect();
            PendingDamage {
                part: DamagePart::original(event, i),
                applied,
            }
        })
        .collect();
    let mut plan: Option<DamagePlan> = None;
    loop {
        for p in &mut parts {
            if let Some(&id) = shielded
                .iter()
                .find(|&&id| p.part.event.target == Target::Object(id))
            {
                p.part.event.shielded = Some(id);
            }
        }
        let grouped = groups(&parts);
        let events: Vec<_> = grouped.iter().map(|g| aggregate(&parts, g).event).collect();
        if plan.as_ref().is_none_or(|p| !p.valid(cx, &events)) {
            plan = Some(DamagePlan::new(cx, &events));
        }
        let Some(current) = plan.as_ref() else { break };
        let order: Vec<_> = current
            .order
            .iter()
            .filter_map(|scope| events.iter().position(|e| DamageScope::of(e) == *scope))
            .collect();
        let mut choice = None;
        let mut unasked = false;
        for at in order {
            let group = &grouped[at];
            let found = formed_candidates(cx, &parts, group);
            if !found.is_empty() {
                if !current.established.contains(&DamageScope::of(&events[at])) {
                    unasked = true;
                    break;
                }
                let proposal = Proposal::Damage(events[at]);
                let pick = if found.len() > 1 && !found.iter().all(|c| prevents_all(cx, c)) {
                    // Identical effects have had their opportunity at the same parts of the damage (CR 614.5, RX-12).
                    let eligible = |cx: &Cx, c: Candidate| eligibility(cx, &parts, group, (c.source, c.index, c.origin));
                    let alike = |cx: &Cx, a: Candidate, b: Candidate| eligible(cx, a) == eligible(cx, b);
                    cx.instruction(
                        |cx| cx.own_text(false, |cx| choose_among(cx, &proposal, &found, std::slice::from_ref(&proposal), &alike)),
                        |_| true,
                    )
                } else {
                    Some(0)
                };
                let Some(pick) = pick else {
                    // A concession changed the participants while choosing. Rebuild the event's APNAP plan.
                    unasked = true;
                    break;
                };
                choice = Some((group.clone(), found[pick]));
                break;
            }
            if events[at].amount > 0
                && let Some(by) = crate::ops::protection_prevents(
                    cx,
                    events[at].source,
                    events[at].target,
                    events[at].combat,
                )
            {
                let mut result = aggregate(&parts, group);
                prevent(cx, &mut result.event, events[at].amount, by);
                resize_selected(&mut parts, group, i64::from(result.event.amount));
            }
        }
        if unasked {
            plan = Some(DamagePlan::new(cx, &events));
            continue;
        }
        let Some((group, candidate)) = choice else {
            break;
        };
        let key = (candidate.source, candidate.index, candidate.origin);
        if candidate_optional(cx, candidate) && cx.concessions_here() {
            plan = None;
            continue;
        }
        if let Origin::Granted(timestamp) = candidate.origin
            && granted(cx, timestamp).is_some_and(|(_, d)| d.once)
        {
            let Some((&effect, def)) = granted(cx, timestamp) else { break };
            // Eligibility is captured for the whole once-only event before it changes any original assignment.
            let snapshots: Vec<_> = groups(&parts)
                .iter()
                .filter(|g| formed_candidates(cx, &parts, g).contains(&candidate))
                .map(|g| eligibility(cx, &parts, g, key))
                .collect();
            // A once-only effect takes the whole event (CR 614.1a): it is about one damage only when the event is one.
            let about = match snapshots.as_slice() {
                [one] => Some(Proposal::Damage(aggregate(&parts, one).event)),
                _ => None,
            };
            if def.optional.is_some_and(|q| !takes(cx, effect.controller, candidate.source, q, about.as_ref())) {
                for selected in snapshots {
                    for i in selected { if !parts[i].applied.contains(&key) { parts[i].applied.push(key); } }
                }
                continue;
            }
            let mut took = false;
            for selected in snapshots {
                let before = aggregate(&parts, &selected).event;
                let mut proposal = Proposal::Damage(before);
                let mut lineage = ancestors(&parts, &selected, key);
                lineage.push(key);
                let outer = std::mem::replace(&mut cx.lineage, lineage.clone());
                let mut added = Vec::new();
                took |= cx.instruction(
                    |cx| {
                        cx.own_text(false, |cx| {
                            apply_granted(
                                cx,
                                &mut proposal,
                                candidate.source,
                                effect,
                                def,
                                &lineage,
                                false,
                                &mut added,
                            )
                        })
                    },
                    |_| true,
                );
                cx.lineage = outer;
                let after = match proposal { Proposal::Damage(after) => after, _ => before };
                if let Some(id) = after.shielded
                    && !shielded.contains(&id)
                {
                    shielded.push(id);
                }
                distribute(&mut parts, &selected, after, added, lineage, key);
            }
            if took {
                used_up(cx, timestamp);
            }
        } else {
            let selected = eligibility(cx, &parts, &group, key);
            let before = aggregate(&parts, &selected).event;
            let mut proposal = Proposal::Damage(before);
            let outer = std::mem::replace(&mut cx.lineage, ancestors(&parts, &selected, key));
            let progress = cx.instruction(
                |cx| {
                    cx.own_text(false, |cx| {
                        apply_each(cx, &mut proposal, None, true, Some(candidate), &mut [None; 8], None)
                    })
                },
                |_| true,
            );
            cx.lineage = outer;
            let after = match proposal { Proposal::Damage(after) => after, _ => before };
            if let Some(id) = after.shielded
                && !shielded.contains(&id)
            {
                shielded.push(id);
            }
            match progress {
                Some(DamageProgress::Expanded { added, applied }) => distribute(&mut parts, &selected, after, added, applied, key),
                // It no longer applied to its part: it has had its opportunity there (CR 614.5), and does nothing.
                None => {
                    let marked = if selected.is_empty() { &group } else { &selected };
                    for &i in marked {
                        if !parts[i].applied.contains(&key) {
                            parts[i].applied.push(key);
                        }
                    }
                }
            }
        }
    }
    finish_damage(&parts)
}

/// Forms replacement-introduced damage atomically (120.4b-d), retaining per-effect original lineage (614.5) and the
/// distinct source-event allowance of specific static prevention (615.10). Final records alone coalesce for triggers.
pub(crate) fn damage_event(
    cx: &mut Cx,
    events: &[DamageEvent],
    shielded: &mut Vec<ObjectId>,
) -> Vec<DamagePart> {
    if !possible(cx, None)
        && events
            .iter()
            .all(|d| shield_damage_applies(cx, d).is_none())
    {
        let parts: Vec<_> = events
            .iter()
            .enumerate()
            .map(|(i, &e)| PendingDamage {
                part: DamagePart::original(e, i),
                applied: Vec::new(),
            })
            .collect();
        let mut out = finish_damage(&parts);
        for p in &mut out {
            let d = p.event;
            if d.amount > 0
                && let Some(by) = crate::ops::protection_prevents(cx, d.source, d.target, d.combat)
            {
                prevent(cx, &mut p.event, d.amount, by);
                p.resize(i64::from(p.event.amount));
            }
        }
        return out;
    }
    let saved = cx.damage.take();
    let lineage = cx.lineage.clone();
    cx.damage = Some(Box::default());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        damage_event_inner(cx, events, shielded)
    }));
    cx.damage = saved;
    if result.is_err() {
        cx.lineage = lineage;
    }
    match result {
        Ok(parts) => parts,
        Err(panic) => std::panic::resume_unwind(panic),
    }
}

/// Life `player` is about to gain (`amount` above zero) or lose (below zero) (CR 119.3, 614.1a): what remains of it once
/// every effect has applied, in the order the player chooses (CR 616.1), each judged again on the event as the one
/// before it left it (CR 616.1f), so a gain turned into a loss meets the effects on losing life. Zero is no event
/// (CR 119.10). `paid`: it is life the player pays (CR 119.4, `LifeChange::paid`).
pub fn life_change(cx: &mut Cx, player: PlayerId, amount: i32, paid: bool) -> i32 {
    if !possible(cx, None) {
        return amount;
    }
    let mut proposal = Proposal::LifeChange(if paid { LifeChange::paying(player, amount) } else { LifeChange::of(player, amount) });
    apply(cx, &mut proposal);
    match proposal {
        Proposal::LifeChange(l) => l.amount,
        _ => unreachable!("an effect cannot change the kind of the event"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Game;
    use cantrip_state::{Frame, FrameKind};

    const ME: PlayerId = PlayerId(0);

    fn you_would_draw(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
        matches!(proposal, Proposal::Draw(d) if d.player == asker.controller)
    }

    fn instead(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
        if let Proposal::Draw(d) = proposal {
            d.replaced = true;
        }
    }

    fn draw_two(g: &mut dyn cantrip_api::Game, asker: &Asker, _: &[Replaced]) -> Vec<Together> {
        g.draw(asker.controller, 2);
        Vec::new()
    }

    fn gain_one(g: &mut dyn cantrip_api::Game, asker: &Asker, _: &[Replaced]) -> Vec<Together> {
        g.gain_life(asker.controller, 1);
        Vec::new()
    }

    /// "Each player can't draw more than one card each turn."
    fn one_each_turn(q: &dyn Query, _: &Asker, player: PlayerId, n: u32) -> bool {
        q.history().drawn(player) as u32 + n > 1
    }

    static FILLER: CardDef = CardDef { name: "Filler", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
    /// "If you would draw a card, draw two cards instead."
    static DOUBLER: CardDef = CardDef {
        name: "Doubler",
        types: TypeSet::of(&[CardType::Enchantment]),
        replacements: &[replacement(ReplacementKind::Draw, you_would_draw, instead, "draws two cards instead").draws(2)],
        ..CardDef::BLANK
    };
    /// "If you would draw a card, you gain 1 life instead."
    static GAINER: CardDef = CardDef {
        name: "Gainer",
        types: TypeSet::of(&[CardType::Enchantment]),
        replacements: &[replacement(ReplacementKind::Draw, you_would_draw, instead, "gains 1 life instead").then(gain_one)],
        ..CardDef::BLANK
    };
    static ASK: Question = Question::new("Gain", "gain 1 life instead?", "", "Gain", "Draw");
    /// "If you would draw a card, you may gain 1 life instead", functioning in its owner's graveyard alone, as dredge does.
    static GRAVE_GAINER: CardDef = CardDef {
        name: "Grave Gainer",
        types: TypeSet::of(&[CardType::Creature]),
        replacements: &[replacement(ReplacementKind::Draw, you_would_draw, instead, "may gain 1 life instead")
            .then(gain_one)
            .optional(&ASK)
            .in_graveyard()],
        ..CardDef::BLANK
    };
    fn an_opponent_would_draw(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
        matches!(proposal, Proposal::Draw(d) if d.player != asker.controller)
    }
    static SKIP: Question = Question::new("Skip", "have that draw not happen?", "", "Skip", "Let it");
    /// "If an opponent would draw a card, you may have them draw nothing instead."
    static DENIER: CardDef = CardDef {
        name: "Denier",
        types: TypeSet::of(&[CardType::Enchantment]),
        replacements: &[replacement(ReplacementKind::Draw, an_opponent_would_draw, instead, "draws nothing instead").optional(&SKIP)],
        ..CardDef::BLANK
    };
    fn any_draw(_: &dyn Query, _: &Asker, _: ObjectId, p: &Proposal) -> bool {
        matches!(p, Proposal::Draw(_))
    }
    fn skip_draw(q: &dyn Query, asker: &Asker, _: ObjectId, p: &mut Proposal) {
        instead(q, asker, p);
    }
    static LASTING_DENIER: CardDef = CardDef {
        name: "Lasting optional replacement probe",
        types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::Draw, any_draw, skip_draw, "skip the draw").optional(&SKIP)],
        ..CardDef::BLANK
    };
    static LASTING_ONCE: CardDef = CardDef {
        name: "Lasting once optional probe",
        types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::Draw, any_draw, skip_draw, "skip the next draw").optional(&SKIP).once()],
        ..CardDef::BLANK
    };
    fn captured_applies(q: &dyn Query, _: &Asker, _: ObjectId, p: &Proposal) -> bool {
        q.replacement_value() > 0 && matches!(p, Proposal::Draw(_))
    }
    fn captured_then(g: &mut dyn cantrip_api::Game, a: &Asker, _: ObjectId, _: &[Replaced]) -> Vec<Together> {
        let value = g.replacement_value();
        g.gain_life(a.controller, value as i32);
        Vec::new()
    }
    static CAPTURE: CardDef = CardDef {
        name: "Captured value probe", types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::Draw, captured_applies, skip_draw, "gain captured life").then(captured_then).show_captured_value().once()],
        ..CardDef::BLANK
    };
    #[test]
    fn captured_effects_keep_independent_values_through_consumption_and_clone() {
        for (choice, first, second) in [(0, 21, 24), (1, 23, 24)] {
            let mut g = game(&[(&CAPTURE, Zone::BATTLEFIELD)], vec![Answer::Index(choice)]);
            let source = g.state.battlefield()[0];
            let card = g.cards.id_of(&CAPTURE);
            let frame = g.state.agenda.len() - 1;
            let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            for value in [1, 3] {
                cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value, player: None }, Duration::EndOfTurn);
            }
            let mut copied = g.clone();
            let before = g.state.clone();
            let mark = g.state.mark();
            let log = g.log.len();
            assert_eq!(draw(&mut g, 1).2, first);
            let after = g.state.clone();
            g.state.rollback(mark);
            g.log.truncate(log);
            assert!(g.state == before);
            assert_eq!(draw(&mut g, 1).2, first);
            assert!(g.state == after);
            assert_eq!(draw(&mut copied, 1).2, first);
            assert_eq!(draw(&mut g, 1).2, second);
            assert_eq!(draw(&mut copied, 1).2, second);
        }
    }
    #[test]
    fn captured_order_prompt_identifies_each_public_value() {
        let mut g = game(&[(&CAPTURE, Zone::BATTLEFIELD)], vec![]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&CAPTURE);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        for value in [1, 3] {
            cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value, player: None }, Duration::EndOfTurn);
        }
        crate::ops::draw_cards(&mut cx, ME, 1);
        let request = cx.s().agenda[frame].pending.as_ref().expect("replacement choice");
        let RequestKind::ChooseReplacement { sources, hints, .. } = &request.kind else { panic!("replacement choice") };
        assert_eq!(sources, &[source, source]);
        assert_eq!(hints.iter().map(|s| s.as_ref()).collect::<Vec<_>>(), ["gain captured life (value: 1)", "gain captured life (value: 3)"]);
    }
    static PRIVATE: CardDef = CardDef {
        name: "Private capture probe", types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::Draw, captured_applies, skip_draw, "gain captured life").then(captured_then).once()],
        ..CardDef::BLANK
    };
    #[test]
    fn captured_order_prompt_keeps_unmarked_values_private() {
        let mut g = game(&[(&PRIVATE, Zone::BATTLEFIELD)], vec![]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&PRIVATE);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        for value in [1, 3] {
            cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value, player: None }, Duration::EndOfTurn);
        }
        crate::ops::draw_cards(&mut cx, ME, 1);
        let request = cx.s().agenda[frame].pending.as_ref().expect("replacement choice");
        let RequestKind::ChooseReplacement { hints, .. } = &request.kind else { panic!("replacement choice") };
        assert_eq!(hints.iter().map(|s| s.as_ref()).collect::<Vec<_>>(), ["gain captured life", "gain captured life"]);
    }
    fn captured_choice_then(g: &mut dyn cantrip_api::Game, a: &Asker, _: ObjectId, _: &[Replaced]) -> Vec<Together> {
        let value = g.replacement_value();
        if let Ok(Answer::Yes) = g.ask(a.controller, RequestKind::May { source: a.source, purpose: Purpose::Ask(&SKIP) }) {
            g.gain_life(a.controller, value as i32);
        }
        Vec::new()
    }
    static CAPTURE_CHOICE: CardDef = CardDef {
        name: "Captured choice probe", types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::Draw, captured_applies, skip_draw, "choose captured life").then(captured_choice_then).once()],
        ..CardDef::BLANK
    };
    #[test]
    fn captured_value_survives_choice_suspension_and_replay() {
        let mut g = game(&[(&CAPTURE_CHOICE, Zone::BATTLEFIELD)], vec![]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&CAPTURE_CHOICE);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 3, player: None }, Duration::EndOfTurn);
        let mark = g.state.mark();
        let log = g.log.len();
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        crate::ops::draw_cards(&mut cx, ME, 1);
        assert!(cx.s().agenda[frame].pending.is_some());
        g.state.rollback(mark);
        g.log.truncate(log);
        let mut no = g.clone();
        g.state.update_frame(frame, |f| f.answers.push((None, Answer::Yes)));
        no.state.update_frame(frame, |f| f.answers.push((None, Answer::No)));
        assert_eq!(draw(&mut g, 1).2, 23);
        assert_eq!(draw(&mut no, 1).2, 20);
        assert!(!g.state.effects.iter().any(|e| matches!(e.kind, EffectKind::ReplacementRule { .. })));
        assert!(!no.state.effects.iter().any(|e| matches!(e.kind, EffectKind::ReplacementRule { .. })));
    }
    fn captured_nested_then(g: &mut dyn cantrip_api::Game, a: &Asker, _: ObjectId, _: &[Replaced]) -> Vec<Together> {
        let value = g.replacement_value();
        g.gain_life(a.controller, value as i32);
        g.draw(a.controller, 1);
        Vec::new()
    }
    static CAPTURE_NESTED: CardDef = CardDef {
        name: "Nested captured value probe", types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::Draw, captured_applies, skip_draw, "gain life and draw").then(captured_nested_then).once()],
        ..CardDef::BLANK
    };
    #[test]
    fn captured_once_effects_survive_source_departure_and_apply_to_nested_draw() {
        for choice in [0, 1] {
            let mut g = game(&[(&CAPTURE_NESTED, Zone::BATTLEFIELD)], vec![Answer::Index(choice)]);
            let source = g.state.battlefield()[0];
            let card = g.cards.id_of(&CAPTURE_NESTED);
            let frame = g.state.agenda.len() - 1;
            let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            for value in [1, 3] {
                cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value, player: None }, Duration::EndOfTurn);
            }
            cx.st().update_obj(source, |o| o.controller = PlayerId(1));
            cantrip_api::Game::exile(&mut cx, source);
            assert_eq!(draw(&mut g, 1), (8, 9, 24));
            assert!(!g.state.effects.iter().any(|e| matches!(e.kind, EffectKind::ReplacementRule { .. })));
        }
    }
    fn captured_mana_applies(q: &dyn Query, _: &Asker, _: ObjectId, p: &Proposal) -> bool {
        q.replacement_value() > 0 && matches!(p, Proposal::ManaProduction(_))
    }
    fn captured_mana_apply(q: &dyn Query, _: &Asker, _: ObjectId, p: &mut Proposal) {
        if let Proposal::ManaProduction(m) = p { m.mana.0[Mana::G as usize] = q.replacement_value(); }
    }
    static CAPTURE_MANA: CardDef = CardDef {
        name: "Captured mana probe", types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::ManaProduction, captured_mana_applies, captured_mana_apply, "captured mana")],
        ..CardDef::BLANK
    };
    #[test]
    fn captured_value_is_used_in_hypothetical_and_actual_mana() {
        let mut g = game(&[(&CAPTURE_MANA, Zone::BATTLEFIELD)], vec![]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&CAPTURE_MANA);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 3, player: None }, Duration::EndOfTurn);
        let mut mana = ManaPool::default();
        mana.0[Mana::G as usize] = 1;
        let production = ManaProduction { permanent: source, player: ME, to: ME, mana, restriction: None, lasts: ManaLasts::Step };
        let outcomes = mana_outcomes(&cx, production);
        assert_eq!(outcomes.len(), 1);
        assert_eq!(outcomes[0].mana.get(Mana::G), 3);
        assert_eq!(mana_production(&mut cx, production).mana.get(Mana::G), 3);
    }
    fn captured_damage_applies(q: &dyn Query, _: &Asker, _: ObjectId, p: &Proposal) -> bool {
        matches!(p, Proposal::Damage(d) if d.target == Target::Player(ME) && d.amount > q.replacement_value())
    }
    fn captured_damage_apply(q: &dyn Query, _: &Asker, _: ObjectId, p: &mut Proposal) {
        if let Proposal::Damage(d) = p { d.amount -= q.replacement_value(); }
    }
    fn captured_damage_components(q: &dyn Query, _: &Asker, _: ObjectId, _: &DamageEvent, _: &DamageEvent) -> Vec<DamageComponent> {
        vec![DamageComponent::Redirected { target: Target::Player(PlayerId(1)), amount: q.replacement_value() }]
    }
    static CAPTURE_DAMAGE: CardDef = CardDef {
        name: "Captured damage probe", types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::Damage, captured_damage_applies, captured_damage_apply, "redirect captured damage").with_damage(captured_damage_components).optional(&SKIP)],
        ..CardDef::BLANK
    };
    #[test]
    fn captured_damage_is_used_in_preview_and_application() {
        let mut g = game(&[(&CAPTURE_DAMAGE, Zone::BATTLEFIELD)], vec![Answer::Yes]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&CAPTURE_DAMAGE);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 3, player: None }, Duration::EndOfTurn);
        let event = DamageEvent { source, target: Target::Player(ME), amount: 5, combat: false, heal_marked: false, shielded: None };
        let parts = damage_event(&mut cx, &[event], &mut Vec::new());
        assert!(cx.s().agenda[frame].pending.is_none());
        assert!(parts.iter().any(|p| p.event.target == Target::Player(ME) && p.event.amount == 2));
        assert!(parts.iter().any(|p| p.event.target == Target::Player(PlayerId(1)) && p.event.amount == 3));
    }
    fn named_player_damage_applies(q: &dyn Query, _: &Asker, _: ObjectId, p: &Proposal) -> bool {
        matches!(p, Proposal::Damage(d) if q.replacement_player().is_some_and(|named| d.target == Target::Player(named)))
    }
    fn named_player_damage_apply(_: &dyn Query, _: &Asker, _: ObjectId, p: &mut Proposal) {
        if let Proposal::Damage(d) = p { d.amount *= 2; }
    }
    static NAMED_PLAYER: CardDef = CardDef {
        name: "Named player probe", types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::Damage, named_player_damage_applies, named_player_damage_apply, "double damage to the named player")],
        ..CardDef::BLANK
    };
    #[test]
    fn a_replacement_rule_applies_to_the_player_it_names() {
        let mut g = game(&[(&NAMED_PLAYER, Zone::BATTLEFIELD)], vec![]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&NAMED_PLAYER);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let damage = |cx: &mut Cx, to: PlayerId| {
            let event = DamageEvent { source, target: Target::Player(to), amount: 2, combat: false, heal_marked: false, shielded: None };
            damage_event(cx, &[event], &mut Vec::new()).iter().map(|p| p.event.amount).sum::<u32>()
        };
        assert_eq!(damage(&mut cx, PlayerId(1)), 2, "no effect names a player yet");
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: Some(PlayerId(1)) }, Duration::EndOfTurn);
        assert_eq!(damage(&mut cx, PlayerId(1)), 4, "the named player's damage is doubled");
        assert_eq!(damage(&mut cx, ME), 2, "another player's is not");
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: Some(ME) }, Duration::EndOfTurn);
        assert_eq!(damage(&mut cx, ME), 4, "a second effect names its own player");
        assert_eq!(damage(&mut cx, PlayerId(1)), 4, "the second effect names another player, so only the first applies");
    }
    fn any_mana(_: &dyn Query, _: &Asker, _: ObjectId, p: &Proposal) -> bool {
        matches!(p, Proposal::ManaProduction(_))
    }
    fn red_mana(_: &dyn Query, _: &Asker, _: ObjectId, p: &mut Proposal) {
        if let Proposal::ManaProduction(m) = p {
            m.mana = ManaPool::default();
            m.mana.0[Mana::R as usize] = 1;
        }
    }
    static LASTING_MANA: CardDef = CardDef {
        name: "Lasting optional mana probe",
        types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::ManaProduction, any_mana, red_mana, "produce red instead").optional(&SKIP)],
        ..CardDef::BLANK
    };
    fn damage_to_me(_: &dyn Query, _: &Asker, p: &Proposal) -> bool {
        matches!(p, Proposal::Damage(d) if d.target == Target::Player(ME) && d.amount > 0)
    }
    fn no_damage(_: &dyn Query, _: &Asker, p: &mut Proposal) {
        if let Proposal::Damage(d) = p { d.amount = 0; }
    }
    fn lasting_damage_to_me(q: &dyn Query, a: &Asker, _: ObjectId, p: &Proposal) -> bool { damage_to_me(q, a, p) }
    fn lasting_redirect(_: &dyn Query, a: &Asker, _: ObjectId, p: &mut Proposal) {
        if let Proposal::Damage(d) = p { d.target = Target::Player(a.controller); }
    }
    static PRINTED_DAMAGE: CardDef = CardDef {
        name: "Competing damage probe",
        replacements: &[replacement(ReplacementKind::Damage, damage_to_me, no_damage, "deal no damage")],
        ..CardDef::BLANK
    };
    static LASTING_DAMAGE: CardDef = CardDef {
        name: "Lasting optional damage probe",
        granted_replacements: &[granted_replacement(ReplacementKind::Damage, lasting_damage_to_me, lasting_redirect, "redirect damage").optional(&SKIP)],
        ..CardDef::BLANK
    };
    static ONCE_DAMAGE: CardDef = CardDef {
        name: "Once optional damage probe",
        granted_replacements: &[granted_replacement(ReplacementKind::Damage, lasting_damage_to_me, lasting_redirect, "redirect next damage").optional(&SKIP).once()],
        ..CardDef::BLANK
    };
    fn partial_rewrite(_: &dyn Query, _: &Asker, _: ObjectId, p: &mut Proposal) {
        if let Proposal::Damage(d) = p { d.amount = d.amount.saturating_sub(1); }
    }
    fn partial_to_departed(_: &dyn Query, _: &Asker, _: ObjectId, _: &DamageEvent, _: &DamageEvent) -> Vec<DamageComponent> {
        vec![DamageComponent::Redirected { target: Target::Player(PlayerId(1)), amount: 1 }]
    }
    static PARTIAL_OPTIONAL: CardDef = CardDef {
        name: "Optional partial redirection probe",
        granted_replacements: &[granted_replacement(ReplacementKind::Damage, lasting_damage_to_me, partial_rewrite, "redirect one")
            .with_damage(partial_to_departed).optional(&SKIP)],
        ..CardDef::BLANK
    };
    fn any_tokens(_: &dyn Query, _: &Asker, _: ObjectId, p: &Proposal) -> bool {
        matches!(p, Proposal::TokenCreation(_))
    }
    fn twice_as_many(_: &dyn Query, _: &Asker, _: ObjectId, p: &mut Proposal) {
        if let Proposal::TokenCreation(t) = p { t.count *= 2; }
    }
    static LASTING_TOKENS: CardDef = CardDef {
        name: "Lasting optional token probe",
        types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[granted_replacement(ReplacementKind::TokenCreation, any_tokens, twice_as_many, "twice that many").optional(&SKIP)],
        ..CardDef::BLANK
    };
    fn goes_to_the_graveyard(_: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
        matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Graveyard))
    }
    fn nothing_changes(_: &dyn Query, _: &Asker, _: &mut Proposal) {}
    /// A replacement effect of something else than draws, as Rest in Peace's.
    static PEACE: CardDef = CardDef {
        name: "Peace",
        types: TypeSet::of(&[CardType::Enchantment]),
        replacements: &[replacement(ReplacementKind::ZoneChange, goes_to_the_graveyard, nothing_changes, "changes nothing")],
        ..CardDef::BLANK
    };
    static LIMITER: CardDef =
        CardDef { name: "Limiter", types: TypeSet::of(&[CardType::Enchantment]), cant_draw: &[one_each_turn], ..CardDef::BLANK };

    fn your_draw_instruction(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
        matches!(proposal, Proposal::DrawInstruction(d) if d.player == asker.controller && d.count > 0)
    }
    fn one_more_draw(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
        if let Proposal::DrawInstruction(d) = proposal { d.count += 1; }
    }
    static COUNT_BOOSTER: CardDef = CardDef {
        name: "Draw receipt count booster",
        replacements: &[replacement(ReplacementKind::DrawInstruction, your_draw_instruction, one_more_draw, "draws one more")],
        ..DOUBLER
    };
    static COUNT_SAME: CardDef = CardDef {
        name: "Draw receipt unchanged count",
        replacements: &[replacement(ReplacementKind::DrawInstruction, your_draw_instruction, nothing_changes, "draws the same number instead")],
        ..DOUBLER
    };
    static COUNT_OPTIONAL: CardDef = CardDef {
        name: "Draw receipt optional count",
        replacements: &[replacement(ReplacementKind::DrawInstruction, your_draw_instruction, one_more_draw, "may draw one more").optional(&ASK)],
        ..DOUBLER
    };
    fn first_draw(q: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
        you_would_draw(q, asker, proposal) && q.history().drawn(asker.controller) == 0
    }
    static FIRST_DOUBLER: CardDef = CardDef {
        name: "Draw receipt first draw doubler",
        replacements: &[replacement(ReplacementKind::Draw, first_draw, instead, "draws two the first time").then(draw_two)],
        ..DOUBLER
    };

    /// A game whose first player has each of `cards` in the zone beside it, a hand of seven Fillers and ten more in the
    /// library, and a frame whose run is given `answers`.
    fn game(cards: &[(&'static CardDef, Zone)], answers: Vec<Answer>) -> Game {
        let table: &'static CardTable =
            Box::leak(Box::new(CardTable::new([&FILLER, &DOUBLER, &GAINER, &GRAVE_GAINER, &LIMITER, &DENIER, &PEACE, &LASTING_DENIER, &LASTING_ONCE, &LASTING_MANA, &PRINTED_DAMAGE, &LASTING_DAMAGE, &ONCE_DAMAGE, &LASTING_TOKENS,
                &COUNT_BOOSTER, &COUNT_SAME, &COUNT_OPTIONAL, &FIRST_DOUBLER,
                &CAPTURE, &PRIVATE, &CAPTURE_NESTED, &CAPTURE_MANA, &CAPTURE_DAMAGE, &NAMED_PLAYER, &CAPTURE_CHOICE])));
        let deck: Vec<CardId> = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
        let mut game = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new()], ..Default::default() });
        for &(def, to) in cards {
            let id = game.state.push_obj(Obj::new(table.id_of(def), ME, to));
            game.state.zone_push(to, id);
        }
        game.state.frame_push(Frame::new(FrameKind::Settle));
        let at = game.state.agenda.len() - 1;
        game.state.update_frame(at, |f| f.answers = answers.into_iter().map(|a| (None, a)).collect());
        game
    }

    /// Has the first player draw `count` cards: their hand, library and life afterwards.
    fn draw(game: &mut Game, count: u32) -> (usize, usize, i32) {
        let frame = game.state.agenda.len() - 1;
        let mut cx = Cx { g: game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        crate::ops::draw_cards(&mut cx, ME, count);
        assert!(cx.s().agenda[frame].pending.is_none(), "every question was answered");
        let s = cx.s();
        (s.zone(Zone::hand(ME)).len(), s.zone(Zone::library(ME)).len(), s.player(ME).life)
    }

    fn draw_receipt(game: &mut Game, count: u32) -> Vec<ObjectId> {
        let frame = game.state.agenda.len() - 1;
        let mut cx = Cx { g: game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let cards = cantrip_api::Game::draw_with_receipt(&mut cx, ME, count);
        assert!(cx.s().agenda[frame].pending.is_none(), "every question was answered");
        cards
    }

    #[test]
    fn draw_receipt_returns_the_drawn_incarnations_in_draw_order() {
        let mut game = game(&[], vec![]);
        let before = game.state.zone(Zone::library(ME)).to_vec();
        let cards = draw_receipt(&mut game, 2);
        let recorded: Vec<_> = game.history().this_turn().iter().filter_map(|r| match r.event {
            Event::Drew { player: ME, card } => Some(card), _ => None,
        }).collect();
        assert_eq!(cards.len(), 2);
        assert_eq!(cards, recorded);
        assert!(cards.iter().all(|id| game.state.zone(Zone::hand(ME)).contains(id) && !before.contains(id)));
    }

    #[test]
    fn draw_receipt_excludes_replacement_draws_without_suppressing_them() {
        let mut game = game(&[(&DOUBLER, Zone::BATTLEFIELD)], vec![]);
        assert!(draw_receipt(&mut game, 1).is_empty());
        assert_eq!(game.history().drawn(ME), 2);
        assert_eq!(game.state.zone(Zone::hand(ME)).len(), 9);
    }

    #[test]
    fn draw_receipt_retains_a_later_unreplaced_draw_of_the_same_instruction() {
        let mut game = game(&[(&FIRST_DOUBLER, Zone::BATTLEFIELD)], vec![]);
        let cards = draw_receipt(&mut game, 2);
        assert_eq!(game.history().drawn(ME), 3);
        assert_eq!(cards.len(), 1);
        assert!(matches!(game.history().this_turn().last().unwrap().event, Event::Drew { card, .. } if cards == [card]));
    }

    #[test]
    fn draw_receipt_excludes_a_nondraw_replacement() {
        let mut game = game(&[(&GAINER, Zone::BATTLEFIELD)], vec![]);
        assert!(draw_receipt(&mut game, 1).is_empty());
        assert_eq!(game.history().drawn(ME), 0);
        assert_eq!(game.state.player(ME).life, 21);
    }

    #[test]
    fn draw_receipt_records_instruction_replacement_even_when_its_count_is_unchanged() {
        for (definition, actual) in [(&COUNT_BOOSTER, 2), (&COUNT_SAME, 1)] {
            let mut game = game(&[(definition, Zone::BATTLEFIELD)], vec![]);
            assert!(draw_receipt(&mut game, 1).is_empty());
            assert_eq!(game.history().drawn(ME), actual);
        }
    }

    #[test]
    fn draw_receipt_distinguishes_a_declined_instruction_replacement() {
        for (answer, receipts, actual) in [(Answer::No, 1, 1), (Answer::Yes, 0, 2)] {
            let mut game = game(&[(&COUNT_OPTIONAL, Zone::BATTLEFIELD)], vec![answer]);
            assert_eq!(draw_receipt(&mut game, 1).len(), receipts);
            assert_eq!(game.history().drawn(ME), actual);
        }
    }

    #[test]
    fn draw_receipt_is_not_erased_by_an_unrelated_replacement() {
        let mut game = game(&[(&PEACE, Zone::BATTLEFIELD)], vec![]);
        assert_eq!(draw_receipt(&mut game, 1).len(), 1);
    }

    #[test]
    fn draw_receipt_handles_draw_limits_and_empty_libraries() {
        let mut limited = game(&[(&LIMITER, Zone::BATTLEFIELD)], vec![]);
        assert_eq!(draw_receipt(&mut limited, 2).len(), 1);
        assert_eq!(limited.history().drawn(ME), 1);
        assert!(draw_receipt(&mut limited, 1).is_empty());
        let mut empty = game(&[], vec![]);
        assert_eq!(draw_receipt(&mut empty, 10).len(), 10);
        assert!(draw_receipt(&mut empty, 0).is_empty());
        assert!(!empty.state.player(ME).drew_from_empty);
        assert!(draw_receipt(&mut empty, 1).is_empty());
        assert!(empty.state.player(ME).drew_from_empty);
    }

    /// A copy of a merged permanent carries exception texts on both its topmost and lower components. Replacement
    /// and prevention lookup must use the same component of origin as the static-ability walk, not the text's index.
    #[test]
    fn replacement_texts_keep_the_copy_exceptions_component_of_origin() {
        let mut g = game(&[(&FILLER, Zone::BATTLEFIELD)], Vec::new());
        let id = g.state.battlefield()[0];
        let (top, lower, below, own) = (g.cards.id_of(&FILLER), g.cards.id_of(&DOUBLER), g.cards.id_of(&GAINER), g.cards.id_of(&PEACE));
        let merged = g.state.merged_sources_push(&[Copiable::of(lower).with_text(below)]);
        let values = Copiable { merged, ..Copiable::of(top).with_text(own) };
        g.state.update_obj(id, |o| o.copy = Some(values));
        let link = Some(g.cards.component_link(&g.state, id, lower));
        let frame = g.state.agenda.len() - 1;
        let cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let texts: Vec<_> = source_texts_linked(&cx, id).map(|(c, l)| (cx.cards().get(c).name, l)).collect();
        assert_eq!(texts, [(FILLER.name, None), (DOUBLER.name, link), (GAINER.name, link), (PEACE.name, None)]);
    }

    /// CR 614.5: each of two "draw two cards instead" effects has one opportunity at a draw and at the draws it is replaced
    /// by. The first replaces the draw with two; the second replaces each of those with two more, and neither applies again,
    /// so one draw is four cards (Thought Reflection's ruling). The player is asked once, at the first draw.
    #[test]
    fn two_effects_that_draw_two_instead_make_one_draw_four_cards() {
        let mut game = game(&[(&DOUBLER, Zone::BATTLEFIELD), (&DOUBLER, Zone::BATTLEFIELD)], vec![Answer::Index(0)]);
        assert_eq!(draw(&mut game, 1), (7 + 4, 10 - 4, 20));
    }

    /// CR 614.6: a replaced draw never happens, so no other effect replaces it as well: of two "gain 1 life instead"
    /// effects only the one chosen applies.
    #[test]
    fn a_draw_replaced_is_not_replaced_again() {
        let mut game = game(&[(&GAINER, Zone::BATTLEFIELD), (&GAINER, Zone::BATTLEFIELD)], vec![Answer::Index(1)]);
        assert_eq!(draw(&mut game, 1), (7, 10, 21));
    }

    /// CR 121.2b, 614.17c: a card the player can't draw is not drawn and its draw is not replaced. The first draw of the
    /// turn is replaced by two, of which only the first is drawn; with the life gain instead, the first draw is replaced
    /// and so not drawn (CR 614.6), the next is too, and once a card has been drawn the draw after it can't happen, so
    /// nothing replaces it.
    #[test]
    fn a_draw_that_cant_happen_is_not_replaced() {
        let mut game = game(&[(&LIMITER, Zone::BATTLEFIELD), (&DOUBLER, Zone::BATTLEFIELD)], Vec::new());
        assert_eq!(draw(&mut game, 1), (8, 9, 20));
        assert_eq!(draw(&mut game, 1), (8, 9, 20));
        let mut game = game_with(&[(&LIMITER, Zone::BATTLEFIELD), (&GAINER, Zone::BATTLEFIELD)]);
        assert_eq!(draw(&mut game, 2), (7, 10, 22));
    }

    /// CR 121.4, 121.6: "draw 2^32 or more cards" (Mathemagics) against an empty library returns at once with a replacement
    /// effect of another event (Rest in Peace) in play; only an effect that would replace this player's draw keeps it going.
    #[test]
    fn an_unrelated_replacement_effect_does_not_keep_an_empty_library_drawing() {
        let mut game = game_with(&[(&PEACE, Zone::BATTLEFIELD)]);
        assert_eq!(draw(&mut game, 10), (17, 0, 20));
        assert_eq!(draw(&mut game, u32::MAX), (17, 0, 20));
        assert!(game.state.player(ME).drew_from_empty);
    }

    fn game_with(cards: &[(&'static CardDef, Zone)]) -> Game {
        game(cards, Vec::new())
    }

    /// CR 702.52a, 614.1a: an ability that functions in its card's graveyard replaces its owner's draws from there, and only
    /// from there; "you may" asks, and declined, the draw goes on as it was (CR 616.1).
    #[test]
    fn a_graveyard_replacement_functions_only_in_the_graveyard_and_may_be_declined() {
        let mut game = game(&[(&GRAVE_GAINER, Zone::graveyard(ME))], vec![Answer::Yes]);
        assert_eq!(draw(&mut game, 1), (7, 10, 21));
        let mut game = game_with(&[(&GRAVE_GAINER, Zone::BATTLEFIELD)]);
        assert_eq!(draw(&mut game, 1), (8, 9, 20));
        let mut game = self::game(&[(&GRAVE_GAINER, Zone::graveyard(ME))], vec![Answer::No]);
        assert_eq!(draw(&mut game, 1), (8, 9, 20));
    }

    #[test]
    fn a_concession_before_an_optional_replacement_removes_its_source() {
        static FAMILIAR: CardDef = CardDef {
            name: "Obstinate Familiar probe",
            types: TypeSet::of(&[CardType::Creature]),
            replacements: &[replacement(ReplacementKind::Draw, you_would_draw, instead, "skip that draw instead").optional(&SKIP)],
            ..CardDef::BLANK
        };
        let owner = PlayerId(2);
        let table = Box::leak(Box::new(CardTable::new([&FILLER, &FAMILIAR])));
        let deck = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
        let mut game = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new(), Vec::new(), Vec::new()], ..Default::default() });
        let source = game.state.push_obj(Obj::new(table.id_of(&FAMILIAR), owner, Zone::BATTLEFIELD));
        game.state.update_obj(source, |o| o.controller = ME);
        game.state.zone_push(Zone::BATTLEFIELD, source);
        game.state.frame_push(Frame::new(FrameKind::Settle));
        let frame = game.state.agenda.len() - 1;
        game.state.update_frame(frame, |f| f.conceded.push((0, 0, owner)));
        assert_eq!(draw(&mut game, 1), (8, 9, 20));
        assert!(game.state.player(owner).lost);
    }

    /// CR 109.5: "you may ... instead" is the choice of the effect's controller, not of the affected player (CR 616.1 gives
    /// that one only the order). Your effect on an opponent's draw asks you, and taken, they draw nothing.
    #[test]
    fn an_optional_replacement_is_chosen_by_its_controller_not_the_affected_player() {
        let mut game = game(&[(&DENIER, Zone::BATTLEFIELD)], Vec::new());
        let them = PlayerId(1);
        let frame = game.state.agenda.len() - 1;
        game.state.update_frame(frame, |f| f.answers = vec![(Some(ME), Answer::Yes)]);
        let mut cx = Cx { g: &mut game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        crate::ops::draw_cards(&mut cx, them, 1);
        assert!(cx.s().agenda[frame].pending.is_none(), "the controller's answer was the one asked for");
        assert!(cx.s().zone(Zone::hand(them)).is_empty(), "the draw was replaced");
    }

    /// A lasting optional replacement asks its effect controller, even when another player is affected; declining
    /// leaves the original draw intact (CR 614.1a, 616.1).
    #[test]
    fn a_lasting_optional_replacement_asks_its_controller_and_can_be_declined() {
        for (answer, hand, library) in [(Answer::Yes, 7, 10), (Answer::No, 8, 9)] {
            let mut g = game(&[(&LASTING_DENIER, Zone::BATTLEFIELD)], vec![]);
            let source = g.state.battlefield()[0];
            let card = g.cards.id_of(&LASTING_DENIER);
            let controller = PlayerId(1);
            let frame = g.state.agenda.len() - 1;
            g.state.update_frame(frame, |f| f.answers = vec![(Some(controller), answer)]);
            let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            cantrip_api::Game::add_player_effect(&mut cx, controller, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
            assert_eq!(draw(&mut g, 1), (hand, library, 20));
        }
    }

    #[test]
    fn competing_lasting_optional_is_ordered_by_affected_player_then_asked_of_controller() {
        for (choice, expected) in [(Answer::Yes, (7, 10, 20)), (Answer::No, (7, 10, 21))] {
            let mut g = game(&[(&GAINER, Zone::BATTLEFIELD), (&LASTING_DENIER, Zone::BATTLEFIELD)], vec![]);
            let source = g.state.battlefield()[1];
            let card = g.cards.id_of(&LASTING_DENIER);
            let them = PlayerId(1);
            let frame = g.state.agenda.len() - 1;
            g.state.update_frame(frame, |f| f.answers = vec![(Some(ME), Answer::Index(1)), (Some(them), choice)]);
            let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            cantrip_api::Game::add_player_effect(&mut cx, them, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
            assert_eq!(draw(&mut g, 1), expected);
        }
    }

    #[test]
    fn declined_lasting_once_remains_for_the_next_event_then_is_consumed() {
        let mut g = game(&[(&LASTING_ONCE, Zone::BATTLEFIELD)], vec![Answer::No, Answer::Yes]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&LASTING_ONCE);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
        assert_eq!(draw(&mut g, 2), (8, 9, 20));
        assert!(!g.state.effects.iter().any(|e| matches!(e.kind, EffectKind::ReplacementRule { card: c, .. } if c == card)));
    }

    #[test]
    fn competing_lasting_damage_is_ordered_by_recipient_and_offered_to_effect_controller() {
        for choice in [Answer::Yes, Answer::No] {
            let mut g = game(&[(&PRINTED_DAMAGE, Zone::BATTLEFIELD), (&LASTING_DAMAGE, Zone::BATTLEFIELD)], vec![]);
            let source = g.state.battlefield()[1];
            let card = g.cards.id_of(&LASTING_DAMAGE);
            let them = PlayerId(1);
            let frame = g.state.agenda.len() - 1;
            g.state.update_frame(frame, |f| f.answers = vec![(Some(ME), Answer::Index(1)), (Some(them), choice.clone())]);
            let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            cantrip_api::Game::add_player_effect(&mut cx, them, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
            let event = DamageEvent { source, target: Target::Player(ME), amount: 2, combat: false, heal_marked: false, shielded: None };
            let parts = damage_event(&mut cx, &[event], &mut Vec::new());
            assert!(cx.s().agenda[frame].pending.is_none());
            assert_eq!(parts[0].event.target, if choice == Answer::Yes { Target::Player(them) } else { Target::Player(ME) });
            assert_eq!(parts[0].event.amount, if choice == Answer::Yes { 2 } else { 0 });
        }
    }

    #[test]
    fn lasting_once_damage_replacement_waits_after_decline() {
        let mut g = game(&[(&ONCE_DAMAGE, Zone::BATTLEFIELD)], vec![]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&ONCE_DAMAGE);
        let them = PlayerId(1);
        let frame = g.state.agenda.len() - 1;
        g.state.update_frame(frame, |f| f.answers = vec![(Some(them), Answer::No), (Some(them), Answer::Yes)]);
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, them, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
        let event = DamageEvent { source, target: Target::Player(ME), amount: 2, combat: false, heal_marked: false, shielded: None };
        let first = damage_event(&mut cx, &[event], &mut Vec::new());
        let second = damage_event(&mut cx, &[event], &mut Vec::new());
        let third = damage_event(&mut cx, &[event], &mut Vec::new());
        assert_eq!([first[0].event.target, second[0].event.target, third[0].event.target], [Target::Player(ME), Target::Player(them), Target::Player(ME)]);
        assert!(cx.s().agenda[frame].pending.is_none());
    }

    #[test]
    fn lasting_optional_draw_uses_stand_in_after_its_controller_leaves() {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &LASTING_DENIER])));
        let deck = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
        let mut g = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new(), Vec::new()], ..Default::default() });
        let source = g.state.push_obj(Obj::new(table.id_of(&LASTING_DENIER), ME, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, source);
        g.state.frame_push(Frame::new(FrameKind::Settle));
        let card = g.cards.id_of(&LASTING_DENIER);
        let them = PlayerId(1);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, them, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
        cx.g.state.update_frame(frame, |f| { f.conceded.push((0, 0, them)); f.answers = vec![(Some(PlayerId(2)), Answer::Yes)]; });
        assert_eq!(draw(&mut g, 1), (7, 10, 20));
        assert!(g.state.player(them).lost);
    }

    #[test]
    fn optional_partial_redirection_to_live_player_is_offered_and_applies() {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &PARTIAL_OPTIONAL])));
        let deck = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
        let mut g = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new(), Vec::new()], ..Default::default() });
        let source = g.state.push_obj(Obj::new(table.id_of(&PARTIAL_OPTIONAL), ME, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, source);
        g.state.frame_push(Frame::new(FrameKind::Settle));
        let card = g.cards.id_of(&PARTIAL_OPTIONAL);
        let frame = g.state.agenda.len() - 1;
        g.state.update_frame(frame, |f| f.answers = vec![(Some(ME), Answer::Yes)]);
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
        let event = DamageEvent { source, target: Target::Player(ME), amount: 2, combat: false, heal_marked: false, shielded: None };
        let parts = damage_event(&mut cx, &[event], &mut Vec::new());
        assert!(cx.s().agenda[frame].pending.is_none());
        assert!(parts.iter().any(|p| p.event.target == Target::Player(ME) && p.event.amount == 1));
        assert!(parts.iter().any(|p| p.event.target == Target::Player(PlayerId(1)) && p.event.amount == 1));
    }

    #[test]
    fn optional_partial_redirection_to_departed_player_is_not_offered() {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &PARTIAL_OPTIONAL])));
        let deck = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
        let mut g = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new(), Vec::new()], ..Default::default() });
        let source = g.state.push_obj(Obj::new(table.id_of(&PARTIAL_OPTIONAL), ME, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, source);
        g.state.frame_push(Frame::new(FrameKind::Settle));
        let card = g.cards.id_of(&PARTIAL_OPTIONAL);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
        crate::ops::concede(&mut cx, PlayerId(1));
        let event = DamageEvent { source, target: Target::Player(ME), amount: 2, combat: false, heal_marked: false, shielded: None };
        let parts = damage_event(&mut cx, &[event], &mut Vec::new());
        assert!(cx.s().agenda[frame].pending.is_none(), "an impossible partial redirect is not a choice");
        assert_eq!((parts[0].event.target, parts[0].event.amount), (Target::Player(ME), 2));
    }

    #[test]
    fn concession_makes_lasting_redirection_to_the_departed_player_inapplicable() {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &LASTING_DAMAGE])));
        let deck = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
        let mut g = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new(), Vec::new()], ..Default::default() });
        let source = g.state.push_obj(Obj::new(table.id_of(&LASTING_DAMAGE), ME, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, source);
        g.state.frame_push(Frame::new(FrameKind::Settle));
        let card = g.cards.id_of(&LASTING_DAMAGE);
        let them = PlayerId(1);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, them, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
        cx.g.state.update_frame(frame, |f| f.conceded.push((0, 0, them)));
        let event = DamageEvent { source, target: Target::Player(ME), amount: 2, combat: false, heal_marked: false, shielded: None };
        let parts = damage_event(&mut cx, &[event], &mut Vec::new());
        assert!(cx.s().player(them).lost);
        assert!(cx.s().agenda[frame].pending.is_none(), "no choice is offered for impossible redirection");
        assert_eq!((parts[0].event.target, parts[0].event.amount), (Target::Player(ME), 2));
    }

    /// A lasting optional replacement of a token creation is its controller's to take, once for the event: declined,
    /// the tokens are created as they would be (CR 614.1a, 616.1).
    #[test]
    fn a_lasting_optional_token_replacement_can_be_declined() {
        for (answer, made) in [(Answer::Yes, 2), (Answer::No, 1)] {
            let mut g = game(&[(&LASTING_TOKENS, Zone::BATTLEFIELD)], vec![answer]);
            let source = g.state.battlefield()[0];
            let card = g.cards.id_of(&LASTING_TOKENS);
            let token = g.cards.id_of(&FILLER);
            let frame = g.state.agenda.len() - 1;
            let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
            let out = token_batch(&mut cx, &[(token, None, ME)]);
            assert_eq!(out.map_or(1, |(tokens, _)| tokens.len()), made);
        }
    }

    fn draw_while_on_battlefield(q: &dyn Query, _: &Asker, affected: ObjectId, p: &Proposal) -> bool {
        matches!(p, Proposal::Draw(_)) && q.is_on_battlefield(affected)
    }
    fn tokens_while_on_battlefield(q: &dyn Query, _: &Asker, affected: ObjectId, p: &Proposal) -> bool {
        matches!(p, Proposal::TokenCreation(_)) && q.is_on_battlefield(affected)
    }
    /// A lasting optional draw replacement and token replacement that apply only while their source is on the battlefield.
    static FIELD_DENIER: CardDef = CardDef {
        name: "Lasting optional replacement while on the battlefield probe",
        types: TypeSet::of(&[CardType::Enchantment]),
        granted_replacements: &[
            granted_replacement(ReplacementKind::Draw, draw_while_on_battlefield, skip_draw, "skip the draw").optional(&SKIP),
            granted_replacement(ReplacementKind::TokenCreation, tokens_while_on_battlefield, twice_as_many, "twice that many").optional(&SKIP),
        ],
        ..CardDef::BLANK
    };

    /// A game of four, with `FIELD_DENIER` on the battlefield owned by the third player and its lasting effect `index`
    /// controlled by the first, and the third conceding at the run's first question.
    fn field_denier_with_its_owner_conceding(index: u8) -> (Game, PlayerId) {
        let owner = PlayerId(2);
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &FIELD_DENIER])));
        let deck = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
        let mut g = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new(), Vec::new(), Vec::new()], ..Default::default() });
        let source = g.state.push_obj(Obj::new(table.id_of(&FIELD_DENIER), owner, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, source);
        g.state.frame_push(Frame::new(FrameKind::Settle));
        let card = g.cards.id_of(&FIELD_DENIER);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index, value: 0, player: None }, Duration::EndOfTurn);
        g.state.update_frame(frame, |f| f.conceded.push((0, 0, owner)));
        (g, owner)
    }

    /// A concession at a lasting optional replacement's question that ends its applying (its source leaves the game with its
    /// owner, CR 800.4a) rebuilds the candidates before anyone is asked: the draw goes on as it was (CR 614.1a).
    #[test]
    fn a_concession_before_a_lasting_optional_replacement_refreshes_its_candidates() {
        let (mut g, owner) = field_denier_with_its_owner_conceding(0);
        assert_eq!(draw(&mut g, 1), (8, 9, 20));
        assert!(g.state.player(owner).lost);
    }

    /// The same for a token creation, which meets its replacements part by part (`apply_to_each_part`).
    #[test]
    fn a_concession_before_a_lasting_optional_token_replacement_refreshes_its_candidates() {
        let (mut g, owner) = field_denier_with_its_owner_conceding(1);
        let token = g.cards.id_of(&FILLER);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let out = token_batch(&mut cx, &[(token, None, ME)]);
        assert!(cx.s().agenda[frame].pending.is_none(), "no one is asked about an effect that no longer applies");
        assert_eq!(out.map_or(1, |(tokens, _)| tokens.len()), 1);
        assert!(g.state.player(owner).lost);
    }

    /// A concession at a once-only lasting optional damage replacement's question that makes its redirection impossible (to
    /// the player who leaves, CR 614.9, 800.4a) rebuilds the event's plan before anyone is asked: the damage is dealt as it
    /// would be, and the effect is still waiting.
    #[test]
    fn a_concession_before_a_once_optional_damage_replacement_rebuilds_the_plan() {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &PRINTED_DAMAGE, &ONCE_DAMAGE])));
        let deck = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
        let mut g = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new(), Vec::new()], ..Default::default() });
        let printed = g.state.push_obj(Obj::new(table.id_of(&PRINTED_DAMAGE), ME, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, printed);
        let source = g.state.push_obj(Obj::new(table.id_of(&ONCE_DAMAGE), ME, Zone::BATTLEFIELD));
        g.state.zone_push(Zone::BATTLEFIELD, source);
        g.state.frame_push(Frame::new(FrameKind::Settle));
        let card = g.cards.id_of(&ONCE_DAMAGE);
        let them = PlayerId(1);
        let frame = g.state.agenda.len() - 1;
        // The damaged player puts the once-only redirection first; its controller concedes as they would be asked about it.
        g.state.update_frame(frame, |f| { f.answers = vec![(Some(ME), Answer::Index(1))]; f.conceded.push((1, 0, them)); });
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, them, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
        let event = DamageEvent { source, target: Target::Player(ME), amount: 2, combat: false, heal_marked: false, shielded: None };
        let parts = damage_event(&mut cx, &[event], &mut Vec::new());
        assert!(cx.s().player(them).lost);
        assert!(cx.s().agenda[frame].pending.is_none(), "no one is asked about an impossible redirection");
        assert_eq!((parts[0].event.target, parts[0].event.amount), (Target::Player(ME), 0), "the printed effect applies");
    }

    /// An optional damage replacement's question names the damage it is about, as the effects so far have left it
    /// (`Purpose::AskDamage`): Blood of the Martyr asked for each creature Pyroclasm would damage says which one.
    #[test]
    fn an_optional_damage_replacement_asks_about_its_damage() {
        static PRINTED_OPTIONAL: CardDef = CardDef {
            name: "Printed optional damage probe",
            replacements: &[replacement(ReplacementKind::Damage, damage_to_me, no_damage, "deal no damage").optional(&SKIP)],
            ..CardDef::BLANK
        };
        for def in [&LASTING_DAMAGE, &ONCE_DAMAGE, &PRINTED_OPTIONAL] {
            let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, def])));
            let deck = std::iter::repeat_n(table.id_of(&FILLER), 17).collect();
            let mut g = Game::new(table, &crate::Setup { decks: vec![deck, Vec::new()], ..Default::default() });
            let them = PlayerId(1);
            let source = g.state.push_obj(Obj::new(table.id_of(def), them, Zone::BATTLEFIELD));
            g.state.zone_push(Zone::BATTLEFIELD, source);
            g.state.frame_push(Frame::new(FrameKind::Settle));
            let card = g.cards.id_of(def);
            let frame = g.state.agenda.len() - 1;
            let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            if def.replacements.is_empty() {
                cantrip_api::Game::add_player_effect(&mut cx, them, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
            }
            let event = DamageEvent { source, target: Target::Player(ME), amount: 2, combat: false, heal_marked: false, shielded: None };
            damage_event(&mut cx, &[event], &mut Vec::new());
            let asked = cx.s().agenda[frame].pending.clone().expect("the effect's controller is asked");
            assert_eq!(asked.player, them);
            let RequestKind::May { purpose: Purpose::AskDamage(question, about), .. } = asked.kind else { panic!("{:?}", asked.kind) };
            assert_eq!((question.verb, about), ("Skip", DamageAbout { source, to: Target::Player(ME), amount: 2 }), "{}", def.name);
        }
    }

    #[test]
    fn optional_lasting_mana_outcomes_include_decline_and_accept() {
        let mut g = game(&[(&LASTING_MANA, Zone::BATTLEFIELD)], vec![]);
        let source = g.state.battlefield()[0];
        let card = g.cards.id_of(&LASTING_MANA);
        let frame = g.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut g, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        cantrip_api::Game::add_player_effect(&mut cx, ME, source, EffectKind::ReplacementRule { card, index: 0, value: 0, player: None }, Duration::EndOfTurn);
        let mut mana = ManaPool::default();
        mana.0[Mana::G as usize] = 1;
        let outcomes = mana_outcomes(&cx, ManaProduction { permanent: source, player: ME, to: ME, mana, restriction: None, lasts: ManaLasts::Step });
        assert_eq!(outcomes.len(), 2);
        assert!(outcomes.iter().any(|m| m.mana.get(Mana::G) == 1));
        assert!(outcomes.iter().any(|m| m.mana.get(Mana::R) == 1));
    }

    /// What the effects before it made of an arrival goes with it where an effect sends the card elsewhere (CR 614.6): the source
    /// it would have been exiled with (CR 607.2b) and the counters it would have arrived with. An effect that changes something
    /// else keeps them, and what the one sending it gives it stays, be it a counter of the same kind.
    #[test]
    fn a_later_effect_that_sends_the_card_elsewhere_replaces_its_arrival() {
        let with = |n: i32, void: i32| {
            let mut counters = [0; CounterKind::COUNT];
            counters[CounterKind::PlusOne as usize] = n;
            counters[CounterKind::Void as usize] = void;
            counters
        };
        let linked = Linked { object: ObjectId(5), text: CardId(3), acquired: Acquired::OWN };
        let exiling = ZoneChange {
            put_by: None,
            object: ObjectId(1),
            from: Zone::hand(ME),
            to: Zone::exile(ME),
            reason: ZoneReason::Other,
            controller: ME,
            tapped: false,
            attacking: false,
            counters: with(2, 0),
            counters_by: ME,
            reveal: false,
            shuffle: false,
            is_card: true,
            madness: false,
            pays_characteristic: false,
            exiled_with: Some(linked),
            sent_by: ObjectId::NONE,
            flashback: false,
            exile_instead: ExileInsteads::NONE,
            bottom: false,
            countered_to: None,
            adventure: false,
            commander_components: [ObjectId::NONE; 8],
            omen: false,
            rebound: false,
            on_adventure: false,
            rebounding: false,
            plotted: false,
            destroy: false,
            regenerated: false,
            regeneration_shield: false,
            shielded: false,
            replaced: false,
        };
        let z = |p: Proposal| match p {
            Proposal::ZoneChange(z) => z,
            _ => unreachable!(),
        };
        let link = |p: Proposal| z(p).exiled_with;
        let before = Proposal::ZoneChange(exiling);
        let mut elsewhere = Proposal::ZoneChange(ZoneChange { to: Zone::library(ME), ..exiling });
        drop_replaced_arrival(&before, &mut elsewhere);
        assert_eq!(link(elsewhere), None, "sent on to a library, it is exiled with nothing");
        assert_eq!(z(elsewhere).counters, with(0, 0), "nor does it have the counters");
        let mut given = Proposal::ZoneChange(ZoneChange { to: Zone::library(ME), counters: with(3, 1), ..exiling });
        drop_replaced_arrival(&before, &mut given);
        assert_eq!(z(given).counters, with(1, 1), "only those the effect sending it there gives it");
        let mut revealed = Proposal::ZoneChange(ZoneChange { reveal: true, ..exiling });
        drop_replaced_arrival(&before, &mut revealed);
        assert_eq!(link(revealed), Some(linked), "still exiled, it stays linked");
        assert_eq!(z(revealed).counters, with(2, 0), "and has its counters");
        let to_graveyard = Proposal::ZoneChange(ZoneChange { to: Zone::graveyard(ME), exiled_with: None, ..exiling });
        let mut exiled = before;
        drop_replaced_arrival(&to_graveyard, &mut exiled);
        assert_eq!(link(exiled), Some(linked), "the effect exiling it links it");
    }
}

#[cfg(test)]
#[path = "prevention_then_tests.rs"]
mod prevention_then_tests;
