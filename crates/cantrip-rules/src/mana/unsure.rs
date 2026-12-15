//! What the mana abilities a player could activate while paying a cost may change, judged from the board as it stands and never
//! by making the boards they would leave: whether one of them takes a permanent whose leaving gives something back (Collector
//! Ouphe's ban ends, CR 611.3a; what Pinnacle Starcage exiled returns, CR 610.3), or changes something a cost or a mana ability
//! reads (a life total, a power, a graveyard). Where one may, what is counted of the board as it stands is not all there could be,
//! and the guess of whether a cost can be paid says it is unsure (`Available::unknown`, `ActionOption::looks`): the owner's
//! decision of 2026-12-14 (`docs/payment-design.md`) is that a player tries a payment, and nothing searches the orders mana
//! abilities could be activated in to tell beforehand.

use cantrip_api::*;
use crate::Cx;
use crate::activate::{activated, activations_left};
use crate::cast::cost::{cost_additions_as, mana_activation_cost};
use crate::layers;
use crate::mana::available::{Alternative, Available, Untold};
use crate::pay::offer::{activation_takes_a_permanent, imposed_any, imposed_takes, takes_a_permanent};
use crate::pay::parts::parts_of;

/// What the mana abilities a player could activate take off the battlefield, gathered as they are counted (`available_on`).
#[derive(Default)]
pub(crate) struct Taking {
    /// Some of them take another permanent than their source, or may.
    pub(crate) outlet: bool,
    /// The sources of those that take only themselves (Lotus Petal).
    pub(crate) themselves: Vec<ObjectId>,
    /// The sources of those whose effect may sacrifice their source as they resolve (Gemstone Mine's): whether it would now is
    /// not asked, which would take a board after the activation.
    pub(crate) by_effect: Vec<ObjectId>,
    /// Some mana ability could not be activated for a condition not met (CR 602.5b) or for want of cards in a graveyard, or
    /// makes as much as its source's power, which may be greater by then.
    pub(crate) unmet: bool,
    /// Some of them discard cards (Skirge Familiar's), which are in the graveyard then.
    pub(crate) discards: bool,
}

/// Whether the mana ability `def`, its cost `cost` as changed, discards cards, in one of the ways it may be paid.
pub(crate) fn discards(def: &ActivatedDef, cost: &Cost) -> bool {
    std::iter::once(cost).chain(def.cost_choice.iter().map(|way| &way.cost)).flat_map(parts_of).any(|p| p.discard_hand || !p.discard.is_none() || p.discard_at_random > 0)
}

impl Taking {
    /// Notes the mana ability `def` of `id`, whose cost could be paid: whether paying it takes a permanent.
    pub(crate) fn note(&mut self, cx: &Cx, changers: &[ObjectId], player: PlayerId, costed: Costed, id: ObjectId, def: &ActivatedDef) -> bool {
        let another = def.cost.permanents.is_some() && !def.cost.tap_permanents
            || !def.cost.components.is_empty() && takes_a_permanent(&def.cost)
            || def.cost.sacrifice_granter
            || def.cost.exile_granter
            || def.cost.variable.is_some()
            || def.cost_choice.iter().any(|way| takes_a_permanent(&way.cost))
            || imposed_takes(cx, changers, cx, player, costed);
        self.outlet |= another;
        let taken = another || takes_a_permanent(&def.cost);
        if taken && !another {
            self.themselves.push(id);
        }
        taken
    }

    pub(crate) fn any(&self) -> bool {
        self.outlet || !self.themselves.is_empty() || !self.by_effect.is_empty()
    }
}

/// Whether the mana ability `def`, its cost `cost` as changed, is paid for with cards of a graveyard, in one of the ways its
/// cost may be paid where it has several (Molt Tender's exile, Cryptex's evidence, Thornvault Forager's forage).
pub(crate) fn pays_from_graveyard(def: &ActivatedDef, cost: &Cost) -> bool {
    std::iter::once(cost)
        .chain(def.cost_choice.iter().map(|way| &way.cost))
        .flat_map(parts_of)
        .any(|p| p.exile_from_graveyard > 0 || p.parts.iter().any(|part| part.rule.does.from.meets(pay::Zones::GRAVEYARD)))
}

/// What a card in the player's hand could be used for: its own mana abilities, and taken once by another's.
#[derive(Clone)]
pub(crate) struct Uses {
    pub(crate) id: ObjectId,
    /// Its own mana abilities, and its tap for the cost being judged.
    pub(crate) own: Vec<Alternative>,
    /// The abilities of others that could take it, each with how - a card of the hand discarded.
    pub(crate) takes: Vec<(Taken, Alternative)>,
}

