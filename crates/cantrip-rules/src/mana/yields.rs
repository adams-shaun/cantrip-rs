//! What a mana ability would make (CR 106.7): the types a permanent could produce, and an effect's yield worked out by running it
//! for every answer it asks.

use cantrip_api::*;

use crate::{Cx, R, Stop};
use crate::actions::stack_item;
use crate::activate::{ability_text, ability_words, acquired_nth, activated, instance_nth};
use crate::advice::advice_game;
use crate::cast::announce::least_x;
use crate::layers;
use crate::mana::available::replaced_yields;
use crate::mana::search::{ANY_COLOR, any_types};
use crate::pay::mana::restriction_from;
use crate::pay::parts::pays_permanents;
use crate::resolve::announced_x;
use crate::targets::{announce_divided, choose_slots, eligible_modes, mode_specs, set_item_targets};

/// The mana types a permanent could produce (CR 106.7): "any type of mana that an ability of that permanent would produce if the
/// ability were to resolve at that time, taking into account any applicable replacement effects in any possible order", costs
/// ignored. A mana ability that lists its mana adds that, and its mana of one color any it may name; one whose mana is its own
/// effect's (a filter land's "{U}{U}, {U}{B}, or {B}{B}", Gemstone Caverns' {C} or a color) is run on a copy of the position
/// for every answer to the questions it asks (`effect_productions`). Through the replacement effects on a tap for mana where
/// its cost has {T} (CR 106.12b).
pub(crate) fn producible_types_in(game: &crate::Game, permanent: ObjectId) -> (ColorSet, bool) {
    let mut copy = advice_game(game);
    let cx = Cx { g: &mut copy, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    producible_types(&cx, permanent)
}

/// A rules query over a read-only state, as target and cost checks outside a frame read it.
pub(crate) fn producible_types_on(cards: &'static CardTable, state: &GameState, events: &[Record], permanent: ObjectId) -> (ColorSet, bool) {
    let mut copy = crate::Game { state: state.clone(), log: events.to_vec(), tree: crate::tree::Tree::new(), at: crate::tree::NodeId::ROOT, cards, verify: false, max_events: crate::MAX_GAME_EVENTS, history_end: None, check: crate::StateCheck::NONE, spells_as_cast: Default::default(), own_text: Default::default(), producible_path: Default::default(), hypothetical_chance: None, effect_words: Default::default(), afterward: None, mana_activation_x: None, mana_rider: 0, mana_interval: None, activation: None, takeback: Default::default(), effect_scope: None, choices_announced: false, casting: None, asking_anew: None, one_event: crate::OneEvent::NONE };
    let cx = Cx { g: &mut copy, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    producible_types(&cx, permanent)
}

/// Restores a query's dependency path, including when an unjudgeable production panics under verification.
struct ProduciblePath<'a>(&'a std::cell::RefCell<Vec<ObjectId>>);

impl Drop for ProduciblePath<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().pop();
    }
}

pub(crate) fn producible_types(cx: &Cx, land: ObjectId) -> (ColorSet, bool) {
    if !cx.is_on_battlefield(land) || cx.g.producible_path.borrow().contains(&land) {
        return (ColorSet::NONE, false);
    }
    cx.g.producible_path.borrow_mut().push(land);
    let _path = ProduciblePath(&cx.g.producible_path);
    let controller = cx.s().obj(land).controller;
    let mut types = 0u8;
    let replaceable = crate::replace::mana_may_be_replaced(cx);
    let chars = cx.chars(land);
    let given = layers::acquisition_possible(cx.cards(), cx.s());
    for (nth, ability) in chars.abilities().enumerate() {
        let definition = cx.cards().ability(ability);
        // Triggering is not simulated: CR 106.7 asks what the ability would produce if resolving now.
        // It keeps its own links, intervening condition, legal targets and ordinary resolution semantics.
        let by = if given { cx.link_nth(land, &chars, nth) } else { None };
        if let AbilityDef::Triggered(t) = definition {
            if (t.produces_mana || t.mana_ability) && t.functions.contains(ZoneKind::Battlefield) {
                if let Some(productions) = effect_productions(cx, land, controller, definition, ability, nth, by) {
                    types |= productions.terminal_types;
                    for made in productions.pools {
                        types |= (0..6).filter(|&m| made[m] > 0).fold(0u8, |types, m| types | 1 << m);
                    }
                }
            }
            continue;
        }
        let Some(def) = activated(cx, ability) else { continue };
        if (!def.is_mana_ability() && !def.produces_mana) || def.from != ZoneKind::Battlefield {
            continue;
        }
        let _text = ability_text(cx, land, nth);
        // A shared recipe can describe its entire unbounded-X output family. This proves all types
        // without selecting guessed X values or using affordability (CR 106.7). Opaque quantity-dependent
        // replacement callbacks still require a symbolic contract, rather than sampling their guards. Power in one named
        // color is its effect run for each color, below.
        if let Some(capability) = def.mana_capability.filter(|c| !matches!(c, ManaCapability::CurrentPowerOneColor)) {
            if let ManaCapability::TakenManaValue(_) = capability {
                // Of any color the activation may name, however much of it.
                types |= any_types(cx, land, controller, def, by);
                continue;
            }
            if let ManaCapability::FiniteBundles(bundles, _) = capability {
                let restriction = def.restricted.map(|r| restriction_from(cx, land, r, by));
                for bundle in bundles {
                    let outcomes = if replaceable && def.cost.taps() {
                        replaced_yields(cx, land, controller, bundle.0, 0, 0, restriction)
                    } else { None };
                    let pools: Vec<ManaPool> = outcomes.map_or_else(|| vec![*bundle], |v| v.into_iter().map(|p| p.mana).collect());
                    for pool in pools {
                        types |= (0..6).filter(|&m| pool.0[m] > 0).fold(0u8, |t, m| t | 1 << m);
                    }
                }
                continue;
            }
            let (colors, total) = match capability {
                ManaCapability::FiniteBundles(..) | ManaCapability::CurrentPowerOneColor | ManaCapability::TakenManaValue(_) => unreachable!(),
                ManaCapability::AnnouncedXCombination(colors) => (colors, None),
                ManaCapability::CurrentPowerCombination(colors) =>
                    (colors, Some(chars.power.unwrap_or(0).max(0) as u32)),
            };
            if total == Some(0) { continue; }
            if replaceable && def.cost.taps() {
                let restriction = def.restricted.map(|r| restriction_from(cx, land, r, by));
                types |= crate::replace::combination_types(cx, land, controller, colors, total, restriction);
            } else {
                types |= colors.0;
            }
            continue;
        }
        // Asked as the ability it is (CR 607.5): one an effect gave the land reads only its own links.
        let any = if def.any_color { any_types(cx, land, controller, def, by) } else { 0 };
        // The mana it would produce, by each answer to its own questions: what its effect adds, or what it lists.
        let productions: Vec<[u32; 6]> = match (def.mana.is_some() || def.produces_mana)
            .then(|| effect_productions(cx, land, controller, definition, ability, nth, by)).flatten() {
            // Only triggered definitions have a terminal instruction today; the types it names are the ability's
            // whatever is asking. Past what can be judged, the listed mana stands beside what was found (KI-124).
            Some(productions) => {
                types |= productions.terminal_types;
                let mut pools = productions.pools;
                if productions.unjudged {
                    pools.extend(listed_productions(def, any));
                }
                pools
            }
            None => listed_productions(def, any),
        };
        let restriction = def.restricted.map(|r| restriction_from(cx, land, r, by));
        for made in productions {
            // A stack ability with a tap cost is not a tap for mana (CR 106.12, 106.12b, 605.1a).
            let outcomes: Option<Vec<[u32; 6]>> = if replaceable && def.is_mana_ability() && def.cost.taps() {
                replaced_yields(cx, land, controller, made, 0, 0, restriction).map(|o| o.into_iter().map(|p| p.mana.0).collect())
            } else {
                None
            };
            for o in outcomes.unwrap_or_else(|| vec![made]) {
                types |= (0..6).filter(|&m| o[m] > 0).fold(0u8, |t, m| t | 1 << m);
            }
        }
    }
    (ColorSet(types & ANY_COLOR), types & (1 << Mana::C as u8) != 0)
}

