//! What a player could pay with once a mana ability has taken one of their permanents off the battlefield (CR 601.2g-h): its
//! leaving can let mana be made that could not be before. A ban it imposed ends (Collector Ouphe sacrificed to Ashnod's Altar,
//! CR 611.3a); what it had exiled "until [it] leaves the battlefield" is back at once (Pinnacle Starcage's, CR 610.3), or what had
//! phased out until then (610.4); an effect that lasts while it is there ends (611.2b); its card in the graveyard meets a
//! condition or lends its abilities (Lys Alana Dignitary, Necrotic Ooze).
//!
//! No list of such cases is kept. Each is judged by what the game itself does: the permanent is taken on a copy, as the cost
//! would take it, and the board that leaves is read as any board is (`Seen`). A cost is then payable where the board as it is pays
//! it, or one of the boards so reached does, judged whole: every source with what it could have been used for on each board passed
//! on the way and on the last, one of those uses
//! (`Seen::merge`). Mana made before a permanent leaves and after are in one pool (CR 106.4: it empties only as the step ends), so
//! what each board could make adds up.
//!
//! For a cast that must be made if able (`Untold::AtMost`), a no has to be certain, so what mana abilities do besides adding mana
//! and taking permanents is judged as well (`changes`): the life they cost, deal or gain, and whatever else they change.
//!
//! Which permanents are worth taking is found from the board (`may_free`, `explore`), so that one where no mana ability takes any,
//! or takes none that holds something back, pays nothing but the question. More boards than `MOST_BOARDS`, or one that can't be
//! told without a card hidden from the player (CR 400.2), leave what can be paid unknown: offered, for the payment to judge.

use cantrip_api::*;
use crate::{Cx, ops, static_rules};
use crate::activate::{ability_text, activated, instance_nth};
use crate::advice::advice_game;
use crate::cast::as_cast::{judge_spells_as_cast, spells_changed, SpellsAsCast};
use crate::cast::cost::{cost_additions_as, cost_change_sources, mana_activation_cost};
use crate::cast::payable::pay_with_grantors;
use crate::layers::{self, live, summoning_sick};
use crate::mana::available::{
    Alternative, Available, available_on, cards_of_hand, Claim, Gang, Join, Joined, Repeat, Repeated, TapFor, Untold,
};
use crate::mana::yields::{answers_to_try, hidden_met, HypotheticalChance};
use crate::pay::offer::{
    activation_takes_a_permanent, imposed_any, imposed_takes, Judged, ManaFeed, takes_a_permanent, tappable_for_mana,
};
use crate::pay::parts::{life_paid, parts_of, pay_life_and_counters, pays_permanents};
use crate::pay::window::{mana_ability_options_as, ManaWindow};
use std::sync::{Arc, Mutex, PoisonError};

/// How many boards are made for one payment (`Game::later_boards`). Two permanents that each hold mana back make four, three
/// fifteen: more are on a board at once, each of them one a mana ability could take, only where somebody built it to be.
pub(crate) const MOST_BOARDS: u32 = 40;
/// How many boards are made by what changes on those (`vary`), where a cost's choices are judged, for each of those.
const VARIED_FOR_EACH: u32 = 3;
/// How many permanents whose cards in a graveyard would let more mana be made are each taken in turn; with more, they are
/// judged as though all of them were there at once and on the battlefield still (`explore`).
const MOST_LENDING: usize = 3;