impl Uses {
    pub(crate) fn of(id: ObjectId) -> Uses {
        Uses { id, own: Vec::new(), takes: Vec::new() }
    }
}

/// What the abilities that could take something make (`Uses::takes`), each once, however it takes it.
pub(crate) fn makes(takes: &[(Taken, Alternative)]) -> Vec<Alternative> {
    let mut makes: Vec<Alternative> = Vec::with_capacity(takes.len());
    for (_, a) in takes {
        if !makes.contains(a) {
            makes.push(*a);
        }
    }
    makes
}

/// How a cost takes a permanent off the battlefield, or a card from the hand.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Taken {
    Sacrificed,
    Discarded,
    Exiled,
    Returned,
}

impl Taken {
    /// How a cost that does `action` to a permanent takes it.
    pub(crate) fn by(action: PermanentAction) -> Taken {
        match action {
            PermanentAction::Sacrifice => Taken::Sacrificed,
            PermanentAction::Exile => Taken::Exiled,
            PermanentAction::ReturnToHand | PermanentAction::BeamUp => Taken::Returned,
        }
    }
}

/// The permanents that something else lasts for: what was exiled, or phased out, until one leaves the battlefield (CR 610.3,
/// 610.4), and the sources of the effects that last only while they are there or as they are (CR 611.2b).
fn lasted_for(cx: &Cx) -> Vec<ObjectId> {
    let s = cx.s();
    let exiled = s.seats().flat_map(|p| s.zone(Zone::exile(p))).filter_map(|&id| s.obj(id).exiled).filter(|link| link.until_leaves).map(|link| link.by);
    let phased = s.zone(Zone::PHASED_OUT).iter().filter_map(|&id| s.obj(id).marks.phased.and_then(|p| p.until_leaves));
    let effects = s.effects.iter().filter(|e| {
        matches!(
            e.duration,
            Duration::WhileSourceOnBattlefield | Duration::WhileSourceTapped | Duration::WhileSourceTappedAndControlled | Duration::WhileSourceControlled | Duration::AsLongAs(..)
        )
    });
    exiled.chain(phased).chain(effects.map(|e| e.source)).collect()
}

/// Whether the static abilities of `id` change what a mana ability of `player`'s costs, or add to it (CR 601.2f, 118.8): one
/// that only makes spells cheaper holds no mana back.
fn changes_mana_abilities(cx: &Cx, player: PlayerId, id: ObjectId) -> bool {
    if !cx.cards().texts(cx.s(), cx.s().obj(id)).any(|c| !cx.card(c).cost_changes.is_empty() || !cx.card(c).cost_additions.is_empty()) {
        return false;
    }
    let given = layers::acquisition_possible(cx.cards(), cx.s());
    cx.permanents_of(player).into_iter().any(|source| {
        let chars = cx.chars(source);
        chars.abilities().enumerate().any(|(index, ability)| {
            activated(cx, ability).filter(|def| def.is_mana_ability()).is_some_and(|def| {
                let costed = Costed::Ability(source, ability, if given { cx.link_nth(source, &chars, index) } else { None });
                let (with, without) = (mana_activation_cost(cx, &[id], player, costed, def), mana_activation_cost(cx, &[], player, costed, def));
                with.mana != without.mana || with.life != without.life || !cost_additions_as(cx, &[id], cx, player, costed).is_empty()
            })
        })
    })
}

/// Whether `id`, as it leaves the battlefield, may let mana be made that could not be: something lasts for it
/// (`lasted_for`), or a static ability of its own holds some back (`CardTable::holds_mana_back`, `changes_mana_abilities`) - or,
/// where some mana ability's condition is not met (`unmet`), any static ability of its that affects others (a -1/-1 for a
/// creature that is to have power 4), and where some card is to move as mana is paid (`moves`), one that says where cards go
/// (Containment Priest, `CardTable::changes_moves`).
fn holds_back(cx: &Cx, player: PlayerId, id: ObjectId, lasting: &[ObjectId], unmet: bool, moves: bool) -> bool {
    if lasting.contains(&id) {
        return true;
    }
    let texts = || cx.cards().texts(cx.s(), cx.s().obj(id));
    let affects_others = |c: CardId| cx.card(c).statics.iter().any(|s| s.from == ZoneKind::Battlefield && !s.own);
    let bit = |bits: &[bool]| texts().any(|c| bits[c.0 as usize]);
    (bit(&cx.cards().holds_mana_back) || moves && bit(&cx.cards().changes_moves) || unmet && texts().any(affects_others) || changes_mana_abilities(cx, player, id))
        && !cx.lost_all_abilities(id)
}