/// What a mana ability lists (CR 106.7): the mana it adds, and its mana of one color any it may name; the stand-in for
/// an effect whose answers are not tried (`effect_productions`, KI-124).
fn listed_productions(def: &ActivatedDef, any: u8) -> Vec<[u32; 6]> {
    let k = if any != 0 { u32::from(def.adds_any.max(1)) } else { 0 };
    if k > 0 {
        (0..6)
            .filter(|&m| any & (1 << m) != 0)
            .map(|m| {
                let mut made = def.adds.0;
                made[m] = made[m].saturating_add(k);
                made
            })
            .collect()
    } else {
        vec![def.adds.0]
    }
}

/// A deterministic replay prefix for chance operations in an advice copy. A new operation tries its first
/// outcome and queues every other outcome, retaining only questions answered before that operation. Later
/// questions can depend on the chance result and must be announced anew (CR 106.7, 705, 706).
///
/// A speculative resolution (`speculate`) plays on through the engine's own runs, which redo a frame's run from its start
/// as each answer arrives: there an operation is known by its place in its frame's run (`speculate::Probing`), so a run
/// redone meets the outcomes it had, and the answers it was given before it are counted by the speculation.
pub(crate) struct HypotheticalChance {
    route: Vec<u32>,
    chosen: Vec<u32>,
    pub(crate) alternatives: Vec<(usize, Vec<u32>)>,
    pub(crate) terminal_types: u8,
    /// The players, a bit each, the run was to gain life who can gain it (CR 119.7), though something may have replaced it
    /// (CR 614.1a).
    pub(crate) life_gain: u32,
    pub(crate) probing: Option<Box<crate::speculate::Probing>>,
}

impl HypotheticalChance {
    pub(crate) fn new(route: Vec<u32>) -> Self { Self { route, chosen: Vec::new(), alternatives: Vec::new(), terminal_types: 0, life_gain: 0, probing: None } }

    /// A speculative resolution's chance: `route` the outcomes it replays, in the order their operations were first met.
    pub(crate) fn probing(route: Vec<u32>, probing: crate::speculate::Probing) -> Self {
        Self { probing: Some(Box::new(probing)), ..Self::new(route) }
    }

    /// How many outcomes have been chosen so far: where the next new operation's outcome goes in a route.
    pub(crate) fn chosen_len(&self) -> usize {
        self.chosen.len()
    }

    /// The outcomes chosen, in the order their operations were first met.
    pub(crate) fn chosen(&self) -> &[u32] {
        &self.chosen
    }

    pub(crate) fn choose(&mut self, count: u32, answers_used: usize, run: crate::speculate::Run) -> u32 {
        let (at, answers_used) = match self.probing.as_mut() {
            Some(probing) => {
                let key = probing.call_key(run);
                // An operation of a run redone: the outcome it had.
                if let Some(i) = probing.met(key) {
                    return self.chosen.get(i).copied().unwrap_or(0).min(count.saturating_sub(1));
                }
                (self.chosen.len(), probing.fed)
            }
            None => (self.chosen.len(), answers_used),
        };
        // The replay is of the same operations in the same order, so a replayed outcome is one of this one's.
        let value = if let Some(&value) = self.route.get(at) {
            value.min(count.saturating_sub(1))
        } else {
            for value in 1..count {
                let mut branch = self.chosen.clone();
                branch.push(value);
                self.alternatives.push((answers_used, branch));
            }
            0
        };
        self.chosen.push(value);
        value
    }
}