/// What `available_on` is asked for.
pub(super) enum View<'a> {
    /// The board as it is, with those reached from it.
    Whole,
    /// What each source could be used for on this board, and nothing added up.
    Sources(&'a mut Option<Seen>),
    /// All there would be to pay with on this board, reached from these, with what could be done on each of them.
    After(&'a [Seen]),
}

/// What the mana abilities a player could activate take off the battlefield, gathered as they are counted (`available_on`).
#[derive(Default)]
pub(super) struct Taking {
    /// Some of them take another permanent than their source, or may.
    pub(super) outlet: bool,
    /// The sources of those that take only themselves (Lotus Petal).
    pub(super) themselves: Vec<ObjectId>,
    /// Those whose effect may sacrifice their source as they resolve (Gemstone Mine's), not asked yet whether it would now
    /// (`sacrificed_by_effect`): each as it is asked, with its cost as changed.
    pub(super) by_effect: Vec<(Asker, &'static ActivatedDef, Cost)>,
    /// Some mana ability could not be activated for a condition not met (CR 602.5b) or for want of cards in a graveyard, or
    /// makes as much as its source's power, which may be greater by then.
    pub(super) unmet: bool,
    /// Some of them discard cards (Skirge Familiar's), which are in the graveyard then.
    pub(super) discards: bool,
}

/// Whether the mana ability `def`, its cost `cost` as changed, discards cards, in one of the ways it may be paid.
pub(super) fn discards(def: &ActivatedDef, cost: &Cost) -> bool {
    std::iter::once(cost).chain(def.cost_choice.iter().map(|way| &way.cost)).flat_map(parts_of).any(|p| p.discard_hand || !p.discard.is_none() || p.discard_at_random > 0)
}

impl Taking {
    /// Notes the mana ability `def` of `id`, whose cost could be paid: whether paying it takes a permanent.
    pub(super) fn note(&mut self, cx: &Cx, changers: &[ObjectId], player: PlayerId, costed: Costed, id: ObjectId, def: &ActivatedDef) -> bool {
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

    pub(super) fn any(&self) -> bool {
        self.outlet || !self.themselves.is_empty() || !self.by_effect.is_empty()
    }
}

/// Whether the mana ability `def`, its cost `cost` as changed, is paid for with cards of a graveyard, in one of the ways its
/// cost may be paid where it has several (Molt Tender's exile, Cryptex's evidence, Thornvault Forager's forage).
pub(super) fn pays_from_graveyard(def: &ActivatedDef, cost: &Cost) -> bool {
    std::iter::once(cost)
        .chain(def.cost_choice.iter().map(|way| &way.cost))
        .flat_map(parts_of)
        .any(|p| p.exile_from_graveyard > 0 || p.parts.iter().any(|part| part.rule.does.from.meets(pay::Zones::GRAVEYARD)))
}

/// What a permanent, or a card in the player's hand, could be used for on one board: one tap of it, and taken once, as
/// `source_units` puts them together.
#[derive(Clone)]
pub(super) struct Uses {
    pub(super) id: ObjectId,
    /// Its own mana abilities, and its tap for the cost being judged.
    pub(super) own: Vec<Alternative>,
    /// The abilities of others that could tap it, those that could take it, each with how - a permanent off the battlefield, or a
    /// card of the hand discarded - and the parts of the cost being judged that could tap it.
    pub(super) taps: Vec<Alternative>,
    pub(super) takes: Vec<(Taken, Alternative)>,
    pub(super) claimed: Vec<Alternative>,
    /// Its own abilities are more than one choice as they are.
    pub(super) split: bool,
}

impl Uses {
    pub(super) fn of(id: ObjectId) -> Uses {
        Uses { id, own: Vec::new(), taps: Vec::new(), takes: Vec::new(), claimed: Vec::new(), split: false }
    }

    /// The ways its own abilities, or others', could take it, each once.
    fn taken(&self) -> Vec<Taken> {
        let mut ways: Vec<Taken> = Vec::new();
        for how in self.own.iter().filter(|a| a.sacrificed).map(|_| Taken::Sacrificed).chain(self.takes.iter().map(|&(how, _)| how)) {
            if !ways.contains(&how) {
                ways.push(how);
            }
        }
        ways
    }
}

/// What the abilities that could take something make (`Uses::takes`), each once, however it takes it.
pub(super) fn makes(takes: &[(Taken, Alternative)]) -> Vec<Alternative> {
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
pub(super) enum Taken {
    Sacrificed,
    Discarded,
    Exiled,
    Returned,
    IntoLibrary,
}

impl Taken {
    /// How a cost that does `action` to a permanent takes it.
    pub(super) fn by(action: PermanentAction) -> Taken {
        match action {
            PermanentAction::Sacrifice => Taken::Sacrificed,
            PermanentAction::Exile => Taken::Exiled,
            PermanentAction::ReturnToHand | PermanentAction::BeamUp => Taken::Returned,
        }
    }
}

/// A mana ability whose activation takes a permanent in a way the permanent's `Uses` don't say: with {T} (Phyrexian Tower's
/// "{T}, Sacrifice a creature"), by exiling or returning its source, or for a cost a static ability adds (Drought's).
#[derive(Clone)]
pub(super) struct Taker {
    source: ObjectId,
    /// Which of its source's abilities it is (`Repeated::of`).
    pub(super) instance: Option<AbilityInstance>,
    /// Its cost has {T}; it sacrifices its source as well as another.
    tap: bool,
    source_goes: bool,
    /// The permanents it could take, each with how, and whether that is all that has to be told: an activation that takes
    /// several at once is not worked out.
    targets: Vec<(ObjectId, Taken, bool)>,
    /// What one activation makes, and whether that is among its source's own uses for itself, as no other ability's is: one that
    /// makes one of several bundles is not kept twice.
    pub(super) makes: Vec<Alternative>,
    listed: bool,
}

impl Taker {
    /// The one the mana ability `def` of `id` is, its cost `cost` as changed: `None` where it takes permanents only as `Uses`
    /// tells. `alone`: nothing else is tapped for it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn of(cx: &Cx, player: PlayerId, skip: Option<ObjectId>, changers: &[ObjectId], id: ObjectId, def: &ActivatedDef, cost: &Cost, costed: Costed, by: Option<Linked>, alone: bool) -> Option<Taker> {
        let imposed = cost_additions_as(cx, changers, cx, player, costed);
        if imposed.is_empty() && matches!(Repeat::of(cost, def), Some(Repeat::Take(..) | Repeat::Card(_))) {
            return None;
        }
        let mut parts: Vec<(Cost, PermanentCost, ObjectId, Option<Linked>)> = Vec::new();
        for part in std::iter::once(cost).chain(def.cost_choice.iter().map(|way| &way.cost)).flat_map(parts_of) {
            if let Some(p) = part.permanents.filter(|_| !part.tap_permanents) {
                parts.push((Cost { tap: part.tap || cost.tap, ..*part }, p, id, by));
            }
        }
        let own = parts.len();
        parts.extend(imposed.iter().map(|&(source, p)| (Cost { permanents: Some(p), ..Cost::NONE }, p, source, None)));
        let whole = |f: fn(&Cost) -> bool| parts_of(cost).any(f);
        let source_goes = whole(|c| c.sacrifice_self);
        // The cards of the hand it discards: any of them where not every one is told.
        let hand: Vec<ObjectId> = if discards(def, cost) { cx.s().zone(Zone::hand(player)).iter().copied().filter(|&t| skip != Some(t)).collect() } else { Vec::new() };
        let discarded = cards_of_hand(cost) + u32::from(whole(|c| c.discard_hand || c.discard_at_random > 0)) * 2;
        let one = alone && def.cost_choice.is_empty() && parts.iter().map(|(_, p, ..)| p.count).sum::<u32>() + discarded <= 1;
        let mut targets: Vec<(ObjectId, Taken, bool)> = hand.into_iter().map(|t| (t, Taken::Discarded, one)).collect();
        for (n, (cost, p, source, by)) in parts.iter().enumerate() {
            // One a static ability applies is asked in that ability's text.
            let _others = (n >= own).then(|| cx.others_text());
            let asker = Asker { instance: None, source: *source, controller: player, by: *by, spell: false };
            let how = Taken::by(p.action);
            let takes = |t: &ObjectId| skip != Some(*t) && !(source_goes && *t == id) && pays_permanents(cx, cost, p, &asker, *t, Some(CostFor::ManaAbility));
            targets.extend(cx.permanents_of(player).into_iter().filter(takes).map(|t| (t, how, one)));
        }
        let itself = [
            (whole(|c| c.exile_self), Taken::Exiled),
            (whole(|c| c.return_self), Taken::Returned),
            (whole(|c| c.put_self_into_library.is_some()), Taken::IntoLibrary),
            (source_goes && !parts.is_empty(), Taken::Sacrificed),
        ];
        targets.extend(itself.into_iter().filter(|&(does, _)| does).map(|(_, how)| (id, how, parts.is_empty() && alone)));
        // The permanent that gave the ability, and a cost the card defines for itself: not worked out.
        if whole(|c| c.sacrifice_granter || c.exile_granter)
            && let Some(by) = by
        {
            targets.push((by.object, Taken::Sacrificed, false));
        }
        if whole(|c| c.variable.is_some()) {
            targets.extend(cx.permanents_of(player).into_iter().map(|t| (t, Taken::Sacrificed, false)));
        }
        (!targets.is_empty()).then(|| Taker { source: id, instance: None, tap: cost.tap, source_goes, targets, makes: Vec::new(), listed: !matches!(def.mana_capability, Some(ManaCapability::FiniteBundles(..))) })
    }
}

/// What a player could do with each of their sources on one board.
#[derive(Clone)]
pub(super) struct Seen {
    pub(super) uses: Vec<Uses>,
    /// The abilities whose costs tap other permanents: what `Join` counts by.
    pub(super) gangs: Vec<Gang>,
    pub(super) repeated: Vec<Repeated>,
    pub(super) takers: Vec<Taker>,
    /// Some mana ability may gain them life; some could not be activated (`Taking::unmet`); and there are more sources than
    /// could be told apart.
    pub(super) gains: bool,
    pub(super) unmet: bool,
    pub(super) many: bool,
}

impl Seen {
    /// Adds what could have been done on the boards `before` this one was reached from: each source one choice among all it
    /// could be used for on any of them, a repeated ability as often as the board that allows it most.
    pub(super) fn merge(&mut self, before: &[Seen]) {
        for seen in before {
            self.gains |= seen.gains;
            self.many |= seen.many;
            // The abilities that tap others, each matched to one alike here: it is on both boards.
            let mut at: Vec<u32> = Vec::new();
            for gang in &seen.gangs {
                let alike = (0..self.gangs.len()).find(|&i| !at.contains(&(i as u32)) && self.gangs[i] == *gang);
                at.push(alike.unwrap_or_else(|| {
                    self.gangs.push(gang.clone());
                    self.gangs.len() - 1
                }) as u32);
            }
            self.many |= self.gangs.len() > Joined::MOST as usize;
            let here = |a: &Alternative| {
                let join = a.join().map(|join| match join {
                    Join::Tapped(i) => Join::Tapped(at[i as usize]),
                    Join::Source(i) => Join::Source(at[i as usize]),
                });
                Alternative { joins: join.map(Joined::of), ..*a }
            };
            for uses in &seen.uses {
                // What an activation on the way made (`Way::restrict`) is no source's use: each is its own.
                let i = self.uses.iter().position(|u| u.id == uses.id && u.id != ObjectId::NONE).unwrap_or_else(|| {
                    self.uses.push(Uses::of(uses.id));
                    self.uses.len() - 1
                });
                let into = &mut self.uses[i];
                into.split |= uses.split;
                for (from, into) in [(&uses.own, &mut into.own), (&uses.taps, &mut into.taps)] {
                    for a in from.iter().map(here) {
                        if !into.contains(&a) {
                            into.push(a);
                        }
                    }
                }
                for &by in &uses.takes {
                    if !into.takes.contains(&by) {
                        into.takes.push(by);
                    }
                }
            }
            for r in &seen.repeated {
                let Some(by) = self.repeated.iter_mut().find(|by| by.of == r.of) else {
                    self.repeated.push(r.clone());
                    continue;
                };
                by.limit = by.limit.zip(r.limit).map(|(a, b)| a.max(b));
                for a in &r.makes {
                    if !by.makes.contains(a) {
                        by.makes.push(*a);
                    }
                }
            }
        }
    }

    /// Whether something could be done on this board that could not on any of those `before` it: what those and this can do
    /// together is judged only then.
    fn adds_to(&self, before: &[Seen]) -> bool {
        // An index of one board's gangs means nothing on another's: the abilities themselves are compared.
        fn same(a: &Alternative, of: &Seen, b: &Alternative, by: &Seen) -> bool {
            let gang = |a: &Alternative, seen: &Seen| {
                a.join().map(|join| match join {
                    Join::Tapped(i) | Join::Source(i) => seen.gangs[i as usize].clone(),
                })
            };
            Alternative { joins: None, ..*a } == Alternative { joins: None, ..*b } && (a.joins == b.joins && a.joins.is_none() || gang(a, of) == gang(b, by))
        }
        fn lists(u: &Uses) -> [&[Alternative]; 2] {
            [&u.own, &u.taps]
        }
        let of = |seen: &Seen, id: ObjectId, has: &dyn Fn(&Uses) -> bool| seen.uses.iter().any(|u| u.id == id && has(u));
        self.uses.iter().any(|uses| {
            uses.takes.iter().any(|by| !before.iter().any(|seen| of(seen, uses.id, &|u| u.takes.contains(by)))) || lists(uses).iter().enumerate().any(|(i, list)| {
                list.iter().any(|a| !before.iter().any(|seen| seen.uses.iter().any(|u| u.id == uses.id && lists(u)[i].iter().any(|b| same(a, self, b, seen)))))
            })
        }) || self.repeated.iter().any(|r| {
            let within = |by: &Repeated| by.of == r.of && by.limit.is_none_or(|n| r.limit.is_some_and(|m| m <= n)) && r.makes.iter().all(|a| by.makes.contains(a));
            !before.iter().any(|seen| seen.repeated.iter().any(within))
        })
    }

    /// Whether some ability could take a permanent.
    fn takes(&self) -> bool {
        !self.takers.is_empty() || self.uses.iter().any(|u| !u.taken().is_empty())
    }

    /// Whether some ability could take `id`.
    fn takeable(&self, id: ObjectId) -> bool {
        self.uses.iter().any(|u| u.id == id && !u.taken().is_empty()) || self.takers.iter().any(|t| t.targets.iter().any(|&(target, ..)| target == id))
    }

    /// The abilities that could take `id`, each once for every way it does: `None` those that could as its `Uses` tell.
    fn outlets(&self, id: ObjectId) -> impl Iterator<Item = (Option<(ObjectId, Option<AbilityInstance>)>, Taken)> {
        let uses = self.uses.iter().filter(move |u| u.id == id).flat_map(|u| u.taken()).map(|how| (None, how));
        uses.chain(self.takers.iter().flat_map(move |t| t.targets.iter().filter(move |&&(target, ..)| target == id).map(|&(_, how, _)| (Some((t.source, t.instance)), how))))
    }

    /// Whether some ability could sacrifice `id`, or discard it: put its card into a graveyard.
    fn sacrificeable(&self, id: ObjectId) -> bool {
        let there = |how: Taken| matches!(how, Taken::Sacrificed | Taken::Discarded);
        self.outlets(id).any(|(_, how)| there(how))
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

/// `holds_back` for the player whose spell another assists with (CR 702.132a), where they could take permanents of their own
/// after (`may_take_some`): whatever rule `id` may impose then, though nothing that it holds back could make mana yet (a Petal that
/// has no abilities until a creature of theirs is sacrificed, and is taxed besides).
fn may_hold_back(cx: &Cx, id: ObjectId) -> bool {
    cx.cards().texts(cx.s(), cx.s().obj(id)).any(|c| {
        let card = cx.card(c);
        let bits = [&cx.cards().holds_mana_back, &cx.cards().changes_moves];
        bits.iter().any(|bits| bits[c.0 as usize]) || !card.cost_changes.is_empty() || !card.cost_additions.is_empty() || card.statics.iter().any(|s| s.from == ZoneKind::Battlefield && !s.own)
    })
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

/// Whether taking one of the permanents the mana abilities could take (`takes`) may let more mana be made: the question that
/// decides whether any other board is looked at.
pub(super) fn may_free(cx: &Cx, player: PlayerId, viewer: PlayerId, skip: Option<ObjectId>, takes: &Taking, work_out: Untold) -> bool {
    // A board reached already is judged as it stands: those beyond it are reached on the way (`explore`).
    if cx.g.later_boards == 0 {
        return false;
    }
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
            || takes.by_effect.iter().any(|(asker, def, cost)| frees(asker.source) && sacrificed_by_effect(cx, asker, def, cost) != Some(false))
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

/// A copy of the position once the mana ability `def`, asked as `asker`, was activated for `cost` - its {T}, its counters and its
/// life paid - and has done what it does, with `color` the color named. `None` where that can't be told: it asks something, or
/// turns on chance or on a hidden card.
fn after_effect(cx: &Cx, asker: &Asker, def: &ActivatedDef, cost: &Cost, color: Color) -> Option<crate::Game> {
    let (player, source) = (asker.controller, asker.source);
    let mut copy = copy_to_run(cx, &[]);
    let frame = copy.state.agenda.len() - 1;
    let mut run = Cx { frame, cursor: 0, mana_source: None, doer: None, ..view(cx, &mut copy) };
    let done = run.acting_as(player, |run| {
        if cost.tap {
            run.st().update_obj(source, |o| o.tapped = true);
        }
        pay_life_and_counters(run, player, source, cost);
        def.mana.map_or(Ok(()), |effect| effect(run, asker, Some(color)))
    });
    let chance = copy.hypothetical_chance.take().is_some_and(|c| c.chosen_len() > 0);
    if done.is_err() || chance || hidden_met(cx, &copy, player) {
        return None;
    }
    copy.state.frame_remove(frame);
    Some(copy)
}

/// Whether the mana ability `def`, asked as `asker`, sacrifices its source as it resolves, were it activated now for `cost`
/// (Gemstone Mine's, if the mining counter its cost removes is the last): what the ability does on a copy, its {T} and counters
/// paid (`after_effect`). `None` where that can't be told, or it takes something else.
#[cold]
#[inline(never)]
pub(super) fn sacrificed_by_effect(cx: &Cx, asker: &Asker, def: &ActivatedDef, cost: &Cost) -> Option<bool> {
    if def.mana.is_none() {
        return Some(false);
    }
    let source = asker.source;
    let copy = after_effect(cx, asker, def, &Cost { life: 0, energy: 0, ..*cost }, Color::White)?;
    let there = |id: ObjectId| live(&copy.state, id) && copy.state.obj(id).zone.is(ZoneKind::Battlefield);
    if cx.s().battlefield().iter().any(|&id| id != source && !there(id)) {
        return None;
    }
    Some(!there(source))
}

/// A copy of the position to run something on, its last frame given these `answers` to what is asked.
fn copy_to_run(cx: &Cx, answers: &[Answer]) -> crate::Game {
    let mut copy = advice_game(cx.g);
    copy.later_boards = 0;
    copy.hypothetical_chance = Some(HypotheticalChance::new(Vec::new()));
    copy.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Settle));
    let frame = copy.state.agenda.len() - 1;
    copy.state.update_frame(frame, |f| f.answers = answers.iter().cloned().map(|a| (None, a)).collect());
    copy
}

/// Whether `a` and `b` are alike for all a payment could ask (two Treasures): taking the one or the other leaves the same.
fn alike(cx: &Cx, a: ObjectId, b: ObjectId, lasting: &[ObjectId]) -> bool {
    let (x, y) = (cx.s().obj(a), cx.s().obj(b));
    let plain = |id: ObjectId| {
        let o = cx.s().obj(id);
        o.copy.is_none() && !o.has_counters() && o.attached_to.is_none() && !lasting.contains(&id) && !cx.s().battlefield().iter().any(|&by| cx.s().obj(by).attached_to == Some(id))
    };
    let sick = |id: ObjectId| summoning_sick(cx.cards(), cx.s(), &cx.g.log, id);
    a == b
        || x.card == y.card
            && x.token == y.token
            && x.owner == y.owner
            && x.tapped == y.tapped
            && x.marks == y.marks
            && plain(a)
            && plain(b)
            && sick(a) == sick(b)
            && cx.chars(a) == cx.chars(b)
}

/// A view of `game`, a copy of `cx`'s, as `cx` is of its own: read in the text of the ability asked of (`Cx::ability_text`), which on
/// a board kept for more than one (`Shared`) is not always that of the one it was made for (CR 612.3).
fn view<'a>(cx: &Cx, game: &'a mut crate::Game) -> Cx<'a> {
    game.own_text.set(cx.g.own_text.get());
    game.effect_words.set(cx.g.effect_words.get());
    Cx {
        g: game, frame: cx.frame, cursor: cx.cursor, mana_source: cx.mana_source, entering: None, lineage: Vec::new(), damage: None,
        asked_at: None, doer: cx.doer, producing: None, reached: None,
    }
}

/// The boards `taken` (each permanent with how) could leave, `tapped` tapped for the same cost first: one for each way the
/// questions asked as they go can be answered (which permanent an Aura returns attached to, CR 303.4f). None of them where the
/// first stays on the battlefield after all. `None` where not every board could be told: too many, one that turns on chance, or
/// one that a card hidden from `viewer` would tell of (`hidden_met`).
fn boards_after(cx: &Cx, player: PlayerId, viewer: PlayerId, taken: &[(ObjectId, Taken)], tapped: Option<ObjectId>, left: &mut u32) -> Option<Vec<crate::Game>> {
    let mut boards = Vec::new();
    let mut waiting: Vec<Vec<Answer>> = vec![Vec::new()];
    while let Some(answers) = waiting.pop() {
        *left = left.checked_sub(1)?;
        let mut copy = copy_to_run(cx, &answers);
        let frame = copy.state.agenda.len() - 1;
        let mut run = Cx { frame, cursor: 0, mana_source: None, doer: None, ..view(cx, &mut copy) };
        run.acting_as(player, |run| {
            if let Some(id) = tapped {
                run.st().update_obj(id, |o| o.tapped = true);
            }
            for &(id, how) in taken {
                match how {
                    Taken::Sacrificed => ops::sacrifice(run, player, &[id]),
                    Taken::Discarded => ops::discard_together(run, &[id]),
                    Taken::Exiled => ops::exile_all(run, &[id]),
                    Taken::Returned => ops::return_to_hand(run, &[id]),
                    Taken::IntoLibrary => ops::put_into_library(run, &[id], LibraryPlace::Top),
                };
            }
        });
        let chance = copy.hypothetical_chance.take().is_some_and(|c| c.chosen_len() > 0);
        if chance || hidden_met(cx, &copy, viewer) {
            return None;
        }
        if let Some(request) = copy.state.agenda[frame].pending.clone() {
            let (tries, all) = answers_to_try(cx.cards(), &request.kind, false, *left as usize).ok()?;
            if !all {
                return None;
            }
            for answer in tries.into_iter().filter(|answer| crate::validate::check(&copy, &request, answer).is_ok()) {
                let mut next = answers.clone();
                next.push(answer);
                waiting.push(next);
            }
            continue;
        }
        copy.state.frame_remove(frame);
        let first = taken[0].0;
        if !live(&copy.state, first) || !copy.state.obj(first).zone.is(ZoneKind::Battlefield) {
            boards.push(copy);
        }
    }
    Some(boards)
}

/// What the judgment is asked of, the same on every board.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Asked {
    player: PlayerId,
    skip: Option<ObjectId>,
    window: ManaWindow,
    work_out: Untold,
    /// Who is told the answer: nothing hidden from them is read (CR 400.2).
    viewer: PlayerId,
    /// The player whose spell `player` assists with (CR 702.132a), who activates their own mana abilities after: what holds their
    /// mana back is worth taking too.
    caster: Option<PlayerId>,
}

impl Asked {
    /// The same of the player whose spell is assisted with (`caster`).
    fn of_caster(self) -> Asked {
        Asked { player: self.caster.unwrap_or(self.player), viewer: self.caster.unwrap_or(self.viewer), caster: None, ..self }
    }
}

/// Whether the player whose spell is assisted with could do something on this board that they could not on the one they could do
/// `before` on: none where no spell is (`Asked::caster`), `None` where it can't be told.
fn adds_to_caster(cx: &Cx, asked: Asked, before: Option<&Seen>) -> Option<bool> {
    let Some(before) = before else { return Some(false) };
    Some(sources(cx, asked.of_caster())?.adds_to(std::slice::from_ref(before)))
}

/// What each source of the player's could do on the board `cx` is of (`Seen`): `None` where some ability's mana can't be told. For a
/// cast that must be made, with what it could once others had changed what it reads (`changes`).
fn sources(cx: &Cx, asked: Asked) -> Option<Seen> {
    let mut seen = sources_now(cx, asked)?;
    if asked.work_out == Untold::AtMost {
        changes(cx, asked, &mut seen, &mut Vec::new())?;
    }
    Some(seen)
}

/// What each source of `player`'s could do now or once mana abilities had changed what others read, for a cast that must be made:
/// nothing where that is no more than they can do now, `None` where some ability's mana can't be told.
#[cold]
#[inline(never)]
pub(super) fn changed(cx: &Cx, player: PlayerId, skip: Option<ObjectId>, window: ManaWindow, work_out: Untold, viewer: PlayerId) -> Option<Option<Seen>> {
    let asked = Asked { player, skip, window, work_out, viewer, caster: None };
    let mut copy = advice_game(cx.g);
    copy.later_boards = 0;
    let here = view(cx, &mut copy);
    let mut seen = sources_now(&here, asked)?;
    let added = changes(&here, asked, &mut seen, &mut Vec::new())?;
    Some(added.then_some(seen))
}

/// Adds to `seen` what could be done on the boards the player's mana abilities leave by what they do besides adding mana (CR
/// 601.2g), no permanent taken: at each life total their damage, their costs and their life gained could come to (Llanowar Wastes',
/// with The Last Ride's power for Fanatic of Rhonas's condition), and after each that changes anything else (Foraging Wickermaw
/// becomes a color), then after the others from there where that let more be done. `done`: those activated on the way. Whether
/// anything was added; `None` where some ability's mana can't be told.
fn changes(cx: &Cx, asked: Asked, seen: &mut Seen, done: &mut Vec<(ObjectId, usize)>) -> Option<bool> {
    let player = asked.player;
    let lands_only = static_rules::land_mana_only(cx, player);
    let changers = cost_change_sources(cx);
    let symbols = static_rules::symbol_life(cx, player);
    let now = cx.s().player(player).life;
    let (mut least, mut most) = (now, now);
    let mut reads = false;
    let mut boards: Vec<((ObjectId, usize), crate::Game)> = Vec::new();
    let mut run: Vec<(AbilityRef, bool)> = Vec::new();
    for id in cx.permanents_of(player) {
        if asked.skip == Some(id) || lands_only && !static_rules::land_of(cx, id, player) {
            continue;
        }
        let chars = cx.chars(id);
        let (mut loses, mut gains) = (0, 0);
        for (index, ability) in chars.abilities().enumerate() {
            let Some(def) = activated(cx, ability).filter(|def| def.is_mana_ability() && !(def.cost.tap && cx.s().obj(id).tapped)) else { continue };
            // One that lists all it makes, on no condition, makes the same on any board.
            reads |= def.condition.is_some() || def.mana.is_some() || def.mana_capability.is_some();
            if done.contains(&(id, index)) {
                continue;
            }
            let by = cx.link_nth(id, &chars, index);
            let cost = mana_activation_cost(cx, &changers, player, Costed::Ability(id, ability, by), def);
            // What its symbols may be paid with instead (Phyrexian mana's 2 life, K'rrik's).
            let per = u32::from(symbols.0.iter().copied().max().unwrap_or(0).max(2));
            let chosen = if symbols.0 == [0; 5] { cost.mana.phyrexian_symbols() } else { cost.mana.mana_value() };
            let mut lost = life_paid(cost.life + per * chosen);
            if def.mana.is_some() {
                let asker = Asker { instance: Some(AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, index) }), source: id, controller: player, by, spell: false };
                let alone = Cost { life: 0, energy: 0, ..cost };
                if let Some(after) = after_effect(cx, &asker, def, &alone, Color::White) {
                    let change = after.state.player(player).life - now;
                    lost -= change.min(0);
                    gains = gains.max(change);
                    // Two alike leave boards alike.
                    if !run.contains(&(ability, chars.is(CardType::Creature))) {
                        run.push((ability, chars.is(CardType::Creature)));
                        // What it does by the color named is an effect it makes.
                        let named = after.state.effects.len() != cx.s().effects.len();
                        boards.push(((id, index), after));
                        if named {
                            let colors = Color::ALL.into_iter().filter(|&c| c != Color::White);
                            boards.extend(colors.filter_map(|c| after_effect(cx, &asker, def, &alone, c)).map(|after| ((id, index), after)));
                        }
                    }
                }
            }
            // One that neither taps nor sacrifices its source may be activated again for as long as there is life to pay.
            loses = loses.max(if lost > 0 && !def.cost.tap && !def.cost.sacrifice_self { now.max(0) } else { lost });
        }
        least -= loses;
        most += gains;
    }
    if !reads {
        return Some(false);
    }
    let mut added = false;
    for life in (least..=most).filter(|&life| life != now) {
        let mut copy = advice_game(cx.g);
        copy.later_boards = 0;
        copy.state.update_player(player, |p| p.life = life);
        let there = sources_now(&view(cx, &mut copy), asked)?;
        if there.adds_to(std::slice::from_ref(seen)) {
            seen.merge(&[there]);
            added = true;
        }
    }
    for (of, mut board) in boards {
        let board = view(cx, &mut board);
        let there = sources_now(&board, asked)?;
        if there.adds_to(std::slice::from_ref(seen)) {
            seen.merge(&[there]);
            done.push(of);
            changes(&board, asked, seen, done)?;
            done.pop();
            added = true;
        }
    }
    Some(added)
}