/// Whether the card of `id` in its owner's graveyard may let mana be made that could not be: a card with a static ability that
/// functions there (Anger); and, where a permanent asks something of the cards there (`read`), any card if some mana ability is
/// short of a condition or a card (`unmet`: Lys Alana Dignitary's, a creature's whose power the graveyard gives it), and one with a
/// mana ability if none is (Necrotic Ooze, which has it then).
///
/// One face down that `viewer` may not see (CR 708.5) may be any of those: what it is, is not asked.
fn may_lend(cx: &Cx, viewer: PlayerId, id: ObjectId, unmet: bool, read: impl Fn() -> bool) -> bool {
    let obj = cx.s().obj(id);
    if crate::hidden_from(cx.s(), viewer, id) {
        return !obj.token;
    }
    // A token is no card (CR 108.2b), and is in no graveyard once the state-based actions have looked.
    !obj.token
        && (cx.cards().graveyard_sources[obj.card.0 as usize]
            || (unmet || cx.card(obj.card).abilities.iter().any(|a| matches!(a, AbilityDef::Activated(d) if d.is_mana_ability()))) && read())
}

/// Whether some permanent has an ability that asks something of the cards in a graveyard (`CardTable::reads_graveyard`), or would
/// once it is back: what is exiled or phased out until another leaves (CR 610.3, 610.4), as the caster's is after the cards of who
/// assists them are there.
fn graveyards_read(cx: &Cx) -> bool {
    let s = cx.s();
    let reads = |id: ObjectId| cx.cards().texts(s, s.obj(id)).any(|c| cx.cards().reads_graveyard[c.0 as usize]);
    s.battlefield().iter().chain(s.zone(Zone::PHASED_OUT)).any(|&id| reads(id))
        // One exiled face down may be any card (CR 406.3).
        || s.seats().flat_map(|p| s.zone(Zone::exile(p))).any(|&id| s.obj(id).exiled.is_some_and(|link| link.until_leaves) && (s.obj(id).face_down || reads(id)))
}

/// Whether something may ask of the cards that go to a graveyard as mana is paid: `graveyards_read`, and for a cast that must be
/// made always, as they may go elsewhere and be asked of there (Rest in Peace, with Cosmogoyf's power for a condition).
fn cards_read(cx: &Cx, work_out: Untold) -> bool {
    work_out == Untold::AtMost || graveyards_read(cx)
}

/// Whether taking one of the permanents the mana abilities could take (`takes`) may let more mana be made: where it may, what is
/// counted of the board as it stands is not all there could be.
pub(crate) fn may_free(cx: &Cx, player: PlayerId, viewer: PlayerId, skip: Option<ObjectId>, takes: &Taking, work_out: Untold) -> bool {
    let whose = [player];
    let frees = frees(cx, &whose, viewer, takes.unmet, work_out);
    let frees = |id: ObjectId| skip != Some(id) && frees(id);
    if takes.discards && may_lend_cards(cx, player, viewer, skip, takes.unmet, work_out) {
        return true;
    }
    if takes.outlet {
        cx.s().battlefield().iter().any(|&id| cx.s().obj(id).controller == player && frees(id))
    } else {
        takes.themselves.iter().any(|&id| frees(id))
            || takes.by_effect.iter().any(|&id| frees(id))
    }
}

/// `may_lend` of the cards in the player's hand, for an ability that discards them.
fn may_lend_cards(cx: &Cx, player: PlayerId, viewer: PlayerId, skip: Option<ObjectId>, unmet: bool, work_out: Untold) -> bool {
    let read = cards_read(cx, work_out);
    cx.s().zone(Zone::hand(player)).iter().any(|&id| skip != Some(id) && may_lend(cx, viewer, id, unmet, || read))
}

/// Whether a permanent's leaving may let one of `players` make more mana, as `viewer` may be told (`holds_back`, `may_lend`).
fn frees<'a>(cx: &'a Cx, players: &'a [PlayerId], viewer: PlayerId, unmet: bool, work_out: Untold) -> impl Fn(ObjectId) -> bool + use<'a> {
    let lasting = lasted_for(cx);
    let read = std::cell::OnceCell::new();
    move |id| {
        may_lend(cx, viewer, id, unmet, || *read.get_or_init(|| cards_read(cx, work_out))) || players.iter().any(|&p| holds_back(cx, p, id, &lasting, unmet, false))
    }
}