/// What the annotated stack ability or effect-backed mana ability `def` of `id` would add if it resolved now (CR 106.7):
/// its effect run on a copy of the position, once for each color the activation may name and each answer to each question it
/// asks as it adds (the colors of "in any combination of", a "you may", a choice of one), the mana held as a tap's would be
/// (`Cx::producing`). Each run is on the advice copy of the position every menu row's advice is judged on (`advice_game`):
/// it is asked from a view of the game (`&Cx`), in the middle of a run, where the working state can't be moved.
///
/// Every legal answer is tried, once for each answer that can make a difference: the targets of a slot, the cards
/// chosen and the modes chosen as sets, and the colors of "in any combination" as multisets, since none of them has an
/// order (CR 601.2c, 700.2, 106.1b). Up to `MOST_RUNS` runs of the effect are made. A question whose answers are not
/// tried, an announcement that can't be bounded, or more runs than that, is a gap (`EffectProductions::unjudged`):
/// what was found stands, with what the ability lists - and with `CANTRIP_VERIFY` it panics, naming the card and the
/// gap, so the first card to reach one fails its scenarios (KI-124). Nothing in a real game panics here.
#[derive(Default)]
pub(crate) struct EffectProductions {
    pub(crate) pools: Vec<[u32; 6]>,
    pub(crate) terminal_types: u8,
    /// Whether one of those runs was to gain its player life (`HypotheticalChance::life_gain`).
    pub(crate) life_gain: bool,
    /// Not every answer was judged: the productions found are some of what it could produce, not all.
    pub(super) unjudged: bool,
    /// As advice, where its effect asks for more mana "in any combination of" colors than there are runs to choose them in
    /// (Axebane Guardian with sixteen defenders): how many, and of which types. Then `pools` has what it makes with all of them
    /// one color, for each.
    pub(crate) combined: Option<(u32, u8)>,
}

/// More runs of one ability's effect than this are not tried (KI-124): no printed land comes near it, Cascading
/// Cataracts' five mana in any combination of colors being 126.
const MOST_RUNS: usize = 4096;

/// `effect_productions` of `player`'s mana ability as advice to them: `None` where not every answer was judged, or where a run
/// met what the player can't know, whatever came of it - a hidden card (`hidden_met`) or a chance - since the advice given would
/// tell them of it (Selvala, Explorer Returned's mana and life, a nonland on top of a library).
pub(crate) fn advised_productions(cx: &Cx, id: ObjectId, player: PlayerId, ability: AbilityRef, nth: usize, by: Option<Linked>) -> Option<EffectProductions> {
    effect_productions_as(cx, id, player, cx.cards().ability(ability), ability, nth, by, Some(player), None).filter(|p| !p.unjudged)
}

/// What the ability would produce, for the rules to ask (CR 106.7): as the game is, what is hidden included.
fn effect_productions(cx: &Cx, id: ObjectId, player: PlayerId, definition: &AbilityDef, ability: AbilityRef, nth: usize, by: Option<Linked>) -> Option<EffectProductions> {
    effect_productions_as(cx, id, player, definition, ability, nth, by, None, None)
}

/// Whether the run of an effect made on `copy`, a copy of `cx`'s position, met a card hidden from `player` as the run began
/// (`hidden_from`: one in a library, in another player's hand, or face down). Every way a card becomes known or moves is a
/// record that names it (docs/engine-design.md, "Visibility is derived"), so the records tell it of every effect - a draw, a
/// reveal, a mill, a look, a search, a question that showed cards (`Event::Shown`, as each answer is tried) - and no effect is
/// asked which of them it does. A card of a library is hidden here though its owner may look at the top, or plays with it
/// revealed: more may then be offered, never less.
pub(crate) fn hidden_met(cx: &Cx, copy: &crate::Game, player: PlayerId) -> bool {
    let hidden: Vec<ObjectId> =
        (0..cx.s().objects.len()).map(|i| ObjectId(i as u32)).filter(|&id| crate::hidden_from(cx.s(), player, id)).collect();
    // A library searched was seen whole, though no card of it was one to choose.
    copy.log[cx.g.log.len()..].iter().any(|r| matches!(r.event, Event::Searched { .. }) || hidden.iter().any(|&id| r.event.is_about(id)))
}