/// `sources` on the board `cx` is of as it is.
fn sources_now(cx: &Cx, asked: Asked) -> Option<Seen> {
    let mut seen = None;
    available_on(cx, asked.player, asked.skip, asked.window, true, None, asked.work_out, &[], asked.viewer, View::Sources(&mut seen));
    seen
}

/// What is asked of each board reached (`explore`): the board, what could be done on those passed on the way to it and, last,
/// on it, and whether that lets something be done which none of them did. False ends it, not judged.
type Visit<'a> = &'a mut dyn FnMut(&Cx, &[Seen], bool) -> bool;

/// Visits every board the player could reach from `cx`'s, the last of `path`, by mana abilities that take permanents which hold
/// mana back, each board before those beyond it. False where some board could not be judged, or `visit` said so.
fn explore(cx: &Cx, asked: Asked, path: &[Seen], left: &mut u32, visit: Visit) -> bool {
    let Some(seen) = path.last() else { return true };
    // What the caster could do here, whose spell the player assists with.
    let casting = match asked.caster {
        Some(_) => match sources(cx, asked.of_caster()) {
            Some(seen) => Some(seen),
            None => return false,
        },
        None => None,
    };
    // What they could take after lets more be held back than can be told from here.
    let casts_on = casting.as_ref().is_some_and(|c| c.takes());
    let unmet = seen.unmet || casts_on || casting.as_ref().is_some_and(|c| c.unmet);
    let lasting = lasted_for(cx);
    let read = cards_read(cx, asked.work_out);
    let hand = cx.s().zone(Zone::hand(asked.player));
    let takeable: Vec<ObjectId> = cx.permanents_of(asked.player).into_iter().chain(hand.iter().copied()).filter(|&id| asked.skip != Some(id) && seen.takeable(id)).collect();
    let lends = |id: ObjectId| (asked.work_out == Untold::AtMost || seen.sacrificeable(id)) && may_lend(cx, asked.viewer, id, unmet, || read);
    let moves = !lasting.is_empty() || takeable.iter().any(|&id| lends(id));
    let holds = |id: ObjectId| casts_on && may_hold_back(cx, id) || [Some(asked.player), asked.caster].into_iter().flatten().any(|p| holds_back(cx, p, id, &lasting, unmet, moves));
    let mut holders: Vec<ObjectId> = Vec::new();
    // Those that only their cards in a graveyard could free anything by.
    let mut lending: Vec<ObjectId> = Vec::new();
    for id in takeable {
        let list = if !hand.contains(&id) && holds(id) {
            &mut holders
        } else if lends(id) {
            if crate::hidden_from(cx.s(), asked.viewer, id) {
                return false;
            }
            if casts_on { &mut holders } else { &mut lending }
        } else {
            continue;
        };
        if !list.iter().any(|&by| alike(cx, by, id, &lasting)) {
            list.push(id);
        }
    }
    if !lending.is_empty() {
        // Looked at once for them all, their cards there and their permanents still here: nearly always that lets nothing more be
        // done, and none of them alone does.
        let Some(rest) = left.checked_sub(1) else { return false };
        *left = rest;
        let mut copy = with_cards_in_graveyards(cx, &lending, asked.work_out);
        let board = view(cx, &mut copy);
        let Some(there) = sources(&board, asked) else { return false };
        let Some(casts_more) = adds_to_caster(&board, asked, casting.as_ref()) else { return false };
        if there.adds_to(path) || casts_more {
            let mut enough = Vec::new();
            for &id in &lending {
                match taken_adds(cx, asked, path, casting.as_ref(), id, left) {
                    None => return false,
                    Some(true) => enough.push(id),
                    Some(false) => {}
                }
                if enough.len() > MOST_LENDING {
                    break;
                }
            }
            if enough.is_empty() && lending.len() > 1 || enough.len() > MOST_LENDING {
                // Too many to take in turn, or none of several enough by itself: judged with both uses of each, more than there
                // is.
                let mut on = path.to_vec();
                on.push(there);
                if !visit(&board, &on, true) {
                    return false;
                }
            } else {
                holders.extend(enough);
            }
        }
    }
    for id in holders {
        for way in ways(cx, path, id, &lasting) {
            let Some(way) = way else { return false };
            let Some(mut boards) = boards_after(cx, asked.player, asked.viewer, &way.taken, way.tapped, left) else { return false };
            for board in &mut boards {
                let board = view(cx, board);
                let Some(after) = sources(&board, asked) else { return false };
                let mut on = path.to_vec();
                way.restrict(&mut on);
                let adds = after.adds_to(&on);
                on.push(after);
                if !visit(&board, &on, adds) || !explore(&board, asked, &on, left, visit) {
                    return false;
                }
            }
        }
    }
    true
}