/// Whether some mana ability of `player`'s is one that a permanent's leaving may let be activated, or make more by (`Taking::unmet`):
/// it has a condition, is paid for from a graveyard, or makes as much as a power.
fn some_unmet(cx: &Cx, player: PlayerId) -> bool {
    some_mana_ability(cx, player, |def| def.condition.is_some() || pays_from_graveyard(def, &def.cost) || matches!(def.mana_capability, Some(ManaCapability::CurrentPowerOneColor)))
}

/// Whether some mana ability of a permanent of `player`'s is one that `is` so.
fn some_mana_ability(cx: &Cx, player: PlayerId, is: impl Fn(&ActivatedDef) -> bool) -> bool {
    cx.permanents_of(player).into_iter().any(|id| cx.chars(id).abilities().filter_map(|a| activated(cx, a)).any(|def| def.is_mana_ability() && is(def)))
}

/// Whether a mana ability of `player`'s, who has `a` to pay with, may take a permanent off the battlefield.
pub(crate) fn may_take(cx: &Cx, player: PlayerId, a: &Available) -> bool {
    if a.unknown { may_take_some(cx, player) } else { a.takes }
}

/// `may_take` by the abilities alone, whether or not they could be activated now, or would sacrifice their source now.
fn may_take_some(cx: &Cx, player: PlayerId) -> bool {
    let takes = |ability: AbilityRef| {
        activated(cx, ability).is_some_and(|def| def.is_mana_ability() && (activation_takes_a_permanent(def) || cx.cards().mana_effect_sacrifices[ability.card.0 as usize]))
    };
    imposed_any(cx) || cx.permanents_of(player).into_iter().any(|id| cx.chars(id).abilities().any(takes))
}

/// How what a player has is counted: at the most it could be while a cast that must be made is.
fn work_out_by_now(cx: &Cx) -> Untold {
    if crate::required::under_way(cx.g) { Untold::AtMost } else { Untold::Anything }
}

/// What the mana abilities of a player could change that a cost paid after them could hang on.
#[derive(Clone, Copy, Default)]
struct Could {
    /// Take a permanent whose leaving gives something back (`may_free`), and one whose leaving may make others something else.
    free: bool,
    take: bool,
    /// Take any at all.
    takes: bool,
    /// Tap permanents, where something is read of which are tapped.
    tap: bool,
    /// What `makes` says of one of them: it does something beside adding mana, or its cost's counters make its source another.
    permanents: bool,
    life: bool,
    /// Something that is not worked out: cards of a hand, a graveyard or a library moved, where something is read of them.
    untold: bool,
    reads: StaticReads,
}

impl Could {
    fn of(cx: &Cx, player: PlayerId, work_out: Untold) -> Could {
        let cards = cx.cards();
        let mut reads = StaticReads::default();
        for &id in cx.s().battlefield() {
            for card in cards.texts(cx.s(), cx.s().obj(id)) {
                let by = cards.statics_read[card.0 as usize];
                reads = StaticReads {
                    board: reads.board | by.board,
                    taps: reads.taps | by.taps,
                    life: reads.life | by.life,
                    cards: reads.cards | by.cards,
                    counters: reads.counters | by.counters,
                };
            }
        }
        let mut could = Could { reads, ..Could::default() };
        let (mut takes, mut gives) = (imposed_any(cx), false);
        for id in cx.permanents_of(player) {
            gives |= gives_others(cx, id);
            let chars = cx.chars(id);
            let tapped = cx.s().obj(id).tapped;
            for (index, ability) in chars.abilities().enumerate() {
                let Some(def) = activated(cx, ability).filter(|def| def.is_mana_ability()) else { continue };
                // One that can't be activated again now changes nothing more (its {T} with its source tapped, its limit reached).
                if def.cost.tap && tapped || activations_left(cx, id, &chars, index, def) == Some(0) {
                    continue;
                }
                takes |= cards.mana_effect_sacrifices[ability.card.0 as usize] || activation_takes_a_permanent(def);
                could.tap |= reads.taps && (def.cost.tap || def.cost.tap_permanents);
                let made = could.makes(cx, ability, def);
                could.permanents |= made.permanents;
                could.life |= made.life;
                could.untold |= reads.cards && (made.cards || moves_cards(def)) || counts_counters(def, reads);
            }
        }
        could.untold |= reads.cards && cx.s().zone(Zone::hand(player)).iter().any(|&id| cards.hand_mana[cx.s().obj(id).card.0 as usize]);
        could.takes = takes;
        could.take = takes && (reads.board || gives);
        could.free = takes && may_free(cx, player, player, None, &Taking { outlet: true, unmet: some_unmet(cx, player), ..Default::default() }, work_out);
        could
    }