/// `effect_productions`, or what it is as advice to `advised` (`advised_productions`). `most_x`: the most an X that is only how much
/// mana is made may be, where how much each X makes is asked; without it only as many are tried as tell the types.
#[allow(clippy::too_many_arguments)]
pub(super) fn effect_productions_as(cx: &Cx, id: ObjectId, player: PlayerId, definition: &AbilityDef, ability: AbilityRef, nth: usize, by: Option<Linked>, advised: Option<PlayerId>, most_x: Option<u32>) -> Option<EffectProductions> {
    let (def, trigger) = match definition {
        AbilityDef::Activated(def) => (Some(def), None),
        AbilityDef::Triggered(trigger) => (None, Some(trigger)),
        _ => unreachable!("only an activated or triggered ability produces mana"),
    };
    // A gap in the judgment (KI-124): a panic only under verification, so that a card reaching one is found.
    let gap = |why: String| {
        if crate::layers::verifying() {
            panic!("{}: what its ability could produce (CR 106.7) can't be judged: {why}", cx.chars(id).name);
        }
    };
    let unjudged = |why: String| -> Option<EffectProductions> {
        gap(why);
        Some(EffectProductions { unjudged: true, ..Default::default() })
    };
    // An announcement may be bounded by its required targets, never by ability to pay its costs (CR 106.7).
    // Unbounded X still needs a symbolic effect judgment; substituting zero would silently lose legal types.
    let xs = if let Some(def) = def {
        let variable_x = matches!(def.cost.variable, Some(VariableCost::SacrificeX(_) | VariableCost::SacrificeWithPowerX(_)
            | VariableCost::RemoveAnyNumberOfCounters(_) | VariableCost::BlightX | VariableCost::TapX(_)));
        if def.cost.variable.is_some() && !variable_x {
            return unjudged("a counted non-X cost needs hypothetical cost-effect context".to_string());
        }
        if def.cost.total_mana().x > 0 || def.cost.loyalty() == Some(LOYALTY_MINUS_X) || variable_x {
            // The filter itself may read X, so its unannounced candidates cannot bound X. A required X slot
            // cannot name more distinct objects/players than exist, irrespective of that filter (CR 601.2c).
            let cap = if def.targets.iter().any(|s| s.min == TargetSpec::COUNTED) {
                cantrip_state::count_u32(cx.s().objects.len()).saturating_add(cantrip_state::count_u32(cx.s().players.len()))
            } else { u32::MAX };
            let cap = if cap == u32::MAX {
                // A declared mana amount (`x_is_mana_amount`) changes only how much mana X makes, never its kinds:
                // one positive X and two (for a replacement with a threshold) witness every type, though the cost
                // that would pay it is ignored (CR 106.7). Anything else has no symbolic contract yet.
                if !def.x_is_mana_amount {
                    return unjudged("unbounded X needs a symbolic hypothetical effect judgment, not an affordability cap".to_string());
                }
                most_x.unwrap_or(2)
            } else {
                cap
            };
            least_x(def.x_cant_be_zero)..=cap
        } else {
            0..=0
        }
    } else {
        0..=0
    };
    let acquired = acquired_nth(cx, id, nth);
    let chars = cx.chars(id);
    let words = ability_words(cx, id, nth);
    // Only real, still-pending trigger instances supply event context. No matcher is called on an invented event,
    // and a historical triggering that has finished is not treated as pending now (CR 603.3, 608.2h, 106.7).
    let mut contexts: Vec<cantrip_state::PendingTrigger> = if trigger.is_some() {
        let mut contexts: Vec<_> = cx.s().triggers.iter().copied()
            .filter(|t| t.source == id && t.ability == ability && t.controller == player && t.acquired == acquired).collect();
        contexts.extend(cx.s().stack.iter()
            .filter(|t| t.kind == StackKind::Triggered && t.object == id && t.ability == ability && t.controller == player && t.acquired == acquired)
            .map(|t| cantrip_state::PendingTrigger { chosen: None, cause: None, source: id, ability, controller: player, subject: t.subject,
                data: t.data, event_amount: t.event_amount, members: t.members, count: Some(t.x), since: Some(t.since), acquired, instance: t.instance.acquired, words: Some(t.words) }));
        contexts
    } else {
        Vec::new()
    };
    if contexts.is_empty() {
        if trigger.is_some_and(|t| t.subject_chooses_targets && !t.targets.is_empty()) {
            return unjudged("subject-chosen trigger targets have no current real chooser context".to_string());
        }
        // No triggering is invented to fill missing references. An undetermined numerical amount is zero
        // (CR 107.2), and no object/player or batch members are supplied by an absent real triggering.
        contexts.push(cantrip_state::PendingTrigger { chosen: None, cause: None, source: id, ability, controller: player, subject: Target::None,
            data: [0; 2], event_amount: None, members: Default::default(), count: None, since: None, acquired,
            instance: cx.triggered_asker(id, player, &chars, nth, ability).instance.map_or(acquired, |i| i.acquisition.acquired), words: Some(words) });
    }
    let named: Vec<Option<Color>> = if let Some(def) = def.filter(|d| d.any_color) {
        let colors = any_types(cx, id, player, def, by);
        let named: Vec<Option<Color>> = Color::ALL.into_iter().filter(|c| colors & (1 << c.mana() as u8) != 0).map(Some).collect();
        if named.is_empty() { vec![None] } else { named }
    } else {
        vec![None]
    };
    // As advice, what a mana ability's cost would take that its effect may read ("equal to the sacrificed artifact's mana
    // value"): each permanent that could pay it. Asked for its types (CR 106.7), no cost is paid.
    let chosen = def.filter(|d| advised.is_some() && d.mana.is_some())
        .and_then(|d| d.cost.parts.iter().enumerate().find(|(_, p)| p.rule.does.chooses_permanents() && p.rule.does.act == cantrip_api::pay::Act::Remove).map(|(place, p)| (d, place, p)));
    let place = chosen.map_or(0, |(_, place, _)| place);
    let paid_with: Vec<Option<ObjectId>> = match chosen {
        Some((d, _, p)) if p.n == 1 => {
            let asker = Asker { instance: None, source: id, controller: player, by, spell: false };
            let pays = |t: &ObjectId| pays_permanents(cx, d.cost.taps(), &p, &asker, *t, Some(CostFor::ManaAbility));
            cx.permanents_of(player).into_iter().filter(pays).map(Some).collect()
        }
        _ => vec![None],
    };
    let mut out = EffectProductions::default();
    let mut runs = 0usize;
    for (color, paid) in named.iter().flat_map(|&color| paid_with.iter().map(move |&paid| (color, paid))) {
        for x in xs.clone() {
            for context in &contexts {
                let mut waiting: Vec<(Vec<Answer>, Vec<u32>)> = vec![(Vec::new(), Vec::new())];
                while let Some((answers, chance_route)) = waiting.pop() {
                    runs += 1;
                    if runs > MOST_RUNS {
                        gap(format!("more than {MOST_RUNS} answers to try"));
                        out.unjudged = true;
                        return Some(out);
                    }
                    let mut copy = advice_game(cx.g);
                    if let Some(paid) = paid {
                        let now = copy.log.len() as u32;
                        let cost_objects = vec![(0, CostPart::Part(place), paid)];
                        copy.mana_interval = Some(crate::ManaInterval { source: id, since: now, tapped_since: now, resolution: now, cost_objects, nested: Vec::new(), found: Vec::new() });
                    }
                    copy.hypothetical_chance = Some(HypotheticalChance::new(chance_route));
                    copy.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Settle));
                    let frame = copy.state.agenda.len() - 1;
                    copy.state.update_frame(frame, |f| f.answers = answers.iter().cloned().map(|a| (None, a)).collect());
                    let mut run = Cx {
                        g: &mut copy,
                        frame,
                        cursor: 0,
                        // Stack effects add mana immediately to this copy as well as recording it, so later instructions see
                        // the changed pool. A tap's production is held whole for its replacement effects (CR 106.12b).
                        mana_source: if def.is_some_and(|d| d.mana.is_some()) { Some(id) } else { None },
                        entering: None,
                        lineage: Vec::new(),
                        damage: None,
                        asked_at: None,
                        doer: None,
                        producing: Some(Vec::new()),
                        reached: None,
                    };
                    let asker = Asker { instance: Some(AbilityInstance { ability, acquisition: instance_nth(cx, id, &chars, nth) }), source: id, controller: player, by, spell: false };
                    let result = run.acting_as(player, |run| -> R<()> {
                        if let Some(effect) = def.and_then(|d| d.mana) {
                            // ManaEffect callbacks read the announced X on their source (CR 107.3a, 605.3a).
                            // Only the advice copy is announced; the actual source and costs stay untouched.
                            if def.is_some_and(|d| d.cost.total_mana().x > 0 || d.cost.loyalty() == Some(LOYALTY_MINUS_X)
                                || matches!(d.cost.variable, Some(VariableCost::SacrificeX(_) | VariableCost::SacrificeWithPowerX(_)
                                    | VariableCost::RemoveAnyNumberOfCounters(_) | VariableCost::BlightX | VariableCost::TapX(_)))) {
                                // Only the advice copy is announced, never the actual source (CR 107.3a):
                                // recipes read the announced X through `mana_ability_x()`.
                                run.g.mana_activation_x = Some(x);
                            }
                            run.as_ability(id, words, |run| effect(run, &asker, color))?;
                        } else {
                            // Reuse the actual announcement procedures, without paying costs or testing activation restrictions.
                            if let Some(def) = def {
                                let mut item = stack_item(StackKind::Activated, id, ability, player, &[]);
                                item.instance = instance_nth(cx, id, &chars, nth);
                                item.acquired = acquired;
                                item.words = words;
                                item.x = x;
                                item.counted = x;
                                run.as_ability(id, words, |run| -> R<()> {
                                    if let Some(modal) = def.modal {
                                        item.modes = hypothetical_modes(run, &asker, ability, modal, x)?;
                                    }
                                    run.st().stack_push(item);
                                    if let Some(modal) = def.modal {
                                        let (targets, of) = choose_slots(run, player, id, Some(AbilityInstance { ability, acquisition: item.instance }), &mode_specs(modal, item.modes),
                                            x, 0, announced_x(&item), by)?;
                                        set_item_targets(run, &targets, &of);
                                    } else if let Some(divide) = def.divide.filter(|_| !def.targets.is_empty()) {
                                        announce_divided(run, player, id, false, divide, def.targets, &item, x, by)?;
                                    } else {
                                        let (targets, of) = choose_slots(run, player, id, Some(AbilityInstance { ability, acquisition: item.instance }), def.targets, x, 0, announced_x(&item), by)?;
                                        set_item_targets(run, &targets, &of);
                                    }
                                    Ok(())
                                })?;
                            } else {
                                let before = run.s().stack.len();
                                crate::settle::announce_trigger(run, *context, by)?;
                                // An impossible announcement is removed, rather than resolving the preexisting top of stack.
                                if run.s().stack.len() == before {
                                    return Ok(());
                                }
                            }
                            let Some(serial) = run.s().stack.last().map(|i| i.serial) else { return Err(Stop::Cancel) };
                            run.st().update_frame(frame, |f| f.kind = cantrip_state::FrameKind::Resolve { serial });
                            crate::resolve::resolve_for_mana_capability(run)?;
                        }
                        Ok(())
                    });
                    let held = run.producing.take().unwrap_or_default();
                    let chance = run.g.hypothetical_chance.take().unwrap_or_else(|| HypotheticalChance::new(Vec::new()));
                    if let Some(viewer) = advised
                        && (chance.chosen_len() > 0 || hidden_met(cx, &copy, viewer))
                    {
                        return Some(EffectProductions { unjudged: true, ..Default::default() });
                    }
                    for (used, route) in chance.alternatives {
                        waiting.push((answers[..used.min(answers.len())].to_vec(), route));
                    }
                    if result.is_ok() {
                        let mut made = [0u32; 6];
                        for h in held {
                            made[h.mana as usize] += h.amount;
                        }
                        out.terminal_types |= chance.terminal_types;
                        out.life_gain |= chance.life_gain & 1 << player.0 != 0;
                        if !out.pools.contains(&made) {
                            out.pools.push(made);
                        }
                        continue;
                    }
                    if matches!(result, Err(Stop::Cancel)) {
                        // No legal announcement, or a combination rejected by the targeting rules, produces no mana.
                        continue;
                    }
                    let Some(request) = copy.state.agenda[frame].pending.clone() else {
                        gap("its effect stopped without a question".to_string());
                        out.unjudged = true;
                        return Some(out);
                    };
                    // More answers than runs are left (those made and those waiting): the first of them are tried, what they find stands (KI-124).
                    let tries = match answers_to_try(cx.cards(), &request.kind, false, MOST_RUNS.saturating_sub(runs + waiting.len())) {
                        Ok((tries, true)) => tries,
                        Ok(_) if advised.is_some()
                            && answers.is_empty()
                            && let RequestKind::ChooseColors { choices, count, .. } = &request.kind =>
                        {
                            let colors = Color::ALL.into_iter().filter(|&c| choices.has(c));
                            out.combined = Some((*count, colors.clone().fold(0, |types, c| types | 1 << c.mana() as u8)));
                            colors.map(|c| Answer::Colors(vec![c; *count as usize])).collect()
                        }
                        Ok((tries, false)) => {
                            gap(format!("more than {MOST_RUNS} answers to try"));
                            out.unjudged = true;
                            tries
                        }
                        Err(why) => {
                            gap(why);
                            out.unjudged = true;
                            return Some(out);
                        }
                    };
                    for answer in tries {
                        if crate::validate::check(&copy, &request, &answer).is_err() {
                            continue;
                        }
                        let mut next = answers.clone();
                        next.push(answer);
                        waiting.push((next, chance.chosen.clone()));
                    }
                }
            }
        }
    }
    Some(out)
}