/// Whether some board reached by taking `id` alone lets something be done that none of `path` did: `None` where not judged.
fn taken_adds(cx: &Cx, asked: Asked, path: &[Seen], casting: Option<&Seen>, id: ObjectId, left: &mut u32) -> Option<bool> {
    for way in ways(cx, path, id, &[]) {
        let way = way?;
        for mut board in boards_after(cx, asked.player, asked.viewer, &way.taken, way.tapped, left)? {
            let board = view(cx, &mut board);
            let after = sources(&board, asked)?;
            let mut on = path.to_vec();
            way.restrict(&mut on);
            if after.adds_to(&on) || adds_to_caster(&board, asked, casting)? {
                return Some(true);
            }
        }
    }
    Some(false)
}

/// A copy of the position with a card like each of `ids` in its owner's graveyard besides; and, for a cast that must be made, one in
/// exile, where it may go instead (Rest in Peace).
fn with_cards_in_graveyards(cx: &Cx, ids: &[ObjectId], work_out: Untold) -> crate::Game {
    let cards = || ids.iter().map(|&id| cx.s().obj(id)).map(|o| (o.card, o.owner));
    with_cards(cx, cards().flat_map(|card| std::iter::once((card, ZoneKind::Graveyard)).chain((work_out == Untold::AtMost).then_some((card, ZoneKind::Exile)))))
}