    fn any(self) -> bool {
        self.free || self.take || self.tap || self.permanents || self.life || self.untold
    }

    /// What activating the mana ability `def`, which is `ability`, changes that a cost could hang on here: what its effect does
    /// beside adding mana, and the counters its cost removes or puts (Channeler Initiate's -1/-1 counter).
    fn makes(&self, cx: &Cx, ability: AbilityRef, def: &ActivatedDef) -> ManaChanges {
        let by = if def.mana.is_some() { cx.cards().mana_changes[ability.card.0 as usize] } else { ManaChanges::default() };
        let counters = def.cost.remove_counters.map(|(kind, _)| kind).into_iter().chain(def.cost.put_counters.map(|(kind, _)| kind));
        ManaChanges { permanents: by.permanents || counters.into_iter().any(|kind| counter_read(kind, self.reads)), life: self.reads.life && by.life, ..by }
    }
}

/// Whether a counter of `kind` makes a permanent another: one that changes power or toughness, or any, where something is read of
/// counters.
fn counter_read(kind: CounterKind, reads: StaticReads) -> bool {
    reads.counters || CounterKind::POWER_TOUGHNESS.iter().any(|&(k, ..)| k == kind)
}

/// Whether the mana ability `def` takes counters in a way that is not worked out, and it matters which: as many as its controller
/// chooses (Haruspex), or of other permanents.
fn counts_counters(def: &ActivatedDef, reads: StaticReads) -> bool {
    parts_of(&def.cost).any(|p| {
        p.remove_any_counter || p.remove_counters_among.is_some() || matches!(p.variable, Some(VariableCost::RemoveAnyNumberOfCounters(kind)) if counter_read(kind, reads))
    })
}

/// Whether the cost of the mana ability `def` moves cards from a hand or a graveyard.
fn moves_cards(def: &ActivatedDef) -> bool {
    pays_from_graveyard(def, &def.cost)
        || std::iter::once(&def.cost)
            .chain(def.cost_choice.iter().map(|way| &way.cost))
            .flat_map(parts_of)
            .any(|p| p.discard_hand || !p.discard.is_none() || p.discard_at_random > 0 || p.exile_from_hand.is_some() || p.forage)
}

/// Whether a static ability of the permanent `id` makes others something (a -1/-0 that ends as it leaves).
fn gives_others(cx: &Cx, id: ObjectId) -> bool {
    cx.cards().texts(cx.s(), cx.s().obj(id)).any(|c| cx.card(c).statics.iter().any(|s| s.from == ZoneKind::Battlefield && !s.own))
}


/// Whether the mana abilities `player` could activate while paying a cost could change something the cost hangs on (CR 601.2g-h:
/// what the cost takes is chosen after them): a permanent whose leaving gives something back, or one that is read, tapped,
/// changed, life, or cards (`Could`). Where they could, a judgment of the cost on the board as it stands is not the last word.
pub(crate) fn may_change_by_then(cx: &Cx, player: PlayerId) -> bool {
    Could::of(cx, player, work_out_by_now(cx)).any()
}

/// Whether a mana ability `player` could activate while paying a cost may take a permanent whose leaving gives something back
/// (`may_free`), which lets more be fed to the cost than the board as it stands shows (`ManaFeed`).
pub(crate) fn may_free_while_paying(cx: &Cx, player: PlayerId) -> bool {
    may_free(cx, player, player, None, &Taking { outlet: true, unmet: some_unmet(cx, player), ..Default::default() }, Untold::Anything)
}

/// Whether some untapped mana ability of `player`'s does something besides adding mana as it is activated - an effect of its
/// own, or life paid - so that what the others read may be otherwise once it was (CR 601.2g: Llanowar Wastes's damage, with The
/// Last Ride's power for Fanatic of Rhonas's condition). For a cast that must be made, a no has to be certain (CR 608.2g): where
/// this holds, a condition of a mana ability is counted as though it were met, and mana by a power that could change is not
/// worked out.
pub(crate) fn mana_abilities_act(cx: &Cx, player: PlayerId) -> bool {
    cx.permanents_of(player).into_iter().any(|id| {
        let tapped = cx.s().obj(id).tapped;
        cx.chars(id).abilities().filter_map(|a| activated(cx, a)).any(|def| {
            def.is_mana_ability() && !(def.cost.tap && tapped) && (def.mana.is_some() || def.cost.life > 0)
        })
    })
}