/// Modes a mana-producing activated ability could announce now (CR 601.2b, 602.2b, 700.2).
/// Eligibility and the printed range apply; ability to pay the mode or escalate costs does not (CR 106.7).
fn hypothetical_modes(cx: &mut Cx, asker: &Asker, ability: AbilityRef, modal: &ModalDef, counted: u32) -> R<u32> {
    let eligible = eligible_modes(cx, asker, modal);
    let most = modal.most(cx, asker, counted);
    if (!modal.repeat && eligible.len() < modal.min as usize) || (eligible.is_empty() && modal.min > 0) {
        return Err(Stop::Cancel);
    }
    let ask = RequestKind::ChooseModes { source: asker.source,
        modes: (0..modal.modes.len() as u8).map(|i| Label::Mode(ability, i)).collect(),
        eligible, count: modal.min, at_most: if most > modal.min { most } else { 0 },
        affordable: Vec::new(), additional_cost: false, repeat: modal.repeat, pawprints: modal.pawprint_weights() };
    let Answer::Modes(chosen) = cx.ask_core(asker.controller, ask, true)? else { return Err(Stop::Cancel) };
    let mask = chosen.iter().fold(0u32, |mask, &i| modal.with(mask, i as usize));
    cx.emit_by(Event::ModesChosen { player: asker.controller, source: asker.source, ability, modes: mask }, asker.instance.map_or(AbilityAcquisition::OWN, |i| i.acquisition));
    Ok(mask)
}