/// A copy of the position with each of `cards` besides, in that zone of its owner's: what could be there once the mana
/// abilities a payment begins with have been activated. No later board is looked for from it.
pub(crate) fn with_cards(cx: &Cx, cards: impl Iterator<Item = ((CardId, PlayerId), ZoneKind)>) -> crate::Game {
    let mut copy = advice_game(cx.g);
    copy.later_boards = 0;
    for ((card, owner), kind) in cards {
        let zone = if kind == ZoneKind::Exile { Zone::exile(owner) } else { Zone::graveyard(owner) };
        let card = copy.state.push_obj(cantrip_state::Obj::new(card, owner, zone));
        copy.state.zone_push(zone, card);
    }
    copy
}

/// One way a permanent is taken on the way to another board.
struct Way {
    taken: Vec<(ObjectId, Taken)>,
    tapped: Option<ObjectId>,
    /// What one activation of the ability that takes it makes, where that is none of its `Uses`.
    makes: Option<Vec<Alternative>>,
}

/// The ways the abilities on the last board of `path` could take `id`: `None` for one not worked out.
fn ways(cx: &Cx, path: &[Seen], id: ObjectId, lasting: &[ObjectId]) -> Vec<Option<Way>> {
    let Some(seen) = path.last() else { return Vec::new() };
    let mut ways = Vec::new();
    // Whichever of the abilities that sacrifice it is used, the board is the same: one of its uses that do is chosen. So of those
    // that exile it.
    for how in seen.uses.iter().filter(|u| u.id == id).flat_map(Uses::taken) {
        ways.push(Some(Way { taken: vec![(id, how)], tapped: None, makes: None }));
    }
    let mut before: Vec<(ObjectId, Taken)> = Vec::new();
    for taker in &seen.takers {
        for &(target, how, told) in taker.targets.iter().filter(|&&(target, ..)| target == id) {
            // Two sources alike (two Phyrexian Towers) leave boards alike.
            if before.iter().any(|&(source, by)| by == how && source != target && source != taker.source && taker.source != target && alike(cx, source, taker.source, lasting)) {
                continue;
            }
            before.push((taker.source, how));
            let mut taken = vec![(target, how)];
            if taker.source_goes && taker.source != target {
                taken.push((taker.source, Taken::Sacrificed));
            }
            ways.push(told.then(|| Way { taken, tapped: taker.tap.then_some(taker.source), makes: Some(taker.makes.clone()) }));
        }
    }
    ways
}

impl Way {
    /// Leaves of what could be done on the boards of `path` what it leaves to do: the permanents it takes are not taken
    /// otherwise, and the {T} it taps its source by is spent; with what it makes itself.
    fn restrict(&self, path: &mut [Seen]) {
        // An ability that could take nothing but what is taken now was not activated before (Phyrexian Tower's, the one creature
        // given to an Altar): no use of its source's.
        for Seen { uses, takers, repeated, .. } in path.iter_mut() {
            for taker in takers {
                let some = !taker.targets.is_empty();
                taker.targets.retain(|&(id, ..)| !self.taken.iter().any(|&(taken, _)| taken == id));
                if !some || !taker.targets.is_empty() {
                    continue;
                }
                repeated.retain(|r| r.of.0 != taker.source || Some(r.of.1) != taker.instance);
                if taker.listed && let Some(of) = uses.iter_mut().find(|u| u.id == taker.source) {
                    for a in &taker.makes {
                        if let Some(i) = of.own.iter().position(|b| a == b) {
                            of.own.remove(i);
                        }
                    }
                }
            }
        }
        // A card discarded was not used as a card of the hand, and a permanent taken one way was not taken another.
        for uses in path.iter_mut().flat_map(|seen| &mut seen.uses) {
            let Some(&(_, how)) = self.taken.iter().find(|&&(id, _)| id == uses.id) else { continue };
            uses.takes.retain(|&(by, _)| by == how);
            match how {
                Taken::Sacrificed => {}
                Taken::Discarded => uses.own.clear(),
                _ => uses.own.retain(|a| !a.sacrificed),
            }
        }
        // One of its `Uses`: the search chooses its sacrifice or leaves it out, and no choice without it pays for more, a sacrifice
        // that costs nothing following any tap for mana (`source_units`).
        let Some(makes) = &self.makes else { return };
        for seen in path.iter_mut() {
            for uses in &mut seen.uses {
                if self.taken.iter().any(|&(id, _)| id == uses.id) {
                    uses.takes.clear();
                    uses.own.retain(|a| !a.sacrificed);
                }
                if self.tapped == Some(uses.id) {
                    uses.taps.clear();
                    uses.own.retain(|a| !a.tapped);
                }
            }
        }
        if let Some(last) = path.last_mut() {
            last.uses.push(Uses { own: makes.clone(), ..Uses::of(ObjectId::NONE) });
        }
    }
}

/// What the boards reached from one position came to, kept for the length of one offer of a player's actions
/// (`SpellsAsCast`, `priority_options`), whose cards and abilities ask the same of them: worked out once, not for each card of a
/// hand. Of the position at `epoch` (`GameState::epoch`) alone, and of nothing a part of the cost judged taps (`Claim`).
#[derive(Default)]
pub(super) struct Shared {
    epoch: u64,
    availables: Vec<(Asked, Option<TapFor>, Option<Vec<Available>>)>,
    feeds: Vec<(PlayerId, ManaFeed)>,
    /// The boards a cost's choices are judged on (`by_then`), and whether they are all there are.
    by_then: Vec<(PlayerId, Vec<crate::Game>, bool)>,
    /// The boards each caster and helper come to together (`assisting`), each with what is kept of it in turn: `None` where not
    /// every one could be judged.
    helped: Vec<(PlayerId, PlayerId, Option<Vec<Helped>>)>,
}

/// A board the player who assists with a spell could leave its caster with (`assisting`).
struct Helped {
    /// The position, which the caster pays from as from any: what it lets them take in turn is looked for from it
    /// (`Game::later_boards`).
    game: crate::Game,
    /// What the helper could pay with by then.
    by: Available,
}

impl Shared {
    pub(super) fn feed_of(&mut self, player: PlayerId) -> Option<ManaFeed> {
        self.feeds.iter().find(|(p, _)| *p == player).map(|&(_, feed)| feed)
    }

    pub(super) fn keep_feed(&mut self, player: PlayerId, feed: ManaFeed) {
        self.feeds.push((player, feed));
    }
}

/// What `of` answers from what is kept of the position as it is: `None` where no offer is being made.
pub(super) fn shared<T>(cx: &Cx, of: impl FnOnce(&mut Shared) -> T) -> Option<T> {
    let offer = &mut *cx.g.spells_as_cast.borrow_mut();
    if !offer.open {
        return None;
    }
    if offer.later.epoch != cx.s().epoch {
        offer.later = Shared { epoch: cx.s().epoch, ..Shared::default() };
    }
    Some(of(&mut offer.later))
}

/// Visits each board reached (`explore`) from the one `cx` is of, judged from a copy of it so that nothing asked on the way
/// looks for boards again. False where some could not be judged.
fn every_board(cx: &Cx, asked: Asked, visit: Visit) -> bool {
    let mut copy = advice_game(cx.g);
    copy.later_boards = 0;
    let here = view(cx, &mut copy);
    let Some(seen) = sources(&here, asked) else { return false };
    explore(&here, asked, &[seen], &mut { cx.g.later_boards }, visit)
}

/// What the player would have to pay with on each board reached that lets more mana be made, or, where permanents may be tapped
/// for the cost itself (`tap`, `claims`), on each board reached (`Available::later`): `None` where not every one could be judged.
#[allow(clippy::too_many_arguments)]
#[cold]
#[inline(never)]
pub(super) fn availables(cx: &Cx, player: PlayerId, skip: Option<ObjectId>, window: ManaWindow, tap: Option<TapFor>, work_out: Untold, claims: &[Claim], viewer: PlayerId) -> Option<Vec<Available>> {
    let asked = Asked { player, skip, window, work_out, viewer, caster: None };
    if claims.is_empty()
        && let Some(kept) = shared(cx, |shared| shared.availables.iter().find(|(a, t, _)| (*a, *t) == (asked, tap)).map(|(.., found)| found.clone())).flatten()
    {
        return kept;
    }
    let mut found = Vec::new();
    let taps = tap.is_some() || !claims.is_empty();
    let (pays_so, spells) = (pays_by_rule(cx, player), spells_changed(cx));
    let judged = every_board(cx, asked, &mut |board, path, adds| {
        // What the mana may be spent on, or as, may be otherwise there (CR 609.4b, 106.6), whether or not more of it can be made.
        let pays_so = pays_so || pays_by_rule(board, player);
        let spells = spells || spells_changed(board);
        let Some((_, before)) = path.split_last().filter(|_| adds || taps || pays_so || spells) else { return true };
        // For a cast that must be made, the board's own is more than is read off it now (`changes`).
        let before = if work_out == Untold::AtMost { path } else { before };
        // What the cost taps is tapped last of all (CR 601.2h): it is there on the last board, or nothing is paid with it.
        if claims.iter().any(|claim| claim.eligible(board, player, skip).len() < claim.p.count as usize) {
            return true;
        }
        let mut a = available_on(board, player, skip, window, true, tap, work_out, claims, viewer, View::After(before));
        let told = !a.unknown;
        if pays_so || spells && !a.unrestricted() {
            a.more.get_or_insert_default().board = Some(Board::of(board, cx));
        } else if !adds && !taps {
            return true;
        }
        found.push(a);
        told
    });
    // For a cast that must be made, where not every board could be judged: those that were, and one that may pay anything.
    if !judged && work_out == Untold::AtMost {
        found.push(Available { unknown: true, ..Available::nothing() });
    }
    let found = (judged || work_out == Untold::AtMost).then_some(found);
    if claims.is_empty() {
        shared(cx, |shared| shared.availables.push((asked, tap, found.clone())));
    }
    found
}

/// Whether a permanent lets `player` spend mana as though it were other mana (CR 609.4b), pay a symbol with life (K'rrik), or
/// pay for a spell with something else than mana (`CardDef::grants_pay_with`): what a cost may be paid with hangs on its being
/// there as it is paid (CR 601.2h, 611.3a).
fn pays_by_rule(cx: &Cx, player: PlayerId) -> bool {
    !static_rules::any_mana_spenders(cx).is_empty() || !pay_with_grantors(cx).is_empty() || !static_rules::symbol_life(cx, player).is_none()
}

/// A position reached, kept to be asked what a cost may be paid with there: what the spell is (CR 106.6), and what mana may be
/// spent as though it were (CR 609.4b).
#[derive(Clone)]
pub(super) struct Board(Arc<Mutex<crate::Game>>);

impl Board {
    /// The one `board` is of, reached from `cx`'s.
    fn of(board: &Cx, cx: &Cx) -> Board {
        let game = kept(board);
        let offer = cx.g.spells_as_cast.borrow();
        if offer.open {
            game.spells_as_cast.replace(SpellsAsCast::open(board, offer.player));
        }
        Board(Arc::new(Mutex::new(game)))
    }

    /// Asks `what` of it, by the way the cast judged on `cx`'s is by.
    pub(super) fn ask<T>(&self, cx: &Cx, what: &dyn Fn(&Cx) -> T) -> T {
        ask_of(cx, &mut self.0.lock().unwrap_or_else(PoisonError::into_inner), &mut |board| what(board))
    }
}