/// Every answer to a question a mana-producing ability asks that can make a difference to what it produces, at most
/// `budget` of them (`effect_productions`): the targets of one slot as a set (CR 601.2c, 115.1: a slot's targets have
/// no order), the cards chosen as a set (`Selection` judges sets), the modes as a set - a multiset where one may be
/// chosen again (CR 700.2, 700.2d: modes are performed in printed order, whatever order they were chosen in) - and the
/// colors of "in any combination" as a multiset (CR 106.1b), a "you may", a number, a player, which replacement effect
/// applies first, with whether that is all of them. For any other question, why not.
///
/// A speculative resolution (`speculate`) asks it of every question a resolution may ask (`ordered`): the cards of a choice
/// or a search then in every order, since where the cards chosen go may follow it (the last chosen of Brainstorm's is put on
/// top); each action a payment offers (a mana ability, for each color it may name and each set of its targets; paying;
/// declining; raising and lowering its X; an announcement of X), and each mana ability an effect has a player activate (CR
/// 605.3a, Drain Power); which cost to pay next; a creature type; every card name
/// the question allows (CR 201.3); where each card looked at goes, in every order where an order is kept (a library's top
/// and bottom, a graveyard's); the counters removed from among permanents; and the cards of a cost's tapping for less
/// or crafting as a set. A question no resolution asks - priority, combat, mulligans, the order of triggers - is
/// one it does not try. Every answer is still checked against its question before it is given (`validate::check`).
///
/// The answers come in one order, the same for every `budget`: a smaller budget lists the first of what a larger one does,
/// which is how the speculation produces them lot by lot (`speculate::offer`). A choice of cards lists none first, then
/// each set by the cards' places (the first, the first two, ... before the first with the third), each set's orders after
/// it in turn, its cards in the question's order first.
pub(crate) fn answers_to_try(cards: &CardTable, kind: &RequestKind, ordered: bool, budget: usize) -> Result<(Vec<Answer>, bool), String> {
    /// Each choice of `least..=most` of `n` items by index, ascending: a set (`again` false) or a multiset (`again`).
    /// False, with the first `budget` of them, where there are more.
    fn choices(n: usize, least: usize, most: usize, again: bool, budget: usize, out: &mut Vec<Vec<usize>>) -> bool {
        #[allow(clippy::too_many_arguments)]
        fn visit(n: usize, least: usize, most: usize, again: bool, from: usize, at: &mut Vec<usize>, budget: usize, out: &mut Vec<Vec<usize>>) -> bool {
            if at.len() >= least {
                if out.len() >= budget {
                    return false;
                }
                out.push(at.clone());
            }
            if at.len() < most {
                for i in from..n {
                    at.push(i);
                    if !visit(n, least, most, again, if again { i } else { i + 1 }, at, budget, out) {
                        return false;
                    }
                    at.pop();
                }
            }
            true
        }
        let most = if again { most } else { most.min(n) };
        visit(n, least, most, again, 0, &mut Vec::new(), budget, out)
    }
    match kind {
        RequestKind::ChooseTarget { candidates, least, count, .. } => {
            let mut sets = Vec::new();
            let all = choices(candidates.len(), *least as usize, *count as usize, false, budget, &mut sets);
            Ok((sets.into_iter().map(|set| Answer::Targets(set.into_iter().map(|i| candidates[i]).collect())).collect(), all))
        }
        RequestKind::ChooseCards { cards: listed, rule, .. } | RequestKind::SearchLibrary { library: listed, rule, .. } => {
            let most = rule.count.most().map_or(listed.len(), |n| (n as usize).min(listed.len()));
            let mut sets = Vec::new();
            let mut all = choices(listed.len(), 0, most, false, budget, &mut sets);
            if ordered {
                let mut orders = Vec::new();
                for set in &sets {
                    all &= permutations(set, budget, &mut orders);
                }
                sets = orders;
            }
            Ok((sets.into_iter().map(|set| Answer::Cards(set.into_iter().map(|i| listed[i]).collect())).collect(), all))
        }
        RequestKind::UnlessPays { options, .. } | RequestKind::ActivateManaAbility { options, .. } => {
            let mut out = Vec::new();
            let all = options.iter().all(|o| option_actions(o, budget, &mut out));
            Ok((out, all))
        }
        RequestKind::PayCosts { options, announcing, least, most, .. } => {
            let mut out = Vec::new();
            let mut all = options.iter().all(|o| option_actions(o, budget, &mut out));
            if *announcing {
                all &= u64::from(*most).saturating_sub(u64::from(*least)) < budget.saturating_sub(out.len()) as u64;
                let room = budget.saturating_sub(out.len());
                out.extend((*least..=*most).take(room).map(Answer::Announce));
            }
            Ok((out, all))
        }
        RequestKind::ChooseCostPayment { choices: payments, .. } =>
            Ok(((0..payments.len()).take(budget).map(Answer::CostPayment).collect(), payments.len() <= budget)),
        RequestKind::ChooseSubtype { choices: subtypes, .. } =>
            Ok((subtypes.iter().take(budget).map(|&s| Answer::Subtype(s)).collect(), subtypes.len() <= budget)),
        RequestKind::ChooseName { kind: named, .. } => {
            let names: Vec<CardId> = crate::validate::nameable(cards, *named).collect();
            let all = names.len() <= budget;
            Ok((names.into_iter().take(budget).map(|c| Answer::Name(Some(c))).collect(), all))
        }
        RequestKind::DistributeCards { cards: looked, destinations, may_shuffle, .. } => {
            let mut out = Vec::new();
            if *may_shuffle {
                out.push(Answer::Placements { placements: vec![Vec::new(); destinations.len()], shuffle: true });
            }
            let all = placements(looked, destinations, budget, &mut out);
            Ok((out, all))
        }
        RequestKind::RemoveCounters { pools, total, up_to, .. } => {
            let mut out = Vec::new();
            let all = removals(pools, *total as u32, *up_to, 0, &mut Vec::new(), budget, &mut out);
            Ok((out, all))
        }
        RequestKind::TapToReduce { cards: offered, .. } | RequestKind::Craft { cards: offered, .. } => {
            let mut sets = Vec::new();
            let all = choices(offered.len(), 0, offered.len(), false, budget, &mut sets);
            Ok((sets.into_iter().map(|set| Answer::Cards(set.into_iter().map(|i| offered[i]).collect())).collect(), all))
        }
        RequestKind::OrderReplacementOccurrences { occurrences } =>
            Ok(((0..occurrences.len()).take(budget).map(Answer::CostPayment).collect(), occurrences.len() <= budget)),
        RequestKind::ChooseReplacement { sources, .. } =>
            Ok(((0..sources.len()).map(|i| Answer::Index(i as u8)).collect(), true)),
        RequestKind::ChooseColors { choices: allowed, count, .. } => {
            let colors: Vec<Color> = Color::ALL.into_iter().filter(|&c| allowed.has(c)).collect();
            if *count == 0 {
                return Ok((vec![Answer::Colors(Vec::new())], true));
            }
            if colors.is_empty() {
                return Err("it asks a choice of colors among none".to_string());
            }
            let mut sets = Vec::new();
            let all = choices(colors.len(), *count as usize, *count as usize, true, budget, &mut sets);
            Ok((sets.into_iter().map(|set| Answer::Colors(set.into_iter().map(|i| colors[i]).collect())).collect(), all))
        }
        RequestKind::May { .. } => Ok((vec![Answer::Yes, Answer::No], true)),
        RequestKind::ChooseNumber { least, most, .. } => {
            let all = u64::from(*most).saturating_sub(u64::from(*least)) < budget as u64;
            Ok(((*least..=*most).take(budget).map(Answer::Announce).collect(), all))
        }
        RequestKind::ChooseModes { eligible, count, at_most, repeat, .. } => {
            let mut sets = Vec::new();
            let all = choices(eligible.len(), *count as usize, (*at_most).max(*count) as usize, *repeat, budget, &mut sets);
            Ok((sets.into_iter().map(|set| Answer::Modes(set.into_iter().map(|i| eligible[i]).collect())).collect(), all))
        }
        RequestKind::ChooseDividedTargets { candidates, total, max_targets, optional, .. } => {
            // Which targets get how much: a set of targets, each given a positive share (CR 601.2d).
            #[allow(clippy::too_many_arguments)]
            fn visit(candidates: &[Target], remaining: u32, most: usize, from: usize, selected: &mut Vec<(Target, u32)>, budget: usize, out: &mut Vec<Answer>) -> bool {
                if remaining == 0 {
                    if out.len() >= budget {
                        return false;
                    }
                    out.push(Answer::Divided(selected.clone()));
                    return true;
                }
                if selected.len() >= most {
                    return true;
                }
                for (i, &candidate) in candidates.iter().enumerate().skip(from) {
                    for amount in 1..=remaining {
                        selected.push((candidate, amount));
                        if !visit(candidates, remaining - amount, most, i + 1, selected, budget, out) {
                            return false;
                        }
                        selected.pop();
                    }
                }
                true
            }
            let mut out = Vec::new();
            if *optional || *total == 0 {
                out.push(Answer::Divided(Vec::new()));
            }
            let most = if *max_targets == 0 { candidates.len() } else { (*max_targets as usize).min(candidates.len()) };
            let all = *total == 0 || visit(candidates, *total, most, 0, &mut Vec::new(), budget, &mut out);
            Ok((out, all))
        }
        RequestKind::ChoosePlayer { candidates, .. } => Ok((candidates.iter().map(|&p| Answer::Player(p)).collect(), true)),
        other => {
            let kind = format!("{other:?}");
            Err(format!("it asks {}, whose answers are not tried", kind.split([' ', '{', '(']).next().unwrap_or("")))
        }
    }
}

/// Every order of `set`, added to `out` while it holds fewer than `budget`: false where some were left out.
fn permutations(set: &[usize], budget: usize, out: &mut Vec<Vec<usize>>) -> bool {
    fn visit(rest: &mut Vec<usize>, at: &mut Vec<usize>, budget: usize, out: &mut Vec<Vec<usize>>) -> bool {
        if rest.is_empty() {
            if out.len() >= budget {
                return false;
            }
            out.push(at.clone());
            return true;
        }
        for i in 0..rest.len() {
            let item = rest.remove(i);
            at.push(item);
            let went = visit(rest, at, budget, out);
            at.pop();
            rest.insert(i, item);
            if !went {
                return false;
            }
        }
        true
    }
    visit(&mut set.to_vec(), &mut Vec::new(), budget, out)
}

/// Each action an option of a payment may be answered with (`Action::of`): for each color its mana ability may name (none,
/// where it may name nothing, CR 106.7) and each set of its targets (CR 601.2c). False where `budget` left some out.
fn option_actions(option: &ActionOption, budget: usize, out: &mut Vec<Answer>) -> bool {
    let colors: Vec<Option<Color>> = if option.color_choices.is_empty() {
        vec![None]
    } else {
        let mut named: Vec<Option<Color>> = Color::ALL.into_iter().filter(|&c| option.color_choices.has(c)).map(Some).collect();
        if option.names_nothing {
            named.push(None);
        }
        named
    };
    let required = option.targets_required as usize;
    let least = if option.targets_optional { 0 } else { required };
    let mut target_sets: Vec<Vec<Target>> = Vec::new();
    let mut at = Vec::new();
    fn sets(candidates: &[Target], least: usize, most: usize, from: usize, at: &mut Vec<Target>, out: &mut Vec<Vec<Target>>) {
        if at.len() >= least {
            out.push(at.clone());
        }
        if at.len() < most {
            for i in from..candidates.len() {
                at.push(candidates[i]);
                sets(candidates, least, most, i + 1, at, out);
                at.pop();
            }
        }
    }
    sets(&option.target_candidates, least, required, 0, &mut at, &mut target_sets);
    for color in colors {
        for targets in &target_sets {
            if out.len() >= budget {
                return false;
            }
            out.push(Answer::Act(Action { color, targets: targets.clone(), ..Action::of(option) }));
        }
    }
    true
}