/// Asks `what` of the position `game`, which the offer or payment on `cx`'s leads to: again where a spell turns out other than
/// the card there, as an offer is (`priority_options`).
fn ask_of<T>(cx: &Cx, game: &mut crate::Game, what: &mut dyn FnMut(&Cx) -> T) -> T {
    {
        let (asked, there) = (cx.g.spells_as_cast.borrow(), game.spells_as_cast.get_mut());
        (there.casting, there.way, there.player) = (asked.casting, asked.way, asked.player);
    }
    let mut board = view(cx, game);
    loop {
        let said = what(&board);
        if !judge_spells_as_cast(&mut board) {
            return said;
        }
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

/// Asks `visit` of each board reached while `player` pays a cost, where the mana abilities may take permanents: false where some
/// could not be judged. Each comes with how many boards were passed on the way to it, the first as 0 among them, so one comes
/// after every board it was reached from. None where no permanent holds anything back.
#[cold]
#[inline(never)]
pub(super) fn while_paying(cx: &Cx, player: PlayerId, visit: &mut dyn FnMut(&Cx, usize) -> bool) -> bool {
    if !may_free(cx, player, player, None, &Taking { outlet: true, unmet: some_unmet(cx, player), ..Default::default() }, Untold::Anything) {
        return true;
    }
    every_board(cx, Asked { player, skip: None, window: ManaWindow::Payment, work_out: Untold::Anything, viewer: player, caster: None }, &mut |board, path, _| visit(board, path.len() - 1))
}

/// Whether a mana ability of `player`'s, who has `a` to pay with, may take a permanent off the battlefield.
pub(super) fn may_take(cx: &Cx, player: PlayerId, a: &Available) -> bool {
    if a.unknown { may_take_some(cx, player) } else { a.takes }
}

/// `may_take` by the abilities alone, whether or not they could be activated now, or would sacrifice their source now.
fn may_take_some(cx: &Cx, player: PlayerId) -> bool {
    let takes = |ability: AbilityRef| {
        activated(cx, ability).is_some_and(|def| def.is_mana_ability() && (activation_takes_a_permanent(def) || cx.cards().mana_effect_sacrifices[ability.card.0 as usize]))
    };
    imposed_any(cx) || cx.permanents_of(player).into_iter().any(|id| cx.chars(id).abilities().any(takes))
}

/// Asks `visit` of each board `helper` could leave the spell's `caster` with, taking permanents for the mana they assist with, and of
/// what each of them could pay with by then, the helper and the caster (CR 702.132a: once the one activates no more mana abilities,
/// the other has a chance to): the ban of a Collector Ouphe of the helper's is over for both. The caster's is `like` what they have
/// as the board is (`Available::again`). As the caster may be told it. False where `visit` said so or some board could not be judged;
/// nothing is asked where nothing the helper has holds anything back.
///
/// Each is a position the caster pays from as from any (`Helped`): all that is asked of it there - what there is to pay with, the
/// creatures convoke taps, what a mana ability puts into the graveyard for delve - comes to the boards the caster's own sacrifices
/// reach after. What the spell is by then, which mana may be limited by (CR 106.6), is judged there too (`SpellsAsCast`): an Arcane
/// Adaptation that the helper's Deputy of Detention had exiled is back. No more boards are made for one such question, from all of
/// the helper's together, than for one payment.
#[cold]
#[inline(never)]
pub(super) fn assisting(cx: &Cx, caster: PlayerId, helper: PlayerId, like: &Available, visit: &mut dyn FnMut(&Cx, &Available, &Available) -> bool) -> bool {
    let both = [helper, caster];
    let casts_on = may_take_some(cx, caster);
    let unmet = casts_on || both.into_iter().any(|p| some_unmet(cx, p));
    let work_out = work_out_by_now(cx);
    let frees = frees(cx, &both, caster, unmet, work_out);
    if !cx.permanents_of(helper).into_iter().any(|id| frees(id) || casts_on && may_hold_back(cx, id))
        && !(some_mana_ability(cx, helper, |def| discards(def, &def.cost)) && may_lend_cards(cx, helper, caster, None, unmet, work_out))
    {
        return true;
    }
    let kept = shared(cx, |shared| {
        let at = shared.helped.iter().position(|&(c, h, _)| (c, h) == (caster, helper))?;
        Some(shared.helped.swap_remove(at).2)
    });
    let mut boards = kept.flatten().unwrap_or_else(|| helped(cx, caster, helper));
    let skip = (like.skip != ObjectId::NONE).then_some(like.skip);
    let told = boards
        .as_mut()
        .is_some_and(|boards| boards.iter_mut().all(|Helped { game, by }| ask_of(cx, game, &mut |board| visit(board, by, &like.again(board, caster, skip)))));
    shared(cx, |shared| shared.helped.push((caster, helper, boards)));
    told
}

/// How what a player has is counted: at the most it could be while a cast that must be made is.
fn work_out_by_now(cx: &Cx) -> Untold {
    if crate::required::under_way(cx.g) { Untold::AtMost } else { Untold::Anything }
}

/// Each board `helper` could leave `caster` with (`assisting`): `None` where not every one could be judged.
fn helped(cx: &Cx, caster: PlayerId, helper: PlayerId) -> Option<Vec<Helped>> {
    let work_out = work_out_by_now(cx);
    let asked = Asked { player: helper, skip: None, window: ManaWindow::Payment, work_out, viewer: caster, caster: Some(caster) };
    let offering = cx.g.spells_as_cast.borrow().open;
    let mut boards = Vec::new();
    let told = every_board(cx, asked, &mut |board, path, _| {
        if let Some((_, before)) = path.split_last() {
            let before = if work_out == Untold::AtMost { path } else { before };
            let by = available_on(board, helper, None, ManaWindow::Payment, true, None, work_out, &[], caster, View::After(before));
            let game = advice_game(board.g);
            if offering {
                game.spells_as_cast.replace(SpellsAsCast::open(board, caster));
            }
            boards.push(Helped { game, by });
        }
        true
    });
    // At least one each: every board here took one of those this position may have.
    let each = cx.g.later_boards / count_u32(boards.len()).max(1);
    for board in &mut boards {
        board.game.later_boards = each;
    }
    told.then_some(boards)
}

/// Asks `visit` of each other board there could be once `player` has activated mana abilities to pay a cost (CR 601.2g): what
/// the cost takes is chosen after them (CR 601.2h). False where not every one could be told. None where nothing on the
/// battlefield could be changed so, which is all that is asked of nearly every position.
///
/// They are those a permanent's leaving gives something back on (`explore`: Pinnacle Starcage's, what it had exiled), and, from
/// each and from the board as it is, those on which what is there is not what it was: `vary`.
pub(super) fn by_then(cx: &Cx, player: PlayerId, visit: &mut dyn FnMut(&Cx) -> bool) -> bool {
    if cx.g.later_boards == 0 {
        return true;
    }
    let could = Could::of(cx, player, work_out_by_now(cx));
    if !could.any() {
        return true;
    }
    let kept = shared(cx, |shared| shared.by_then.iter().position(|(p, ..)| *p == player).map(|i| shared.by_then.swap_remove(i))).flatten();
    let (_, mut boards, told) = kept.unwrap_or_else(|| boards_by_then(cx, player, could));
    let more = boards.iter_mut().all(|board| visit(&view(cx, board)));
    shared(cx, |shared| shared.by_then.push((player, boards, told)));
    told || !more
}

/// What the mana abilities of a player could change that a cost paid after them could hang on.
#[derive(Clone, Copy, Default)]
struct Could {
    /// Take a permanent whose leaving gives something back (`may_free`), and one whose leaving may make others something else.
    free: bool,
    take: bool,
    /// Take any at all.
    takes: bool,
    /// Every permanent's leaving may: something is read of what is there (`StaticReads::board`), not only what it gives others.
    any: bool,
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
        let mut could = Could { any: reads.board, reads, ..Could::default() };
        let (mut takes, mut gives) = (imposed_any(cx), false);
        for id in cx.permanents_of(player) {
            gives |= gives_others(cx, id);
            for ability in cx.chars(id).abilities() {
                let Some(def) = activated(cx, ability).filter(|def| def.is_mana_ability()) else { continue };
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

/// The boards `by_then` asks of, and whether they are all there are.
#[cold]
#[inline(never)]
fn boards_by_then(cx: &Cx, player: PlayerId, could: Could) -> (PlayerId, Vec<crate::Game>, bool) {
    let asked = Asked { player, skip: None, window: ManaWindow::Payment, work_out: work_out_by_now(cx), viewer: player, caster: None };
    let mut copy = advice_game(cx.g);
    copy.later_boards = 0;
    let here = view(cx, &mut copy);
    let mut boards = Vec::new();
    let Some(seen) = sources(&here, asked) else { return (player, boards, false) };
    // What the abilities of a permanent do before its own leaving gives something back, which may read it, is not worked out.
    if could.free {
        let lasting = lasted_for(&here);
        let all = Could { reads: StaticReads { life: true, counters: true, ..could.reads }, ..could };
        let changes = |id: ObjectId| {
            here.chars(id).abilities().any(|ability| {
                activated(&here, ability).filter(|def| def.is_mana_ability()).is_some_and(|def| {
                    let made = all.makes(&here, ability, def);
                    made.permanents || made.life
                })
            })
        };
        if here.permanents_of(player).into_iter().any(|id| changes(id) && holds_back(&here, player, id, &lasting, true, true)) {
            return (player, boards, false);
        }
    }
    let path = [seen];
    // Those reached by what gives something back are counted apart from those they are varied by.
    let mut varied = cx.g.later_boards.saturating_mul(VARIED_FOR_EACH);
    let told = vary(&here, asked, could, &path[0], &mut varied, &mut boards)
        && (!could.free
            || explore(&here, asked, &path, &mut { cx.g.later_boards }, &mut |board, path, _| {
                let Some(seen) = path.last() else { return true };
                boards.push(kept(board));
                // What came back may do more than what was there.
                vary(board, asked, Could::of(board, player, asked.work_out), seen, &mut varied, &mut boards)
            }));
    (player, boards, told)
}

/// A copy of the board `cx` is of, to be asked of as it stands.
fn kept(cx: &Cx) -> crate::Game {
    let mut copy = advice_game(cx.g);
    copy.later_boards = 0;
    copy
}

/// Adds the boards on which what is on `cx`'s is not what it was, though nothing has come back: one for each choice of the mana
/// abilities that change something, each activated or not and, where it names a color, for each color (`by_effects`:
/// Foraging Wickermaw becomes that color), and from each of those and from `cx`'s, one for each set of the permanents that mana
/// abilities could take, or tap, where that matters (`without`). False where they are too many, or one can't be told: none are
/// made then that were not yet, and what the cost takes is left to the payment.
///
/// Every such set is one, since what reads the board may ask for any: of two permanents that do, one may want more to have
/// left and the other fewer (Nim Shrieker's power counts the artifacts, Liliana's Elite's the creature cards in the graveyard).
fn vary(cx: &Cx, asked: Asked, could: Could, seen: &Seen, left: &mut u32, boards: &mut Vec<crate::Game>) -> bool {
    if could.untold {
        return false;
    }
    let from = boards.len();
    if (could.permanents || could.life) && !by_effects(cx, asked.player, could, left, boards) {
        return false;
    }
    if !could.take && !could.tap {
        return true;
    }
    let made = boards.len();
    let Some(changes) = changed_sets(cx, asked.player, could, seen, None, *left) else { return false };
    if !without(cx, asked, could, seen, changes, left, boards) {
        return false;
    }
    for i in from..made {
        let mut on = kept(&view(cx, &mut boards[i]));
        let on = view(cx, &mut on);
        // What an effect made of a permanent may be what another ability takes (a creature that has become green).
        let Some(seen) = sources(&on, asked) else { return false };
        let Some(changes) = changed_sets(&on, asked.player, could, &seen, None, *left) else { return false };
        if !without(&on, asked, could, &seen, changes, left, boards) {
            return false;
        }
    }
    true
}

/// What has become of a permanent by the time a cost is paid.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Became {
    Taken(Taken),
    Tapped,
}

/// Each set of what could have become of `player`'s permanents, where that may make others something else or be read (`Could`),
/// nothing at all not among them: as many are taken with a {T}, or with the taker itself, as there are abilities to (Phyrexian
/// Tower takes one creature), and of several alike, only how many. `only`: those with one of these. `None` where there are more than `most`.
fn changed_sets(cx: &Cx, player: PlayerId, could: Could, seen: &Seen, only: Option<&[ObjectId]>, most: u32) -> Option<Vec<Vec<(ObjectId, Became)>>> {
    /// A permanent, what may become of it - each with the takers that do it once each, none where any number may be taken so -
    /// and the one before it that is alike.
    struct May {
        id: ObjectId,
        ways: Vec<(Became, Vec<usize>)>,
        like: Option<usize>,
    }
    let tappable = if could.tap { tappable_for_mana(cx, player) } else { Vec::new() };
    let lasting = lasted_for(cx);
    let mut may: Vec<May> = Vec::new();
    for id in cx.permanents_of(player) {
        let mut ways: Vec<(Became, Vec<usize>)> = Vec::new();
        if could.take && (could.any || gives_others(cx, id)) {
            ways.extend(seen.uses.iter().filter(|u| u.id == id).flat_map(Uses::taken).map(|how| (Became::Taken(how), Vec::new())));
            for (i, taker) in seen.takers.iter().enumerate() {
                for &(_, how, one) in taker.targets.iter().filter(|&&(target, ..)| target == id) {
                    let once = one && (taker.tap || taker.source_goes) && taker.source != id;
                    match ways.iter_mut().find(|(way, _)| *way == Became::Taken(how)) {
                        Some((_, by)) if !once => by.clear(),
                        Some((_, by)) if !by.is_empty() => by.push(i),
                        Some(_) => {}
                        None => ways.push((Became::Taken(how), if once { vec![i] } else { Vec::new() })),
                    }
                }
            }
        }
        if tappable.contains(&id) {
            ways.push((Became::Tapped, Vec::new()));
        }
        if !ways.is_empty() {
            let like = may.iter().rposition(|m| alike(cx, m.id, id, &lasting) && m.ways == ways);
            may.push(May { id, ways, like });
        }
    }
    // Whether each of `takes` can have a taker of its own.
    fn served(takes: &[&[usize]]) -> bool {
        fn find(i: usize, takes: &[&[usize]], asked: &mut Vec<usize>, given: &mut Vec<(usize, usize)>) -> bool {
            for &taker in takes[i] {
                if asked.contains(&taker) {
                    continue;
                }
                asked.push(taker);
                match given.iter().position(|&(t, _)| t == taker) {
                    None => given.push((taker, i)),
                    Some(at) if find(given[at].1, takes, asked, given) => {
                        if let Some(by) = given.iter_mut().find(|(t, _)| *t == taker) {
                            by.1 = i;
                        }
                    }
                    Some(_) => continue,
                }
                return true;
            }
            false
        }
        let mut given = Vec::new();
        (0..takes.len()).all(|i| find(i, takes, &mut Vec::new(), &mut given))
    }
    // The first `chosen.len()` permanents, each with which of its ways: `ways.len()` where it is as it was.
    let mut sets = Vec::new();
    let mut waiting: Vec<Vec<usize>> = vec![Vec::new()];
    // Every step but those to a set left out (`only`) leads to one that counts.
    let mut steps = (most as usize + 1) * (may.len() + 1) * 4;
    while let Some(chosen) = waiting.pop() {
        steps = steps.checked_sub(1)?;
        let Some(next) = may.get(chosen.len()) else {
            let set: Vec<(ObjectId, Became)> = chosen.iter().zip(&may).filter_map(|(&way, m)| Some((m.id, m.ways.get(way)?.0))).collect();
            if !set.is_empty() && only.is_none_or(|only| set.iter().any(|(id, _)| only.contains(id))) {
                if sets.len() == most as usize {
                    return None;
                }
                sets.push(set);
            }
            continue;
        };
        // Of those alike, the first has the first of the ways that they have between them.
        let first = next.like.map_or(0, |like| chosen[like]);
        for way in first..=next.ways.len() {
            if next.ways.get(way).is_some_and(|(_, by)| !by.is_empty()) {
                let takes: Vec<&[usize]> = chosen.iter().zip(&may).filter_map(|(&w, m)| m.ways.get(w)).map(|(_, by)| &by[..]).chain([&next.ways[way].1[..]]).filter(|by| !by.is_empty()).collect();
                if !served(&takes) {
                    continue;
                }
            }
            let mut more = chosen.clone();
            more.push(way);
            waiting.push(more);
        }
    }
    Some(sets)
}

/// Adds the boards these `changes` of `cx`'s (`changed_sets`) leave, and those beyond them: what is something else once others have left may be
/// what another ability takes.
fn without(cx: &Cx, asked: Asked, could: Could, seen: &Seen, changes: Vec<Vec<(ObjectId, Became)>>, left: &mut u32, boards: &mut Vec<crate::Game>) -> bool {
    if changes.len() > *left as usize {
        return false;
    }
    let player = asked.player;
    for set in changes {
        let taken: Vec<_> = set.iter().filter_map(|&(id, became)| if let Became::Taken(how) = became { Some((id, how)) } else { None }).collect();
        let after = if taken.is_empty() {
            let Some(rest) = left.checked_sub(1) else { return false };
            *left = rest;
            vec![kept(cx)]
        } else {
            let Some(after) = boards_after(cx, player, player, &taken, None, left) else { return false };
            after
        };
        for mut board in after {
            for &(id, became) in &set {
                if became == Became::Tapped && live(&board.state, id) {
                    board.state.update_obj(id, |o| o.tapped = true);
                }
            }
            if !taken.is_empty() {
                let on = view(cx, &mut board);
                let Some(then) = sources(&on, asked) else { return false };
                // Not what has come back: that is looked at from where it did (`explore`).
                let new: Vec<ObjectId> = on.permanents_of(player).into_iter().filter(|&id| then.outlets(id).any(|by| !seen.outlets(id).any(|before| before == by)) && cx.s().battlefield().contains(&id)).collect();
                if !new.is_empty() {
                    let Some(more) = changed_sets(&on, player, could, &then, Some(&new), *left) else { return false };
                    if !without(&on, asked, could, &then, more, left, boards) {
                        return false;
                    }
                }
            }
            boards.push(board);
        }
    }
    true
}

/// `vary` by the mana abilities `player` could activate that change something themselves (`Could::makes`).
fn by_effects(cx: &Cx, player: PlayerId, could: Could, left: &mut u32, boards: &mut Vec<crate::Game>) -> bool {
    /// One of them: how often it may be activated, and whether what it does hangs on the color it is activated for.
    struct One {
        id: ObjectId,
        index: usize,
        times: u32,
        names: bool,
    }
    let mut options = Vec::new();
    mana_ability_options_as(cx, player, ManaWindow::Payment, &mut options, Judged::Nested);
    let mut abilities: Vec<One> = Vec::new();
    for id in cx.permanents_of(player) {
        for (index, ability) in cx.chars(id).abilities().enumerate() {
            let Some(def) = activated(cx, ability).filter(|def| def.is_mana_ability()) else { continue };
            let makes = could.makes(cx, ability, def);
            if !makes.permanents && !makes.life {
                continue;
            }
            if !options.iter().any(|o| o.source == Some(id) && o.index as usize == index) {
                // One that could be activated once something else has left.
                if def.condition.is_some() && could.takes && !(def.cost.tap && cx.s().obj(id).tapped) {
                    return false;
                }
                continue;
            }
            let cost = &def.cost;
            let once = cost.tap || cost.sacrifice_self || def.once_each_turn || def.once || def.times_each_turn == 1;
            let times = match cost.remove_counters {
                _ if once => 1,
                Some((kind, n)) if n > 0 && def.times_each_turn == 0 => cx.s().obj(id).counters(kind).max(0) as u32 / u32::from(n),
                _ => return false,
            };
            abilities.push(One { id, index, times, names: def.mana.is_some() && def.text.contains("color") });
        }
    }
    let all = abilities.iter().try_fold(1u32, |all, one| all.checked_mul(1 + one.times * if one.names { 5 } else { 1 }));
    if all.is_none_or(|all| all - 1 > *left) {
        return false;
    }
    // One activated as it is on the board `on`: `None` where that can't be told.
    let run = |on: &Cx, one: &One, color: Color| -> Option<crate::Game> {
        let chars = on.chars(one.id);
        let ability = chars.abilities().nth(one.index)?;
        let def = activated(on, ability)?;
        // In its own words, whichever cost it is activated for (CR 612.3).
        let _text = ability_text(on, one.id, one.index);
        let by = on.link_nth(one.id, &chars, one.index);
        let instance = Some(AbilityInstance { ability, acquisition: instance_nth(on, one.id, &chars, one.index) });
        let cost = mana_activation_cost(on, &cost_change_sources(on), player, Costed::Ability(one.id, ability, by), def);
        let mut after = after_effect(on, &Asker { instance, source: one.id, controller: player, by, spell: false }, def, &Cost { life: 0, energy: 0, ..cost }, color)?;
        after.later_boards = 0;
        Some(after)
    };
    // Each choice of the abilities before, the first that of none, with each of what the next may be activated for.
    let mut made: Vec<crate::Game> = vec![kept(cx)];
    for one in &abilities {
        let colors = if one.names { &Color::ALL[..] } else { &Color::ALL[..1] };
        for i in 0..made.len() {
            for &color in colors {
                let mut from = i;
                for _ in 0..one.times {
                    let on = view(cx, &mut made[from]);
                    // Gone or tapped for another of them.
                    let there = live(on.s(), one.id) && on.s().obj(one.id).zone.is(ZoneKind::Battlefield);
                    if !there || on.s().obj(one.id).tapped && on.chars(one.id).abilities().nth(one.index).and_then(|a| activated(&on, a)).is_some_and(|def| def.cost.tap) {
                        break;
                    }
                    let Some(rest) = left.checked_sub(1) else { return false };
                    *left = rest;
                    let Some(after) = run(&on, one, color) else { return false };
                    from = made.len();
                    made.push(after);
                }
            }
        }
    }
    boards.extend(made.into_iter().skip(1));
    true
}