/// Every placement of the cards looked at among `destinations` (`Answer::Placements`): each card in one that takes it, the
/// cards of one that keeps an order (a library's top or bottom, a graveyard's order, CR 401.4, 404.3) in each order, of any
/// other as a set. `validate` judges how many each takes. False where `budget` left some out.
fn placements(cards: &[ObjectId], destinations: &[Destination], budget: usize, out: &mut Vec<Answer>) -> bool {
    fn ordered(d: &Destination) -> bool {
        matches!(d.kind, DestinationKind::LibraryTop | DestinationKind::LibraryBottom | DestinationKind::GraveyardOrder)
    }
    #[allow(clippy::too_many_arguments)]
    fn place(cards: &[ObjectId], destinations: &[Destination], at: usize, chosen: &mut Vec<Vec<ObjectId>>, budget: usize, out: &mut Vec<Answer>) -> bool {
        if at == cards.len() {
            if crate::validate::distribution_problem(cards, destinations, chosen).is_some() {
                return true;
            }
            // Each ordering of every destination that keeps one.
            fn orders(destinations: &[Destination], d: usize, chosen: &mut Vec<Vec<ObjectId>>, budget: usize, out: &mut Vec<Answer>) -> bool {
                if d == destinations.len() {
                    if out.len() >= budget {
                        return false;
                    }
                    out.push(Answer::Placements { placements: chosen.clone(), shuffle: false });
                    return true;
                }
                if !ordered(&destinations[d]) || chosen[d].len() < 2 {
                    return orders(destinations, d + 1, chosen, budget, out);
                }
                let these = chosen[d].clone();
                let mut each = Vec::new();
                permutations(&(0..these.len()).collect::<Vec<_>>(), usize::MAX, &mut each);
                for order in each {
                    chosen[d] = order.iter().map(|&i| these[i]).collect();
                    if !orders(destinations, d + 1, chosen, budget, out) {
                        chosen[d] = these;
                        return false;
                    }
                }
                chosen[d] = these;
                true
            }
            return orders(destinations, 0, chosen, budget, out);
        }
        for d in 0..destinations.len() {
            if !destinations[d].eligible.contains(&cards[at]) || chosen[d].len() >= destinations[d].max as usize {
                continue;
            }
            chosen[d].push(cards[at]);
            let went = place(cards, destinations, at + 1, chosen, budget, out);
            chosen[d].pop();
            if !went {
                return false;
            }
        }
        true
    }
    place(cards, destinations, 0, &mut vec![Vec::new(); destinations.len()], budget, out)
}

/// Every removal of counters from among `pools` (`Answer::Counters`): `total` of them, or with `up_to` from none to `total`
/// (CR 122.1). False where `budget` left some out.
fn removals(pools: &[CounterPool], total: u32, up_to: bool, at: usize, taken: &mut Vec<(ObjectId, CounterKind, u32)>, budget: usize, out: &mut Vec<Answer>) -> bool {
    let sum: u32 = taken.iter().map(|t| t.2).sum();
    if at == pools.len() {
        if sum == total || (up_to && sum <= total) {
            if out.len() >= budget {
                return false;
            }
            out.push(Answer::Counters(taken.clone()));
        }
        return true;
    }
    let pool = pools[at];
    for n in 0..=pool.count.min(total - sum) {
        if n > 0 {
            taken.push((pool.object, pool.kind, n));
        }
        let went = removals(pools, total, up_to, at + 1, taken, budget, out);
        if n > 0 {
            taken.pop();
        }
        if !went {
            return false;
        }
    }
    true
}
