//! The engine's requests as the wire's prompts, in a seat's own handle space.
//!
//! The native requests mirror the C# prompts kind for kind, so most of this is a field-for-field transcription. The
//! mapping, request by request (docs/native-host.md in the report has the same table):
//!
//! | native `RequestKind`   | wire prompt                                                                        |
//! |------------------------|------------------------------------------------------------------------------------|
//! | `Priority`             | `PriorityPromptMessage`                                                            |
//! | `PayCosts`             | `PayCostsPromptMessage` (announcing X/kicks sets `AnnouncesXOrKicks`)              |
//! | `UnlessPays`           | `UnlessPaysPromptMessage`                                                          |
//! | `ActivateManaAbility`  | `ActivateManaAbilityPromptMessage`                                                 |
//! | `ChooseCards`          | `ChooseCardsPromptMessage`                                                         |
//! | `ChooseCards`          | `ChooseTargetPromptMessage` for an unrestricted `SeparatePiles` or `SeparateFaceDown` choice (`pile_selection`): untargeted, any number |
//! | `TapToReduce`          | `ChooseCardsPromptMessage` (purpose `TapToReduce`, up to one, `Powers`, `PowersUpTo`) |
//! | `Craft`                | `ChooseCardsPromptMessage` (purpose `Craft`, the quality as `Kind`, `Minimum` for "one or more")               |
//! | `ChooseTarget`         | `ChooseTargetPromptMessage`                                                        |
//! | `ChooseModes`          | `ChooseModesPromptMessage`                                                         |
//! | `ChooseSubtype`        | `ChooseModesPromptMessage` over the subtypes (the C# engine asks it that way too)  |
//! | `ChooseColors`         | `ChooseColorsPromptMessage`                                                        |
//! | `ChooseName`           | `NameCardPromptMessage`                                                            |
//! | `May`                  | `MayPromptMessage` (the verb is the purpose's name)                                |
//! | `ChoosePlayer`         | `ChoosePlayerPromptMessage`                                                        |
//! | `ChooseDividedTargets` | `ChooseDividedTargetsPromptMessage`                                                |
//! | `RemoveCounters`       | `RemoveCountersPromptMessage`                                                      |
//! | `DeclareAttackers`     | `DeclareAttackersPromptMessage`                                                    |
//! | `AssignCombatDamage`   | `AssignCombatDamagePromptMessage`                                                  |
//! | `DeclareBlockers`      | `DeclareBlockersPromptMessage`                                                     |
//! | `DiscardToHandSize`    | `DiscardPromptMessage`                                                             |
//! | `Mulligan`             | `MulliganPromptMessage`                                                            |
//! | `ChooseStartingPlayer` | `ChooseStartingPlayerPromptMessage`                                                |
//! | `OrderTriggers`        | `OrderTriggersPromptMessage`                                                       |
//! | `DistributeCards`      | `DistributeCardsPromptMessage`                                                     |
//! | `SearchLibrary`        | `SearchLibraryPromptMessage`                                                       |
//! | `ChooseReplacement`    | `ChooseReplacementPromptMessage`                                                   |

use cantrip_engine::*;

use crate::handles::HandleSpace;
use crate::protocol::*;
use crate::view::*;

/// What a prompt may not say about an object that is gone: a source that has left and is no longer in the view is no
/// handle, and the client draws the ability from its text.
fn source_handle(game: &Game, handles: &mut HandleSpace, id: ObjectId) -> ViewHandle {
    let existing = handles.existing(id);
    if !existing.is_none() {
        existing
    } else if id.index() < game.state.objects.len() && live(&game.state, id) {
        handles.handle(id)
    } else {
        ViewHandle::NONE
    }
}

/// A replacement effect's source by name, for a seat that may hold no handle to it: one that has left - its last-known
/// name (CR 608.2h) - and was seen where it was. Nothing for an object in a zone the seat may not look into (a hand, a
/// library); a face-down one has no name (CR 708.2).
fn source_name(game: &Game, viewer: PlayerId, id: ObjectId) -> String {
    if id.index() >= game.state.objects.len() {
        return String::new();
    }
    let zone = game.state.obj(id).zone;
    if zone.is(ZoneKind::Gone) || crate::view::looks_into(&game.state, viewer, zone) { game.name(id).to_string() } else { String::new() }
}

fn target_message(handles: &mut HandleSpace, target: Target) -> Option<TargetMessage> {
    match target {
        Target::Player(p) => Some(TargetMessage::player(seat(p))),
        Target::Object(id) => Some(TargetMessage::object(handles.handle(id))),
        Target::Ability(serial) => Some(TargetMessage::object(handles.handle(ability_key(serial)))),
        Target::None => None,
    }
}

pub(crate) fn action_kind_view(kind: ActionKind) -> ActionKindView {
    match kind {
        ActionKind::PlayLand => ActionKindView::PlayLand,
        ActionKind::CastSpell => ActionKindView::CastSpell,
        ActionKind::ActivateAbility => ActionKindView::ActivateAbility,
        ActionKind::CancelCasting => ActionKindView::CancelCasting,
        ActionKind::PayCost => ActionKindView::PayCost,
        ActionKind::DeclineCost => ActionKindView::DeclineCost,
        ActionKind::AssignMana => ActionKindView::AssignMana,
        ActionKind::ConfirmCasting => ActionKindView::ConfirmCasting,
        ActionKind::IncreaseX => ActionKindView::IncreaseX,
        ActionKind::DecreaseX => ActionKindView::DecreaseX,
        ActionKind::TapToPay => ActionKindView::TapToPay,
        ActionKind::ExileToPay => ActionKindView::ExileToPay,
        ActionKind::TakeCompanion => ActionKindView::TakeCompanion,
    }
}

/// A cost as rules text, for a mana ability's row in a menu.
fn cost_text_of(cost: &Cost, name: &str) -> String {
    let mut parts = Vec::new();
    if cost.mana != ManaCost::ZERO {
        parts.push(cost.mana.to_string());
    }
    if cost.taps() {
        parts.push("{T}".to_string());
    }
    if cost.energy() > 0 {
        parts.push(format!("Pay {}", "{E}".repeat(cost.energy() as usize)));
    }
    if cost.life() > 0 {
        parts.push(format!("Pay {} life", cost.life()));
    }
    if cost.sacrifices_self() {
        parts.push(format!("Sacrifice {name}"));
    }
    for p in cost.parts.iter().filter(|p| p.rule.does.chooses_permanents()) {
        let does = p.rule.does;
        let verb = match does.chosen_verb() {
            "Return to hand" => "Return",
            verb => verb,
        };
        let what = if p.n == 1 { "a permanent".to_string() } else { format!("{} permanents", p.n) };
        parts.push(format!("{verb} {what}"));
    }
    if cost.discards_self() {
        parts.push("Discard".to_string());
    }
    let n = cost.parts.exiled_from_graveyard();
    if n > 0 {
        let s = if n == 1 { "" } else { "s" };
        let single = cost.parts.iter().any(|p| p.from_a_single_graveyard());
        parts.push(if single { format!("Exile {n} card{s} from a single graveyard") } else { format!("Exile {n} other card{s} from your graveyard") });
    }
    parts.join(", ")
}

/// What an option costs as data (`OptionCostView`): `mana`, the total it comes to, any {X} as none (CR 107.3); and how much
/// each other part of `parts` takes, added up. No judgment of whether it can be paid: that is the client's
/// (`Cantrip.Client.LooksPayable`).
fn cost_view(mana: &ManaCost, parts: &[Cost]) -> OptionCostView {
    let mut v = OptionCostView {
        generic: wire(mana.generic),
        colored: remaining_colored(mana),
        hybrid: remaining_hybrid(mana),
        colorless: wire(mana.symbols[Mana::C as usize]),
        snow: wire(mana.snow),
        ..OptionCostView::default()
    };
    // {2/W}: the least it may be paid with is one mana of its color (CR 107.4e).
    for (color, &n) in Color::ALL.iter().zip(&mana.twobrid) {
        for _ in 0..n {
            v.colored.push(color_view(*color));
        }
    }
    for cost in parts {
        v.tap |= cost.taps();
        for p in cost.parts.iter().filter(|p| p.rule.does.chooses_permanents() && !p.rule.does.tapped) {
            if p.rule.does.chosen_verb() == "Tap" { v.tap_permanents += wire(p.n) } else { v.permanents += wire(p.n) }
        }
        v.discards += wire(cost.parts.discards());
        v.exile_from_graveyard += wire(cost.parts.exiled_from_graveyard());
        v.exile_from_hand += wire(cost.parts.exiled_from_hand());
        v.energy += wire(cost.energy());
        // A loyalty cost of −X removes X, at least none (CR 107.3).
        let removed = match (cost.removes_counters(), cost.loyalty()) {
            (Some((kind, n)), _) => Some((kind, n)),
            (None, Some(LOYALTY_MINUS_X)) => Some((CounterKind::Loyalty, 0)),
            (None, Some(l)) if l < 0 => Some((CounterKind::Loyalty, u32::from(l.unsigned_abs()))),
            _ => None,
        };
        if let Some((kind, n)) = removed {
            v.counter = kind.name().to_string();
            v.counters += wire(n);
        }
    }
    v
}

/// Of the totals an action comes to with each candidate of its one target (`OptionCosts::each`), the least by mana value.
fn least_total(each: &[(ManaCost, u32)]) -> Option<ManaCost> {
    each.iter().map(|&(mana, _)| mana).min_by_key(ManaCost::mana_value)
}

/// An option of a prompt as the wire's: what it costs is the engine's (`option_costs`), asked of the prompt's one advice
/// copy (`Advice`), which every option of it shares.
fn option_message(advice: &Advice, handles: &mut HandleSpace, o: &ActionOption) -> ActionOptionMessage {
    let game = advice.game;
    let source = o.source.map(|s| handles.handle(s)).unwrap_or(ViewHandle::NONE);
    let mut m = ActionOptionMessage::new(action_kind_view(o.kind), source);
    m.ability_index = i32::from(o.index);
    m.snow = o.snow;
    m.pay_snow = o.pay_snow;
    m.rider = o.rider;
    m.source_was = crate::view::source_was(o.kinds);

    // A face-down permanent's special action that turns it face up (CR 116.2b): for its mana cost (CR 701.40b, 701.58b), or
    // for the morph or disguise cost it would have face up (CR 702.37e, 702.168d), that way's keyword line naming the cost.
    let mut turn_up_way = None;
    if o.kind == ActionKind::ActivateAbility
        && let Some(s) = o.source
        && let Some(by) = game.chars(s).abilities().nth(o.index as usize).and_then(|a| game.cards.turn_up(a))
    {
        m.kind = ActionKindView::TurnFaceUp;
        turn_up_way = game.turn_up_way(s, by);
    }
    // A Room's locked door is unlocked by paying its mana cost (CR 709.5e): its own kind, saying which door and what it costs.
    if o.kind == ActionKind::ActivateAbility
        && let Some(s) = o.source
        && let Some(a) = game.chars(s).abilities().nth(o.index as usize)
        && a.card == game.cards.intrinsic
        && matches!(a.index, intrinsic::UNLOCK_LEFT | intrinsic::UNLOCK_RIGHT)
    {
        let room = game.cards.get(game.chars(s).card);
        if let Some((left, right)) = room.split {
            let door = if a.index == intrinsic::UNLOCK_LEFT { left } else { right };
            m.kind = ActionKindView::UnlockDoor;
            m.cost_text = door.cost.to_string();
            m.cost = cost_view(&door.cost, &[]);
            m.spell_name = door.name.to_string();
        }
    }
    m.targets_required = wire(o.targets_required);
    m.targets_optional = o.targets_optional;
    m.color_choices = colors_view(o.color_choices);
    m.description = describe(game.cards, &game.state, &game.log, o).to_string();
    // Mana from a snow source says whether it pays a {S} symbol (CR 107.4h) or an ordinary one; any other pool mana keeps
    // its own description.
    if o.kind == ActionKind::AssignMana && (o.snow || o.pay_snow) && let Some(mana) = o.mana {
        m.description = format!("Pay {} with snow {{{}}}", if o.pay_snow { "{S}" } else { "an ordinary symbol" }, mana.symbol());
    }
    // Mana spent as though it were another type (CR 609.4b): the unit is still its own.
    if o.kind == ActionKind::AssignMana && let (Some(mana), Some(spent_as)) = (o.mana, o.spend_as) {
        let word = match spent_as { Mana::W => "white", Mana::U => "blue", Mana::B => "black", Mana::R => "red", Mana::G => "green", Mana::C => "colorless" };
        m.description = format!("Spend {{{}}} as though it were {word} mana", mana.symbol());
    }
    if m.kind == ActionKindView::UnlockDoor {
        m.description = format!("Unlock {} {}", m.spell_name, m.cost_text);
    }
    if let Some(way) = turn_up_way {
        m.description = format!("Turn face up: {}", way.text);
        m.cost_text = cost_text_of(&way.turn_up, "");
        m.has_x = way.turn_up.mana.x > 0;
        m.cost = cost_view(&way.turn_up.mana, &[way.turn_up]);
    }
    if let Some(mana) = o.mana {
        m.produces = vec![mana_view(mana)];
    }
    // What restricts the mana: of pool mana to assign, or of the mana a mana ability adds (CR 106.6).
    if let Some(restriction) = o.restriction {
        (m.filter, m.effect, m.spend_subtypes, m.spend_mana_value) = restriction_view(restriction);
        m.spend_card = crate::view::restriction_card(handles, game, restriction);
    }
    m.pays_nothing = o.pays_nothing;
    let candidates: Vec<TargetMessage> = o.target_candidates.iter().filter_map(|t| target_message(handles, *t)).collect();

    // A player's own ability or action (CR 605.1a, 611.2a; CR 116.2c): Channel's "pay 1 life", Guardian Angel's "pay {1}".
    // No object has it, so it names no card the page draws - the card that gave it may be in a graveyard, in exile, or gone
    // (a copy, CR 707.10a) - but the player, by the card that gave it (`granted_by`), with its cost and what it does.
    if o.kind == ActionKind::ActivateAbility
        && o.index >= PLAYER_SPECIAL_ACTION
        && let Some(src) = o.source
    {
        let asked = game.pending().map_or(game.state.turn.priority, |r| r.player);
        let name = game.cards.get(game.state.obj(src).card).name;
        m.source = ViewHandle::NONE;
        m.granted_by = name.to_string();
        if let Some((ability, about)) = players_own(game, asked, o.index)
            && let AbilityDef::Activated(d) = game.cards.ability(ability)
        {
            m.description = players_own_text(game, asked, ability, about);
            m.cost_text = cost_text_of(&d.cost, name);
            // The plot action a rule gives for the top card of the library costs that card's mana cost, changes included.
            let own = own_special_action_cost(advice, asked, o.index);
            if let Some(cost) = own {
                m.cost_text = cost.to_string();
            }
            m.cost = cost_view(&own.unwrap_or(d.cost.mana), &[d.cost]);
            m.life_cost = i32::try_from(option_costs(advice, asked, o).life).unwrap_or(i32::MAX);
            for mana in Mana::ALL.into_iter().filter(|_| o.mana.is_none()) {
                for _ in 0..d.adds.get(mana) {
                    m.produces.push(mana_view(mana));
                }
            }
        }
        m.target_candidates = candidates;
        return m;
    }

    let Some(src) = o.source else {
        m.target_candidates = candidates;
        return m;
    };
    let def = game.cards.get(game.state.obj(src).card);
    match o.kind {
        ActionKind::CastSpell => {
            // Cast as its Adventure or its Omen (CR 716.3, 721.3), it is that spell: its name, and its own mana cost.
            // Cast prototyped (CR 719.3b), it is its prototyped face: the card with the prototype's mana cost.
            let prototyped = if o.index == WAY_PROTOTYPE { prototyped_face(def) } else { None };
            m.cast_prototyped = prototyped.is_some();
            let inset = def.inset_face(o.index).or(prototyped);
            // A cast another object makes possible names the face it casts (a Room's door, an Adventure): its name and its cost.
            // So does a cast for an alternative cost another object gives (CR 118.9: Dracogenesis), of a face it casts.
            let granted_face = (o.granted_by.is_some() || o.paid_by.is_some())
                .then(|| cast_face_of(game, src, o.index))
                .filter(|&face| !std::ptr::eq(face, def));
            if let Some(face) = granted_face.or(inset) {
                m.spell_name = face.name.to_string();
            }
            if let Some(face) = inset {
                m.cost_text = face.cost.to_string();
            }
            // A cast a permanent grants (CR 604, 118.9) says what it costs, which the way's text need not: Iroh's flashback
            // "equal to that card's mana cost", Underworld Breach's escape. A face it casts shows it as its cost; the card
            // itself, beside the way's text, unless that text already names a cost ("Flashback {1}").
            // Whoever is asked casts it: a card in an opponent's exile cast under a permission is not its owner's cast.
            let asked = game.pending().map_or(game.state.turn.priority, |r| r.player);
            // What it costs, as the cast reckons it (`option_costs`): the cost of the way it is cast by, the totals the cost
            // changes make, the life it pays.
            let costs = option_costs(advice, asked, o);
            let total = costs.total.map(|(total, _)| total).unwrap_or(costs.base);
            // A way that casts without paying the mana cost (CR 118.9), whose X is 0 (CR 107.3b), is marked so,
            // and its row says what it comes to with the cost changes in play before any target ({0}, or {1} under Thalia).
            let granted = costs.paid.filter(|_| o.paid_by.is_none()).map(|way| (way, total));
            // An alternative cost a static ability gives (CR 118.9): "without paying its mana cost" (Omniscience, Dracogenesis) is
            // marked so; one in mana ({W}{U}{B}{R}{G} rather than the mana cost) is its cost. Either says what it comes to.
            let alternative = costs.paid.filter(|_| o.paid_by.is_some()).map(|paid| (paid, total));
            if let Some((cost, _)) = granted {
                let text = cost_text_of(&cost, def.name);
                if granted_face.is_some() {
                    m.cost_text = text;
                } else if !text.is_empty() && !m.description.contains('{') {
                    m.description = if m.description.is_empty() { text } else { format!("{} {text}", m.description) };
                }
            }
            let cost = if let Some((paid, total)) = alternative {
                // Rooftop Storm's {0} is nothing paid as well; a face whose own cost is {0} is cast the same either way. Energy
                // paid instead (Primal Prayers' {E}) is a cost, so no cast for nothing: the row's words say it.
                let face = granted_face.unwrap_or(def);
                m.without_paying_mana_cost =
                    paid.energy() == 0 && paid.mana == ManaCost::ZERO && (face.cost != ManaCost::ZERO || !face.has_cost);
                m.cost_text = total.to_string();
                paid.mana
            } else if let Some((way, total)) = granted {
                let face = granted_face.unwrap_or(def);
                m.without_paying_mana_cost = way.mana == ManaCost::ZERO && (face.cost != ManaCost::ZERO || !face.has_cost);
                if m.without_paying_mana_cost {
                    m.cost_text = total.to_string();
                }
                way.mana
            } else if let Some(face) = granted_face.or(inset) {
                face.cost
            } else if o.index == 0 {
                def.cost
            } else {
                def.ways.get(o.index as usize - 1).map_or(def.cost, |w| w.cost.mana)
            };
            m.has_x = cost.x > 0;
            // Cast face down by morph or disguise (CR 702.37c, 702.168b): for {3}, as a 2/2 face-down creature spell its row
            // says it is, beside the way's keyword line in `description`.
            if o.index > 0 && def.ways.get(o.index as usize - 1).is_some_and(|w| w.kind.face_down()) && granted.is_none() && alternative.is_none() {
                m.cast_face_down = true;
                m.cost_text = cost.to_string();
            }
            // A way whose cost returns tapped permanents, chosen once the mana is paid (web-slinging, CR 702.188a, 601.2g-h).
            let way = match granted {
                Some((way, _)) => Some(way),
                None if granted_face.or(inset).is_none() && o.index > 0 => def.ways.get(o.index as usize - 1).map(|w| w.cost),
                None => None,
            };
            m.tapped_after_mana = way.is_some_and(|c| c.parts.iter().any(|p| p.rule.does.chooses_permanents() && p.rule.does.tapped));
            // What it costs as data, for the client's own look: the least total, the parts of the cost it is cast for (an
            // alternative cost another object gives, a granted way, its own way) and of its additional cost (CR 601.2f).
            let parts: Vec<Cost> = alternative.map(|(paid, _)| paid).or(way).into_iter().chain(def.additional_cost).collect();
            let least = if costs.for_life.is_some() { ManaCost::ZERO } else { least_total(&costs.each).unwrap_or(total) };
            m.cost = cost_view(&least, &parts);
            // Paid in life rather than its mana cost (CR 118.9, 119.4: Inside Information, Bolas's Citadel): the life is the
            // cost the row shows, and no mana cost, which is not paid; an X in it is 0 (CR 107.3).
            let for_life = costs.for_life;
            if let Some(life) = for_life {
                m.cost_text = format!("for {life} life");
                m.has_x = false;
            }
            // The life the cast costs, as the engine knows it before it is announced: that life, the way's (Snuff Out's), its
            // additional cost's (Fumarole's) and what the cost changes add (Terror of the Peaks's).
            m.life_cost = i32::try_from(costs.life).unwrap_or(i32::MAX);
            // A cost that depends on the target it is cast with (CR 601.2c, 601.2f): the row says what the cast costs with
            // each candidate, where that is not what it costs otherwise - mana, and the whole of the life it pays, its own with
            // what a change adds (CR 118.8).
            let by_target = !costs.each.is_empty();
            if by_target {
                let each = costs_by_target(game, &o.target_candidates, &costs.each);
                m.description = if m.description.is_empty() { format!("costs {each}") } else { format!("{} (costs {each})", m.description) };
            }
            // A total the cost changes in play make other than the cost it is cast for (CR 601.2f: Thalia's tax, Helm of
            // Awakening's discount, Trinisphere's three): the row says it, so the cast says what it costs before it is paid.
            // One for a cost another object gives is its cost text, above.
            if !by_target
                && for_life.is_none()
                && costs.paid.is_none()
                && let Some((total, life)) = costs.total
                && (total != costs.base || life > costs.own_life)
            {
                let total = if life > 0 { format!("{total} and {life} life") } else { total.to_string() };
                m.description = if m.description.is_empty() { format!("costs {total}") } else { format!("{} (costs {total})", m.description) };
            }
            m.target_candidates = candidates;
        }
        ActionKind::ActivateAbility => {
            let ability_ref = game.chars(src).abilities().nth(o.index as usize);
            let ability = ability_ref.map(|a| game.cards.ability(a));
            if let Some(AbilityDef::Activated(d)) = ability {
                // The ability in the words its text has now, as the activation reads it (CR 612.1): its card's, changed, or, where
                // an effect gave it its object, the giving text's and not the object's (CR 612.3). Its own card's names are no
                // words of it.
                let words = game.ability_words(src, o.index as usize);
                if !words.is_printed()
                    && let (Some(a), Some(rest)) = (ability_ref, m.description.strip_prefix(d.text))
                {
                    m.description = crate::text::changed_text(d.text, game.cards.get(a.card), game.cards, words) + rest;
                }
                // What it costs, as the activation reckons it (`option_costs`): the life it pays as known before it is
                // announced - its own, none for an alternative cost paid rather than its whole cost (CR 118.9, 602.2b), a morph
                // cost's for turning it face up, and what the cost changes add (War Room's, CR 118.8, 601.2f) - and the totals
                // those changes make.
                let asked = game.pending().map_or(game.state.turn.priority, |r| r.player);
                let costs = option_costs(advice, asked, o);
                let life = costs.life;
                m.life_cost = i32::try_from(life).unwrap_or(i32::MAX);
                // What it costs as data, for the client's own look: the least total, and the parts of the cost it is activated
                // for - its own, or an alternative cost another permanent gives (CR 118.9, 602.2b). A face-down permanent's turn
                // and a door's unlocking said theirs above.
                if m.kind == ActionKindView::ActivateAbility {
                    let least = least_total(&costs.each).or(costs.total.map(|(total, _)| total)).unwrap_or(costs.base);
                    let parts = if o.paid_by.is_some() { costs.paid } else { Some(d.cost) };
                    m.cost = cost_view(&least, parts.as_slice());
                }
                // A cost that returns tapped permanents, chosen once the mana is paid (CR 602.2b, 601.2g-h: Urban Retreat).
                m.tapped_after_mana = !d.is_mana_ability() && d.cost.parts.iter().any(|p| p.rule.does.chooses_permanents() && p.rule.does.tapped);
                // A special action whose cost a static ability changes (CR 116.2k, 118.7: "plotting cards from your hand costs
                // {2} less"): the row says what it costs now, which its printed text does not.
                if d.special_action
                    && let Some(cost) = special_action_costs(advice, game.state.obj(src).controller, src, o.index)
                {
                    m.description = format!("{} (costs {cost})", m.description);
                    if m.kind == ActionKindView::ActivateAbility {
                        m.cost = cost_view(&cost, &[d.cost]);
                    }
                }
                // A changed total for an ability whose cost no target decides (CR 601.2f by way of 602.2b), told apart from the
                // cost it starts from: the ability's mana cost, or for an activation for an alternative cost another permanent
                // gives (`paid_by`), that cost, paid rather than its whole cost (CR 118.9, 602.2b). Mana abilities below also
                // expose the payable cost and any life it adds, and annotate their row once.
                if !d.special_action && !d.is_mana_ability() {
                    if let Some((total, life)) = costs.total
                        && (total != costs.base || life > costs.own_life)
                    {
                        let total = if life > 0 { format!("{total} and {life} life") } else { total.to_string() };
                        m.description = if m.description.is_empty() { format!("costs {total}") } else { format!("{} (costs {total})", m.description) };
                    }
                }
                if d.is_mana_ability() {
                    // What it adds as the replacement effects on a tap for mana leave it (CR 106.12b), where any would change
                    // it and the row can say it; else what it lists.
                    let player = game.state.obj(src).controller;
                    let yields = replaced_mana_yields(advice, player, src, o.index);
                    let replaced = yields.as_deref().and_then(row_yield);
                    let bundles = match d.mana_capability {
                        Some(ManaCapability::FiniteBundles(bundles, _)) => Some(yields.as_ref().map_or_else(
                            || bundles.to_vec(), |y| y.iter().flat_map(|(_, pools)| pools.iter().copied()).collect())),
                        _ => None,
                    };
                    let (fixed, any) = if let Some(bundles) = &bundles {
                        (ManaPool(std::array::from_fn(|m| bundles.iter().map(|p| p.0[m]).min().unwrap_or(0))), 0)
                    } else { replaced.unwrap_or((d.adds, u32::from(d.adds_any.max(1)))) };
                    if let Some(bundles) = &bundles {
                        m.produces_alternatives = bundles.iter().map(|pool| {
                            let mut mana = Vec::new();
                            for kind in Mana::ALL {
                                for _ in 0..pool.get(kind) { mana.push(mana_view(kind)); }
                            }
                            mana
                        }).collect();
                        let text: Vec<String> = bundles.iter().map(|pool| {
                            let mut text = String::new();
                            for mana in Mana::ALL {
                                for _ in 0..pool.get(mana) { text.push_str(&format!("{{{}}}", mana.symbol())); }
                            }
                            if text.is_empty() { text.push_str("no mana"); }
                            text
                        }).collect();
                        m.description = format!("{} (can add {} now)", m.description, text.join(" or "));
                    }
                    // The printed ability remains the description; say separately when the current yield differs from
                    // it, so a replacement effect or variable mana ability does not leave that text misleading.
                    if bundles.is_none() && replaced.is_some() && (fixed != d.adds || (!o.color_choices.is_empty() && any != u32::from(d.adds_any.max(1)))) {
                        let mut now = String::new();
                        for mana in Mana::ALL {
                            for _ in 0..fixed.get(mana) {
                                now.push_str(&format!("{{{}}}", mana.symbol()));
                            }
                        }
                        if !o.color_choices.is_empty() && any > 0 {
                            if !now.is_empty() { now.push_str(" and "); }
                            now.push_str(&format!("{any} of the chosen color"));
                        }
                        if now.is_empty() { now.push_str("no mana"); }
                        // Affected players may choose the order of replacement effects, so row_yield chooses one
                        // achievable outcome rather than promising it is the only one.
                        m.description = format!("{} (can add {now} now)", m.description);
                    }
                    for mana in Mana::ALL {
                        for _ in 0..fixed.get(mana) {
                            m.produces.push(mana_view(mana));
                        }
                    }
                    if !o.color_choices.is_empty() {
                        m.produces_of_any_one_color = wire(any);
                    }
                    let mut cost = d.cost.without_life().plus_life(life);
                    // A mana ability has no alternative cost (`activated_options` offers none for one).
                    if let Some((total, whole_life)) = costs.total {
                        cost.mana = total;
                        if cost.mana != d.cost.mana || whole_life > costs.own_life {
                            let total = if cost.life() > 0 { format!("{total} and {} life", cost.life()) } else { total.to_string() };
                            m.description = format!("{} (costs {total})", m.description);
                        }
                    }
                    m.cost_text = cost_text_of(&cost, def.name);
                    // A mana ability's sacrifice comes with the activation: the engine takes it as a target.
                    if d.cost.parts.chosen_permanents().is_some_and(|p| p.n == 1) && o.targets_required > 0 {
                        m.sacrifice_candidates = candidates.iter().map(|t| t.object).collect();
                        m.targets_required = 0;
                        return m;
                    }
                } else if !costs.each.is_empty() {
                    // A cost that depends on the target it is announced with (CR 601.2c, 601.2f, 602.2b): the row says what
                    // the activation costs with each candidate - its mana, and the whole of the life it pays - where that is not
                    // the cost it starts from.
                    m.description = format!("{} (costs {})", m.description, costs_by_target(game, &o.target_candidates, &costs.each));
                }
            }
            m.target_candidates = candidates;
        }
        // {3} (CR 702.139a).
        ActionKind::TakeCompanion => {
            m.cost = OptionCostView { generic: 3, ..OptionCostView::default() };
            m.target_candidates = candidates;
        }
        ActionKind::TapToPay | ActionKind::ExileToPay => {
            m.alternative = i32::from(o.index);
            m.pays_up_to = if o.index == PAY_CONVOKE { 0 } else { i32::MAX };
            m.target_candidates = candidates;
        }
        _ => m.target_candidates = candidates,
    }
    m
}

/// The action of `player`'s own an option numbered `index` takes (`PLAYER_SPECIAL_ACTION + n`): the nth of their own special
/// actions, and what it is about (an action's "that permanent or player").
pub(crate) fn players_own(game: &Game, player: PlayerId, index: u8) -> Option<(AbilityRef, Target)> {
    if !(PLAYER_SPECIAL_ACTION..PLAYER_SPECIAL_ACTION_END).contains(&index) {
        return None;
    }
    let own = own_special_actions(game, &game.cards, player);
    let action = own.get(usize::from(index - PLAYER_SPECIAL_ACTION))?;
    Some((action.ability, action.about))
}

/// How a player's own ability or action reads, for `viewer`: its words, and what it is about where it is about something -
/// Guardian Angel's "that permanent or player" is the one its spell targeted, which the words alone do not say: "(on
/// Kraken Hatchling)", "(on you)".
pub(crate) fn players_own_text(game: &Game, viewer: PlayerId, ability: AbilityRef, about: Target) -> String {
    let text = game.cards.ability(ability).text();
    let on = match about {
        Target::Object(id) => game.name(id).to_string(),
        Target::Player(p) if p == viewer => "you".to_string(),
        Target::Player(_) if game.state.players.len() == 2 => "your opponent".to_string(),
        Target::Player(p) => format!("the player in seat {}", crate::view::seat(p)),
        _ => return text.to_string(),
    };
    format!("{} (on {on}).", text.trim_end_matches('.'))
}

/// What a mana ability's row says it adds where replacement effects change what a tap for mana produces
/// (`replaced_mana_yields`): its fixed mana, and how many of the type its activation names. Of several outcomes, the order
/// that leaves the most mana, which the player orders the effects for as the tap resolves (CR 616.1). None where the row
/// can't say it: the outcome of a type named is not that many of the type named and the same fixed mana for every type.
/// A replacement can also leave the same fixed mana regardless of the chosen type (Damping Sphere, Contamination).
fn row_yield(yields: &[(Option<Mana>, Vec<ManaPool>)]) -> Option<(ManaPool, u32)> {
    let best = |outcomes: &[ManaPool]| outcomes.iter().copied().fold(None::<ManaPool>, |b, o| match b {
        Some(b) if b.total() >= o.total() => Some(b),
        _ => Some(o),
    });
    let outcomes: Vec<(Option<Mana>, ManaPool)> = yields.iter().map(|(c, o)| best(o).map(|o| (*c, o))).collect::<Option<_>>()?;
    match outcomes.as_slice() {
        [] => None,
        [(None, o)] => Some((*o, 0)),
        [(Some(_), o)] => Some((*o, 0)),
        several => {
            if several.iter().all(|(c, o)| c.is_some() && *o == several[0].1) {
                return Some((several[0].1, 0));
            }
            let fixed = ManaPool(std::array::from_fn(|m| several.iter().map(|(_, o)| o.0[m]).min().unwrap_or(0)));
            let mut k = None;
            for (c, o) in several {
                let c = (*c)?;
                let rest: Vec<(usize, u32)> = (0..6).map(|m| (m, o.0[m] - fixed.0[m])).filter(|&(_, n)| n > 0).collect();
                match rest.as_slice() {
                    [(m, n)] if *m == c as usize && k.is_none_or(|k| k == *n) => k = Some(*n),
                    _ => return None,
                }
            }
            k.map(|k| (fixed, k))
        }
    }
}

/// What an action costs with each candidate target, for its menu row: "{1} targeting Dwarven Mauler, {4} targeting
/// Ornithopter".
fn costs_by_target(game: &Game, candidates: &[Target], costs: &[(ManaCost, u32)]) -> String {
    let each: Vec<String> = candidates
        .iter()
        .zip(costs)
        .map(|(t, &(cost, life))| {
            let cost = if life > 0 { format!("{cost} and {life} life") } else { cost.to_string() };
            match t.object() {
                Some(id) => format!("{cost} targeting {}", game.name(id)),
                None => format!("{cost} targeting a player"),
            }
        })
        .collect();
    each.join(", ")
}

fn options_messages(advice: &Advice, handles: &mut HandleSpace, options: &[ActionOption]) -> Vec<ActionOptionMessage> {
    options
        .iter()
        .enumerate()
        .map(|(i, o)| ActionOptionMessage { option_id: i as i32 + 1, ..option_message(advice, handles, o) })
        .collect()
}

fn remaining_colored(cost: &ManaCost) -> Vec<ColorView> {
    let mut out = Vec::new();
    for color in Color::ALL {
        for _ in 0..cost.symbols[color.mana() as usize] {
            out.push(color_view(color));
        }
    }
    out
}

/// The types of mana that may pay X (`XMana::types`), as the client names them.
fn x_mana_view(x_mana: XMana) -> Vec<ManaTypeView> {
    Mana::ALL.into_iter().zip(ManaTypeView::ALL).filter(|&(m, _)| x_mana.may_pay(m)).map(|(_, v)| v).collect()
}

fn remaining_hybrid(cost: &ManaCost) -> Vec<HybridSymbolView> {
    let mut out = Vec::new();
    for (a, b) in cost.hybrid.iter() {
        out.push(HybridSymbolView { colors: [a, b].iter().filter_map(|m| m.color()).map(color_view).collect(), life_cost: 0 });
    }
    for (i, &n) in cost.phyrexian.iter().enumerate() {
        for _ in 0..n {
            out.push(HybridSymbolView { colors: vec![color_view(Color::ALL[i])], life_cost: 2 });
        }
    }
    // A hybrid Phyrexian symbol: either of its colors, or 2 life (CR 107.4f).
    for (&(a, b), &n) in HYBRID_PHYREXIAN.iter().zip(&cost.hybrid_phyrexian) {
        for _ in 0..n {
            out.push(HybridSymbolView { colors: vec![color_view(a), color_view(b)], life_cost: 2 });
        }
    }
    out
}

fn purpose_view(purpose: Purpose, opening: bool) -> CardChoicePurposeView {
    use CardChoicePurposeView as V;
    match purpose {
        Purpose::Band => V::Band,
        Purpose::Enlist => V::Enlist,
        Purpose::Discard => {
            if opening {
                V::PutOnBottom
            } else {
                V::Discard
            }
        }
        Purpose::TakeFromHand => V::Discard,
        Purpose::Sacrifice | Purpose::SacrificeCost => V::Sacrifice,
        Purpose::ReturnToHand => V::ReturnToHand,
        Purpose::PutOnLibrary | Purpose::PutOnTop => V::PutOnTop,
        Purpose::PutOntoBattlefield => V::PutOntoBattlefield,
        Purpose::KeepLegend => V::KeepLegend,
        Purpose::Exile => V::Exile,
        Purpose::Untap => V::Untap,
        Purpose::Tap => V::Tap,
        Purpose::ExileToPay => V::ExileToPay,
        Purpose::Keep => V::Keep,
        Purpose::PutIntoHand => V::PutIntoHand,
        Purpose::Cast => V::Cast,
        Purpose::CastFree => V::CastFree,
        Purpose::CastCopyFree => V::CastCopyFree,
        Purpose::CastCopyFreeWithin(_) => V::CastCopyFreeWithin,
        Purpose::TapToPay => V::TapToPay,
        Purpose::OrderSimultaneous => V::OrderSimultaneous,
        Purpose::Destroy => V::Destroy,
        Purpose::Vote => V::Vote,
        Purpose::PutIntoGraveyard => V::PutIntoGraveyard,
        Purpose::Play => V::Play,
        Purpose::Splice => V::Splice,
        Purpose::PutOnBottom => V::PutOnBottom,
        Purpose::Attach => V::Attach,
        Purpose::Encode => V::Encode,
        Purpose::Behold => V::Behold,
        Purpose::Craft => V::Craft,
        Purpose::ChooseAsEnters => V::ChooseAsEnters,
        Purpose::Choose => V::Choose,
        Purpose::Pair => V::Pair,
        Purpose::Blight => V::Blight,
        Purpose::TapToReduce => V::TapToReduce,
        Purpose::Reveal => V::Reveal,
        Purpose::Plot => V::Plot,
        Purpose::PutCounters(..) => V::PutCounters,
        Purpose::PreventDamageFrom(_) => V::PreventDamageFrom,
        Purpose::PayLifeOrPutOnTop(_) => V::PayLifeOrPutOnTop,
        Purpose::SeparatePiles
        | Purpose::SeparateFaceDown
        | Purpose::ChoosePile
        | Purpose::CopyAsEnters
        | Purpose::CopyWhich
        | Purpose::Targets
        | Purpose::ChangeTargetTo
        | Purpose::EnterAttacking
        | Purpose::ReselectAttackTarget
        | Purpose::Color
        | Purpose::Optional
        | Purpose::Ask(_)
        | Purpose::AskDamage(..)
        | Purpose::AskMove(..)
        | Purpose::EndTurn
        | Purpose::RevealForMiracle(_)
        | Purpose::CastForMiracleCost(_)
        | Purpose::PromiseGift(_)
        | Purpose::Assist
        | Purpose::CastTransformedFree
        | Purpose::CastForMadness
        | Purpose::CastFoundOrHand
        | Purpose::CastOrBottom
        | Purpose::AlternativeCost => V::Keep,
    }
}

/// The costs a spell's card may ask a keyword action for: its optional cost, its additional cost, and each of its choices.
fn costs_of(game: &Game, source: ObjectId) -> Vec<Cost> {
    let def = game.cards.get(game.state.obj(source).card);
    def.optional_cost.map(|o| o.cost).into_iter().chain(def.additional_cost).chain(def.additional_choice.iter().map(|c| c.cost)).collect()
}

/// Whether the X being announced for `source` is paid in life ("Pay X life", CR 107.3, 119.4): its spell's costs, or the
/// ability being activated (CR 602.2b).
fn x_paid_in_life(game: &Game, source: ObjectId) -> bool {
    match game.activation_under_way() {
        Some(a) if a.source == source => game.activated_ability(a.ability).is_some_and(|d| d.cost.pays_x_life()),
        _ => costs_of(game, source).iter().any(|c| c.pays_x_life()),
    }
}

/// "Behold" or "Blight" for an additional cost that is that keyword action, else nothing.
fn cost_kind(game: &Game, source: ObjectId) -> &'static str {
    let costs = costs_of(game, source);
    if costs.iter().any(|c| c.beholds().is_some()) {
        "Behold"
    } else if costs.iter().any(|c| c.blights() > 0) {
        "Blight"
    } else {
        ""
    }
}

/// The quality a spell's behold cost names ("Dragon").
fn beheld_quality(game: &Game, source: ObjectId) -> &'static str {
    costs_of(game, source).iter().find_map(|c| c.beholds().map(|part| part.called)).unwrap_or("")
}

/// Where a payment with assist stands (CR 702.132a), as the prompt names it: empty for any other payment.
fn assist_step_view(step: AssistStep) -> &'static str {
    match step {
        AssistStep::None => "",
        AssistStep::HelperActivates => "HelperActivates",
        AssistStep::CasterActivates => "CasterActivates",
        AssistStep::HelperAnnounces => "HelperAnnounces",
        AssistStep::HelperPays => "HelperPays",
        AssistStep::CasterPays => "CasterPays",
    }
}

/// How much mana players other than `player` have spent on the spell `spell` as it is cast: what the player who assisted
/// with it paid (CR 702.132a), for the caster's payment to show.
fn assisted_mana(game: &Game, spell: ObjectId, player: PlayerId) -> i32 {
    let paid: u32 = game
        .log
        .iter()
        .rev()
        .filter_map(|r| match r.event {
            Event::ManaSpent { player: p, on, cast: true, mana, .. } if on == spell && p != player => Some(mana.total()),
            _ => None,
        })
        .sum();
    i32::try_from(paid).unwrap_or(i32::MAX)
}

/// The verb of a "you may" and its amount (`CastDuringResolution` with an amount of 1 is a cast without paying).
fn may_verb(purpose: Purpose) -> (String, i32) {
    let verb = match purpose {
        Purpose::Cast => "CastDuringResolution",
        Purpose::CastFree => return ("CastDuringResolution".into(), 1),
        Purpose::CastCopyFree | Purpose::CastCopyFreeWithin(_) => "CastCopyWithoutPaying",
        Purpose::CastTransformedFree => "CastTransformed",
        Purpose::CastForMadness => "CastForMadnessCost",
        Purpose::CastFoundOrHand => "CastFoundOrPutIntoHand",
        Purpose::CastOrBottom => "CastWithoutPaying",
        Purpose::CastForMiracleCost(_) => "CastForMiracleCost",
        Purpose::PromiseGift(gift) => match gift {
            Gift::Food => "PromiseGiftFood",
            Gift::Card => "PromiseGiftCard",
            Gift::TappedFish => "PromiseGiftTappedFish",
            Gift::ExtraTurn => "PromiseGiftExtraTurn",
            Gift::Treasure => "PromiseGiftTreasure",
            Gift::Octopus => "PromiseGiftOctopus",
        },
        Purpose::CopyAsEnters => "CopyAsEnters",
        other => return (format!("{other:?}"), 0),
    };
    (verb.into(), 0)
}

/// The modal spell or ability whose modes `modes` are the labels of.
fn modal_of(game: &Game, modes: &[Label]) -> Option<&'static ModalDef> {
    let Some(Label::Mode(ability, _)) = modes.first() else { return None };
    game.cards.modal_of(*ability)
}

/// What a choice of modes says beyond its heading, and whether choosing more of them than the fewest costs something: a
/// modal's extra modes cost their escalate cost or their own cost (spree, CR 702.172a), the faces of a card are not modes
/// at all, and the labels of a pile or a plain choice are chosen without a target.
/// What a target holds, in words: an object's name, or the seat of a player.
fn target_words(game: &Game, target: Target) -> String {
    match target {
        Target::Object(id) => game.name(id).to_string(),
        Target::Player(p) => format!("Player {}", seat(p)),
        _ => String::new(),
    }
}

/// The question of where a mutating creature spell merges (CR 702.140c), naming the creature it merges with: its name, or for one
/// with none (CR 708.2a) "the face-down creature" ("the nameless creature" if it is not face down), or "the creature" when the
/// spell's target cannot be found.
fn mutate_heading(game: &Game, source: ObjectId, target: Option<ObjectId>) -> String {
    let creature = match target {
        Some(id) if !game.name(id).is_empty() => game.name(id).to_string(),
        Some(id) if game.obj(id).face_down => "the face-down creature".into(),
        Some(_) => "the nameless creature".into(),
        None => "the creature".into(),
    };
    let spell = game.name(source);
    format!("Merge {spell} on top of or under {creature}: on top, the merged creature has {spell}'s characteristics; under, it keeps {creature}'s; either way it has the abilities of all its cards")
}

fn modes_detail(game: &Game, modes: &[Label], faces: bool) -> (String, bool) {
    if faces && modes.iter().any(|l| matches!(l, Label::Fused(_))) {
        return ("Only the face you choose is cast, with its own cost and mana value; fused, both halves are, for both costs".into(), false);
    }
    // Face up for that face's own cost, or face down for {3}, with no mana cost and so no mana value (CR 702.37c, 702.168b,
    // 708.2a, 202.3a); a land can only be played, or cast face down.
    if faces && modes.iter().any(|l| matches!(l, Label::Way(..))) {
        return if modes.iter().any(|l| matches!(l, Label::Face(face) if game.cards.get(*face).is(CardType::Land))) {
            ("Face up, a land is the land play and a spell is cast for its own cost; face down, it is cast for {3} and its mana value is 0".into(), false)
        } else {
            ("Face up, it is cast for its own cost; face down, it is cast for {3} and its mana value is 0".into(), false)
        };
    }
    // The card as an Aura spell with enchant creature, for its bestow cost (CR 702.103a-b).
    if faces && modes.iter().any(|l| matches!(l, Label::Bestow(_))) {
        return ("As itself, or bestowed: for its bestow cost, as an Aura spell that targets a creature".into(), false);
    }
    // A face that is a land is played (Word of Command's "the player plays that card", CR 305.1, 712.9).
    if faces && modes.iter().any(|l| matches!(l, Label::Face(face) if game.cards.get(*face).is(CardType::Land))) {
        return ("Only the face you choose is played: a land face as the land play, a spell face cast with its own cost".into(), false);
    }
    if faces {
        return ("Only the face you choose is cast, with its own cost and mana value".into(), false);
    }
    // More than one permission lets the spell be cast now (CR 601.3), and only its own has the permanent sacrificed.
    if matches!(modes.first(), Some(Label::CastPermission { .. })) {
        return ("More than one permission lets you cast it now; the one you cast it by decides whether it is sacrificed".into(), false);
    }
    // "Sacrifice an artifact or discard a nonland card" in an ability's cost (CR 602.2b, 601.2b): one of them is paid as it is
    // activated, with the rest of its cost.
    if matches!(modes.first(), Some(Label::AbilityExtra(..))) {
        return ("Paid as you activate it, with the rest of its cost".into(), false);
    }
    // The Phyrexian symbols paid with life (CR 107.4f): what is not chosen is paid with mana - a hybrid one's with mana of
    // either of its colors.
    if let Some(first) = modes.first()
        && modes.iter().all(|l| matches!(l, Label::PayLife(_) | Label::PayLifeHybrid(..)))
    {
        return match first {
            Label::PayLife(color) if modes.iter().all(|l| l == first) => (format!("Each one not chosen is paid with {{{}}}", color.symbol()), false),
            Label::PayLifeHybrid(a, b) if modes.iter().all(|l| l == first) => {
                (format!("Each one not chosen is paid with {{{}}} or {{{}}}", a.symbol(), b.symbol()), false)
            }
            _ if modes.iter().all(|l| matches!(l, Label::PayLife(_))) => ("Each one not chosen is paid with mana of its color".into(), false),
            _ => ("Each one not chosen is paid with mana of its color, a hybrid one with mana of either of its colors".into(), false),
        };
    }
    // The symbols paid with life rather than mana, as a static ability lets the payer (CR 601.2h: K'rrik's): what is not
    // chosen is paid with mana - a hybrid one's with mana of either of its halves.
    if let Some(first) = modes.first()
        && modes.iter().all(|l| matches!(l, Label::PayLifeFor(..)))
    {
        return match *first {
            Label::PayLifeFor(a, b, _) if modes.iter().all(|l| matches!(l, Label::PayLifeFor(x, y, _) if (*x, *y) == (a, b))) => {
                if a == b {
                    (format!("Each one not chosen is paid with {{{}}}", a.symbol()), false)
                } else {
                    (format!("Each one not chosen is paid with {{{}}} or {{{}}}", a.symbol(), b.symbol()), false)
                }
            }
            _ => ("Each one not chosen is paid with mana".into(), false),
        };
    }
    match modal_of(game, modes) {
        Some(modal) => {
            if let Some(escalate) = modal.escalate {
                (format!("Each mode past the first costs {}", cost_text_of(&escalate, "")), true)
            } else if modal.modes.iter().any(|m| m.cost.mana_value() > 0) {
                ("Each mode adds the cost shown with it".into(), true)
            } else {
                (String::new(), false)
            }
        }
        None if modes.iter().all(|l| matches!(l, Label::Counter(_) | Label::Card(..) | Label::Option(..) | Label::WordedCard(..) | Label::WordedOption(..) | Label::Name(_) | Label::Pile { .. } | Label::FaceUpPile { .. } | Label::FaceDownPile { .. })) => ("Chosen, not targeted".into(), false),
        None => (String::new(), false),
    }
}

/// A miracle cost as words: its symbols, or that it can't be paid (CR 118.6).
fn cost_words(cost: Option<ManaCost>) -> String {
    cost.map_or_else(|| "(unpayable: it has no mana cost)".to_string(), |c| c.to_string())
}

/// What a miracle ability costs, in words, from the card table alone (the card being drawn is no object yet when it is
/// asked about), reduced as its grant says: a split card's for each half it may be cast as, since a granted cost may be
/// read off the half (CR 709.3a), and what of a reduction is left to come off X (CR 118.7a).
fn miracle_cost_words(game: &Game, miracle: MiracleOf) -> String {
    let words = |face: CardId| match miracle_cost_and_x_less(game, miracle, face) {
        Some((cost, x_less)) if x_less > 0 => format!("{cost} (X less {x_less})"),
        cost => cost_words(cost.map(|(c, _)| c)),
    };
    match game.cards.get(miracle.card).split {
        Some((left, right)) if !miracle.is_own() => {
            [left, right].iter().map(|half| format!("{} {}", half.name, words(game.cards.id_of(half)))).collect::<Vec<_>>().join(" or ")
        }
        _ => words(miracle.card),
    }
}

/// One miracle ability of a card, for the choice of which to reveal it with (CR 702.94a, 607.5): its cost and whose it is.
fn miracle_label(game: &Game, miracle: MiracleOf) -> String {
    let cost = miracle_cost_words(game, miracle);
    if miracle.is_own() { format!("Miracle {cost}, its own") } else { format!("Miracle {cost}, from {}", game.cards.get(miracle.granter).name) }
}

/// A miracle ability as the questions about it word it: "miracle {2}", and who gave it, if not the card itself.
fn miracle_words(game: &Game, miracle: MiracleOf) -> (String, String) {
    let cost = format!("miracle {}", miracle_cost_words(game, miracle));
    let from = if miracle.is_own() { String::new() } else { format!("{} gives it {cost}", game.cards.get(miracle.granter).name) };
    (cost, from)
}

/// Miracle's two questions (CR 702.94a), worded with the cost: whether to reveal the card being drawn, and, as the linked
/// ability resolves, whether to cast it for the cost of the miracle ability it was revealed with. A cost a permanent gave
/// is not on the card's face, so the question says where it comes from.
fn miracle_prompt(game: &Game, player: i32, handle: ViewHandle, purpose: Purpose) -> MayPrompt {
    let seen = "Every player sees it from now on, even if you then decide not to cast it";
    let (verb, question, detail, yes, no, no_default) = match purpose {
        Purpose::RevealForMiracle(Some(one)) => {
            let (cost, from) = miracle_words(game, one);
            let detail = if from.is_empty() { seen.to_string() } else { format!("{from}  ·  {seen}") };
            ("RevealForMiracle", format!("Reveal {{source}} for its {cost}?"), detail, "Reveal", "Keep it hidden", true)
        }
        Purpose::RevealForMiracle(None) => (
            "RevealForMiracle",
            "Reveal {source} for one of its miracle abilities?".to_string(),
            format!("It has more than one: you choose which next  ·  {seen}"),
            "Reveal",
            "Keep it hidden",
            true,
        ),
        Purpose::CastForMiracleCost(miracle) => {
            let (cost, from) = miracle_words(game, miracle);
            let pay = format!("You pay its {cost} instead of its mana cost");
            let detail = if from.is_empty() { pay } else { format!("{pay}  ·  {from}") };
            ("CastForMiracleCost", format!("Cast {{source}} for its {cost}?"), detail, "Cast", "Don't cast", false)
        }
        _ => unreachable!("only miracle's questions are worded here"),
    };
    MayPrompt { player, source: handle, verb: verb.into(), amount: 0, question, detail, yes: yes.into(), no: no.into(), no_default, ..MayPrompt::default() }
}

/// What a card of the request is cast as, for the face choice: its name and its cost.
fn face_text(game: &Game, face: CardId) -> String {
    let def = game.cards.get(face);
    if def.has_cost { format!("{} {}", def.name, def.cost) } else { def.name.to_string() }
}

/// What the spell of a way that casts a card face down is, and the {3} it costs (CR 702.37c, 702.168b).
fn face_down_spell(way: &WayDef) -> &'static str {
    if way.kind == WayKind::Disguise { "face down as a 2/2 with ward {2} for {3}" } else { "face down as a 2/2 for {3}" }
}

/// The keyword's line as what turns the permanent face up, which its cost is (CR 702.37e, 702.168d).
fn turns_it_up(way: &WayDef) -> String {
    format!("{} turns it face up", way.text.trim_end_matches('.'))
}

/// The way that casts `card` face down, where it can be cast no other way: a land card's (CR 305.9, 601.3e).
fn face_down_only(card: &CardDef) -> Option<&WayDef> {
    card.ways.iter().find(|way| matches!(way.kind, WayKind::Morph | WayKind::Megamorph | WayKind::Disguise)).filter(|_| card.is(CardType::Land))
}

/// A part of a question its card words (`Question`: the question, its detail, its two buttons) as the text asking it reads
/// now (CR 612.1): every color word, basic land type and creature type in it read through the words that text had where
/// the engine asked (`Request::words`), the source's name never changed (CR 612.2) - so every card's caption follows a
/// text change with nothing in the card. As printed for nearly every question. The words are those of text-changing
/// effects, which are public, on the object the prompt already names: nothing hidden is in them.
fn worded(game: &Game, source: ObjectId, words: Words, text: &str) -> String {
    if words.is_printed() {
        return text.to_string();
    }
    crate::text::changed_text(text, game.cards.get(game.chars(source).card), game.cards, words)
}

/// A label of a choice that is rules text of the spell or ability asking (`Label::in_asking_words`: a mode, a way of paying a
/// cost its text names) as that text reads now (CR 612.1): read through the words the engine captured of it where it asked
/// (`Request::words`) - a triggered ability's as it is put on the stack (CR 113.7a) - every name its card's text has kept
/// (CR 612.2), and a mode's name before its dash with them (CR 207.2c-d). Any other label as printed.
fn label_in_words(game: &Game, label: &Label, words: Words) -> String {
    let text = label_text_in(game.cards, label);
    let card = match *label {
        Label::Mode(ability, _) | Label::AbilityExtra(ability, _) => ability.card,
        Label::Extra(card, _) | Label::Way(card, _) => card,
        _ => return text.into_owned(),
    };
    if words.is_printed() {
        return text.into_owned();
    }
    crate::text::changed_text(&text, game.cards.get(card), game.cards, words)
}

/// How an attack's permanent cost names its permanents (`AttackSacrifice::one`, `many`) as the text of the permanent asking
/// it reads now (CR 612.1): read through the words the rule read them by (`AttackSacrifice::words`), so Leviathan's
/// "Islands" are "Swamps" once its Island became Swamp. As printed in every game no text-changing effect has touched. The
/// words are text-changing effects', public, on a permanent on the battlefield.
fn sacrifice_words(game: &Game) -> impl Fn(&AttackSacrifice, &'static str) -> std::borrow::Cow<'static, str> + '_ {
    move |s, text| if s.words.is_printed() { text.into() } else { worded(game, s.source, s.words, text).into() }
}

/// The words of a selection rule's parts that have some (`Part::words`: "with total mana value {n} or less", "a Sphinx"), as
/// the text asking reads them now: each template read through `words` (`worded`) before its number and any card's name are
/// filled in, so neither is ever changed (CR 612.2).
fn rule_words<'a>(game: &Game, source: ObjectId, words: Words, parts: impl Iterator<Item = &'a Part>) -> Vec<String> {
    let card = |id: u32| game.cards.get(CardId(id as u16)).name.to_string();
    parts.filter(|p| !p.words.is_empty()).map(|p| p.worded_as(&worded(game, source, words, p.words), &card)).collect()
}

/// Damage that replacement effects are about to change, in words for the player who orders them (CR 616.1): how much,
/// from what and to whom as the effects applied so far have left it ("3 damage from Lightning Bolt to you").
fn damage_words(game: &Game, asked: PlayerId, d: DamageAbout) -> String {
    let to = match d.to {
        Target::Player(p) if p == asked => "you".to_string(),
        Target::Player(_) => "your opponent".to_string(),
        Target::Object(id) => game.name(id).to_string(),
        _ => "nothing".to_string(),
    };
    format!("{} damage from {} to {to}", d.amount, game.name(d.source))
}

/// Damage in words as `damage_words` has it, for a player who need not control what it would be dealt to: a permanent is
/// named with whose it is ("3 damage from Pyroclasm to your opponent's Ornithopter"), so two of the same name are told apart.
fn damage_words_owned(game: &Game, asked: PlayerId, d: DamageAbout) -> String {
    let Target::Object(id) = d.to else { return damage_words(game, asked, d) };
    let whose = if game.state.obj(id).controller == asked { "your" } else { "your opponent's" };
    format!("{} damage from {} to {whose} {}", d.amount, game.name(d.source), game.name(id))
}

/// Counters about to be put on a permanent, in words: "2 +1/+1 counters would be put on Walking Ballista".
fn counter_words(game: &Game, subject: Option<ObjectId>, counters: &[(CounterKind, i32)]) -> String {
    let kinds: Vec<String> = counters
        .iter()
        .map(|&(kind, n)| format!("{n} {} counter{}", kind.name(), if n == 1 { "" } else { "s" }))
        .collect();
    let on = subject.map_or("it", |s| game.name(s));
    format!("{} would be put on {on}", kinds.join(" and "))
}

fn handles_of(handles: &mut HandleSpace, ids: &[ObjectId]) -> Vec<ViewHandle> {
    ids.iter().map(|&id| handles.handle(id)).collect()
}

/// The handle of an object a choice offers: the object as it was where it has become another (CR 400.7), so that the one
/// offered is the one answered ("a source of your choice" may be a permanent that has since died, CR 609.7a). Any other
/// object has the handle it has always had.
pub fn offered_handle(game: &Game, handles: &mut HandleSpace, id: ObjectId) -> ViewHandle {
    if id.index() < game.state.objects.len() && game.state.obj(id).became.is_some() { handles.former(id) } else { handles.handle(id) }
}

/// Blocks, (blocker, attacker), as the wire names them.
fn blocks(handles: &mut HandleSpace, pairs: &[(ObjectId, ObjectId)]) -> Vec<BlockMessage> {
    pairs.iter().map(|&(blocker, attacker)| BlockMessage { blocker: handles.handle(blocker), attacker: handles.handle(attacker) }).collect()
}

/// A verdict on a declaration of blockers as the seat with `handles` sees it.
pub fn block_verdict_view(verdict: &BlockVerdict, handles: &mut HandleSpace) -> BlockVerdictView {
    BlockVerdictView {
        complete: verdict.complete,
        addable: blocks(handles, &verdict.addable),
        issue: verdict.issue.as_ref().map(|i| BlockIssueView {
            creature: handles.handle(i.creature),
            words: i.words.clone(),
            other: i.other.map_or(ViewHandle::NONE, |o| handles.handle(o)),
            rule: i.rule.to_string(),
        }),
        cost: if verdict.cost.is_zero() { String::new() } else { verdict.cost.to_string() },
    }
}

fn attack_messages(handles: &mut HandleSpace, attacks: &[(ObjectId, Target)]) -> Vec<AttackMessage> {
    attacks
        .iter()
        .map(|&(a, t)| AttackMessage {
            attacker: handles.handle(a),
            target_player: t.player().map_or(0, seat),
            target_permanent: t.object().map_or(ViewHandle::NONE, |o| handles.handle(o)),
        })
        .collect()
}

/// A verdict on a declaration of attackers as the seat with `handles` sees it.
pub fn attack_verdict_view(verdict: &AttackVerdict, handles: &mut HandleSpace) -> AttackVerdictView {
    AttackVerdictView {
        complete: verdict.complete,
        addable: attack_messages(handles, &verdict.addable),
        issue: verdict.issue.as_ref().map(|i| AttackIssueView {
            creature: if i.creature == ObjectId::NONE { ViewHandle::NONE } else { handles.handle(i.creature) },
            words: i.words.clone(),
            other_player: i.other.and_then(|t| t.player()).map_or(0, seat),
            other_permanent: i.other.and_then(|t| t.object()).map_or(ViewHandle::NONE, |o| handles.handle(o)),
            rule: i.rule.to_string(),
        }),
        cost: if verdict.cost.is_zero() { String::new() } else { verdict.cost.to_string() },
        nonmana: verdict.nonmana.clone(),
        free: verdict.free,
        // No mana to pay is paid; a cost of mana is asked of the game (`with_attack_payment`).
        payable: verdict.cost.is_zero(),
        can_pay_costs: 0,
        can_pay_x_costs: 0,
        unjudged: false,
    }
}

/// `verdict`, a verdict on declaring `attacks` for the declaration of attackers outstanding in `game`, with what the game
/// says of paying for it where it costs mana (`Game::attack_payment`): the mana there is for it, and whether its total could
/// be paid - or that this could not be judged (`unjudged`), never `payable` then. Asked only where a client checks a declaration it proposes (`Session::check_attacks`), never of a request alone.
pub fn with_attack_payment(game: &mut Game, attacks: &[(ObjectId, Target)], verdict: &mut AttackVerdictView) {
    if verdict.cost.is_empty() {
        return;
    }
    if let Some((mana, payable)) = game.attack_payment(attacks) {
        let wire = |n: u32| if n == u32::MAX { -1 } else { n as i32 };
        // Not judged is said so, never payable.
        verdict.payable = payable == Some(true);
        verdict.unjudged = payable.is_none();
        verdict.can_pay_costs = wire(mana.without_x);
        verdict.can_pay_x_costs = wire(mana.with_x);
    } else {
        verdict.unjudged = true;
    }
}

/// What the rules make of `attacks` for `request`, a declaration of attackers in `game` (`AttackRules::judge`), as the seat
/// with `handles` sees it, the permanents attacks cost named as their text reads now (`sacrifice_words`); none for any other
/// question.
pub fn attacks_verdict_of(game: &Game, request: &Request, attacks: &[(ObjectId, Target)], handles: &mut HandleSpace) -> Option<AttackVerdictView> {
    match &request.kind {
        RequestKind::DeclareAttackers { eligible, players, planeswalkers, battles, requirements, costs, .. } => Some(attack_verdict_view(
            &requirements.judge_in(eligible, &attack_targets(players, planeswalkers, battles), costs, attacks, true, &sacrifice_words(game)),
            handles,
        )),
        _ => None,
    }
}

/// What the rules make of `blocks` for `request`, a declaration of blockers (`BlockRequirements::judge`), as the seat with
/// `handles` sees it; none for any other question.
pub fn blocks_verdict_of(request: &Request, blocks: &[(ObjectId, ObjectId)], handles: &mut HandleSpace) -> Option<BlockVerdictView> {
    match &request.kind {
        RequestKind::DeclareBlockers { allowed, requirements, .. } => Some(block_verdict_view(&requirements.judge(allowed, blocks, true), handles)),
        _ => None,
    }
}

/// What the payment asked now for `source` pays for (`PayCostsPrompt::pays_for`, `PAYS_FOR_*`), from what the frame asking it
/// is doing. A spell being cast: the frame's action casts a card, or the frame is resolving an effect that casts one (CR
/// 608.2g), and `source` is the spell that cast put on the stack - the newest object there, moved before anything else is
/// proposed (CR 601.2a), so its X is announced there too (CR 601.2b) - and not the object resolving, whose own payments
/// ("counter it unless its controller pays") are no cast. Otherwise what the frame's action does with `source`: activate an
/// ability of it (CR 602.2), turn it face up (CR 116.2b, 702.37e, 702.168d), or take another special action (CR 116.2:
/// unlocking a door, plotting, taking a companion, a player's own action that is no ability). Empty for anything else: a cost
/// to attack or block (asked by the declaration's frame), or a mana ability's cost paid while another cost is (it has no
/// frame of its own, and the frame's action is that other one).
fn pays_for(game: &Game, source: ObjectId) -> &'static str {
    let Some(frame) = game.state.agenda.last() else { return "" };
    // The spell a cast moved to the stack is a new object (CR 400.7), so it is told by being the newest object there.
    let proposed = game.state.zone(Zone::STACK).last() == Some(&source);
    let action = match (frame.kind, frame.answers.first()) {
        (FrameKind::Act { player }, Some((_, Answer::Act(action)))) => Some((player, action)),
        _ => None,
    };
    match (frame.kind, action) {
        (FrameKind::Act { .. }, Some((_, action))) if action.kind == ActionKind::CastSpell => {
            return if proposed { PAYS_FOR_CAST } else { "" };
        }
        (FrameKind::Resolve { serial }, _) => {
            let resolving = game.state.stack.iter().any(|item| item.serial == serial && item.object == source);
            return if proposed && !resolving { PAYS_FOR_CAST } else { "" };
        }
        _ => {}
    }
    let Some((player, action)) = action else { return "" };
    if action.source != Some(source) {
        return "";
    }
    match action.kind {
        ActionKind::TakeCompanion => PAYS_FOR_SPECIAL_ACTION,
        ActionKind::ActivateAbility => {
            let ability = if action.index >= PLAYER_SPECIAL_ACTION {
                players_own(game, player, action.index).map(|(ability, _)| ability)
            } else {
                game.chars(source).abilities().nth(action.index as usize)
            };
            match ability {
                Some(a) if game.cards.turn_up(a).is_some() => PAYS_FOR_TURN_FACE_UP,
                Some(a) => match game.cards.ability(a) {
                    AbilityDef::Activated(d) if d.special_action => PAYS_FOR_SPECIAL_ACTION,
                    AbilityDef::Activated(_) => PAYS_FOR_ACTIVATION,
                    _ => "",
                },
                None => "",
            }
        }
        _ => "",
    }
}

/// The prompt a request is, and whether the seat may give the announcement up.
pub fn prompt(game: &Game, request: &Request, handles: &mut HandleSpace) -> Result<(PromptPayload, bool), String> {
    // One copy of the game, at most, for the advice every option of the prompt asks (`Advice`).
    let advice = Advice::new(game);
    let player = seat(request.player);
    let opening = game.state.agenda.last().is_some_and(|f| f.kind == FrameKind::Opening);
    let payload = match &request.kind {
        RequestKind::ChooseCostPayment { source, choices } => PromptPayload::ChooseCostPaymentPromptMessage(ChooseCostPaymentPrompt {
            player,
            source: source_handle(game, handles, *source),
            choices: choices.iter().enumerate().map(|(index, c)| CostPaymentChoiceView {
                key: index.to_string(), label: c.label.clone(),
                objects: c.objects.iter().map(|&object| offered_handle(game, handles, object)).collect(),
            }).collect(),
        }),
        // Every action the rules let be begun is offered whatever it costs (CR 601.2a, 602.2); what each costs goes with it as
        // data (`OptionCostView`), and whether it looks payable is the client's to work out (docs/engine-design.md, "Payments as parts").
        RequestKind::Priority { options } => {
            PromptPayload::PriorityPromptMessage(PriorityPrompt { player, options: options_messages(&advice, handles, options) })
        }
        RequestKind::ActivateManaAbility { source, options } => PromptPayload::ActivateManaAbilityPromptMessage(ActivateManaAbilityPrompt {
            player,
            source: source_handle(game, handles, *source),
            options: options_messages(&advice, handles, options),
        }),
        RequestKind::PayCosts { source, total, remaining, options, mana_abilities, announcing, x, most, least, loyalty, attackers, blockers, life, governs, assist, x_cost } => {
            let def = game.cards.get(game.state.obj(*source).card);
            let kicker = def.kicker;
            let spends_no_mana = game.chars(*source).has(Keyword::CantSpendManaToCast);
            // "You may sacrifice any number of ... This spell costs {1} less for each" (CR 601.2b): what the number announced is.
            let sacrifices = if *announcing { sacrifices_for_reduction(&advice, *source, request.player) } else { None };
            // An X paid in life alone (Toxic Deluge, Fire Covenant); one paid in mana as well (Krumar Initiate) is announced as
            // mana's, for the total the client works out at each X (KI-175).
            let x_life = *announcing && total.x == 0 && x_paid_in_life(game, *source);
            PromptPayload::PayCostsPromptMessage(PayCostsPrompt {
                player,
                spell: source_handle(game, handles, *source),
                total: total.to_string(),
                remaining: remaining.to_string(),
                remaining_generic: wire(remaining.generic),
                remaining_snow: remaining.snow,
                remaining_colored: remaining_colored(remaining),
                remaining_colorless: wire(remaining.symbols[Mana::C as usize]),
                remaining_hybrid: remaining_hybrid(remaining),
                options: options_messages(&advice, handles, options),
                mana_abilities: *mana_abilities,
                has_x: total.x > 0 || (*announcing && kicker.is_some()) || x_life,
                x: wire(*x),
                // The kicker's cost: its mana, and in words what it is beside mana (Squad--Exile four cards, CR 702.157a), which
                // the client reads for its mana symbols alone.
                kicker: kicker.map_or(String::new(), |k| match k.extra {
                    Some(more) => cost_text_of(&Cost { mana: k.cost, ..more }, def.name),
                    None => k.cost.to_string(),
                }),
                multikicker: kicker.is_some_and(|k| k.multi),
                // Squad is the one optional cost with more than mana in it (`multikicker_cost`).
                squad: kicker.is_some_and(|k| k.extra.is_some()),
                kicker_paid: kicker.is_some() && *x > 0,
                announces_x_or_kicks: *announcing,
                // A "−X" loyalty cost reaches as far as the loyalty there is (CR 606.4, 118.3); mana is not asked.
                most_affordable: if *loyalty {
                    i32::from(game.state.obj(*source).counters(CounterKind::Loyalty).max(0))
                } else if let Some((_, could)) = sacrifices {
                    could.min(i32::MAX as usize) as i32
                } else if x_life {
                    // An X paid in life alone: as much as leaves the player alive (CR 119.4, 704.5a), and no more than may be
                    // announced - none where they may pay no life (CR 119.8: Yasharn, Platinum Emperion).
                    game.state.player(request.player).life.saturating_sub(1).max(0).min(wire(*most))
                } else if let Some(paid) = x_cost.as_deref().filter(|_| *announcing && governs.is_empty()) {
                    // An X paid in mana: the most the mana at hand could pay for, with the total the cast or activation
                    // would lock in at each X - the cost changes applied (CR 601.2f) - and split between X and the rest as
                    // the payment splits it where only some mana may pay X (`most_affordable_x`).
                    most_affordable_x(&advice, request.player, *source, paid, *least, *most).map_or(-1, wire)
                } else {
                    -1
                },
                x_mana: if remaining.x_mana.is_any() { Vec::new() } else { x_mana_view(remaining.x_mana) },
                x_mana_one_each: remaining.x_mana.one_each,
                remaining_x: wire(remaining.x_part()),
                sacrifice_reduces: sacrifices.map_or(0, |(each, _)| i32::from(each)),
                most_announced: wire(*most),
                least_announced: wire(*least),
                x_removes_loyalty: *loyalty,
                x_paid_in_life: x_life,
                x_governs: (*governs).into(),
                spends_no_mana,
                attackers: handles_of(handles, attackers),
                blockers: blockers.as_deref().map_or_else(Vec::new, |b| handles_of(handles, b)),
                life: (*life).min(i32::MAX as u32) as i32,
                assist_step: assist_step_view(*assist).into(),
                // Only a payment with assist has another player's mana in it: no other reads the log.
                assisted: if *assist == AssistStep::None { 0 } else { assisted_mana(game, *source, request.player) },
                pays_for: pays_for(game, *source).into(),
                ..Default::default()
            })
        }
        RequestKind::UnlessPays { source, subject, total, remaining, life, life_payable, question, options, x, x_most, times, removes, parts, x_of_part, .. } => PromptPayload::UnlessPaysPromptMessage(UnlessPaysPrompt {
            remaining_snow: remaining.snow,
            player,
            source: source_handle(game, handles, *source),
            subject: source_handle(game, handles, *subject),
            total: total.to_string(),
            remaining: remaining.to_string(),
            remaining_generic: wire(remaining.generic),
            remaining_colored: remaining_colored(remaining),
            remaining_hybrid: remaining_hybrid(remaining),
            options: options_messages(&advice, handles, options),
            verb: question.verb.into(),
            life: i32::try_from(*life).unwrap_or(i32::MAX),
            life_short: !*life_payable,
            amount: question.amount as i32,
            question: worded(game, *source, request.words(), question.ask),
            detail: worded(game, *source, request.words(), question.detail),
            yes: worded(game, *source, request.words(), question.yes),
            no: worded(game, *source, request.words(), question.no),
            // "You may pay {X}" (CR 107.3f): X is chosen as it is paid, raised and lowered by the options.
            choosing_x: x.is_some() && times.is_none(),
            x: x.map_or(0, |x| x as i32),
            // "X can't be greater than N" (CR 107.3f): the most X may be chosen as; no raise is offered past it.
            most_x: x_most.filter(|_| x.is_some() && times.is_none()).map(wire),
            // "You may pay [cost] up to N times" (CR 603.12a): the number of times is chosen as it is paid.
            choosing_times: times.is_some(),
            most_times: match times {
                Some(cantrip_engine::ANY_NUMBER_OF_TIMES) | None => 0,
                Some(most) => *most as i32,
            },
            // An X that is a number of counters removed from the source (Tetravus), named as the counters on the table are.
            x_counter: removes.map_or_else(String::new, |kind| kind.name().to_string()),
            // What the cost asks by rules of its own, in their words, and whether X is the number of one (Incinerator of the Guilty's
            // "collect evidence X").
            parts: parts.to_vec(),
            x_of_part: *x_of_part,
        }),
        // The protocol already shows an unrestricted, non-targeted set choice. Keep that presentation for pile
        // separation while the engine asks and validates it through its selection rule.
        RequestKind::ChooseCards { source, cards, purpose, .. } if pile_selection(&request.kind) => {
            let source = source_handle(game, handles, *source);
            let text = if *purpose == Purpose::SeparateFaceDown {
                "Separate into a face-down pile and a face-up pile: choose the face-down pile; the rest form the face-up pile. Either pile may be empty."
            } else {
                "Separate into two piles: choose the first pile; the rest form the second. Either pile may be empty."
            };
            PromptPayload::ChooseTargetPromptMessage(ChooseTargetPrompt {
                player, source, ability: source,
                text: text.into(),
                candidates: cards.iter().filter_map(|&id| target_message(handles, Target::Object(id))).collect(),
                count: wire(count_u32(cards.len())),
                targeted: false, optional: true, any_number: true,
                ..Default::default()
            })
        }
        // What a part of a cost takes, with a total to come to (crew's power, the mana value of evidence): what each counts for, a
        // negative power taking from it (CR 107.1b).
        // Craft's materials (CR 702.167a): permanents and graveyard cards together, of the quality the ability names; an exact
        // number, or at least so many ("one or more").
        RequestKind::ChooseCards { source, purpose: Purpose::Craft, cards, rule } => {
            let (minimum, maximum) = match (&rule.goal, rule.count) {
                (Some(goal), _) => (goal.least, u32::try_from(cards.len()).unwrap_or(u32::MAX)),
                (None, count) => (count.most().unwrap_or(0), count.most().unwrap_or(0)),
            };
            PromptPayload::ChooseCardsPromptMessage(ChooseCardsPrompt {
                player,
                owner: player,
                source: source_handle(game, handles, *source),
                purpose: CardChoicePurposeView::Craft,
                cards: handles_of(handles, cards),
                verdict: verdict_of(game, request, &[], handles).unwrap_or_default(),
                count: wire(maximum),
                count_kind: if minimum < maximum { CountKindView::UpTo } else { CountKindView::Exactly },
                minimum: if minimum < maximum { wire(minimum) } else { 0 },
                kind: worded(game, *source, request.words(), rule.kind),
                ..Default::default()
            })
        }
        RequestKind::ChooseCards { source, purpose, cards, rule } if let Some(goal) = &rule.goal => {
            let power = goal.of == "power";
            let (least, worth) = (wire(goal.least), goal.worth.clone());
            PromptPayload::ChooseCardsPromptMessage(ChooseCardsPrompt {
                player,
                owner: player,
                source: source_handle(game, handles, *source),
                purpose: purpose_view(*purpose, opening),
                cards: cards.iter().map(|&id| offered_handle(game, handles, id)).collect(),
                verdict: verdict_view(game, request, handles),
                count: cards.len() as i32,
                count_kind: CountKindView::UpTo,
                minimum_power: if power { least } else { 0 },
                powers: if power { worth.clone() } else { Vec::new() },
                // Anything but mana value is named for the caption ("black mana symbols").
                pays: rule.pays.clone().unwrap_or_default(),
                kind: if power || goal.of == "mana value" { String::new() } else { goal.of.into() },
                minimum_mana_value: if power { 0 } else { least },
                mana_values: if power { Vec::new() } else { worth },
                ..Default::default()
            })
        }
        RequestKind::ChooseCards { source, purpose, cards, rule } => {
            let kind = &rule.kind;
            let verdict = verdict_view(game, request, handles);
            // A rule that keeps a running total of mana value (CR 202.3): its most, and each card's mana value, read where it is
            // (an {X} in a library or graveyard is 0, CR 202.3e), index for index with the cards.
            let tally = rule.parts().find(|p| p.tally == cantrip_engine::select::Tally::ManaValueAtMost).map(|p| p.n);
            let owner = if *purpose == Purpose::TakeFromHand {
                cards.first().map_or(request.player, |c| game.state.obj(*c).owner)
            } else {
                request.player
            };
            PromptPayload::ChooseCardsPromptMessage(ChooseCardsPrompt {
                player,
                owner: seat(owner),
                source: source_handle(game, handles, *source),
                purpose: purpose_view(*purpose, opening),
                cards: cards.iter().map(|&id| offered_handle(game, handles, id)).collect(),
                count: count_shown(rule.count, &verdict),
                count_kind: count_kind_view(rule.count),
                words: rule_words(game, *source, request.words(), rule.parts()),
                pays: rule.pays.clone().unwrap_or_default(),
                mana_values: if tally.is_some() { cards.iter().map(|&c| wire(game.mana_value(c))).collect() } else { Vec::new() },
                maximum_total_mana_value: tally.map(wire),
                // Blight (CR 701.68a) is a creature you control; behold (CR 701.4a) names its quality ("Dragon"): the
                // client says so in its caption. Any other choice is worded as the asking card words it ("nonland"), if it does,
                // in the words that text has now (`worded`).
                kind: match purpose {
                    Purpose::Blight => "creature".into(),
                    Purpose::Behold if kind.is_empty() => worded(game, *source, request.words(), beheld_quality(game, *source)),
                    _ => worded(game, *source, request.words(), kind),
                },
                maximum_mana_value: match purpose {
                    Purpose::CastCopyFreeWithin(left) => i32::from(*left),
                    _ => 0,
                },
                // The counters the chosen permanent gets, for the caption ("put 2 loyalty counters on").
                counter: match purpose {
                    Purpose::PutCounters(counter, _) => counter.name().into(),
                    _ => String::new(),
                },
                counter_count: match purpose {
                    Purpose::PutCounters(_, n) => i32::from(*n),
                    _ => 0,
                },
                prevent_left: match purpose {
                    Purpose::PreventDamageFrom(n) => wire(*n),
                    _ => 0,
                },
                // A band may have at most one creature without banding (CR 702.22c): which of the ones offered those are.
                without_banding: match purpose {
                    Purpose::Band => handles_of(
                        handles,
                        &cards.iter().copied().filter(|&c| !game.chars(c).has(Keyword::Banding)).collect::<Vec<_>>(),
                    ),
                    _ => Vec::new(),
                },
                verdict,
                life: match purpose {
                    Purpose::PayLifeOrPutOnTop(n) => i32::from(*n),
                    _ => 0,
                },
                ..Default::default()
            })
        }
        // Harmonize's creature (CR 702.180a) is up to one, and `powers` is what tapping each takes off the cost: exactly, or with
        // `up_to` the most it could, the total not settled yet (CR 702.180b, 601.2b).
        RequestKind::TapToReduce { source, cards, powers, up_to } => {
            PromptPayload::ChooseCardsPromptMessage(ChooseCardsPrompt {
                player,
                owner: player,
                source: source_handle(game, handles, *source),
                purpose: CardChoicePurposeView::TapToReduce,
                cards: handles_of(handles, cards),
                verdict: verdict_view(game, request, handles),
                count: 1,
                kind: "creature".into(),
                count_kind: CountKindView::UpTo,
                powers: powers.clone(),
                powers_up_to: *up_to,
                ..Default::default()
            })
        }
        RequestKind::ChooseTarget { source, purpose, candidates, optional, least, count, any_number, label, slot_player, together, replacing, ability } => {
            let source_handle = source_handle(game, handles, *source);
            // The ability on the stack whose targets are being changed, by the handle its stack entry has (CR 115.7): its source
            // alone does not say which of its abilities it is, and may have left (CR 113.7a). Otherwise the source.
            let ability_handle = ability.map_or(source_handle, |serial| handles.handle(ability_key(serial)));
            // A rule of the slot's targets together that keeps a running total of mana value (CR 202.3): its most, and each
            // candidate's mana value, read where it is (an {X} in a graveyard is 0, CR 202.3e).
            let tally = together.as_slice().iter().find(|p| p.tally == cantrip_engine::select::Tally::ManaValueAtMost).map(|p| p.n);
            let value = |t: &Target| match *t {
                Target::Object(id) if tally.is_some() => wire(game.mana_value(id)),
                _ => 0,
            };
            // Each candidate the wire can carry, with its mana value when the targets are limited to a total of them.
            let sent: Vec<(TargetMessage, i32)> = candidates.iter().filter_map(|t| target_message(handles, *t).map(|m| (m, value(t)))).collect();
            // The rule's words and its verdict on none chosen; every other selection is asked of the host (`Check`).
            let words = rule_words(game, *source, request.words(), together.as_slice().iter());
            let verdict = if together.is_none() { None } else { Some(verdict_view(game, request, handles)) };
            PromptPayload::ChooseTargetPromptMessage(ChooseTargetPrompt {
                player,
                ability: ability_handle,
                source: source_handle,
                text: match replacing {
                    Some(replacing) => {
                        let named = target_words(game, replacing.current);
                        let named = if named.is_empty() { "an ability or unavailable target" } else { &named };
                        format!("Target {} ({named}). {label}", replacing.index + 1)
                    }
                    // What the slot is for, as its card labels it in the words that text has now (`worded`).
                    None => worded(game, *source, request.words(), label),
                },
                // A copy being made is not what `Source` names (CR 707.10c): the client words its targets as the copy's.
                copy_of: match replacing.and_then(|r| r.copy) {
                    None => CopyOfView::None,
                    Some(StackKind::Spell) => CopyOfView::Spell,
                    Some(StackKind::Activated) => CopyOfView::ActivatedAbility,
                    Some(StackKind::Triggered) => CopyOfView::TriggeredAbility,
                },
                // "With total mana value X or less" (CR 601.2c, 202.3): each candidate's mana value, index for index, and the
                // most the targets chosen may add up to.
                mana_values: if tally.is_some() { sent.iter().map(|&(_, v)| v).collect() } else { Vec::new() },
                maximum_total_mana_value: tally.map(wire),
                words,
                verdict,
                candidates: sent.into_iter().map(|(m, _)| m).collect(),
                optional: *optional,
                count: wire(*count),
                targeted: *purpose == Purpose::Targets,
                keep_original: replacing.is_some(),
                // Only a printed range has a minimum (the wire's zero is "exactly count, or none where optional").
                minimum: if *least > 0 && least < count { wire(*least) } else { 0 },
                any_number: *any_number,
                for_player: slot_player.map_or(0, seat),
            })
        }
        RequestKind::ChooseModes { source, modes, eligible, count, at_most, affordable, additional_cost, repeat, pawprints } => {
            // The faces a card may be cast as (CR 709.3): not modes, so each is its name and its cost, and the question says so. A
            // card that may also be cast face down has that way of its own beside them (CR 702.37c, 702.168b, `CastWay::label`),
            // said as what that cast is: the spell it is and the {3} it costs, its keyword's cost only what turns it up.
            // So has one that may be cast bestowed (CR 702.103a).
            let face = |l: &Label| matches!(l, Label::Face(_) | Label::Fused(_) | Label::Bestow(_));
            let faces = modes.iter().any(face) && modes.iter().all(|l| face(l) || matches!(l, Label::Way(..)));
            // Ways to cast one face - face down, bestowed - and not only faces to choose among.
            let ways = faces && modes.iter().any(|l| matches!(l, Label::Way(..) | Label::Bestow(_)));
            let (mut detail, extra_modes_cost) = modes_detail(game, modes, faces);
            if matches!(modes.first(), Some(Label::TargetSlot(..))) {
                detail = format!("That target becomes {}", game.name(*source));
            }
            // The order of a cost's reductions (CR 601.2f), where the orders leave different amounts to pay.
            if matches!(modes.first(), Some(Label::ReductionOrder(..))) {
                detail = "The player applies cost reductions in any order; here the order changes what is left to pay".into();
            }
            PromptPayload::ChooseModesPromptMessage(ChooseModesPrompt {
                player,
                source: source_handle(game, handles, *source),
                modes: modes
                    .iter()
                    .map(|l| match l {
                        Label::Face(face) => face_text(game, *face),
                        Label::Way(card, n) if faces => {
                            let card = game.cards.get(*card);
                            let way = &card.ways[usize::from(*n)];
                            format!("{} {} \u{2014} {}", card.name, face_down_spell(way), turns_it_up(way))
                        }
                        // Both halves at once, for both mana costs (CR 702.102a, 702.102c).
                        Label::Fused(card) => format!("Fuse: both halves {}", game.cards.get(*card).cost),
                        Label::Miracle(m) => miracle_label(game, *m),
                        // The slot's text, in the words of the spell or ability whose target it is (CR 612.1, 113.7a), and
                        // what it holds now, so two slots worded alike are told apart.
                        Label::TargetSlot(_, held, ..) => format!("{}: {}", label_text_in(game.cards, l), target_words(game, *held)),
                        // Which permission casts it now (CR 601.3): only its own has the permanent it becomes sacrificed at the
                        // next cleanup step (`CardDef::untimely_cleanup_rider`).
                        Label::CastPermission { own: true, .. } => "By its own permission: the permanent it becomes is sacrificed at the beginning of the next cleanup step".into(),
                        Label::CastPermission { by: Some(card), .. } => format!("By {}'s permission: it isn't sacrificed", game.cards.get(*card).name),
                        Label::CastPermission { by: None, .. } => "As an instant or with flash: it isn't sacrificed".into(),
                        // An alternative cost a resolved spell or ability gave the asked player's next spell (CR 611.2c), in the
                        // words its effect was made with (CR 612.1), as the pending effect beside their life says it.
                        Label::LastingAlternativeCost(card, index) => game
                            .state
                            .effects
                            .iter()
                            .find_map(|e| match e.kind {
                                EffectKind::SpellAlternative { card: c, index: i, player: p, words } if c == *card && i == *index && p == request.player => Some(words),
                                _ => None,
                            })
                            .map_or_else(|| label_text_in(game.cards, l).to_string(), |words| crate::text::changed_text(&label_text_in(game.cards, l), game.cards.get(*card), game.cards, words)),
                        // The face-down pile's cards are not the chooser's to see, only how many there are (CR 700.3).
                        Label::FaceDownPile { count } if *count > 0 => format!("{}: {count} {}", label_text(l), if *count == 1 { "card" } else { "cards" }),
                        Label::Pile { cards, .. } | Label::FaceUpPile { cards } if !cards.is_empty() => format!("{}: {}", label_text(l), cards.iter()
                            .map(|&id| {
                                let name = game.name(id);
                                if !name.is_empty() { name } else if game.obj(id).face_down { "Face-down permanent" } else { "Nameless permanent" }
                            }).collect::<Vec<_>>().join(", ")),
                        // A mode, or a way of paying a cost its text names, in the words of the text asking (CR 612.1).
                        l if l.in_asking_words() => label_in_words(game, l, request.words()),
                        other => label_text_in(game.cards, other).to_string(),
                    })
                    .collect(),
                eligible: eligible.iter().map(|&m| i32::from(m)).collect(),
                count: i32::from(*count),
                may_repeat: *repeat,
                additional_cost: *additional_cost,
                heading: if ways {
                    "Choose how to cast it".into()
                } else if faces {
                    "Choose which face to cast".into()
                } else if matches!(modes.first(), Some(Label::Miracle(..))) {
                    "Choose which miracle to reveal it with".into()
                } else if matches!(modes.first(), Some(Label::ManaType(..))) {
                    "Choose which type of mana to add".into()
                } else if matches!(modes.first(), Some(Label::ManaCost | Label::GivenWay(..) | Label::Overload(_))) {
                    "Choose how to pay for it".into()
                } else if matches!(modes.first(), Some(Label::AbilityExtra(..))) {
                    // The ways of paying an activated ability's own cost (CR 602.2b, 601.2b): not an additional cost, and no cast.
                    "Choose how to pay its ability's cost".into()
                } else if matches!(modes.first(), Some(Label::CastPermission { .. })) {
                    "Choose which permission you cast it by".into()
                } else if matches!(modes.first(), Some(Label::ReductionOrder(..))) {
                    "Choose the order its cost reductions apply in".into()
                } else if matches!(modes.first(), Some(Label::Mutate { .. })) {
                    // CR 702.140c: the merged creature has the topmost card's characteristics and every card's abilities.
                    // The creature it merges with is the mutating spell's one target (CR 702.140a).
                    let target = game
                        .state
                        .stack
                        .iter()
                        .rev()
                        .find(|i| i.kind == StackKind::Spell && i.object == *source)
                        .and_then(|i| match game.state.targets(i).first() {
                            Some(Target::Object(id)) => Some(*id),
                            _ => None,
                        });
                    mutate_heading(game, *source, target)
                } else if matches!(modes.first(), Some(Label::TargetSlot(..))) {
                    // Two instances of "target" hold the same object (CR 115.3): which one changes to the source (CR 115.7b).
                    format!("Choose which target to change to {}", game.name(*source))
                } else if let Some(heading) = phyrexian_heading(game, *source, modes) {
                    heading
                } else if let Some(heading) = options_heading(game, modes) {
                    heading
                } else {
                    String::new()
                },
                at_most: i32::from(*at_most),
                affordable: affordable.iter().map(|&m| i32::from(m)).collect(),
                pawprints: pawprints.iter().map(|&p| i32::from(p)).collect(),
                cost_kind: if *additional_cost { cost_kind(game, *source).into() } else { String::new() },
                detail,
                extra_modes_cost,
                texts: modes
                    .iter()
                    .filter_map(|l| match l {
                        Label::Face(face) | Label::Fused(face) => Some(game.cards.get(*face).text.to_string()),
                        Label::Bestow(card) => game.cards.get(*card).bestow.map(|aura| aura.text.to_string()),
                        // A way beside the faces keeps its place among the texts.
                        Label::Way(..) if faces => Some(String::new()),
                        _ => None,
                    })
                    .collect(),
            })
        }
        RequestKind::ChooseSubtype { source, choices, purpose } => PromptPayload::ChooseModesPromptMessage(ChooseModesPrompt {
            player,
            source: source_handle(game, handles, *source),
            modes: choices.iter().map(|s| s.name().to_string()).collect(),
            eligible: (0..choices.len() as i32).collect(),
            count: 1,
            at_most: 1,
            heading: subtype_heading(game.name(*source), choices, *purpose),
            detail: match purpose {
                WordUse::Chosen | WordUse::FirstChosen | WordUse::SecondChosen => String::new(),
                WordUse::Replaced => "Every instance of it in the target's text is replaced".into(),
                WordUse::Replacing => "It replaces every instance of the first in the target's text".into(),
            },
            ..Default::default()
        }),
        RequestKind::ChooseNumber { source, least, most, heading } => {
            if most < least { return Err("ChooseNumber requires an inclusive nonempty range".into()); }
            if most - least > 255 {
                return Ok((PromptPayload::ChooseNumberPromptMessage(ChooseNumberPrompt {
                    player, source: source_handle(game, handles, *source), least: *least, most: *most, heading: (*heading).into(),
                }), request.may_cancel));
            }
            let modes: Vec<String> = (*least..=*most).map(|n| n.to_string()).collect();
            PromptPayload::ChooseModesPromptMessage(ChooseModesPrompt {
                player,
                source: source_handle(game, handles, *source),
                eligible: (0..modes.len() as i32).collect(),
                count: 1,
                at_most: 1,
                heading: (*heading).to_string(),
                modes,
                ..Default::default()
            })
        }
        RequestKind::ChooseColors { source, choices, count, purpose } => PromptPayload::ChooseColorsPromptMessage(ChooseColorsPrompt {
            player,
            source: source_handle(game, handles, *source),
            choices: colors_view(*choices),
            count: wire(*count),
            may_repeat: *count as usize > choices.iter().count(),
            verb: match purpose {
                ColorUse::Any => String::new(),
                ColorUse::AddMana => "AddMana".into(),
                ColorUse::Benefit => "Benefit".into(),
                ColorUse::ReplacedWord => "ReplaceWord".into(),
                ColorUse::ReplacingWord => "ReplacingWord".into(),
            },
        }),
        RequestKind::ChooseName { source, looked_at, suggestion, kind } => {
            // Only a card's name is listed: a token's or an emblem's is not one unless a card has it too (CR 201.4), and a split
            // card has two names and a player names one of them (CR 709.4a): its halves are listed, not the whole.
            let mut names: Vec<String> = nameable(game.cards, *kind).map(|c| game.cards.get(c).name.to_string()).collect();
            names.sort();
            names.dedup();
            let owner = looked_at.first().map_or(0, |c| seat(game.state.obj(*c).owner));
            PromptPayload::NameCardPromptMessage(NameCardPrompt {
                player,
                source: source_handle(game, handles, *source),
                owner,
                hand: handles_of(handles, looked_at),
                suggestion: default_name(game.cards, *kind, *suggestion).map_or_else(String::new, |c| game.cards.get(c).name.to_string()),
                names,
                kind: kind.words(),
            })
        }
        RequestKind::May { source, purpose: purpose @ (Purpose::Ask(question) | Purpose::AskDamage(question, _) | Purpose::AskMove(question, _)) } => {
            // An optional replacement of damage, asked once for each creature a spell would damage, says which one this is;
            // one of a move, asked once for each card one discard discards, which card - by name only where the seat may
            // look at it (a card in its own hand, a permanent).
            let (event, subject) = match purpose {
                Purpose::AskDamage(_, d) => (
                    damage_words_owned(game, request.player, *d),
                    match d.to { Target::Object(id) => source_handle(game, handles, id), _ => ViewHandle::NONE },
                ),
                Purpose::AskMove(_, id) => {
                    let name = source_name(game, request.player, *id);
                    let subject = if name.is_empty() { ViewHandle::NONE } else { source_handle(game, handles, *id) };
                    (name, subject)
                }
                _ => (String::new(), ViewHandle::NONE),
            };
            PromptPayload::MayPromptMessage(MayPrompt {
                player,
                source: source_handle(game, handles, *source),
                verb: question.verb.into(),
                amount: i32::from(question.amount),
                question: worded(game, *source, request.words(), question.ask),
                detail: worded(game, *source, request.words(), question.detail),
                yes: worded(game, *source, request.words(), question.yes),
                no: worded(game, *source, request.words(), question.no),
                no_default: !question.yes_is_default,
                event,
                subject,
            })
        }
        RequestKind::May { source, purpose: purpose @ (Purpose::RevealForMiracle(_) | Purpose::CastForMiracleCost(_)) } => {
            PromptPayload::MayPromptMessage(miracle_prompt(game, player, source_handle(game, handles, *source), *purpose))
        }
        RequestKind::May { source, purpose } => {
            let (verb, amount) = may_verb(*purpose);
            let asked = MayPrompt { player, source: source_handle(game, handles, *source), verb, amount, ..MayPrompt::default() };
            PromptPayload::MayPromptMessage(match face_down_only(game.cards.get(game.obj(*source).card)).filter(|_| *purpose == Purpose::Cast) {
                Some(way) => MayPrompt {
                    question: format!("Cast {{source}} {}?", face_down_spell(way)),
                    detail: format!("{}. If you don't, it stays where it is", turns_it_up(way)),
                    yes: "Cast".into(),
                    no: "Don't cast".into(),
                    ..asked
                },
                None => asked,
            })
        }
        RequestKind::ChoosePlayer { source, candidates, verb, amount, subject } => PromptPayload::ChoosePlayerPromptMessage(ChoosePlayerPrompt {
            player,
            source: source_handle(game, handles, *source),
            candidates: candidates.iter().map(|&p| seat(p)).collect(),
            verb: (*verb).to_string(),
            amount: *amount as i32,
            subject: subject.map_or(ViewHandle::NONE, |s| source_handle(game, handles, s)),
        }),
        // Counters removed from among permanents (CR 118.3, 122.1) - as a cost (Dawnhand Dissident's casts) or as an effect
        // resolves (Dyadrine's "a +1/+1 counter from each of two creatures", a pool of one each; Heartless Act's "up to three
        // counters", `up_to`, CR 608.2d): each kind on each permanent, named as the counters on the table are. Counters chosen to
        // be moved rather than removed (Resourceful Defense, CR 122.5) carry the permanent they are moved onto.
        RequestKind::RemoveCounters { source, pools, total, up_to, onto } => PromptPayload::RemoveCountersPromptMessage(RemoveCountersPrompt {
            player,
            source: source_handle(game, handles, *source),
            total: wire(*total),
            up_to: *up_to,
            pools: pools
                .iter()
                .map(|p| CounterPoolMessage { object: handles.handle(p.object), counter: p.kind.name().to_string(), count: p.count as i32 })
                .collect(),
            onto: onto.map_or(ViewHandle::NONE, |o| handles.handle(o)),
        }),
        RequestKind::ChooseDividedTargets { source, candidates, total, max_targets, optional, trigger } => {
            let source_handle = source_handle(game, handles, *source);
            // What divides, in its own words, so the division reads as damage or as counters: the spell being cast or the
            // ability being activated, each on the stack as it is announced (CR 601.2a, 602.2a): the spell in the words its
            // object has, the ability in the words its item announces (a granted ability, a text-changing effect). A triggered
            // ability is put on the stack only once its targets are chosen (CR 603.3d), so the request carries it, with the
            // words it will have there.
            let card = game.cards.get(game.chars(*source).card);
            let text = match (game.state.stack.last(), trigger) {
                (_, Some((ability, words))) => crate::text::changed_text(game.cards.ability(*ability).text(), card, game.cards, *words),
                (Some(item), None) if item.object == *source && item.kind == StackKind::Spell => {
                    crate::text::changed_text(card.text, card, game.cards, Query::words(game, *source))
                }
                (Some(item), None) if item.object == *source && item.kind == StackKind::Activated => {
                    crate::text::changed_text(game.cards.ability(item.ability).text(), card, game.cards, item.words)
                }
                _ => String::new(),
            };
            PromptPayload::ChooseDividedTargetsPromptMessage(ChooseDividedTargetsPrompt {
                player,
                ability: source_handle,
                source: source_handle,
                text,
                candidates: candidates.iter().filter_map(|t| target_message(handles, *t)).collect(),
                total: wire(*total),
                max_targets: wire(*max_targets),
                optional: *optional,
            })
        }
        RequestKind::DeclareAttackers { eligible, players, planeswalkers, battles, requirements, costs, can_pay, can_pay_total } => {
            let mana = |n: u32| if n == u32::MAX { -1 } else { n as i32 };
            PromptPayload::DeclareAttackersPromptMessage(DeclareAttackersPrompt {
                player,
                eligible: handles_of(handles, eligible),
                attackable_players: players.iter().map(|&p| seat(p)).collect(),
                attackable_planeswalkers: handles_of(handles, planeswalkers),
                attackable_battles: handles_of(handles, battles),
                requirements: requirements
                    .required
                    .iter()
                    .map(|r| {
                        let (target_player, target_permanent, other_than) = match r.aim {
                            AttackAim::Anything => (0, ViewHandle::NONE, 0),
                            AttackAim::At(t) => (t.player().map_or(0, seat), t.object().map_or(ViewHandle::NONE, |o| handles.handle(o)), 0),
                            AttackAim::PlayerOtherThan(p) => (0, ViewHandle::NONE, seat(p)),
                        };
                        AttackRequirementMessage { attacker: handles.handle(r.attacker), target_player, target_permanent, other_than }
                    })
                    .collect(),
                // CR 508.1c: the attacks a restriction forbids one creature ("creatures with flying can't attack you").
                forbidden: attack_messages(handles, &requirements.barred),
                costs: costs
                    .iter()
                    .map(|c| AttackCostMessage {
                        attacker: handles.handle(c.attacker),
                        target_player: c.target.player().map_or(0, seat),
                        target_permanent: c.target.object().map_or(ViewHandle::NONE, |id| handles.handle(id)),
                        // An attack that costs only permanents (CR 508.1h) costs no mana: no "{0}".
                        cost: if c.cost.is_zero() { String::new() } else { c.cost.to_string() },
                        mana_value: c.cost.mana_value() as i32,
                        generic: wire(c.cost.generic),
                        nonmana: requirements.nonmana_words_in(&[(c.attacker, c.target)], &sacrifice_words(game)),
                        contains_x: c.contains_x(),
                    })
                    .collect(),
                can_pay: mana(*can_pay),
                can_pay_costs: mana(can_pay_total.without_x),
                can_pay_x_costs: mana(can_pay_total.with_x),
                most_requirements: wire(requirements.most),
                suggested: attack_messages(handles, &requirements.suggested),
                verdict: attack_verdict_view(
                    &requirements.judge_in(eligible, &attack_targets(players, planeswalkers, battles), costs, &[], true, &sacrifice_words(game)),
                    handles,
                ),
                taken_back: requirements.taken_back,
            })
        }
        RequestKind::AssignCombatDamage { divisions } => PromptPayload::AssignCombatDamagePromptMessage(AssignCombatDamagePrompt {
            player,
            divisions: divisions
                .iter()
                .map(|d| DamageDivisionMessage {
                    source: handles.handle(d.source),
                    damage: d.damage as i32,
                    creatures: handles_of(handles, &d.creatures),
                    lethal: d.lethal.iter().map(|&l| l as i32).collect(),
                    may_assign_to_defender: d.may_assign_to_defender,
                    defender: d.defender.player().map_or(0, seat),
                    suggested: d.suggested.iter().map(|&l| l as i32).collect(),
                    suggested_to_defender: d.suggested_to_defender as i32,
                    defender_permanent: d.defender.object().map_or(ViewHandle::NONE, |id| handles.handle(id)),
                    banding: d.banding,
                })
                .collect(),
        }),
        RequestKind::DeclareBlockers { eligible, attackers, allowed, requirements } => {
            PromptPayload::DeclareBlockersPromptMessage(DeclareBlockersPrompt {
                player,
                eligible: handles_of(handles, eligible),
                attackers: handles_of(handles, attackers),
                allowed: allowed
                    .iter()
                    .map(|&(blocker, attacker)| BlockMessage { blocker: handles.handle(blocker), attacker: handles.handle(attacker) })
                    .collect(),
                minimum_blockers: attackers.iter().map(|&a| wire(requirements.limits_of(a).0)).collect(),
                maximum_blockers: attackers
                    .iter()
                    .map(|&a| match requirements.limits_of(a).1 {
                        u32::MAX => 0,
                        most => wire(most),
                    })
                    .collect(),
                requirements: requirements
                    .required
                    .iter()
                    .map(|r| BlockMessage { blocker: r.blocker.map_or(ViewHandle::NONE, |b| handles.handle(b)), attacker: r.attacker.map_or(ViewHandle::NONE, |a| handles.handle(a)) })
                    .collect(),
                most_requirements: wire(requirements.most),
                suggested: blocks(handles, &requirements.suggested),
                verdict: block_verdict_view(&requirements.judge(allowed, &[], true), handles),
                bands: attackers
                    .iter()
                    .map(|a| requirements.bands.iter().find(|b| b.0 == *a).map_or(0, |b| b.1 as i32))
                    .collect(),
                block_capacities: eligible
                    .iter()
                    .map(|&b| match requirements.capacity_of(b) {
                        u32::MAX => 0,
                        most => wire(most),
                    })
                    .collect(),
                taken_back: requirements.taken_back,
            })
        }
        RequestKind::DiscardToHandSize { count, hand } => PromptPayload::DiscardPromptMessage(DiscardPrompt {
            player,
            count: wire(*count),
            // The maximum the hand is cut down to (CR 402.2, 514.1): seven, or whatever an effect set (The Ten Rings: ten).
            maximum_hand_size: wire(hand.len() as u32 - *count),
            hand: handles_of(handles, hand),
        }),
        RequestKind::Mulligan { mulligans } => PromptPayload::MulliganPromptMessage(MulliganPrompt {
            player,
            mulligans: i32::from(*mulligans),
            // The starting hand size, less a card for each counted mulligan (CR 103.5).
            keeps: i32::from(game.state.player(request.player).starting_hand_size) - i32::from(counted_mulligans(&game.state, *mulligans)),
        }),
        RequestKind::ChooseStartingPlayer { candidates } => {
            PromptPayload::ChooseStartingPlayerPromptMessage(ChooseStartingPlayerPrompt {
                player,
                candidates: candidates.iter().map(|&p| seat(p)).collect(),
            })
        }
        RequestKind::OrderTriggers { sources, abilities } => PromptPayload::OrderTriggersPromptMessage(OrderTriggersPrompt {
            player,
            sources: sources.iter().map(|&s| source_handle(game, handles, s)).collect(),
            texts: abilities.iter().map(|&a| game.cards.ability(a).text().to_string()).collect(),
        }),
        RequestKind::DistributeCards { source, cards, destinations, may_shuffle } => {
            PromptPayload::DistributeCardsPromptMessage(DistributeCardsPrompt {
                player,
                source: source_handle(game, handles, *source),
                cards: handles_of(handles, cards),
                destinations: destinations
                    .iter()
                    .map(|d| CardDestinationMessage {
                        kind: match d.kind {
                            DestinationKind::LibraryTop => CardDestinationKindView::LibraryTop,
                            DestinationKind::LibraryBottom => CardDestinationKindView::LibraryBottom,
                            DestinationKind::Graveyard | DestinationKind::GraveyardOrder => CardDestinationKindView::Graveyard,
                            DestinationKind::Hand => CardDestinationKindView::Hand,
                            DestinationKind::Exile => CardDestinationKindView::Exile,
                            DestinationKind::BattlefieldFaceDown => CardDestinationKindView::BattlefieldFaceDown,
                        },
                        owner: player,
                        min: d.min as i32,
                        max: if d.max == u32::MAX { i32::MAX } else { d.max as i32 },
                        eligible: handles_of(handles, &d.eligible),
                        // A graveyard's order, the first on top (CR 404.3), as a library top's is.
                        ordered: matches!(d.kind, DestinationKind::LibraryTop | DestinationKind::LibraryBottom | DestinationKind::GraveyardOrder),
                        randomized: false,
                        groups: Vec::new(),
                        group_names: Vec::new(),
                    })
                    .collect(),
                may_shuffle: *may_shuffle,
            })
        }
        RequestKind::SearchLibrary { source, library, rule, destination, zones } => {
            // Whose library it is: the cards in it are all its owner's.
            let owner = library.first().map_or(request.player, |c| game.state.obj(*c).owner);
            let verdict = verdict_view(game, request, handles);
            PromptPayload::SearchLibraryPromptMessage(SearchLibraryPrompt {
                player,
                count: count_shown(rule.count, &verdict),
                count_kind: count_kind_view(rule.count),
                kind: worded(game, *source, request.words(), rule.kind),
                words: rule_words(game, *source, request.words(), rule.parts()),
                verdict,
                library: handles_of(handles, library),
                destination: match destination {
                    SearchDestination::Hand => SearchDestinationView::Hand,
                    SearchDestination::TopOfLibrary => SearchDestinationView::TopOfLibrary,
                    SearchDestination::Graveyard => SearchDestinationView::Graveyard,
                    SearchDestination::Battlefield => SearchDestinationView::Battlefield,
                    SearchDestination::Exile => SearchDestinationView::Exile,
                    SearchDestination::ExileFaceDown => SearchDestinationView::ExileFaceDown,
                    SearchDestination::Cast => SearchDestinationView::Cast,
                    SearchDestination::Found => SearchDestinationView::Found,
                    SearchDestination::BattlefieldTapped => SearchDestinationView::BattlefieldTapped,
                    SearchDestination::CastFree => SearchDestinationView::CastFree,
                    SearchDestination::LandTappedElseHand => SearchDestinationView::LandTappedElseHand,
                },
                owner: seat(owner),
                zones: searched_zones(*zones),
            })
        }
        RequestKind::OrderReplacementOccurrences { occurrences } => {
            use cantrip_engine::ReplacementOccurrence as O;
            PromptPayload::ChooseReplacementPromptMessage(ChooseReplacementPrompt {
                player,
                subject: ViewHandle::NONE,
                event: "Simultaneous events".into(),
                sources: occurrences.iter().map(|o| match o {
                    O::Object { object, .. } if object.index() < game.state.objects.len()
                        && crate::view::looks_into(&game.state, request.player, game.state.obj(*object).zone) => source_handle(game, handles, *object),
                    O::Object { .. } | O::Life { .. } => ViewHandle::NONE,
                }).collect(),
                source_names: occurrences.iter().enumerate().map(|(i, o)| match o {
                    O::Object { object, .. } => {
                        let name = source_name(game, request.player, *object);
                        if name.is_empty() { format!("Hidden object {}", i + 1) } else { name }
                    }
                    O::Life { player, .. } if *player == request.player => "Your life total".into(),
                    O::Life { player, .. } => format!("Player {} life total", player.0 + 1),
                }).collect(),
                hints: occurrences.iter().map(|o| match o {
                    O::Life { amount, occurrence, .. } if *amount > 0 => format!("event {}: would gain {amount} life", occurrence + 1),
                    O::Life { amount, occurrence, .. } => format!("event {}: would lose {} life", occurrence + 1, amount.unsigned_abs()),
                    O::Object { reason: cantrip_engine::ZoneReason::Destroy | cantrip_engine::ZoneReason::DestroyNoRegen, component: true, occurrence, .. } => format!("event {}: its card component would be destroyed", occurrence + 1),
                    O::Object { reason: cantrip_engine::ZoneReason::Destroy | cantrip_engine::ZoneReason::DestroyNoRegen, occurrence, .. } => format!("event {}: would be destroyed", occurrence + 1),
                    O::Object { reason: cantrip_engine::ZoneReason::Sacrifice, occurrence, .. } => format!("event {}: would be sacrificed", occurrence + 1),
                    O::Object { reason: cantrip_engine::ZoneReason::Discard, occurrence, .. } => format!("event {}: would be discarded", occurrence + 1),
                    O::Object { occurrence, .. } => format!("event {}: would change zones", occurrence + 1),
                }).collect(),
                occurrence_order: true,
            })
        }
        RequestKind::ChooseReplacement { subject, life, sources, hints, hint_words, damage, turn, counters, draw, mana } => {
            PromptPayload::ChooseReplacementPromptMessage(ChooseReplacementPrompt {
                player,
                subject: subject.map_or(ViewHandle::NONE, |s| source_handle(game, handles, s)),
                // A change of life is asked of the player whose life it is (CR 616.1); damage, of the player it would be
                // dealt to or whose permanent it would be dealt to, as the effects so far have left it.
                event: match (life, damage) {
                    (Some(n), _) if *n > 0 => format!("You would gain {n} life"),
                    (Some(n), _) => format!("You would lose {} life", n.unsigned_abs()),
                    (None, Some(d)) => damage_words(game, request.player, *d),
                    // The turn effects would skip (CR 614.10) is the asked player's.
                    (None, None) if *turn => "Your turn would begin".to_string(),
                    // Counters about to be put on a permanent (CR 122.6), as the effects so far have left them.
                    (None, None) if !counters.is_empty() => counter_words(game, *subject, counters),
                    // A card about to be drawn (CR 121.6), asked of the player who would draw it (CR 616.1).
                    (None, None) if *draw => "You would draw a card".to_string(),
                    // Unspent mana about to be lost (CR 106.4, 500.5), asked of the player whose it is (CR 616.1).
                    (None, None) if *mana => "You would lose unspent mana".to_string(),
                    (None, None) => String::new(),
                },
                sources: sources.iter().map(|&s| source_handle(game, handles, s)).collect(),
                // Each hint as the text it is written in reads now (CR 612.1): Draconic Visitor's "red Dragon" tokens are
                // "blue Goblin" ones once its text says so. The words are text-changing effects', public, on the source
                // the prompt names beside it.
                hints: hints
                    .iter()
                    .enumerate()
                    .map(|(i, h)| match hint_words.get(i) {
                        Some(&Some((card, words))) => crate::text::changed_text(h, game.cards.get(card), game.cards, words),
                        _ => h.to_string(),
                    })
                    .collect(),
                source_names: sources.iter().map(|&s| source_name(game, request.player, s)).collect(),
                occurrence_order: false,
            })
        }
    };
    Ok((payload, request.may_cancel))
}

/// The unrestricted pile selection that the protocol can show as its existing non-targeted choice. Any rule with
/// further constraints keeps the ordinary selection prompt and its `Check` feedback.
pub(crate) fn pile_selection(kind: &RequestKind) -> bool {
    matches!(kind, RequestKind::ChooseCards { purpose: Purpose::SeparatePiles | Purpose::SeparateFaceDown, rule, .. }
        if rule.count == Count::AnyNumber && rule.parts().next().is_none() && rule.among.is_none())
}

/// What the rule of `request`, a question that picks a set of cards, says of `selected` (`selection_verdict`), as the seat
/// with `handles` sees it: whether it is an answer, and the cards that may be added. The prompt carries it for none chosen;
/// the host's `Check` answers it for any other selection.
pub fn verdict_of(game: &Game, request: &Request, selected: &[ObjectId], handles: &mut HandleSpace) -> Option<SelectionVerdictView> {
    let (cards, verdict) = selection_verdict(game, request, selected)?;
    Some(SelectionVerdictView { complete: verdict.complete, addable: verdict.addable.ones().map(|i| offered_handle(game, handles, cards[i])).collect(), complete_alone: Vec::new() })
}

/// The prompt's first verdict (`verdict_of` of none chosen), and for a question that takes one card at most, which of the
/// cards that may be picked are an answer alone (`SelectionVerdictView::complete_alone`): the client sends such a pick at
/// once, where any other pick waits for the host's verdict on the cards chosen so far.
fn verdict_view(game: &Game, request: &Request, handles: &mut HandleSpace) -> SelectionVerdictView {
    let mut view = verdict_of(game, request, &[], handles).unwrap_or_default();
    if let RequestKind::ChooseCards { rule, .. } | RequestKind::SearchLibrary { rule, .. } = &request.kind {
        if rule.count.most() == Some(1) {
            let (cards, first) = selection_verdict(game, request, &[]).expect("a rule's question");
            for i in first.addable.ones() {
                if selection_verdict(game, request, &[cards[i]]).is_some_and(|(_, v)| v.complete) {
                    view.complete_alone.push(offered_handle(game, handles, cards[i]));
                }
            }
        }
    }
    view
}

fn count_kind_view(count: Count) -> CountKindView {
    match count {
        Count::Exactly(_) => CountKindView::Exactly,
        Count::UpTo(_) => CountKindView::UpTo,
        Count::AnyNumber => CountKindView::AnyNumber,
        Count::AsManyAsCan(_) => CountKindView::AsManyAsCan,
    }
}

/// The kinds of zone a search searched (CR 701.23a), in the order its cards are listed: the other zones of the instruction
/// first, the library last.
fn searched_zones(zones: ZoneKinds) -> Vec<ZoneKindView> {
    const ORDER: [ZoneKind; 8] = [
        ZoneKind::Graveyard,
        ZoneKind::Hand,
        ZoneKind::Exile,
        ZoneKind::Battlefield,
        ZoneKind::Stack,
        ZoneKind::Command,
        ZoneKind::Sideboard,
        ZoneKind::Library,
    ];
    ORDER.into_iter().filter(|&kind| zones.contains(kind)).map(zone_kind_view).collect()
}

/// The number a caption says of a count: its own, for "as many as can be found" no more than can be, and for "any number"
/// every card that may be picked first.
fn count_shown(count: Count, verdict: &SelectionVerdictView) -> i32 {
    let found = count_u32(verdict.addable.len());
    match count {
        Count::AsManyAsCan(n) => wire(n.min(found)),
        _ => count.most().map_or(wire(found), wire),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// The announcement of a hybrid Phyrexian symbol's life (CR 107.4f, 601.2b) is worded for the symbol and true of what is
    /// not chosen - paid with mana of either color - and one still owed is shown as both colors or 2 life.
    #[test]
    fn a_hybrid_phyrexian_symbol_is_announced_and_shown_as_both_colors_or_life() {
        static WALKER: CardDef = CardDef { name: "Hybrid Phyrexian walker", cost: mana("{2}{G}{G/U/P}{U}"), has_cost: true, ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&WALKER])));
        let mut game = Game::new(cards, &Setup { decks: vec![Vec::new(), Vec::new()], ..Setup::default() });
        let source = game.state.push_obj(Obj::new(cards.id_of(&WALKER), PlayerId(0), Zone::hand(PlayerId(0))));
        game.state.zone_push(Zone::hand(PlayerId(0)), source);
        let gu = Label::PayLifeHybrid(Color::Green, Color::Blue);
        assert_eq!(phyrexian_heading(&game, source, &[gu.clone()]).as_deref(), Some("Hybrid Phyrexian walker: choose which {G/U/P} to pay with 2 life"));
        assert_eq!(modes_detail(&game, &[gu.clone(), gu.clone()], false).0, "Each one not chosen is paid with {G} or {U}");
        let mixed = [Label::PayLife(Color::White), gu.clone()];
        assert_eq!(phyrexian_heading(&game, source, &mixed).as_deref(), Some("Hybrid Phyrexian walker: choose which Phyrexian symbols to pay with 2 life"));
        assert_eq!(modes_detail(&game, &mixed, false).0, "Each one not chosen is paid with mana of its color, a hybrid one with mana of either of its colors");
        // The plain Phyrexian wording is as it was.
        assert_eq!(modes_detail(&game, &[Label::PayLife(Color::Black)], false).0, "Each one not chosen is paid with {B}");
        assert_eq!(label_text_in(game.cards, &gu), "Pay 2 life for {G/U/P}");
        let owed = remaining_hybrid(&mana("{G/U/P}"));
        assert_eq!(owed.len(), 1);
        assert_eq!((owed[0].colors.len(), owed[0].life_cost), (2, 2));
    }

    /// The symbols a static ability lets be paid with life rather than mana (CR 601.2h: K'rrik, Son of Yawgmoth's) are no
    /// Phyrexian symbols: the announcement is worded for the symbols and the life each asks, and what is not chosen is paid
    /// with mana - a hybrid one's with either half.
    #[test]
    fn symbols_paid_with_life_by_a_static_ability_are_not_called_phyrexian() {
        static SPELL: CardDef = CardDef { name: "Black spell", cost: mana("{1}{B}{B/R}"), has_cost: true, ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&SPELL])));
        let mut game = Game::new(cards, &Setup { decks: vec![Vec::new(), Vec::new()], ..Setup::default() });
        let source = game.state.push_obj(Obj::new(cards.id_of(&SPELL), PlayerId(0), Zone::hand(PlayerId(0))));
        game.state.zone_push(Zone::hand(PlayerId(0)), source);
        let b = Label::PayLifeFor(Mana::B, Mana::B, 2);
        let br = Label::PayLifeFor(Mana::B, Mana::R, 2);
        assert_eq!(phyrexian_heading(&game, source, &[b.clone(), b.clone()]).as_deref(), Some("Black spell: choose which {B} to pay with 2 life"));
        assert_eq!(modes_detail(&game, &[b.clone(), b.clone()], false).0, "Each one not chosen is paid with {B}");
        assert_eq!(phyrexian_heading(&game, source, &[br.clone()]).as_deref(), Some("Black spell: choose which {B/R} to pay with 2 life"));
        assert_eq!(modes_detail(&game, &[br.clone()], false).0, "Each one not chosen is paid with {B} or {R}");
        let mixed = [b.clone(), br.clone()];
        assert_eq!(phyrexian_heading(&game, source, &mixed).as_deref(), Some("Black spell: choose which symbols to pay with 2 life each"));
        assert_eq!(modes_detail(&game, &mixed, false).0, "Each one not chosen is paid with mana");
        assert_eq!(label_text_in(game.cards, &b), "Pay 2 life for {B}");
        assert_eq!(label_text_in(game.cards, &br), "Pay 2 life for {B/R}");
    }

    #[test]
    fn finite_bundle_row_is_one_action_and_reports_all_outcomes() {
        fn applies(_: &dyn Query, asker: &Asker, proposal: &Proposal) -> bool {
            matches!(proposal, Proposal::ManaProduction(m) if m.player == asker.controller)
        }
        fn double(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
            if let Proposal::ManaProduction(m) = proposal { m.mana = ManaPool(m.mana.0.map(|n| n * 2)); }
        }
        static BUNDLES: [ManaPool; 2] = [ManaPool([0, 1, 0, 0, 0, 0]), ManaPool([0, 1, 0, 0, 0, 1])];
        static SOURCE: CardDef = CardDef { name: "Bundle source", types: TypeSet::of(&[CardType::Land]),
            abilities: &[mana_ability(TAP, add_one_bundle_of(&BUNDLES, 0).only_for(ManaRestriction::CumulativeUpkeep), "{T}: Add {U} or {C}{U}.")],
            labels: &["Add {U}", "Add {C}{U}"], ..CardDef::BLANK };
        static REPLACEMENT: CardDef = CardDef { name: "Bundle doubler", types: TypeSet::of(&[CardType::Enchantment]),
            replacements: &[replacement(ReplacementKind::ManaProduction, applies, double, "double")], ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &REPLACEMENT])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Setup::default() });
        let player = PlayerId(0);
        let source = game.state.push_obj(Obj::new(cards.id_of(&SOURCE), player, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        let option = ActionOption::on(ActionKind::ActivateAbility, source, 0);
        let message = option_message(&Advice::new(&game), &mut HandleSpace::new(), &option);
        assert_eq!(message.produces_alternatives.len(), 2);
        assert_eq!(message.produces_alternatives[0].len(), 1);
        assert_eq!(message.produces_alternatives[1].len(), 2);
        let modifier = game.state.push_obj(Obj::new(cards.id_of(&REPLACEMENT), player, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, modifier);
        game.state.see_statics();
        let message = option_message(&Advice::new(&game), &mut HandleSpace::new(), &option);
        assert_eq!(message.produces_alternatives[0].len(), 2);
        assert_eq!(message.produces_alternatives[1].len(), 4);
        assert_eq!(message.produces.len(), 2);
        let wire = serde_json::to_value(&message).unwrap();
        assert_eq!(wire["ProducesAlternatives"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_mana_ability_row_shows_the_total_cost_including_added_life() {
        fn reduction(_: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
            if matches!(costed, Costed::Ability(..)) {
                CostDelta { life: 3, ..CostDelta::less_to_one(2) }
            } else { CostDelta::NONE }
        }
        static SOURCE: CardDef = CardDef {
            name: "Cost row source", types: TypeSet::of(&[CardType::Artifact]),
            abilities: &[mana_ability(cost("{2}, {T}"), add(Mana::U), "{2}, {T}: Add {U}.")], ..CardDef::BLANK
        };
        static MODIFIER: CardDef = CardDef { name: "Cost row modifier", cost_changes: &[reduction], ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &MODIFIER])));
        let mut game = Game::new(cards, &Setup { decks: vec![Vec::new(), Vec::new()], ..Setup::default() });
        let me = game.state.seats().next().unwrap();
        let mut put = |def| {
            let id = game.state.push_obj(Obj::new(cards.id_of(def), me, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id); game.state.see_statics(); id
        };
        let source = put(&SOURCE); put(&MODIFIER);
        let option = ActionOption::on(ActionKind::ActivateAbility, source, 0);
        let message = option_message(&Advice::new(&game), &mut HandleSpace::new(), &option);
        assert_eq!(message.cost_text, "{1}, {T}, Pay 3 life");
        assert_eq!(message.life_cost, 3);
        assert!(message.description.contains("costs {1} and 3 life"));
        let modifier = game.state.battlefield()[1];
        game.state.zone_remove(Zone::BATTLEFIELD, modifier);
        game.state.see_statics();
        let message = option_message(&Advice::new(&game), &mut HandleSpace::new(), &option);
        assert_eq!(message.cost_text, "{2}, {T}");
        assert_eq!(message.life_cost, 0);
        assert!(!message.description.contains("(costs"));
    }

    /// An activation for an alternative cost another permanent gives (`paid_by`, CR 118.9, 602.2b) says what that costs once
    /// the cost changes meet it (CR 601.2f), not what the ability's own cost would: {0} with a {1} tax is {1}, never {4}.
    #[test]
    fn an_alternative_cost_activation_row_shows_the_alternatives_changed_total() {
        fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> { Ok(()) }
        fn a_creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
            matches!(t, Target::Object(id) if q.is_on_battlefield(id) && q.chars(id).is(CardType::Creature))
        }
        fn tax(_: &dyn Query, _: ObjectId, _: PlayerId, costed: Costed, _: &[Target]) -> CostDelta {
            if matches!(costed, Costed::Ability(..)) { CostDelta::more(1) } else { CostDelta::NONE }
        }
        fn for_nothing(_: &dyn Query, asker: &Asker, activator: PlayerId, _: ObjectId, _: &ActivatedDef) -> Option<ManaCost> {
            (activator == asker.controller).then_some(ManaCost::ZERO)
        }
        static SOURCE: CardDef = CardDef {
            name: "Alternative row source", types: TypeSet::of(&[CardType::Artifact]),
            abilities: &[
                ability(cost("{3}"), nothing, "{3}: Nothing."),
                ability(cost("{3}"), nothing, "{3}: Nothing happens to target creature.").targets(&[target(a_creature)]),
            ],
            ..CardDef::BLANK
        };
        static TAX: CardDef = CardDef { name: "Alternative row tax", cost_changes: &[tax], ..CardDef::BLANK };
        static FREE: CardDef = CardDef { name: "Alternative row free", ability_alternatives: &[for_nothing], ..CardDef::BLANK };
        static BEAR: CardDef = CardDef { name: "Alternative row bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &TAX, &FREE, &BEAR])));
        let mut game = Game::new(cards, &Setup { decks: vec![Vec::new(), Vec::new()], ..Setup::default() });
        let me = game.state.seats().next().unwrap();
        let mut put = |def| {
            let id = game.state.push_obj(Obj::new(cards.id_of(def), me, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id); game.state.see_statics(); id
        };
        let (source, free, bear) = (put(&SOURCE), put(&FREE), put(&BEAR));
        put(&TAX);
        let paid_by = Some(Grant { object: free, ability: AbilityRef::ability_alternative(cards.id_of(&FREE), 0) });
        let row = |index: u8, paid_by: Option<Grant>| {
            let mut option = ActionOption { paid_by, ..ActionOption::on(ActionKind::ActivateAbility, source, index) };
            if index == 1 {
                option.target_candidates = vec![Target::Object(bear)];
                option.targets_required = 1;
            }
            option_message(&Advice::new(&game), &mut HandleSpace::new(), &option).description
        };
        // Its own cost, {3} and the tax: {4}.
        assert!(row(0, None).contains("costs {4}"), "{}", row(0, None));
        assert!(row(1, None).contains("{4}"), "{}", row(1, None));
        // For {0} rather than its cost, the tax makes it {1}, with a target or without.
        for index in [0, 1] {
            let text = row(index, paid_by);
            assert!(text.contains("paying {0} rather than its cost") && text.contains("{1}") && !text.contains("{4}"), "{text}");
        }
    }

    /// A game dealt these two decks, top of the library first, and the objects of the first seat's opening hand.
    fn game_with(first: &[&str]) -> (Game, Vec<ObjectId>) {
        let deck = |top: &[&str]| top.iter().map(|c| c.to_string()).chain(std::iter::repeat_n("Forest".to_string(), 20)).collect::<Vec<_>>();
        let game = deal(&[deck(first), deck(&[])], 1, false, None).expect("a game");
        let seat = game.state.seats().next().expect("a seat");
        let hand = game.state.zone(Zone::hand(seat)).to_vec();
        (game, hand)
    }

    /// The row of an ability another object lends, the card view's line for it and the log's, as it goes on the stack, read in the
    /// words of the lender's text (CR 612.3): Marvin, Murderous Mimic has Goblin Chirurgeon's "Sacrifice a Goblin:
    /// Regenerate target creature.", which a change of Marvin's own text leaves and one of the Chirurgeon's changes.
    #[test]
    fn a_lent_ability_is_shown_in_the_lenders_words() {
        for (changed, says) in [(None, "Goblin:"), (Some(false), "Goblin:"), (Some(true), "Elf:")] {
            let (mut game, _) = game_with(&[]);
            let (cards, me) = (game.cards, PlayerId(0));
            let mut put = |name: &str| {
                let id = game.state.push_obj(Obj::new(cards.find(name).expect(name), me, Zone::BATTLEFIELD));
                game.state.zone_push(Zone::BATTLEFIELD, id);
                id
            };
            let (marvin, chirurgeon) = (put("Marvin, Murderous Mimic"), put("Goblin Chirurgeon"));
            game.state.see_statics();
            if let Some(lender) = changed {
                let (affected, timestamp) = (if lender { chirurgeon } else { marvin }, game.state.timestamp());
                game.state.effect_push(ContinuousEffect {
                    source: affected,
                    controller: me,
                    timestamp,
                    affected,
                    kind: EffectKind::ChangeText { from: Word::Subtype(Subtype::Goblin), to: Word::Subtype(Subtype::Elf) },
                    duration: Duration::Indefinite,
                    words: Words::NONE,
                });
            }
            let index = game.chars(marvin).abilities().position(|a| cards.ability(a).text().contains("Regenerate")).expect("the Chirurgeon's ability") as u8;
            let option = ActionOption::on(ActionKind::ActivateAbility, marvin, index);
            let row = option_message(&Advice::new(&game), &mut HandleSpace::new(), &option).description;
            assert!(row.contains(says), "the row, {changed:?}: {row}");

            let mut handles = HandleSpace::new();
            let view = crate::view::player_view(&game, me, &mut handles, &["A".into(), "B".into()], &[false, false], &HashSet::new(), &HashSet::new(), &HashSet::new());
            let shown = &view.objects.iter().find(|o| o.handle == handles.handle(marvin)).expect("Marvin").granted_abilities;
            assert!(shown.iter().any(|a| a.text.contains(says)), "the card, {changed:?}: {shown:?}");

            // The log says it as it was put on the stack (CR 113.7a).
            while !game.state.agenda.is_empty() {
                game.state.frame_remove(0);
            }
            game.state.update_turn(|t| {
                t.active = me;
                t.priority = me;
                t.set_step(Step::PrecombatMain);
            });
            game.state.frame_push(Frame::new(FrameKind::Priority));
            let mut tracker = crate::events::Tracker::new(&game);
            while game.state.stack.is_empty() {
                game.run();
                let r = game.pending().cloned().expect("a question");
                let answer = match &r.kind {
                    RequestKind::Priority { options } => {
                        let offered = options.iter().find(|o| (o.kind, o.source, o.index) == (option.kind, option.source, option.index)).expect("offered");
                        let mut action = Action::of(offered);
                        if offered.targets_required > 0 {
                            action.targets = vec![Target::Object(marvin)];
                        }
                        Answer::Act(action)
                    }
                    RequestKind::ChooseTarget { .. } => Answer::Targets(vec![Target::Object(marvin)]),
                    RequestKind::ChooseCards { cards, .. } => Answer::Cards(cards[..1].to_vec()),
                    RequestKind::PayCosts { options, .. } => Answer::Act(Action::of(options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("paid"))),
                    other => panic!("unexpected {other:?}"),
                };
                game.answer(r.id, r.player, answer).expect("a legal answer");
            }
            let put = tracker.collect(&game, &[], 0);
            let told = put.iter().find_map(|p| if let crate::events::Proto::AbilityPut { text, .. } = p { Some(text) } else { None }).expect("the ability put");
            assert!(told.contains(says), "the log, {changed:?}: {told}");
        }
    }

    /// A cast's row says the total the cost changes make wherever the card is cast from (CR 601.2f), as a hand's does: from a
    /// graveyard by the card's own flashback (CR 702.34a), and from exile by the permission an Adventure leaves (CR 716.3d),
    /// Sphere of Resistance's {1} included.
    #[test]
    fn a_cast_row_from_a_graveyard_or_exile_says_its_total() {
        let (mut game, _) = game_with(&[]);
        let (cards, me) = (game.cards, PlayerId(0));
        let mut put = |name: &str, zone: Zone| {
            let id = game.state.push_obj(Obj::new(cards.find(name).expect(name), me, zone));
            game.state.zone_push(zone, id);
            id
        };
        let think = put("Think Twice", Zone::graveyard(me));
        let giant = put("Bonecrusher Giant", Zone::exile(me));
        game.state.update_obj(giant, |o| o.on_adventure = Some(me));
        let row = |game: &Game, card: ObjectId, index: u8| option_message(&Advice::new(game), &mut HandleSpace::new(), &ActionOption::on(ActionKind::CastSpell, card, index)).description;
        // Nothing changes either cost: no total said.
        assert!(!row(&game, think, 1).contains("costs"), "{}", row(&game, think, 1));
        assert!(!row(&game, giant, 0).contains("costs"), "{}", row(&game, giant, 0));
        let sphere = game.state.push_obj(Obj::new(cards.find("Sphere of Resistance").unwrap(), me, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, sphere);
        game.state.see_statics();
        assert!(row(&game, think, 1).contains("costs {3}{U}"), "{}", row(&game, think, 1));
        assert!(row(&game, giant, 0).contains("costs {3}{R}"), "{}", row(&game, giant, 0));
    }

    /// #3859: an activation's `LifeCost` is the life its activation pays (`option_costs`), the life its own cost change adds
    /// included (CR 118.8, 601.2f by way of 602.2b): War Room's draw under a five-color commander costs {3} and 5 life, and its
    /// row says 5, as its description does; its mana ability costs none.
    #[test]
    fn war_rooms_draw_carries_the_life_its_cost_change_adds() {
        let cards = cantrip_engine::cards();
        let card = |name: &str| cards.find(name).expect(name);
        let islands = vec![card("Island"); 20];
        let mut game = Game::new(cards, &Setup {
            decks: vec![islands.clone(), islands],
            commanders: vec![vec![card("Kenrith, the Returned King")], vec![card("Kytheon, Hero of Akros")]],
            commander: true,
            shuffle: false,
            ..Default::default()
        });
        let me = game.state.turn.priority;
        let room = game.state.push_obj(Obj::new(card("War Room"), me, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, room);
        game.state.see_statics();
        let row = |index: u8| option_message(&Advice::new(&game), &mut HandleSpace::new(), &ActionOption::on(ActionKind::ActivateAbility, room, index));
        let draw = row(1);
        assert_eq!(draw.life_cost, 5);
        assert!(draw.description.contains("costs {3} and 5 life"), "{}", draw.description);
        assert_eq!(row(0).life_cost, 0, "{{T}}: Add {{C}} costs no life");
    }

    /// A cast's `LifeCost` is the life the cast pays whatever is announced (`option_costs`): the life of the way it is cast by
    /// (Snuff Out's "Pay 4 life", CR 118.9) and of its additional cost (Fumarole's "pay 3 life", CR 118.8), none for a mana
    /// cost; and the life a cost change adds (CR 118.8, 601.2f), once the one target it reads is announced (CR 601.2c):
    /// Terror of the Peaks's 3 for a spell aimed at it, beside the spell's own life, and the least of what the candidates make
    /// it where they differ - the row says each.
    #[test]
    fn a_cast_row_carries_its_own_life_and_the_life_a_cost_change_adds() {
        let (mut game, _) = game_with(&[]);
        let (cards, me) = (game.cards, PlayerId(0));
        let them = game.state.opponents(me).next().expect("an opponent");
        let put = |game: &mut Game, name: &str, owner: PlayerId, zone: Zone| {
            let id = game.state.push_obj(Obj::new(cards.find(name).expect(name), owner, zone));
            game.state.zone_push(zone, id);
            id
        };
        let fumarole = put(&mut game, "Fumarole", me, Zone::hand(me));
        let snuff = put(&mut game, "Snuff Out", me, Zone::hand(me));
        let bolt = put(&mut game, "Lightning Bolt", me, Zone::hand(me));
        let bears = put(&mut game, "Grizzly Bears", them, Zone::BATTLEFIELD);
        game.state.see_statics();
        let life = |game: &Game, card: ObjectId, index: u8, candidates: &[ObjectId]| {
            let mut option = ActionOption::on(ActionKind::CastSpell, card, index);
            option.target_candidates = candidates.iter().map(|&id| Target::Object(id)).collect();
            option.targets_required = u32::from(!candidates.is_empty());
            option_message(&Advice::new(game), &mut HandleSpace::new(), &option).life_cost
        };
        assert_eq!(life(&game, fumarole, 0, &[]), 3, "Fumarole's additional cost");
        assert_eq!(life(&game, snuff, 1, &[bears]), 4, "Snuff Out cast for its alternative cost");
        assert_eq!(life(&game, snuff, 0, &[bears]), 0, "Snuff Out cast for its mana cost");
        assert_eq!(life(&game, bolt, 0, &[bears]), 0, "no life anywhere");
        // An opponent's Terror of the Peaks: 3 life more for a spell that targets it.
        let terror = put(&mut game, "Terror of the Peaks", them, Zone::BATTLEFIELD);
        game.state.see_statics();
        assert_eq!(life(&game, bolt, 0, &[terror]), 3);
        assert_eq!(life(&game, snuff, 1, &[terror]), 7, "the way's 4 and the change's 3");
        assert_eq!(life(&game, snuff, 1, &[terror, bears]), 4, "the least of the candidates'");
        // The row says what the cast pays with each candidate, the way's own 4 life with the 3 the change adds: 7 at Terror,
        // 4 at the Bears.
        let mut option = ActionOption::on(ActionKind::CastSpell, snuff, 1);
        option.target_candidates = vec![Target::Object(terror), Target::Object(bears)];
        option.targets_required = 1;
        let row = option_message(&Advice::new(&game), &mut HandleSpace::new(), &option).description;
        assert!(row.contains("{0} and 7 life targeting Terror of the Peaks, {0} and 4 life targeting Grizzly Bears"), "{row}");
        assert_eq!(life(&game, fumarole, 0, &[]), 3, "targets chosen as it is cast are not known yet");
    }

    /// An activation with life of its own whose cost a change raises by the target it is announced with (CR 601.2c, 601.2f by
    /// way of 602.2b): its row says what it pays with each candidate, its own 2 life with the 3 the change adds aimed at the
    /// guarded creature, and its `LifeCost` the least of them.
    #[test]
    fn an_activation_row_says_its_own_life_with_what_a_change_adds_for_each_target() {
        fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> { Ok(()) }
        fn a_creature(q: &dyn Query, _: &Asker, t: Target) -> bool {
            matches!(t, Target::Object(id) if q.is_on_battlefield(id) && q.chars(id).is(CardType::Creature))
        }
        fn guarded(_: &dyn Query, source: ObjectId, _: PlayerId, costed: Costed, targets: &[Target]) -> CostDelta {
            let aimed = matches!(costed, Costed::Ability(..)) && targets.contains(&Target::Object(source));
            if aimed { CostDelta::life(3) } else { CostDelta::NONE }
        }
        static SOURCE: CardDef = CardDef {
            name: "Life row source", types: TypeSet::of(&[CardType::Artifact]),
            abilities: &[ability(Cost::mana(mana("{1}")).plus_life(2), nothing, "{1}, Pay 2 life: Nothing happens to target creature.")
                .targets(&[target(a_creature)])],
            ..CardDef::BLANK
        };
        static GUARDED: CardDef = CardDef {
            name: "Life row guard", types: TypeSet::of(&[CardType::Creature]), power: Some(1), toughness: Some(1), cost_changes: &[guarded],
            ..CardDef::BLANK
        };
        static BEAR: CardDef = CardDef { name: "Life row bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &GUARDED, &BEAR])));
        let mut game = Game::new(cards, &Setup { decks: vec![Vec::new(), Vec::new()], ..Setup::default() });
        let me = game.state.seats().next().unwrap();
        let mut put = |def| {
            let id = game.state.push_obj(Obj::new(cards.id_of(def), me, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id); game.state.see_statics(); id
        };
        let (source, guard, bear) = (put(&SOURCE), put(&GUARDED), put(&BEAR));
        let mut option = ActionOption::on(ActionKind::ActivateAbility, source, 0);
        option.target_candidates = vec![Target::Object(guard), Target::Object(bear)];
        option.targets_required = 1;
        let message = option_message(&Advice::new(&game), &mut HandleSpace::new(), &option);
        assert!(
            message.description.contains("{1} and 5 life targeting Life row guard, {1} and 2 life targeting Life row bear"),
            "{}",
            message.description
        );
        assert_eq!(message.life_cost, 2);
    }

    /// An option whose cost has no life part and that nothing in play could change says 0, and the cost changes are not asked:
    /// a card that changes costs only does so on the battlefield, and the guard is the game's, never the card table's.
    #[test]
    fn an_option_with_no_life_asks_no_cost_change() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static ASKED: AtomicUsize = AtomicUsize::new(0);
        fn counted(_: &dyn Query, _: ObjectId, _: PlayerId, _: Costed, _: &[Target]) -> CostDelta {
            ASKED.fetch_add(1, Ordering::Relaxed);
            CostDelta::NONE
        }
        fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> { Ok(()) }
        static SOURCE: CardDef = CardDef {
            name: "Lifeless row source", types: TypeSet::of(&[CardType::Artifact]),
            abilities: &[ability(cost("{1}"), nothing, "{1}: Nothing.")], ..CardDef::BLANK
        };
        static COUNTER: CardDef = CardDef { name: "Lifeless row counter", types: TypeSet::of(&[CardType::Artifact]), cost_changes: &[counted], ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&SOURCE, &COUNTER])));
        let mut game = Game::new(cards, &Setup { decks: vec![Vec::new(), Vec::new()], ..Setup::default() });
        let me = game.state.seats().next().unwrap();
        let source = game.state.push_obj(Obj::new(cards.id_of(&SOURCE), me, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, source);
        let counter = game.state.push_obj(Obj::new(cards.id_of(&COUNTER), me, Zone::hand(me)));
        game.state.zone_push(Zone::hand(me), counter);
        game.state.see_statics();
        let option = ActionOption::on(ActionKind::ActivateAbility, source, 0);
        let copies = advice_copies();
        assert_eq!(option_costs(&Advice::new(&game), me, &option).life, 0);
        assert_eq!(ASKED.load(Ordering::Relaxed), 0, "nothing in play changes costs: no change is asked");
        assert_eq!(advice_copies(), copies, "and no copy of the game is made");
        // On the battlefield it is asked, and adds no life.
        let in_play = game.state.push_obj(Obj::new(cards.id_of(&COUNTER), me, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, in_play);
        game.state.see_statics();
        assert_eq!(option_costs(&Advice::new(&game), me, &option).life, 0);
        assert!(ASKED.load(Ordering::Relaxed) > 0, "a cost changer in play is asked");
    }

    /// A prompt's options share one copy of the game for what they ask of a frame's view (`Advice`): with Thalia, Guardian of
    /// Thraben and War Room in play - a change to spells' costs and one to an ability's own - a priority prompt with casts,
    /// activations and mana abilities copies the game once, its rows saying what each costs; with no cost changer, not at all.
    #[test]
    fn a_prompt_copies_the_game_at_most_once() {
        let cards = cantrip_engine::cards();
        let card = |name: &str| cards.find(name).expect(name);
        let islands = vec![card("Island"); 20];
        let mut game = Game::new(cards, &Setup {
            decks: vec![islands.clone(), islands],
            commanders: vec![vec![card("Kenrith, the Returned King")], vec![card("Kytheon, Hero of Akros")]],
            commander: true,
            shuffle: false,
            ..Default::default()
        });
        let me = game.state.turn.priority;
        let put = |game: &mut Game, name: &str, zone: Zone| {
            let id = game.state.push_obj(Obj::new(card(name), me, zone));
            game.state.zone_push(zone, id);
            id
        };
        let hand: Vec<ObjectId> = ["Lightning Bolt", "Fumarole", "Snuff Out", "Grizzly Bears"].iter().map(|n| put(&mut game, n, Zone::hand(me))).collect();
        let lands: Vec<ObjectId> = (0..3).map(|_| put(&mut game, "Island", Zone::BATTLEFIELD)).collect();
        game.state.see_statics();
        let mut options: Vec<ActionOption> = hand.iter().map(|&c| ActionOption::on(ActionKind::CastSpell, c, 0)).collect();
        options.push(ActionOption::on(ActionKind::CastSpell, hand[2], 1));
        options.extend(lands.iter().map(|&l| ActionOption::on(ActionKind::ActivateAbility, l, 0)));
        let rows_of = |game: &Game, options: &[ActionOption]| {
            let request = Request { id: 1, player: me, may_cancel: false, words: None, kind: RequestKind::Priority { options: options.to_vec() } };
            let before = advice_copies();
            let (payload, _) = prompt(game, &request, &mut HandleSpace::new()).expect("a prompt");
            let PromptPayload::PriorityPromptMessage(p) = payload else { panic!("a priority prompt") };
            (advice_copies() - before, p.options)
        };
        // No cost changer in play: the rows ask nothing of a copy, and say the life their costs ask. No row guesses whether it
        // can be paid: its cost goes as data, and that is the client's to judge.
        let (copies, rows) = rows_of(&game, &options);
        assert_eq!(copies, 0, "no copy without a cost changer");
        assert_eq!(rows.iter().map(|r| r.life_cost).collect::<Vec<_>>(), [0, 3, 0, 0, 4, 0, 0, 0]);
        // What each costs goes as data: Lightning Bolt's {R}, Snuff Out's 4 life rather than its mana, an Island's {T}.
        assert_eq!((rows[0].cost.generic, rows[0].cost.colored.clone()), (0, vec![ColorView::Red]));
        assert!(rows[4].cost.generic == 0 && rows[4].cost.colored.is_empty(), "{:?}", rows[4].cost);
        assert!(rows[5].cost.tap && !rows[0].cost.tap);
        // War Room's own change is in play: one copy, and its draw says its 5 life.
        let room = put(&mut game, "War Room", Zone::BATTLEFIELD);
        game.state.see_statics();
        options.push(ActionOption::on(ActionKind::ActivateAbility, room, 0));
        options.push(ActionOption::on(ActionKind::ActivateAbility, room, 1));
        let (copies, rows) = rows_of(&game, &options);
        assert_eq!(copies, 1, "one copy for every row");
        assert_eq!(rows.iter().map(|r| r.life_cost).collect::<Vec<_>>(), [0, 3, 0, 0, 4, 0, 0, 0, 0, 5]);
        // Thalia taxes the noncreature spells: still one copy.
        put(&mut game, "Thalia, Guardian of Thraben", Zone::BATTLEFIELD);
        game.state.see_statics();
        let (copies, rows) = rows_of(&game, &options);
        assert_eq!(copies, 1, "one copy for every row");
        assert!(rows[0].description.contains("costs {1}{R}"), "{}", rows[0].description);
        assert_eq!((rows[0].cost.generic, rows[0].cost.colored.clone()), (1, vec![ColorView::Red]), "the total, tax and all");
        assert!(!rows[3].description.contains("costs"), "a creature spell is not taxed: {}", rows[3].description);
    }

    /// A payment says what it pays for: a spell being cast (CR 601.2a: on the stack from the start), an activated ability of
    /// the source being activated (CR 602.2: Krumar Initiate's "{X}{B}, {T}, Pay X life"), a face-down permanent being turned
    /// face up (CR 116.2b) or another special action (CR 116.2g: taking a companion) - and nothing for a payment of another
    /// object than the action's (a mana ability activated while that other cost is paid).
    #[test]
    fn a_payment_says_what_it_pays_for() {
        let (mut game, hand) = game_with(&["Lightning Bolt"]);
        let (cards, me) = (game.cards, PlayerId(0));
        let put = |game: &mut Game, name: &str, zone: Zone| {
            let id = game.state.push_obj(Obj::new(cards.find(name).expect(name), me, zone));
            game.state.zone_push(zone, id);
            id
        };
        let krumar = put(&mut game, "Krumar Initiate", Zone::BATTLEFIELD);
        let bolt = put(&mut game, "Lightning Bolt", Zone::STACK);
        let bears = put(&mut game, "Grizzly Bears", Zone::BATTLEFIELD);
        let manifested = cards.face_down_values(FaceDown::Manifested);
        game.state.update_obj(bears, |o| { o.face_down = true; o.marks.face_down_as = Some(manifested); });
        game.state.see_statics();
        let turn_up = game.chars(bears).abilities().position(|a| cards.turn_up(a).is_some()).expect("a manifested creature card turns face up") as u8;
        let paying = |game: &mut Game, kind: ActionKind, source: ObjectId, index: u8, asked: ObjectId| {
            let mut frame = Frame::new(FrameKind::Act { player: me });
            frame.answers.push((Some(me), Answer::Act(Action::of(&ActionOption::on(kind, source, index)))));
            game.state.frame_push(frame);
            let what = pays_for(game, asked);
            game.state.frame_remove(game.state.agenda.len() - 1);
            what
        };
        assert_eq!(paying(&mut game, ActionKind::ActivateAbility, krumar, 0, krumar), PAYS_FOR_ACTIVATION, "Krumar Initiate's ability is activated");
        assert_eq!(paying(&mut game, ActionKind::CastSpell, hand[0], 0, bolt), PAYS_FOR_CAST, "a spell on the stack is being cast");
        assert_eq!(paying(&mut game, ActionKind::ActivateAbility, bears, turn_up, bears), PAYS_FOR_TURN_FACE_UP, "turning it face up");
        assert_eq!(paying(&mut game, ActionKind::TakeCompanion, hand[0], 0, hand[0]), PAYS_FOR_SPECIAL_ACTION, "taking a companion");
        assert_eq!(paying(&mut game, ActionKind::ActivateAbility, krumar, 0, hand[0]), "", "a payment for another object");
        assert_eq!(paying(&mut game, ActionKind::ActivateAbility, krumar, 0, bolt), "", "a spell on the stack, but no cast under way");
        assert_eq!(pays_for(&game, krumar), "", "no action under way");
        // An effect that casts a spell as it resolves (CR 608.2g): the spell it put on the stack, the newest object there, is
        // being cast; the object resolving, paying for its own "unless" (a payment it asks of a player), is not.
        let resolving = |game: &mut Game, serial: u32, asked: ObjectId| {
            game.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
            let what = pays_for(game, asked);
            game.state.frame_remove(game.state.agenda.len() - 1);
            what
        };
        let item = StackItem { chosen: None, event_amount: None, kind: StackKind::Spell, object: bolt,
            ability: AbilityRef { card: game.chars(bolt).card, index: 0 }, controller: me, inline_targets: [Target::None; 16],
            target_count: 0, inline_spec_of: [0; 16], x: 0, kicked: 0, counted: 0, paid: 0, way: 0, modes: 0, choice: 0,
            subject: Target::None, data: [0; 2], members: Default::default(), serial: 7, gift: None, shares: StackItem::NO_SHARES,
            opponent_choosing: None, spill: 0, exile_instead: ExileInsteads::NONE, flashback: false, attacking: false, since: 0,
            tapped_since: 0, copied: false, cast_known: u32::MAX, acquired: Acquired::OWN, instance: AbilityAcquisition::OWN,
            words: Words::NONE };
        game.state.stack_push(item);
        assert_eq!(resolving(&mut game, 7, bolt), "", "the spell resolving pays for no cast of its own");
        let cast = put(&mut game, "Lightning Bolt", Zone::STACK);
        assert_eq!(resolving(&mut game, 7, cast), PAYS_FOR_CAST, "a spell the resolving one casts");
        assert_eq!(resolving(&mut game, 7, bolt), "", "an older object on the stack is not the one proposed");
        // The face-down permanent's real name is in no wire field of the prompt: `spell` is its handle, and every seat's view
        // of it is what that seat may see.
        let request = Request { id: 1, player: me, may_cancel: true, words: None, kind: RequestKind::PayCosts {
            source: bears, total: ManaCost::ZERO, remaining: ManaCost::ZERO, options: Vec::new(), mana_abilities: true, announcing: false,
            x: 0, most: 0, least: 0, loyalty: false, attackers: Vec::new(), blockers: None, life: 0, governs: "", assist: AssistStep::None, x_cost: None } };
        let mut frame = Frame::new(FrameKind::Act { player: me });
        frame.answers.push((Some(me), Answer::Act(Action::of(&ActionOption::on(ActionKind::ActivateAbility, bears, turn_up)))));
        game.state.frame_push(frame);
        let (payload, _) = prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt");
        let PromptPayload::PayCostsPromptMessage(p) = payload else { panic!("a payment") };
        assert_eq!(p.pays_for, PAYS_FOR_TURN_FACE_UP);
        assert!(!serde_json::to_string(&p).unwrap().contains("Grizzly Bears"));
    }

    #[test]
    fn wide_number_range_projects_without_enumerating_values() {
        let (game, hand) = game_with(&["Forest"]);
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseNumber { source: hand[0], least: 1, most: u32::MAX, heading: "Put counters" } };
        let (payload, _) = prompt(&game, &request, &mut HandleSpace::new()).expect("a bounded numeric prompt");
        let json = serde_json::to_value(payload).unwrap();
        assert_eq!(json["Least"], 1); assert_eq!(json["Most"], u32::MAX);
        assert_eq!(json["Heading"], "Put counters"); assert!(json.get("Modes").is_none());
        assert!(json.to_string().len() < 512);
    }
    #[test]
    fn a_bounded_x_sends_its_bound_and_a_defined_x_chooses_nothing() {
        // "You may pay {X}, where X is less than or equal to ..." (CR 107.3f): the bound goes out as `MostX` while X is
        // chosen; an X the text defines (CR 107.3c) is no choice, and no bound is sent.
        static ASK: Question = Question::new("Pay", "pay {cost}?", "", "Pay {cost}", "Don't pay");
        let (game, hand) = game_with(&["Forest"]);
        let unless = |x: Option<u32>, x_most: Option<u32>, total: u32| Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::UnlessPays { source: hand[0], subject: hand[0], total: ManaCost { generic: total, ..ManaCost::ZERO },
                remaining: ManaCost::ZERO, life: 0, life_payable: true, question: &ASK, payment: &ASK, options: Vec::new(), x, x_most, times: None,
                removes: None, parts: Box::default(), x_of_part: false } };
        let (payload, _) = prompt(&game, &unless(Some(2), Some(3), 2), &mut HandleSpace::new()).unwrap();
        let PromptPayload::UnlessPaysPromptMessage(p) = payload else { panic!("a payment") };
        assert!(p.choosing_x);
        assert_eq!((p.x, p.most_x), (2, Some(3)));
        assert!(serde_json::to_string(&p).unwrap().contains(r#""MostX":3"#));
        let (payload, _) = prompt(&game, &unless(None, None, 2), &mut HandleSpace::new()).unwrap();
        let PromptPayload::UnlessPaysPromptMessage(p) = payload else { panic!("a payment") };
        assert!(!p.choosing_x);
        assert_eq!((p.most_x, p.total.as_str()), (None, "{2}"));
        assert!(!serde_json::to_string(&p).unwrap().contains("MostX"));
    }
    /// An X paid in life (Toxic Deluge's "As an additional cost to cast this spell, pay X life", CR 107.3, 119.4) is announced
    /// saying so, with as much as leaves the player alive as the most the dock advises (KI-175); an X paid in mana is not.
    #[test]
    fn an_x_paid_in_life_is_announced_as_life() {
        let (game, hand) = game_with(&["Toxic Deluge", "Forest"]);
        let announcing = |source: ObjectId| Request { id: 1, player: PlayerId(0), may_cancel: true, words: None,
            kind: RequestKind::PayCosts { source, total: mana("{2}{B}"), remaining: mana("{2}{B}"), options: Vec::new(), mana_abilities: false,
                announcing: true, x: 3, most: 20, least: 0, loyalty: false, attackers: Vec::new(), blockers: None, life: 0, governs: "",
                assist: AssistStep::None, x_cost: None } };
        let deluge = hand.iter().copied().find(|&id| game.chars(id).name == "Toxic Deluge").expect("the Deluge in hand");
        let (payload, _) = prompt(&game, &announcing(deluge), &mut HandleSpace::new()).unwrap();
        let PromptPayload::PayCostsPromptMessage(p) = payload else { panic!("an announcement") };
        assert!(p.x_paid_in_life && p.has_x);
        assert_eq!(p.most_affordable, game.state.player(PlayerId(0)).life - 1);
        // Where no life may be paid the engine announces X up to 0 (CR 119.8: Yasharn), and the advice is none either.
        let mut banned = announcing(deluge);
        if let RequestKind::PayCosts { most, .. } = &mut banned.kind { *most = 0; }
        let (payload, _) = prompt(&game, &banned, &mut HandleSpace::new()).unwrap();
        let PromptPayload::PayCostsPromptMessage(p) = payload else { panic!("an announcement") };
        assert_eq!((p.x_paid_in_life, p.most_affordable), (true, 0));
        let forest = hand.iter().copied().find(|&id| game.chars(id).name == "Forest").expect("a Forest in hand");
        let (payload, _) = prompt(&game, &announcing(forest), &mut HandleSpace::new()).unwrap();
        let PromptPayload::PayCostsPromptMessage(p) = payload else { panic!("an announcement") };
        assert!(!p.x_paid_in_life);
    }

    /// A part of a cost says what it is in its own words: where its objects are chosen, with the total they must come to, and in the
    /// question whether to pay it as something resolves, where an X that is its number is said to be.
    #[test]
    fn a_part_of_a_cost_goes_out_in_its_own_words() {
        static ASK: Question = Question::new("Pay", "pay {cost}?", "", "Pay {cost}", "Don't pay");
        let (game, hand) = game_with(&["Forest", "Forest"]);
        let request = |kind| Request { id: 1, player: PlayerId(0), may_cancel: false, words: None, kind };
        let choose = |of: &'static str, words: &str| {
            let rule = Selection { goal: Some(cantrip_state::Goal { least: 3, of, worth: vec![2, 1] }), pays: Some(words.into()), ..Selection::new(Count::AnyNumber) };
            let ask = request(RequestKind::ChooseCards { source: hand[0], purpose: Purpose::ExileToPay, cards: hand.clone(), rule: Box::new(rule) });
            let (payload, _) = prompt(&game, &ask, &mut HandleSpace::new()).unwrap();
            let PromptPayload::ChooseCardsPromptMessage(p) = payload else { panic!("a choice of cards") };
            assert!(!p.verdict.complete, "none comes to 3");
            (p.pays, p.kind, p.minimum_power, p.powers, p.minimum_mana_value, p.mana_values)
        };
        assert_eq!(choose("power", "Tap creatures"), ("Tap creatures".into(), "".into(), 3, vec![2, 1], 0, vec![]));
        assert_eq!(choose("mana value", "Collect evidence 3"), ("Collect evidence 3".into(), "".into(), 0, vec![], 3, vec![2, 1]));
        assert_eq!(choose("black mana symbols", "Exile cards"), ("Exile cards".into(), "black mana symbols".into(), 0, vec![], 3, vec![2, 1]));

        let ask = request(RequestKind::UnlessPays { source: hand[0], subject: hand[0], total: ManaCost::ZERO, remaining: ManaCost::ZERO, life: 0, life_payable: true,
            question: &ASK, payment: &ASK, options: Vec::new(), x: Some(3), x_most: None, times: None, removes: None, parts: Box::new(["Collect evidence 3".into()]), x_of_part: true });
        let (payload, _) = prompt(&game, &ask, &mut HandleSpace::new()).unwrap();
        let json = serde_json::to_value(payload).unwrap();
        assert_eq!((&json["Parts"], &json["XOfPart"]), (&serde_json::json!(["Collect evidence 3"]), &serde_json::json!(true)));
    }

    /// Under Sphere of Safety, "unless their controller pays {X} for each of those creatures" (CR 107.3c), each attack's cost
    /// goes out saying it contains {X} though its text is the mana it comes to, and the advice on the mana for a total says
    /// Rosheen Meanderer's four, "only on costs that contain {X}", pay a total with it and none without (CR 106.6, 508.1h):
    /// the prompt as the game asks it, not one made by hand.
    #[test]
    fn an_attack_cost_with_x_goes_out_saying_so_with_the_mana_that_may_pay_it() {
        let text = include_str!("../../../scenarios/attack-cost-advice-counts-rosheen-meanderers-mana-for-sphere-of-safetys-x-total-alone.cantrip");
        let prefix = text.split("? Combat.AttackMana").next().unwrap();
        let script = cantrip_script::GameScript::parse(&format!("{prefix}[Handover Bot1.Attack]\n"), "sphere-advice").expect("the script parses");
        let result = cantrip_script::run(&script).unwrap_or_else(|f| panic!("{}\n{}", f.message, f.report));
        assert!(result.handed_over, "handed over at the declaration of attackers");
        let request = result.game.pending().cloned().expect("a declaration of attackers");
        let (payload, _) = prompt(&result.game, &request, &mut HandleSpace::new()).expect("a prompt");
        let PromptPayload::DeclareAttackersPromptMessage(p) = payload else { panic!("not a declaration of attackers") };
        // Memnite and Rosheen Meanderer, each {X} at 1 (one enchantment), written as the {1} it comes to.
        assert_eq!(p.costs.len(), 2, "{:?}", p.costs);
        assert!(p.costs.iter().all(|c| c.contains_x && c.cost == "{1}" && c.mana_value == 1), "{:?}", p.costs);
        assert_eq!((p.can_pay, p.can_pay_costs, p.can_pay_x_costs), (0, 0, 4));
        let wire = serde_json::to_value(&p).unwrap();
        assert_eq!(wire["Costs"][0]["ContainsX"], true);
        assert_eq!(wire["CanPayXCosts"], 4);
    }

    /// The game at the declaration of attackers a scenario's text leads to (up to `stop`, then handed over at Bot1's `Attack`),
    /// with the request.
    fn at_the_declaration(text: &str, stop: &str) -> (Game, Request) {
        let prefix = text.split(stop).next().unwrap();
        let script = cantrip_script::GameScript::parse(&format!("{prefix}[Handover Bot1.Attack]\n"), "attack-payment").expect("the script parses");
        let result = cantrip_script::run(&script).unwrap_or_else(|f| panic!("{}\n{}", f.message, f.report));
        assert!(result.handed_over, "handed over at the declaration of attackers");
        let request = result.game.pending().cloned().expect("a declaration of attackers");
        (result.game, request)
    }

    /// The eligible creatures of a declaration of attackers named `name`, in the order the question lists them.
    fn eligible_named(game: &Game, request: &Request, name: &str) -> Vec<ObjectId> {
        let RequestKind::DeclareAttackers { eligible, .. } = &request.kind else { panic!("not a declaration of attackers") };
        eligible.iter().copied().filter(|&id| game.cards.get(game.state.obj(id).card).name == name).collect()
    }

    /// A check of a declaration of attackers says whether its mana total could be paid, read with the attackers it taps tapped
    /// (CR 508.1f-j): under Sphere of Safety ({X} at 1 an attack) with Supportive Parents ("Tap two untapped creatures you
    /// control: Add one mana of any color"), two Memnites and an Island, one Memnite's {1} could be paid (Parents taps itself
    /// and the other Memnite) but both Memnites' {2} could not - Parents has no second creature to tap - though the mana there
    /// is before anything attacks is 2. The game is as it was after each check.
    #[test]
    fn a_checked_declaration_says_whether_its_mana_could_be_paid_with_its_attackers_tapped() {
        let text = include_str!("../../../scenarios/attack-cost-advice-is-judged-for-each-declaration-with-supportive-parents-tapping-two-creatures.cantrip");
        let (mut game, request) = at_the_declaration(text, "? Combat.AttackMana");
        let RequestKind::DeclareAttackers { players, can_pay_total, .. } = &request.kind else { panic!() };
        assert_eq!((can_pay_total.without_x, can_pay_total.with_x), (2, 2));
        let bot2 = Target::Player(players[0]);
        let memnites = eligible_named(&game, &request, "Memnite");
        assert_eq!(memnites.len(), 2);
        let before = (game.state.mark(), game.log.len(), game.state.clone());
        let check = |game: &mut Game, attacks: &[(ObjectId, Target)]| {
            let mut verdict = attacks_verdict_of(game, &request, attacks, &mut HandleSpace::new()).expect("a verdict");
            with_attack_payment(game, attacks, &mut verdict);
            (verdict.complete, verdict.payable, verdict.can_pay_x_costs)
        };
        assert_eq!(check(&mut game, &[(memnites[0], bot2)]), (true, true, 2));
        assert_eq!(check(&mut game, &[(memnites[0], bot2), (memnites[1], bot2)]), (true, false, 1));
        assert_eq!(check(&mut game, &[]), (true, true, 0));
        assert!((game.state.mark(), game.log.len()) == (before.0, before.1) && game.state == before.2, "a check changed the game");
    }

    /// A yield a mana ability doesn't state is worked out for a checked declaration (Gaea's Cradle's "Add {G} for each creature
    /// you control": 2 with two Memnites, tapped by attacking or not), so under Propaganda ({2} an attack) one Memnite's {2} is
    /// judged payable and both Memnites' {4} not - though the prompt's own reading before anything attacks is not known
    /// (`mana::available::attack_total_payable`'s own test has a reading that can't be judged said so, never payable).
    #[test]
    fn a_checked_declaration_works_out_an_unstated_yield() {
        let text = include_str!("../../../scenarios/attack-cost-advice-works-out-gaeas-cradles-mana-for-each-declaration.cantrip");
        let (mut game, request) = at_the_declaration(text, "? Combat.AttackMana");
        let RequestKind::DeclareAttackers { players, can_pay_total, .. } = &request.kind else { panic!() };
        assert_eq!(can_pay_total.without_x, u32::MAX, "the prompt's reading leaves Cradle's yield not known");
        let bot2 = Target::Player(players[0]);
        let memnites = eligible_named(&game, &request, "Memnite");
        let check = |game: &mut Game, request: &Request, attacks: &[(ObjectId, Target)]| {
            let mut verdict = attacks_verdict_of(game, request, attacks, &mut HandleSpace::new()).expect("a verdict");
            with_attack_payment(game, attacks, &mut verdict);
            (verdict.payable, verdict.unjudged, verdict.can_pay_costs)
        };
        assert_eq!(check(&mut game, &request, &[(memnites[0], bot2)]), (true, false, 2));
        assert_eq!(check(&mut game, &request, &[(memnites[0], bot2), (memnites[1], bot2)]), (false, false, 2));
    }

    /// The mana a declaration has leaves out the mana of an attacker attacking taps (CR 508.1f), and only that: under
    /// Propaganda ({2} an attack) with Esika, God of the Tree (vigilance, CR 702.20b), Llanowar Elves and an Island, 3 before
    /// anything attacks; the Elves attacking leave 2 (their own {G} is gone), Esika attacking leaves all 3, and both together
    /// leave 2 for their {4}.
    #[test]
    fn a_checked_declaration_leaves_out_the_mana_of_an_attacker_it_taps_and_keeps_a_vigilant_ones() {
        let text = include_str!("../../../scenarios/attack-cost-advice-keeps-a-vigilant-creatures-mana-and-takes-an-attacking-llanowar-elves.cantrip");
        let (mut game, request) = at_the_declaration(text, "? Combat.AttackMana");
        let RequestKind::DeclareAttackers { players, can_pay_total, .. } = &request.kind else { panic!() };
        assert_eq!(can_pay_total.without_x, 3);
        let bot2 = Target::Player(players[0]);
        let (elves, esika) = (eligible_named(&game, &request, "Llanowar Elves")[0], eligible_named(&game, &request, "Esika, God of the Tree")[0]);
        let check = |game: &mut Game, attacks: &[(ObjectId, Target)]| {
            let mut verdict = attacks_verdict_of(game, &request, attacks, &mut HandleSpace::new()).expect("a verdict");
            with_attack_payment(game, attacks, &mut verdict);
            (verdict.payable, verdict.can_pay_costs)
        };
        assert_eq!(check(&mut game, &[(elves, bot2)]), (true, 2));
        assert_eq!(check(&mut game, &[(esika, bot2)]), (true, 3));
        assert_eq!(check(&mut game, &[(elves, bot2), (esika, bot2)]), (false, 2));
    }

    /// A search says the zones it searches (CR 701.23a), in the order it lists their cards, the library last, and names one
    /// that holds no card: "search their graveyard, hand, and library" with an empty graveyard is still a search of it.
    #[test]
    fn a_search_sends_the_zones_it_searches_in_the_order_it_lists_them() {
        let (game, hand) = game_with(&["Forest"]);
        let seat = game.state.seats().next().expect("a seat");
        let zones_of = |zones: ZoneKinds| {
            let request = Request { id: 1, player: seat, may_cancel: false, words: None,
                kind: RequestKind::SearchLibrary { source: hand[0], library: hand.clone(), rule: Box::new(Selection::new(Count::UpTo(1))),
                    destination: SearchDestination::Exile, zones } };
            let (payload, _) = prompt(&game, &request, &mut HandleSpace::new()).unwrap();
            let PromptPayload::SearchLibraryPromptMessage(p) = payload else { panic!("a search") };
            let json = serde_json::to_value(&p).unwrap()["Zones"].clone();
            (p.zones, json)
        };
        let (library, json) = zones_of(ZoneKinds::of(&[ZoneKind::Library]));
        assert_eq!(library, vec![ZoneKindView::Library]);
        assert_eq!(json, serde_json::json!(["Library"]));
        let (three, _) = zones_of(ZoneKinds::of(&[ZoneKind::Library, ZoneKind::Hand, ZoneKind::Graveyard]));
        assert_eq!(three, vec![ZoneKindView::Graveyard, ZoneKindView::Hand, ZoneKindView::Library]);
        // The library search could not be made: only the other zones were searched.
        let (forbidden, _) = zones_of(ZoneKinds::of(&[ZoneKind::Graveyard, ZoneKind::Hand]));
        assert_eq!(forbidden, vec![ZoneKindView::Graveyard, ZoneKindView::Hand]);
        let (outside, _) = zones_of(ZoneKinds::of(&[ZoneKind::Sideboard, ZoneKind::Library]));
        assert_eq!(outside, vec![ZoneKindView::Sideboard, ZoneKindView::Library]);
    }
    #[test]
    fn wide_number_small_range_control_retains_the_modes_wire_shape() {
        let (game, hand) = game_with(&["Forest"]);
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseNumber { source: hand[0], least: 5, most: 7, heading: "Put counters" } };
        let (payload, _) = prompt(&game, &request, &mut HandleSpace::new()).unwrap();
        let PromptPayload::ChooseModesPromptMessage(p) = payload else { panic!("legacy modes") };
        assert_eq!(p.modes, ["5", "6", "7"]); assert_eq!(p.eligible, [0, 1, 2]);
        assert_eq!(p.heading, "Put counters");
    }
    #[test]
    fn wide_number_answers_roundtrip_exact_values_and_reject_invalid_values_without_clamping() {
        let (game, hand) = game_with(&["Forest"]); let mut handles = HandleSpace::new();
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseNumber { source: hand[0], least: 300, most: u32::MAX, heading: "Put counters" } };
        for value in [300, 65535, u32::MAX] {
            let native = Answer::Announce(value);
            let payload = crate::answer::payload_of(&native, &request, &mut handles, &game);
            let bytes = serde_json::to_vec(&payload).unwrap(); let read: AnswerPayload = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(crate::answer::translate(&read, &request, &handles, &game).ok(), Some(native));
        }
        assert!(crate::answer::translate(&AnswerPayload::NumberChosenAnswer(NumberChosenAnswer { value: 299 }), &request, &handles, &game).is_err());
        assert!(serde_json::from_str::<AnswerPayload>(r#"{"$type":"NumberChosenAnswer","Value":4294967296}"#).is_err());
        assert!(serde_json::from_str::<AnswerPayload>(r#"{"$type":"NumberChosenAnswer","Value":-1}"#).is_err());
        let (payload, _) = prompt(&game, &request, &mut handles).unwrap();
        assert_eq!(crate::answer::translate(&payload.default_answer(), &request, &handles, &game).ok(), Some(Answer::Announce(300)));
    }
    #[test]
    fn wide_number_small_high_range_retains_modes_and_exact_native_answer_values() {
        let (game, hand) = game_with(&["Forest"]); let mut handles = HandleSpace::new();
        for (least, most) in [(u32::MAX - 1, u32::MAX), (i32::MAX as u32 - 1, i32::MAX as u32 + 1)] {
            let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None,
                kind: RequestKind::ChooseNumber { source: hand[0], least, most, heading: "Put counters" } };
            let (payload, _) = prompt(&game, &request, &mut handles).unwrap();
            let PromptPayload::ChooseModesPromptMessage(p) = payload else { panic!("small ranges retain modes") };
            assert_eq!(p.modes, (least..=most).map(|n| n.to_string()).collect::<Vec<_>>());
            for value in least..=most {
                let native = Answer::Announce(value);
                let payload = crate::answer::payload_of(&native, &request, &mut handles, &game);
                let bytes = serde_json::to_vec(&payload).unwrap(); let read: AnswerPayload = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(crate::answer::translate(&read, &request, &handles, &game).ok(), Some(native));
                if value <= i32::MAX as u32 { assert!(matches!(read, AnswerPayload::AnnounceAnswer(_)), "existing representable answer shape"); }
            }
            assert!(crate::answer::translate(&AnswerPayload::ModesChosenAnswer(ModesChosenAnswer { modes: vec![(most - least + 1) as i32] }), &request, &handles, &game).is_err());
        }
    }

    /// A choice is worded as its card words it, not as the cards that happen to be eligible: a hand with only creatures left is
    /// still a choice of "a nonland card" when that is what the card says, and a card that says nothing says "card".
    #[test]
    fn a_choice_says_the_kind_its_card_gave_and_infers_none() {
        let (game, hand) = game_with(&["Llanowar Elves", "Ornithopter", "Forest"]);
        let creatures: Vec<ObjectId> = hand.iter().copied().filter(|&c| game.chars(c).is(CardType::Creature)).collect();
        assert_eq!(creatures.len(), 2, "the Elves and the Ornithopter");
        let seat = game.state.seats().next().expect("a seat");
        let kind_of = |kind: &'static str| {
            let request = Request {
                id: 1,
                player: seat,
                kind: RequestKind::choose_cards(hand[0], Purpose::Exile, hand.clone(), creatures.clone(), 1, false, kind),
                may_cancel: false, words: None,
            };
            match prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::ChooseCardsPromptMessage(p) => p.kind,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(kind_of("nonland"), "nonland");
        assert_eq!(kind_of("artifact or creature"), "artifact or creature");
        // Only creatures were eligible, and nothing was said: nothing is claimed.
        assert_eq!(kind_of(""), "");
    }

    /// The discard to the maximum hand size says the real maximum, the cards left once `count` are discarded (CR 402.2, 514.1),
    /// not always seven: eleven cards and one to discard is a maximum of ten (The Ten Rings), eight and one is seven.
    #[test]
    fn a_discard_to_hand_size_says_the_real_maximum() {
        let (game, hand) = game_with(&["Llanowar Elves", "Ornithopter", "Forest"]);
        let seat = game.state.seats().next().expect("a seat");
        let library = game.state.zone(Zone::library(seat)).to_vec();
        let maximum = |cards: &[ObjectId], count: u32| {
            let request = Request { id: 1, player: seat, kind: RequestKind::DiscardToHandSize { count, hand: cards.to_vec() }, may_cancel: false, words: None };
            match prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::DiscardPromptMessage(p) => (p.count, p.maximum_hand_size),
                other => panic!("{other:?}"),
            }
        };
        let eleven: Vec<ObjectId> = hand.iter().chain(&library).copied().take(11).collect();
        assert_eq!(eleven.len(), 11);
        assert_eq!(maximum(&eleven, 1), (1, 10));
        assert_eq!(maximum(&eleven[..8], 1), (1, 7));
        assert_eq!(maximum(&eleven, 4), (4, 7));
    }

    /// A part of a test rule that refuses an Ornithopter: what a card's own rule would be.
    fn no_ornithopter(q: &dyn Query, choice: &Choice, _: u32) -> Verdict {
        Verdict::each(choice, |card| q.chars(card).name != "Ornithopter")
    }

    #[test]
    fn retarget_prompt_names_the_kept_target_without_offering_it_as_a_candidate() {
        let (mut game, hand) = game_with(&["Llanowar Elves", "Ornithopter"]);
        let seat = game.state.seats().next().expect("a seat");
        // The old object is no longer live, yet its identity is still the copied target.
        game.state.update_obj(hand[0], |obj| obj.became = Some(hand[1]));
        let request = Request {
            id: 1,
            player: seat,
            kind: RequestKind::ChooseTarget {
                replacing: Some(Retargeting { index: 1, current: Target::Object(hand[0]), copy: None }),
                source: hand[0], purpose: Purpose::Targets,
                candidates: vec![Target::Object(hand[1])], optional: true, least: 0, count: 1,
                any_number: false, label: "Choose a new target or none to keep the current one.",
                slot_player: None, together: None, ability: None,
            },
            may_cancel: false, words: None,
        };
        let mut handles = HandleSpace::new();
        let PromptPayload::ChooseTargetPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("targets") };
        assert_eq!(p.text, "Target 2 (Llanowar Elves). Choose a new target or none to keep the current one.");
        assert!(p.optional && p.keep_original);
        assert_eq!(p.candidates.len(), 1);
        assert_eq!(p.candidates[0].object, handles.handle(hand[1]));
        // A spell is what it is about: no ability is named apart from it, and it is no copy.
        assert_eq!(p.ability, p.source);
        assert_eq!(p.copy_of, CopyOfView::None);
    }

    /// New targets chosen for a copy as it is made (CR 707.10c) say what the copy copies: the copy is neither the spell, nor
    /// the ability's source, that the prompt names, so a client words the targets as the copy's.
    #[test]
    fn retarget_prompt_for_a_copy_being_made_says_what_it_copies() {
        let (game, hand) = game_with(&["Llanowar Elves", "Ornithopter"]);
        let seat = game.state.seats().next().expect("a seat");
        for (copy, view) in [
            (StackKind::Spell, CopyOfView::Spell),
            (StackKind::Activated, CopyOfView::ActivatedAbility),
            (StackKind::Triggered, CopyOfView::TriggeredAbility),
        ] {
            let request = Request {
                id: 1,
                player: seat,
                kind: RequestKind::ChooseTarget {
                    replacing: Some(Retargeting { index: 0, current: Target::Object(hand[1]), copy: Some(copy) }),
                    source: hand[0], purpose: Purpose::Targets,
                    candidates: vec![Target::Player(seat)], optional: true, least: 0, count: 1,
                    any_number: false, label: "Choose a new target for the copy, or none to keep the one it copied.",
                    slot_player: None, together: None, ability: None,
                },
                may_cancel: false, words: None,
            };
            let mut handles = HandleSpace::new();
            let PromptPayload::ChooseTargetPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("targets") };
            assert_eq!(p.copy_of, view);
            assert_eq!(p.ability, p.source, "the copy is on no stack: no ability of it is named");
            assert_eq!(p.text, "Target 1 (Ornithopter). Choose a new target for the copy, or none to keep the one it copied.");
        }
    }

    /// New targets for an ability on the stack (CR 115.7d) name that ability by its stack entry's handle - the one the view's
    /// stack and a "target spell or ability" candidate give it - and its source apart, so a client tells two abilities of one
    /// source apart, and names one whose source has left (CR 113.7a).
    #[test]
    fn retarget_prompt_for_an_ability_names_the_ability_on_the_stack_apart_from_its_source() {
        let (game, hand) = game_with(&["Llanowar Elves", "Ornithopter"]);
        let seat = game.state.seats().next().expect("a seat");
        let request = Request {
            id: 1,
            player: seat,
            kind: RequestKind::ChooseTarget {
                replacing: Some(Retargeting { index: 0, current: Target::Object(hand[1]), copy: None }),
                source: hand[0], purpose: Purpose::Targets,
                candidates: vec![Target::Player(seat)], optional: true, least: 0, count: 1,
                any_number: false, label: "Choose a new target or none to keep the current one.",
                slot_player: None, together: None, ability: Some(7),
            },
            may_cancel: false, words: None,
        };
        let mut handles = HandleSpace::new();
        let PromptPayload::ChooseTargetPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("targets") };
        assert_eq!(p.ability, handles.handle(ability_key(7)));
        assert_eq!(handles.handle(ability_key(7)), target_message(&mut handles, Target::Ability(7)).expect("an ability").object);
        assert_ne!(p.ability, p.source);
        assert!(p.keep_original);
    }

    /// A choice of cards reaches the client as its rule says it: the count and how it counts, the words its parts add to the
    /// caption, the running total a part keeps, and the rule's verdict on choosing nothing yet - the cards that may be picked first, which the rule's parts and
    /// its list decide together, and whether none at all is an answer.
    #[test]
    fn a_choice_sends_its_rule_as_count_words_and_first_verdict() {
        let (game, hand) = game_with(&["Llanowar Elves", "Ornithopter", "Forest"]);
        let seat = game.state.seats().next().expect("a seat");
        let part = cantrip_engine::select::tallied(&(no_ornithopter as SelectFn), 6, "with total mana value {n} or less", cantrip_engine::select::Tally::ManaValueAtMost);
        let rule = Selection::listed(Count::UpTo(2), &hand, hand[..2].to_vec()).called("creature").with(part);
        let request = Request {
            id: 1,
            player: seat,
            kind: RequestKind::ChooseCards { source: hand[0], purpose: Purpose::PutOntoBattlefield, cards: hand.clone(), rule: Box::new(rule) },
            may_cancel: false, words: None,
        };
        let mut handles = HandleSpace::new();
        let PromptPayload::ChooseCardsPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("cards") };
        assert_eq!((p.count, p.count_kind, p.kind.as_str()), (2, CountKindView::UpTo, "creature"));
        assert_eq!(p.words, vec!["with total mana value 6 or less".to_string()]);
        // The running total it keeps (display alone): its most, and every card's mana value, index for index.
        assert_eq!((p.maximum_total_mana_value, p.mana_values.len()), (Some(6), hand.len()));
        assert_eq!(p.mana_values[..2], [1, 0], "the Elves 1, the Ornithopter 0");
        // The Elves alone: the Ornithopter is refused by the part, the Forest by the list.
        assert_eq!(p.verdict, SelectionVerdictView { complete: true, addable: vec![handles.handle(hand[0])], complete_alone: vec![] });
        assert_eq!(verdict_of(&game, &request, &[hand[0]], &mut handles).map(|v| (v.complete, v.addable.len())), Some((true, 0)));
    }

    /// A question that takes one card at most says in its prompt which cards are an answer alone, so the client sends such a
    /// pick without asking; a question of more cards says none.
    #[test]
    fn a_one_card_choice_marks_the_cards_that_are_an_answer_alone() {
        let (game, hand) = game_with(&["Llanowar Elves", "Ornithopter", "Forest"]);
        let seat = game.state.seats().next().expect("a seat");
        let ask = |rule: Selection| Request {
            id: 1,
            player: seat,
            kind: RequestKind::ChooseCards { source: hand[0], purpose: Purpose::PutOntoBattlefield, cards: hand.clone(), rule: Box::new(rule) },
            may_cancel: false, words: None,
        };
        let mut handles = HandleSpace::new();
        let PromptPayload::ChooseCardsPromptMessage(one) = prompt(&game, &ask(Selection::listed(Count::Exactly(1), &hand, hand[..2].to_vec())), &mut handles).expect("a prompt").0 else { panic!("cards") };
        assert_eq!(one.verdict.addable, vec![handles.handle(hand[0]), handles.handle(hand[1])]);
        assert_eq!(one.verdict.complete_alone, one.verdict.addable, "either of the two is the whole answer");
        let PromptPayload::ChooseCardsPromptMessage(two) = prompt(&game, &ask(Selection::new(Count::Exactly(2))), &mut handles).expect("a prompt").0 else { panic!("cards") };
        assert!(two.verdict.complete_alone.is_empty(), "no one card answers a choice of two");
        // "As many as can be found" says the number that can be: two wanted, one findable.
        let PromptPayload::ChooseCardsPromptMessage(found) = prompt(&game, &ask(Selection::listed(Count::AsManyAsCan(2), &hand, hand[..1].to_vec())), &mut handles).expect("a prompt").0 else { panic!("cards") };
        assert_eq!((found.count, found.count_kind), (1, CountKindView::AsManyAsCan));
    }

    fn total_mana_value(q: &dyn Query, choice: &cantrip_engine::select::Choice, most: u32) -> cantrip_engine::select::Verdict {
        let total: u32 = choice.selected.iter().map(|&c| q.mana_value(c)).sum();
        let addable = cantrip_engine::select::Bits::of(choice.candidates.len(), |i| q.mana_value(choice.candidates[i]) + total <= most);
        cantrip_engine::select::Verdict { complete: total <= most, addable }
    }

    fn different_mana_values(q: &dyn Query, choice: &cantrip_engine::select::Choice, _: u32) -> cantrip_engine::select::Verdict {
        let chosen: Vec<u32> = choice.selected.iter().map(|&c| q.mana_value(c)).collect();
        let addable = cantrip_engine::select::Bits::of(choice.candidates.len(), |i| !chosen.contains(&q.mana_value(choice.candidates[i])));
        cantrip_engine::select::Verdict { complete: chosen.iter().enumerate().all(|(i, v)| !chosen[..i].contains(v)), addable }
    }

    /// "Any number of target creature cards with total mana value X or less" reaches the client as the limit and each
    /// candidate's mana value, index for index, with the rule's words and its verdict on none chosen; the default answer takes
    /// the first candidates that fit together.
    #[test]
    fn targets_within_a_total_mana_value_send_the_limit_and_each_candidates_value() {
        use cantrip_engine::select::{SelectFn, Tally, tallied};
        let (game, hand) = game_with(&["Llanowar Elves", "Ornithopter", "Guerrilla Gorilla"]);
        let seat = game.state.seats().next().expect("a seat");
        let ask = |together: Option<Part>| {
            let request = Request {
                id: 1,
                player: seat,
                kind: RequestKind::ChooseTarget { replacing: None, ability: None,
                    source: hand[0],
                    purpose: Purpose::Targets,
                    candidates: hand[..3].iter().map(|&c| Target::Object(c)).collect(),
                    optional: false,
                    least: 0,
                    count: 3,
                    any_number: true,
                    label: "",
                    slot_player: None,
                    together,
                },
                may_cancel: false, words: None,
            };
            match prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::ChooseTargetPromptMessage(p) => p,
                other => panic!("{other:?}"),
            }
        };
        let total = tallied(&(total_mana_value as SelectFn), 1, "with total mana value {n} or less", Tally::ManaValueAtMost);
        let limited = ask(Some(total));
        assert_eq!((limited.maximum_total_mana_value, limited.mana_values.clone()), (Some(1), vec![1, 0, 2]));
        assert_eq!(limited.words, vec!["with total mana value 1 or less".to_string()]);
        assert_eq!(limited.verdict.as_ref().map(|v| (v.complete, v.addable.len())), Some((true, 2)), "Guerrilla Gorilla (2) is no target alone");
        let AnswerPayload::TargetsChosenAnswer(default) = PromptPayload::ChooseTargetPromptMessage(limited.clone()).default_answer() else {
            panic!("a targets answer")
        };
        // Llanowar Elves (1) and Ornithopter (0) fit within 1; Guerrilla Gorilla (2) would not.
        assert_eq!(default.targets.len(), 2);
        let free = ask(None);
        assert_eq!((free.maximum_total_mana_value, free.mana_values, free.verdict), (None, Vec::new(), None));
    }

    /// A slot whose targets must each have a different mana value sends no total, only the rule's words and verdict; the
    /// host's check of a selection says which candidates may still be added (Llanowar Elves and Birds of Paradise share 1).
    #[test]
    fn targets_with_different_mana_values_are_checked_by_the_host() {
        use cantrip_engine::select::{SelectFn, part};
        let (game, hand) = game_with(&["Llanowar Elves", "Birds of Paradise", "Guerrilla Gorilla"]);
        let seat = game.state.seats().next().expect("a seat");
        let request = Request {
            id: 1,
            player: seat,
            kind: RequestKind::ChooseTarget { replacing: None, ability: None,
                source: hand[0],
                purpose: Purpose::Targets,
                candidates: hand[..3].iter().map(|&c| Target::Object(c)).collect(),
                optional: true,
                least: 0,
                count: 3,
                any_number: true,
                label: "",
                slot_player: None,
                together: Some(part(&(different_mana_values as SelectFn), 0, "with different mana values")),
            },
            may_cancel: false, words: None,
        };
        let mut handles = HandleSpace::new();
        let PromptPayload::ChooseTargetPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("targets") };
        assert_eq!((p.maximum_total_mana_value, p.words.clone()), (None, vec!["with different mana values".to_string()]));
        assert_eq!(p.verdict.as_ref().map(|v| v.addable.len()), Some(3));
        let after_elves = verdict_of(&game, &request, &[hand[0]], &mut handles).expect("a target slot judged together");
        assert_eq!(after_elves.addable, vec![handles.handle(hand[2])], "Birds of Paradise has the Elves' mana value");
        assert!(after_elves.complete);
        let both = verdict_of(&game, &request, &[hand[0], hand[1]], &mut handles).expect("a verdict");
        assert!(!both.complete, "two of mana value 1");
    }

    /// A choice between the words a card's text offers (CR 607.2f) is captioned with every word, in the card's words and
    /// under its name; the same labels offered as anything else are not.
    #[test]
    fn a_choice_of_a_cards_words_is_captioned_with_them() {
        let (game, hand) = game_with(&["Gollum, Riddle Master"]);
        let seat = game.state.seats().next().expect("a seat");
        let card = game.obj(hand[0]).card;
        let ask = |modes: Vec<Label>| {
            let request = Request {
                id: 1,
                player: seat,
                kind: RequestKind::ChooseModes { source: hand[0], modes, eligible: vec![0, 1], count: 1, at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new() },
                may_cancel: false, words: None,
            };
            match prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::ChooseModesPromptMessage(p) => (p.heading, p.modes),
                other => panic!("{other:?}"),
            }
        };
        let (heading, modes) = ask(vec![Label::Option(card, 0), Label::Option(card, 1)]);
        assert_eq!(heading, "Gollum, Riddle Master: choose Odd or Even");
        assert_eq!(modes, vec!["Odd".to_string(), "Even".to_string()]);
        assert_eq!(ask(vec![Label::Card(card, 0), Label::Card(card, 1)]).0, "");
    }

    /// A choice among every card type (CR 205.2a, 607.2d) is captioned as the card's text has it, not with fifteen words; the
    /// answers are the types. Some of them offered alone are named.
    #[test]
    fn a_choice_of_any_card_type_is_captioned_as_one() {
        static CHOOSER: CardDef = CardDef { name: "Type Chooser", types: TypeSet::of(&[CardType::Creature]), labels: CardType::WORDS, ..CardDef::BLANK };
        let cards = Box::leak(Box::new(CardTable::new([&CHOOSER])));
        let mut game = Game::new(cards, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
        let card = cards.id_of(&CHOOSER);
        let source = game.state.push_obj(Obj::new(card, PlayerId(0), Zone::BATTLEFIELD));
        let ask = |count: u8| {
            let request = Request {
                id: 1,
                player: PlayerId(0),
                kind: RequestKind::ChooseModes {
                    source, modes: (0..count).map(|i| Label::Option(card, i)).collect(), eligible: (0..count).collect(), count: 1, at_most: 0,
                    affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new(),
                },
                may_cancel: false, words: None,
            };
            match prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::ChooseModesPromptMessage(p) => (p.heading, p.modes),
                other => panic!("{other:?}"),
            }
        };
        let (heading, modes) = ask(CardType::WORDS.len() as u8);
        assert_eq!(heading, "Type Chooser: choose a card type");
        assert_eq!(modes, CardType::WORDS);
        assert_eq!(ask(3).0, "Type Chooser: choose Artifact, Battle or Creature");
    }

    #[test]
    fn choice_captions_do_not_promise_targets_for_counter_kinds() {
        let (game, hand) = game_with(&["Llanowar Elves"]);
        let request = Request {
            id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseModes { source: hand[0],
                modes: vec![Label::Counter(CounterKind::PlusOne), Label::Counter(CounterKind::MinusOne)],
                eligible: vec![0, 1], count: 1, at_most: 1, affordable: Vec::new(),
                additional_cost: false, repeat: false, pawprints: Vec::new() },
        };
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut HandleSpace::new()).unwrap().0
            else { panic!("a counter kind choice") };
        assert_eq!(p.detail, "Chosen, not targeted", "the browser's empty-detail fallback promises targets next");
        assert_eq!(p.eligible, [0, 1]);
    }

    #[test]
    fn choice_captions_name_the_actual_chosen_subtype_family() {
        let (game, hand) = game_with(&["Llanowar Elves"]);
        for (choices, heading) in [(vec![Subtype::Plains, Subtype::Island], "Choose a basic land type"),
                                   (vec![Subtype::Elf, Subtype::Goblin], "Choose a creature type")] {
            let request = Request {
                id: 1, player: PlayerId(0), may_cancel: false, words: None,
                kind: RequestKind::ChooseSubtype { source: hand[0], choices, purpose: WordUse::Chosen },
            };
            let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut HandleSpace::new()).unwrap().0
                else { panic!("a subtype choice") };
            assert_eq!(p.heading, heading);
        }
    }

    #[test]
    fn captured_choice_words_reach_both_rows_and_heading_on_the_games_table() {
        static DEF: CardDef = CardDef {
            name: "Worded Wall", labels: &["1/6 Wall artifact creature with defender", "swampwalk"],
            types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK
        };
        let table = Box::leak(Box::new(CardTable::new([&DEF])));
        let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        let card = table.id_of(&DEF);
        let source = game.state.push_obj(Obj::new(card, PlayerId(0), Zone::hand(PlayerId(0))));
        game.state.zone_push(Zone::hand(PlayerId(0)), source);
        let words = Words::NONE.changed(Word::Subtype(Subtype::Wall), Word::Subtype(Subtype::Elf))
            .changed(Word::Subtype(Subtype::Swamp), Word::Subtype(Subtype::Island));
        let request = Request {
            id: 1, player: PlayerId(0), may_cancel: false, words: None,
            kind: RequestKind::ChooseModes { source,
                modes: vec![Label::Option(card, 0).with_words(words), Label::Option(card, 1).with_words(words)],
                eligible: vec![0, 1], count: 1, at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new() },
        };
        let PromptPayload::ChooseModesPromptMessage(prompt) = prompt(&game, &request, &mut HandleSpace::new()).unwrap().0
            else { panic!("a modes prompt") };
        assert_eq!(prompt.modes, ["1/6 Elf artifact creature with defender", "islandwalk"]);
        assert_eq!(prompt.heading, "Worded Wall: choose 1/6 Elf artifact creature with defender or islandwalk");
        assert_eq!(prompt.detail, "Chosen, not targeted");
    }

    /// #3851: a modal spell's or ability's modes read through the words the core captured of the text asking
    /// (`Request::words`, CR 612.1) - a color word (Pyroblast's "blue"), a basic land type (Glimpse the Core's "Forest"), a
    /// creature type (Black Market Connections' Shapeshifter) - a mode's name before its dash never changed (CR 207.2c-d:
    /// Battle Menu's "Attack", Black Market Connections' "Hire a Mercenary"). Printed words leave them as printed.
    #[test]
    fn a_choice_of_modes_reads_each_mode_through_the_words_of_the_text_asking() {
        let (game, hand) = game_with(&["Pyroblast", "Glimpse the Core", "Black Market Connections", "Battle Menu"]);
        let modes = |at: usize, ability: Option<u8>, count: u8, words: Option<Words>| {
            let card = game.obj(hand[at]).card;
            // A modal spell's modes are those of the ability `u8::MAX` (`Label::Mode`).
            let ability = AbilityRef { card, index: ability.unwrap_or(u8::MAX) };
            let request = Request {
                id: 1, player: PlayerId(0), may_cancel: false, words: words.map(Box::new),
                kind: RequestKind::ChooseModes { source: hand[at], modes: (0..count).map(|i| Label::Mode(ability, i)).collect(),
                    eligible: (0..count).collect(), count: 1, at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false,
                    pawprints: Vec::new() },
            };
            let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0
                else { panic!("a choice of modes") };
            p.modes
        };
        let change = |from: Word, to: Word| Some(Words::NONE.changed(from, to));
        assert_eq!(modes(0, None, 2, None), ["Counter target spell if it's blue.", "Destroy target permanent if it's blue."]);
        assert_eq!(
            modes(0, None, 2, change(Word::Color(Color::Blue), Word::Color(Color::Green))),
            ["Counter target spell if it's green.", "Destroy target permanent if it's green."]
        );
        assert_eq!(
            modes(1, None, 2, change(Word::Subtype(Subtype::Forest), Word::Subtype(Subtype::Island)))[0],
            "Search your library for a basic Island card, put that card onto the battlefield tapped, then shuffle."
        );
        let mercenary = |words| modes(2, Some(0), 3, words)[2].clone();
        assert_eq!(mercenary(None), "Hire a Mercenary \u{2014} Create a 3/2 colorless Shapeshifter creature token with changeling. You lose 3 life.");
        assert_eq!(
            mercenary(change(Word::Subtype(Subtype::Shapeshifter), Word::Subtype(Subtype::Goblin))),
            "Hire a Mercenary \u{2014} Create a 3/2 colorless Goblin creature token with changeling. You lose 3 life."
        );
        // A mode's name keeps its words; the text after its dash changes.
        let attack = |words| modes(3, None, 4, words)[0].clone();
        assert_eq!(attack(change(Word::Color(Color::White), Word::Color(Color::Black))), "Attack \u{2014} Create a 2/2 black Knight creature token.");
        assert_eq!(attack(change(Word::Subtype(Subtype::Knight), Word::Subtype(Subtype::Zombie))), "Attack \u{2014} Create a 2/2 white Zombie creature token.");
        // A mode's name that is a changeable word is a label, and kept (#3845): "Hire a Mercenary" under Mercenary -> Elf.
        assert!(mercenary(change(Word::Subtype(Subtype::Mercenary), Word::Subtype(Subtype::Elf))).starts_with("Hire a Mercenary \u{2014} "));

        // A way of paying a cost the spell's own text names: an additional cost's (Lys Alana Dignitary's behold, CR 601.2b) and
        // an alternative cost's (Force of Will's, CR 118.9), read through the same words.
        let (game, hand) = game_with(&["Lys Alana Dignitary", "Force of Will"]);
        let way = |at: usize, label: Label, words: Option<Words>| {
            let request = Request {
                id: 1, player: PlayerId(0), may_cancel: false, words: words.map(Box::new),
                kind: RequestKind::ChooseModes { source: hand[at], modes: vec![label, Label::ManaCost], eligible: vec![0, 1], count: 1,
                    at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new() },
            };
            let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0
                else { panic!("a choice of ways") };
            p.modes[0].clone()
        };
        let (dignitary, force) = (game.obj(hand[0]).card, game.obj(hand[1]).card);
        assert_eq!(way(0, Label::Extra(dignitary, 0), None), "Behold an Elf");
        assert_eq!(way(0, Label::Extra(dignitary, 0), change(Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Goblin))), "Behold a Goblin");
        assert_eq!(
            way(1, Label::Way(force, 0), change(Word::Color(Color::Blue), Word::Color(Color::Red))),
            "Pay 1 life, exile a red card from your hand"
        );
    }

    /// Which permission a spell is cast by, where its text asks (CR 601.3: Necromancy beside Valley Floodcaller): the question
    /// says so, and each choice says what it means for the cleanup sacrifice, the other naming the card that gives it.
    #[test]
    fn a_choice_of_permission_says_which_one_has_it_sacrificed() {
        let (game, hand) = game_with(&["Necromancy", "Valley Floodcaller"]);
        let seat = game.state.seats().next().expect("a seat");
        let floodcaller = game.obj(hand[1]).card;
        let request = Request {
            id: 1,
            player: seat,
            kind: RequestKind::ChooseModes {
                source: hand[0],
                modes: vec![Label::CastPermission { own: true, by: None }, Label::CastPermission { own: false, by: Some(floodcaller) }],
                eligible: vec![0, 1],
                count: 1,
                at_most: 0,
                affordable: Vec::new(),
                additional_cost: false,
                repeat: false,
                pawprints: Vec::new(),
            },
            may_cancel: false, words: None,
        };
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 else { panic!("a choice of modes") };
        assert_eq!(p.heading, "Choose which permission you cast it by");
        assert_eq!(
            p.modes,
            vec![
                "By its own permission: the permanent it becomes is sacrificed at the beginning of the next cleanup step".to_string(),
                "By Valley Floodcaller's permission: it isn't sacrificed".to_string(),
            ]
        );
        assert!(!p.detail.is_empty());
    }

    #[test]
    fn a_counters_choice_says_whether_the_counters_are_removed_or_moved_and_onto_what() {
        let (game, hand) = game_with(&["Heartless Act", "Ornithopter", "Memnite"]);
        let seat = game.state.seats().next().expect("a seat");
        let mut handles = HandleSpace::new();
        let ask = |onto| Request {
            id: 1, player: seat, may_cancel: false, words: None,
            kind: RequestKind::RemoveCounters {
                source: hand[0],
                pools: vec![CounterPool { object: hand[1], kind: CounterKind::Flying, count: 1 }],
                total: 3,
                up_to: true,
                onto,
            },
        };
        let PromptPayload::RemoveCountersPromptMessage(removal) = prompt(&game, &ask(None), &mut handles).expect("a prompt").0 else { panic!("counters") };
        assert_eq!(removal.onto, ViewHandle::NONE, "counters taken off are removed, onto nothing");
        assert!(!serde_json::to_string(&removal).expect("json").contains("Onto"), "a removal reads on the wire as it always has");
        let PromptPayload::RemoveCountersPromptMessage(moving) = prompt(&game, &ask(Some(hand[2])), &mut handles).expect("a prompt").0 else { panic!("counters") };
        assert_eq!(moving.onto, handles.handle(hand[2]), "counters moved say the permanent they are moved onto");
        assert_eq!(moving.pools, removal.pools);
        assert!(serde_json::to_string(&moving).expect("json").contains("\"Onto\""));
    }

    #[test]
    fn separating_piles_is_an_any_number_choice_and_names_each_piles_members() {
        let (mut game, hand) = game_with(&["Liliana of the Veil", "Lightning Bolt", "Counterspell", "Forest"]);
        let seat = game.state.seats().next().expect("a seat");
        let source = hand[0];
        let request = Request {
            id: 1,
            player: seat,
            kind: RequestKind::ChooseCards {
                source, purpose: Purpose::SeparatePiles, cards: hand[1..3].to_vec(),
                rule: Box::new(Selection::new(Count::AnyNumber)),
            },
            may_cancel: false, words: None,
        };
        let mut handles = HandleSpace::new();
        let PromptPayload::ChooseTargetPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("a compatible choice") };
        assert!(!p.targeted && p.any_number && p.optional);
        assert_eq!(p.candidates.len(), 2);
        assert!(p.text.contains("the rest form the second"));
        assert!(verdict_of(&game, &request, &[], &mut handles).expect("a verdict").complete, "the first pile may be empty");
        assert!(verdict_of(&game, &request, &hand[1..3], &mut handles).expect("a verdict").complete, "the second pile may be empty");
        for selected in [vec![], vec![hand[1]], hand[1..3].to_vec(), vec![hand[1], hand[1]], vec![hand[3]]] {
            let wire = crate::answer::payload_of(&Answer::Cards(selected.clone()), &request, &mut handles, &game);
            assert!(matches!(wire, AnswerPayload::TargetsChosenAnswer(_)));
            let Ok(Answer::Cards(back)) = crate::answer::translate(&wire, &request, &handles, &game) else { panic!("a card selection") };
            assert_eq!(back, selected);
            let legal = back != vec![hand[1], hand[1]] && back != vec![hand[3]];
            assert_eq!(verdict_of(&game, &request, &back, &mut handles).expect("a verdict").complete, legal);
        }
        let player = AnswerPayload::TargetsChosenAnswer(TargetsChosenAnswer { targets: vec![TargetMessage { player: 2, ..Default::default() }] });
        assert!(matches!(crate::answer::translate(&player, &request, &handles, &game), Err(crate::answer::Untranslatable::Illegal(_))));
        for rule in [Selection::new(Count::Exactly(1)), Selection::listed(Count::AnyNumber, &hand[1..3], vec![hand[1]])] {
            let kind = RequestKind::ChooseCards { source, purpose: Purpose::SeparatePiles, cards: hand[1..3].to_vec(), rule: Box::new(rule) };
            assert!(!pile_selection(&kind), "a restricted choice keeps its selection prompt");
        }

        let ask = |first: Vec<ObjectId>, second: Vec<ObjectId>| Request {
            id: 2, player: seat, may_cancel: false, words: None,
            kind: RequestKind::ChooseModes {
                source, modes: vec![Label::Pile { first: true, cards: first }, Label::Pile { first: false, cards: second }],
                eligible: vec![0, 1], count: 1, at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new(),
            },
        };
        let request = ask(vec![hand[1]], vec![hand[2]]);
        let mut shown = Vec::new();
        request.kind.objects(&mut |id| shown.push(id));
        assert_eq!(shown, hand[..3], "the chooser sees both piles, without unrelated cards");
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("piles") };
        assert_eq!(p.modes, ["First pile: Lightning Bolt", "Second pile: Counterspell"]);
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &ask(vec![], vec![hand[1], hand[2]]), &mut handles).expect("a prompt").0 else { panic!("piles") };
        assert_eq!(p.modes, ["First pile: nothing", "Second pile: Lightning Bolt, Counterspell"]);
        let printed = game.obj(hand[1]).card;
        let renamed = game.state.push_obj(Obj::new(printed, seat, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, renamed);
        game.state.update_obj(renamed, |o| o.copy = Some(Copiable::of(printed).named("Renamed permanent")));
        let hidden = game.state.push_obj(Obj::new(printed, seat, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, hidden);
        let values = game.cards.face_down_values(FaceDown::Manifested);
        game.state.update_obj(hidden, |o| { o.face_down = true; o.marks.face_down_as = Some(values); });
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &ask(vec![renamed], vec![hidden]), &mut handles).expect("a prompt").0 else { panic!("piles") };
        assert_eq!(p.modes, ["First pile: Renamed permanent", "Second pile: Face-down permanent"]);

        // The creature a mutating spell merges with is named in the heading; one with no name (CR 708.2a) is described.
        let heading = |target| mutate_heading(&game, hand[1], target);
        assert!(heading(Some(renamed)).starts_with("Merge Lightning Bolt on top of or under Renamed permanent: "));
        assert!(heading(Some(renamed)).contains("it keeps Renamed permanent's;"));
        assert!(heading(Some(hidden)).starts_with("Merge Lightning Bolt on top of or under the face-down creature: "));
        assert!(heading(Some(hidden)).contains("it keeps the face-down creature's;"));
        assert!(heading(None).contains("under the creature:"));
    }

    /// A face-down pile and a face-up pile (CR 700.3): the separator is asked for the face-down pile in words that say so, and the one
    /// who chooses between the piles sees the face-up pile's cards by name but only how many cards the face-down pile holds, and has
    /// the face-up pile's cards, not the face-down pile's, among the objects it may look at.
    #[test]
    fn a_face_down_pile_is_shown_to_its_chooser_as_a_count_only() {
        let (game, hand) = game_with(&["Riddles in the Dark", "Lightning Bolt", "Counterspell", "Forest"]);
        let seat = game.state.seats().next().expect("a seat");
        let source = hand[0];
        let mut handles = HandleSpace::new();
        let rule = Selection::new(Count::AnyNumber);
        let kind = RequestKind::ChooseCards { source, purpose: Purpose::SeparateFaceDown, cards: hand[1..4].to_vec(), rule: Box::new(rule) };
        assert!(pile_selection(&kind), "an unrestricted face-down pile choice is shown as the non-targeted set choice");
        let request = Request { id: 1, player: seat, may_cancel: false, words: None, kind };
        let PromptPayload::ChooseTargetPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("separation") };
        assert!(p.text.contains("face-down pile") && p.text.contains("face-up pile"), "{}", p.text);

        let ask = |face_up: Vec<ObjectId>, face_down: u16| Request {
            id: 2, player: seat, may_cancel: false, words: None,
            kind: RequestKind::ChooseModes {
                source, modes: vec![Label::FaceUpPile { cards: face_up }, Label::FaceDownPile { count: face_down }],
                eligible: vec![0, 1], count: 1, at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new(),
            },
        };
        let request = ask(vec![hand[1], hand[2]], 1);
        let mut shown = Vec::new();
        request.kind.objects(&mut |id| shown.push(id));
        assert_eq!(shown, hand[..3], "the chooser sees the source and the face-up pile, and not the face-down pile's card");
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("piles") };
        assert_eq!(p.modes, ["Face-up pile: Lightning Bolt, Counterspell", "Face-down pile: 1 card"]);
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &ask(vec![], 3), &mut handles).expect("a prompt").0 else { panic!("piles") };
        assert_eq!(p.modes, ["Face-up pile: nothing", "Face-down pile: 3 cards"]);
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &ask(vec![hand[1]], 0), &mut handles).expect("a prompt").0 else { panic!("piles") };
        assert_eq!(p.modes, ["Face-up pile: Lightning Bolt", "Face-down pile: nothing"]);
    }

    /// A prompt names the source and a held target by the name each has (CR 111.4, 612.2a, 707.2), not by its definition's: a
    /// permanent whose copiable values are renamed is captioned with the new name.
    #[test]
    fn captions_name_a_renamed_object_by_the_name_it_has() {
        let (mut game, hand) = game_with(&["Lightning Bolt"]);
        let seat = game.state.seats().next().expect("a seat");
        let printed = game.obj(hand[0]).card;
        let renamed = game.state.push_obj(Obj::new(printed, seat, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, renamed);
        game.state.update_obj(renamed, |o| o.copy = Some(Copiable::of(printed).named("Renamed permanent")));
        let mut handles = HandleSpace::new();
        let modes = |source, modes: Vec<Label>| Request {
            id: 1, player: seat, may_cancel: false, words: None,
            kind: RequestKind::ChooseModes {
                source, eligible: (0..modes.len() as u8).collect(), modes,
                count: 1, at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new(),
            },
        };
        let request = modes(renamed, vec![
            Label::TargetSlot("target creature", Target::Object(renamed), printed, Words::NONE),
            Label::TargetSlot("target spell", Target::Object(renamed), printed, Words::NONE),
        ]);
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("modes") };
        assert_eq!(p.modes, ["target creature: Renamed permanent", "target spell: Renamed permanent"]);
        assert_eq!(p.detail, "That target becomes Renamed permanent");
        assert_eq!(p.heading, "Choose which target to change to Renamed permanent");

        let request = Request {
            id: 2, player: seat, may_cancel: false, words: None,
            kind: RequestKind::ChooseSubtype { source: renamed, choices: vec![Subtype::Goblin, Subtype::Zombie], purpose: WordUse::Replaced },
        };
        let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut handles).expect("a prompt").0 else { panic!("subtypes") };
        assert_eq!(p.heading, "Renamed permanent: choose the creature type to replace");
    }

    #[test]
    fn casts_during_resolution_are_asked_in_the_words_of_what_they_cost() {
        assert_eq!(may_verb(Purpose::CastFree), ("CastDuringResolution".to_string(), 1));
        assert_eq!(may_verb(Purpose::Cast), ("CastDuringResolution".to_string(), 0));
        assert_eq!(may_verb(Purpose::CastCopyFree).0, "CastCopyWithoutPaying");
        assert_eq!(may_verb(Purpose::CastForMadness).0, "CastForMadnessCost");
        assert_eq!(may_verb(Purpose::CastTransformedFree).0, "CastTransformed");
        assert_eq!(may_verb(Purpose::CastOrBottom).0, "CastWithoutPaying");
        assert_eq!(may_verb(Purpose::CastFoundOrHand).0, "CastFoundOrPutIntoHand");
    }

    /// A card that can be cast as itself or face down as an effect resolves (Chandra, Torch of Defiance's, CR 702.37c) is asked
    /// about by what each cast is: its name and its cost, and face down the 2/2 that {3} casts - with ward {2} by its disguise
    /// (CR 702.168b) - the keyword's own cost named only as what turns it up, a cost in words too.
    #[test]
    fn the_face_down_way_says_what_is_cast_for_three_and_what_turns_it_up() {
        let asked = |name: &str| {
            let (game, hand) = game_with(&[name]);
            let card = game.obj(hand[0]).card;
            let request = Request {
                id: 1, player: PlayerId(0), may_cancel: false, words: None,
                kind: RequestKind::ChooseModes { source: hand[0], modes: vec![Label::Face(card), Label::Way(card, 0)], eligible: vec![0, 1], count: 1,
                    at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new() },
            };
            let PromptPayload::ChooseModesPromptMessage(p) = prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0
                else { panic!("a choice of ways") };
            p
        };
        let guide = asked("Abzan Guide");
        assert_eq!(guide.heading, "Choose how to cast it");
        assert_eq!(guide.detail, "Face up, it is cast for its own cost; face down, it is cast for {3} and its mana value is 0");
        assert_eq!(guide.modes, ["Abzan Guide {3}{W}{B}{G}", "Abzan Guide face down as a 2/2 for {3} \u{2014} Morph {2}{W}{B}{G} turns it face up"]);
        assert_eq!(guide.texts.len(), 2);
        assert_eq!(guide.texts[1], "");
        assert_eq!(
            asked("Alley Assailant").modes[1],
            "Alley Assailant face down as a 2/2 with ward {2} for {3} \u{2014} Disguise {4}{B}{B} turns it face up"
        );
        assert_eq!(
            asked("Putrid Raptor").modes[1],
            "Putrid Raptor face down as a 2/2 for {3} \u{2014} Morph\u{2014}Discard a Zombie card turns it face up"
        );
        let land = asked("Branch of Vitu-Ghazi");
        assert!(land.detail.starts_with("Face up, a land is the land play"), "{}", land.detail);
    }

    /// Whether to cast a land card an effect has its controller cast (CR 702.168b, 601.3e) is asked as the one cast it could be, face
    /// down; a card that may be cast as itself is asked about by name, and how comes next.
    #[test]
    fn a_land_card_is_asked_about_as_the_face_down_cast_it_would_be() {
        let asked = |name: &str, purpose: Purpose| {
            let (game, hand) = game_with(&[name]);
            let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None, kind: RequestKind::May { source: hand[0], purpose } };
            let PromptPayload::MayPromptMessage(p) = prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 else { panic!("a may") };
            (p.verb, p.question, p.detail)
        };
        let (verb, question, detail) = asked("Branch of Vitu-Ghazi", Purpose::Cast);
        assert_eq!(verb, "CastDuringResolution");
        assert_eq!(question, "Cast {source} face down as a 2/2 with ward {2} for {3}?");
        assert_eq!(detail, "Disguise {3} turns it face up. If you don't, it stays where it is");
        assert_eq!(asked("Branch of Vitu-Ghazi", Purpose::Play).1, "");
        assert_eq!(asked("Abzan Guide", Purpose::Cast).1, "");
    }

    /// A card cast bestowed stands beside itself as the Aura it becomes (CR 702.103b: Springheart Nantuko under Conduit of
    /// Worlds), named by its bestow cost and with that Aura's text; and overload stands beside the mana cost, a choice of what
    /// to pay (CR 702.96a), alone where there is nothing to target.
    #[test]
    fn a_bestow_cost_names_a_way_to_cast_a_card_and_an_overload_cost_a_way_to_pay() {
        let (game, hand) = game_with(&["Springheart Nantuko", "Vandalblast"]);
        let card = |at: usize| game.obj(hand[at]).card;
        let asked = |at: usize, modes: Vec<Label>| {
            let request = Request {
                id: 1, player: PlayerId(0), may_cancel: false, words: None,
                kind: RequestKind::ChooseModes { source: hand[at], eligible: (0..modes.len() as u8).collect(), modes, count: 1,
                    at_most: 0, affordable: Vec::new(), additional_cost: false, repeat: false, pawprints: Vec::new() },
            };
            match prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::ChooseModesPromptMessage(p) => p,
                other => panic!("a choice of ways, not {other:?}"),
            }
        };
        let nantuko = asked(0, vec![Label::Face(card(0)), Label::Bestow(card(0))]);
        assert_eq!(nantuko.modes, ["Springheart Nantuko {1}{G}", "Bestow {1}{G}"]);
        assert_eq!((nantuko.heading.as_str(), nantuko.texts.len()), ("Choose how to cast it", 2));
        assert_eq!(nantuko.detail, "As itself, or bestowed: for its bestow cost, as an Aura spell that targets a creature");
        let vandalblast = asked(1, vec![Label::ManaCost, Label::Overload(card(1))]);
        assert_eq!(vandalblast.modes, ["Pay its mana cost", "Overload {4}{R}"]);
        assert_eq!((vandalblast.heading.as_str(), vandalblast.texts.len()), ("Choose how to pay for it", 0));
        assert_eq!(asked(1, vec![Label::Overload(card(1))]).heading, "Choose how to pay for it");
        // A way a permanent gives is a cost too, named by what it is called and its mana: Tannuk, Steadfast Second's warp.
        let tannuk = game.cards.find("Tannuk, Steadfast Second").expect("Tannuk");
        let warp = asked(1, vec![Label::GivenWay(cantrip_api::AbilityRef::granted_way(tannuk, 0), cantrip_api::mana("{2}{R}"))]);
        assert_eq!((warp.modes[0].as_str(), warp.heading.as_str()), ("Warp {2}{R}", "Choose how to pay for it"));
    }

    #[test]
    fn the_faces_of_a_card_are_named_with_their_costs_and_say_so() {
        let (game, _) = game_with(&["Bonecrusher Giant"]);
        let giant = card("Bonecrusher Giant").expect("the card");
        assert_eq!(face_text(&game, giant), "Bonecrusher Giant {2}{R}");

        let (detail, costs) = modes_detail(&game, &[Label::Face(giant), Label::Face(giant)], true);
        assert!(detail.contains("Only the face you choose"), "{detail}");
        assert!(!costs);
    }

    /// Miracle's questions name the cost (CR 702.94a), and a choice between miracle abilities names each one's cost and
    /// whose it is: the card's own, or the permanent's that gave it (CR 607.5), whose cost is not on the card's face. A
    /// Room's granted cost is read off each door (CR 709.3a).
    #[test]
    fn miracle_questions_name_the_cost_and_who_gave_it() {
        let (game, _) = game_with(&[]);
        let fanatic = card("Metamorphosis Fanatic").expect("the card");
        let hop = card("Hop to It").expect("the card");
        let room = card("Unholy Annex // Ritual Chamber").expect("the card");
        let lorehold = card("Lorehold, the Historian").expect("the card");
        let aminatou = card("Aminatou, Veil Piercer").expect("the card");
        let own = MiracleOf { card: fanatic, granter: fanatic, index: MiracleOf::OWN };
        let given = MiracleOf { card: hop, granter: lorehold, index: 0 };

        let reveal = miracle_prompt(&game, 1, ViewHandle(7), Purpose::RevealForMiracle(Some(own)));
        assert_eq!((reveal.verb.as_str(), reveal.question.as_str()), ("RevealForMiracle", "Reveal {source} for its miracle {1}{B}?"));
        assert!(reveal.no_default, "revealing is never the default");
        let reveal = miracle_prompt(&game, 1, ViewHandle(7), Purpose::RevealForMiracle(Some(given)));
        assert!(reveal.detail.starts_with("Lorehold, the Historian gives it miracle {2}"), "{}", reveal.detail);
        let several = miracle_prompt(&game, 1, ViewHandle(7), Purpose::RevealForMiracle(None));
        assert_eq!(several.question, "Reveal {source} for one of its miracle abilities?");

        assert_eq!(miracle_label(&game, own), "Miracle {1}{B}, its own");
        assert_eq!(miracle_label(&game, given), "Miracle {2}, from Lorehold, the Historian");
        assert_eq!(miracle_label(&game, MiracleOf { card: hop, granter: aminatou, index: 0 }), "Miracle {W}, from Aminatou, Veil Piercer");
        assert_eq!(
            miracle_label(&game, MiracleOf { card: room, granter: aminatou, index: 0 }),
            "Miracle Unholy Annex {B} or Ritual Chamber {B}{B}, from Aminatou, Veil Piercer"
        );
        let meathook = card("The Meathook Massacre").expect("the card");
        assert_eq!(miracle_label(&game, MiracleOf { card: meathook, granter: aminatou, index: 0 }), "Miracle {X}{B}{B} (X less 4), from Aminatou, Veil Piercer");
        assert_eq!(cost_words(None), "(unpayable: it has no mana cost)");

        let cast = miracle_prompt(&game, 1, ViewHandle(7), Purpose::CastForMiracleCost(given));
        assert_eq!((cast.verb.as_str(), cast.question.as_str()), ("CastForMiracleCost", "Cast {source} for its miracle {2}?"));
        assert!(cast.detail.starts_with("You pay its miracle {2} instead of its mana cost"), "{}", cast.detail);
        assert!(!cast.no_default);
    }

    /// A replacement's source is named with the prompt (KI-34): one that has left - Ral Zarek's skip, Ral in the graveyard -
    /// is named to a seat that holds no handle to it, by its last-known name; one in a hand only to the hand's player.
    #[test]
    fn replacement_occurrence_prompt_identifies_life_and_object_events() {
        let (game, hand) = game_with(&["Llanowar Elves"]);
        let player = PlayerId(0);
        let request = Request { id: 1, player, may_cancel: false, words: None, kind: RequestKind::OrderReplacementOccurrences {
            occurrences: vec![
                cantrip_engine::ReplacementOccurrence::Life { player, amount: -2, occurrence: 0 },
                cantrip_engine::ReplacementOccurrence::Object { object: hand[0], reason: cantrip_engine::ZoneReason::Destroy, component: false, occurrence: 1 },
            ],
        } };
        let (payload, _) = prompt(&game, &request, &mut HandleSpace::new()).unwrap();
        let PromptPayload::ChooseReplacementPromptMessage(p) = payload else { panic!("occurrence ordering prompt") };
        assert!(p.occurrence_order);
        assert_eq!(p.source_names[0], "Your life total");
        assert_eq!(p.hints, ["event 1: would lose 2 life", "event 2: would be destroyed"]);
        assert!(matches!(PromptPayload::ChooseReplacementPromptMessage(p).default_answer(), AnswerPayload::CostPaymentChosenAnswer(_)));
    }

    #[test]
    fn replacement_occurrence_order_does_not_reveal_another_players_hidden_card() {
        let (game, hand) = game_with(&["Llanowar Elves"]);
        let owner = game.state.obj(hand[0]).owner;
        let viewer = game.state.seats().find(|&p| p != owner).unwrap();
        let kind = RequestKind::OrderReplacementOccurrences { occurrences: vec![
            cantrip_engine::ReplacementOccurrence::Object { object: hand[0], reason: cantrip_engine::ZoneReason::Discard, component: false, occurrence: 0 },
        ] };
        let mut shown = Vec::new();
        kind.objects(&mut |id| shown.push(id));
        assert!(!shown.contains(&hand[0]), "ordering a replacement does not reveal the hidden card");
        let request = Request { id: 1, player: viewer, may_cancel: false, words: None, kind };
        let (payload, _) = prompt(&game, &request, &mut HandleSpace::new()).unwrap();
        let PromptPayload::ChooseReplacementPromptMessage(p) = payload else { panic!("occurrence ordering prompt") };
        assert_eq!(p.source_names, ["Hidden object 1"]);
        assert_eq!(p.sources, [ViewHandle::NONE]);
    }

    #[test]
    fn replacement_hints_and_indexes_survive_json_serialization() {
        let (game, hand) = game_with(&["Llanowar Elves"]);
        let player = game.state.seats().next().unwrap();
        let request = Request { id: 1, player, may_cancel: false, words: None, kind: RequestKind::ChooseReplacement {
            subject: None, life: None, sources: vec![hand[0], hand[0]],
            hints: vec!["draw instead (value: 1)".into(), "draw instead (value: 3)".into()], hint_words: Vec::new(),
            damage: None, turn: false, counters: Vec::new(), draw: true, mana: false,
        }};
        let (payload, _) = prompt(&game, &request, &mut HandleSpace::new()).unwrap();
        let json = serde_json::to_value(&payload).unwrap();
        let text = json.to_string();
        assert!(text.contains("draw instead (value: 1)"));
        assert!(text.contains("draw instead (value: 3)"));
        let PromptPayload::ChooseReplacementPromptMessage(p) = payload else { panic!("replacement prompt") };
        assert_eq!(p.sources[0], p.sources[1]);
        assert_eq!(p.hints, ["draw instead (value: 1)", "draw instead (value: 3)"]);
    }

    #[test]
    fn a_replacements_source_is_named_with_the_prompt_even_without_a_handle() {
        let (mut game, hand) = game_with(&["Llanowar Elves"]);
        let mut seats = game.state.seats();
        let (me, them) = (seats.next().expect("a seat"), seats.next().expect("a seat"));
        let elves = hand[0];
        let ask = |game: &Game, player: PlayerId| {
            let request = Request {
                id: 1,
                player,
                kind: RequestKind::ChooseReplacement {
                    subject: None,
                    life: None,
                    sources: vec![elves],
                    hints: vec!["you skip this turn".into()],
                    hint_words: Vec::new(),
                    damage: None,
                    turn: true,
                    counters: Vec::new(),
                    draw: false,
                    mana: false,
                },
                may_cancel: false, words: None,
            };
            match prompt(game, &request, &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::ChooseReplacementPromptMessage(p) => p,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(ask(&game, me).source_names, vec!["Llanowar Elves".to_string()]);
        assert_eq!(ask(&game, them).source_names, vec![String::new()], "a card in another's hand is not named");

        // A card that left a hand (discarded, CR 400.7) is a new object; its old record stays in the zone it left, as the
        // engine leaves it (`ops::move_together`), and that zone is still hidden from the other seat.
        let new = ObjectId(game.state.objects.len() as u32 - 1);
        game.state.objects[elves.index()].became = Some(new);
        assert_eq!(ask(&game, them).source_names, vec![String::new()], "a card that left another's hand is not named");

        // A permanent that left the battlefield - Ral Zarek put into the graveyard - stays recorded there: no handle in a
        // fresh view, but its last-known name.
        game.state.objects[elves.index()].zone = Zone::BATTLEFIELD;
        let asked = ask(&game, them);
        assert!(asked.sources[0].is_none(), "a gone source has no handle in a fresh view");
        assert_eq!(asked.source_names, vec!["Llanowar Elves".to_string()]);
    }

    /// An optional replacement of damage, asked once for each creature damaged (Blood of the Martyr and Pyroclasm), says
    /// which creature, whose, how much and from what, and hands the creature's handle (CR 614.1a); a plain worded "you may"
    /// says none of it.
    #[test]
    fn an_optional_damage_replacement_says_which_damage_it_is_about() {
        static REDIRECT: Question = Question::new("Redirect", "have that damage dealt to you instead?", "", "Redirect", "Decline").no_default();
        let (mut game, hand) = game_with(&["Llanowar Elves", "Lightning Bolt"]);
        let mut seats = game.state.seats();
        let (me, them) = (seats.next().expect("a seat"), seats.next().expect("a seat"));
        let (elves, bolt) = (hand[0], hand[1]);
        game.state.objects[elves.index()].zone = Zone::BATTLEFIELD;
        let ask = |game: &Game, player: PlayerId, purpose: Purpose| {
            let request = Request { id: 1, player, kind: RequestKind::May { source: bolt, purpose }, may_cancel: false, words: None };
            let mut handles = HandleSpace::new();
            match prompt(game, &request, &mut handles).expect("a prompt").0 {
                PromptPayload::MayPromptMessage(p) => (p, handles.handle(elves)),
                other => panic!("{other:?}"),
            }
        };
        let damage = DamageAbout { source: bolt, to: Target::Object(elves), amount: 3 };
        let (asked, handle) = ask(&game, me, Purpose::AskDamage(&REDIRECT, damage));
        assert_eq!(asked.event, "3 damage from Lightning Bolt to your Llanowar Elves");
        assert_eq!(asked.subject, handle);
        assert_eq!((asked.question.as_str(), asked.yes.as_str(), asked.no_default), ("have that damage dealt to you instead?", "Redirect", true));
        assert_eq!(ask(&game, them, Purpose::AskDamage(&REDIRECT, damage)).0.event, "3 damage from Lightning Bolt to your opponent's Llanowar Elves");
        let to_player = ask(&game, me, Purpose::AskDamage(&REDIRECT, DamageAbout { to: Target::Player(them), ..damage })).0;
        assert_eq!((to_player.event.as_str(), to_player.subject), ("3 damage from Lightning Bolt to your opponent", ViewHandle::NONE));
        let plain = ask(&game, me, Purpose::Ask(&REDIRECT)).0;
        assert_eq!((plain.event.as_str(), plain.subject), ("", ViewHandle::NONE));
    }

    /// An optional replacement of a move, asked once for each card one discard discards (Library of Leng), names the card
    /// and hands its handle to a seat that may look at it - its owner, the card in their hand - and names nothing to a seat
    /// that may not (CR 614.1a).
    #[test]
    fn an_optional_move_replacement_names_the_card_it_would_move_to_who_may_see_it() {
        static ON_TOP: Question = Question::new("PutOnTopOfLibrary", "put the discarded card on top of your library?", "", "Top of library", "Graveyard");
        let (game, hand) = game_with(&["Llanowar Elves", "Lightning Bolt"]);
        let mut seats = game.state.seats();
        let (me, them) = (seats.next().expect("a seat"), seats.next().expect("a seat"));
        let (elves, bolt) = (hand[0], hand[1]);
        let ask = |player: PlayerId| {
            let request = Request { id: 1, player, kind: RequestKind::May { source: elves, purpose: Purpose::AskMove(&ON_TOP, bolt) }, may_cancel: false, words: None };
            let mut handles = HandleSpace::new();
            match prompt(&game, &request, &mut handles).expect("a prompt").0 {
                PromptPayload::MayPromptMessage(p) => (p, handles.handle(bolt)),
                other => panic!("{other:?}"),
            }
        };
        let (mine, handle) = ask(me);
        assert_eq!((mine.event.as_str(), mine.subject, mine.question.as_str()), ("Lightning Bolt", handle, "put the discarded card on top of your library?"));
        let (theirs, _) = ask(them);
        assert_eq!((theirs.event.as_str(), theirs.subject), ("", ViewHandle::NONE), "a card in another's hand is not named");
    }

    /// #3736: a question its card words reads through the words the asking text had (`Request::words`, CR 612.1) - its
    /// question, detail and both buttons, a creature type singular and plural with the article before it, a color word -
    /// and the source's name never changes (CR 612.2). Printed words leave it as printed.
    #[test]
    fn a_worded_question_reads_through_the_words_of_the_text_asking_it() {
        static MAY: Question = Question::new("CreateToken", "untap Llanowar Elves and create a 1/1 green Elf Warrior token?", "For each Elf or other Elves", "Create an Elf Warrior", "Don't");
        static PAY: Question = Question::new("CreateToken", "pay {cost} to create two 1/1 white Dog creature tokens?", "", "Pay {cost}", "Don't pay");
        let (game, hand) = game_with(&["Llanowar Elves"]);
        let elves = hand[0];
        let may = |words: Words| {
            let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: Some(Box::new(words)), kind: RequestKind::May { source: elves, purpose: Purpose::Ask(&MAY) } };
            match prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::MayPromptMessage(p) => (p.question, p.detail, p.yes, p.no),
                other => panic!("{other:?}"),
            }
        };
        let goblins = Words::NONE.changed(Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Goblin));
        assert_eq!(
            may(goblins),
            (
                "untap Llanowar Elves and create a 1/1 green Goblin Warrior token?".to_string(),
                "For each Goblin or other Goblins".to_string(),
                "Create a Goblin Warrior".to_string(),
                "Don't".to_string()
            )
        );
        assert_eq!(may(Words::NONE).0, MAY.ask, "printed words leave it as printed");

        let blue = Words::NONE.changed(Word::Color(Color::White), Word::Color(Color::Blue));
        let pay = |words: Words| {
            let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: Some(Box::new(words)),
                kind: RequestKind::UnlessPays { source: elves, subject: elves, total: ManaCost { generic: 1, ..ManaCost::ZERO },
                    remaining: ManaCost::ZERO, life: 0, life_payable: true, question: &PAY, payment: &PAY, options: Vec::new(), x: None, x_most: None,
                    times: None, removes: None, parts: Box::default(), x_of_part: false } };
            let PromptPayload::UnlessPaysPromptMessage(p) = prompt(&game, &request, &mut HandleSpace::new()).expect("a prompt").0 else { panic!("a payment") };
            p.question
        };
        assert_eq!(pay(blue), "pay {cost} to create two 1/1 blue Dog creature tokens?");
        assert_eq!(pay(Words::NONE), PAY.ask);
    }

    /// #3827: a name in a card's caption or Oracle text is never changed (CR 612.2), though the same word as a creature
    /// type would be - a token the text makes by name, a Role's name (CR 111.10), the card's back face - while the
    /// creature types the text uses as such still change.
    #[test]
    fn a_worded_caption_and_the_oracle_text_keep_every_name_the_card_gives() {
        let cards = ["Kiora, the Rising Tide", "Merry Bards", "Spellbook Vendor", "Unassuming Sage", "Emet-Selch, Unsundered"];
        let (game, hand) = game_with(&cards);
        let to_goblin = |from: Subtype| Words::NONE.changed(Word::Subtype(from), Word::Subtype(Subtype::Goblin));
        let caption = |at: usize, from: Subtype, text: &str| worded(&game, hand[at], to_goblin(from), text);
        let oracle = |at: usize, from: Subtype| {
            let def = game.cards.get(game.chars(hand[at]).card);
            crate::text::changed_text(def.text, def, game.cards, to_goblin(from))
        };
        assert_eq!(caption(0, Subtype::Scion, "create Scion of the Deep?"), "create Scion of the Deep?");
        assert_eq!(caption(0, Subtype::Scion, "Create Scion of the Deep"), "Create Scion of the Deep");
        assert!(oracle(0, Subtype::Scion).contains("create Scion of the Deep, a legendary 8/8 blue Octopus creature token"));
        // The Octopus, a creature type the text uses as one, still changes.
        assert!(oracle(0, Subtype::Octopus).contains("create Scion of the Deep, a legendary 8/8 blue Goblin creature token"));
        let young_hero = "pay {cost} to create a Young Hero Role token attached to target creature you control?";
        assert_eq!(caption(1, Subtype::Hero, young_hero), young_hero);
        assert!(oracle(1, Subtype::Hero).contains("create a Young Hero Role token"));
        let sorcerer = "pay {cost} to create a Sorcerer Role token attached to target creature you control?";
        assert_eq!(caption(2, Subtype::Sorcerer, sorcerer), sorcerer);
        assert!(oracle(2, Subtype::Sorcerer).contains("a Sorcerer Role token"));
        let sage = "pay {cost} to create a Sorcerer Role token attached to this creature?";
        assert_eq!(caption(3, Subtype::Sorcerer, sage), sage);
        assert!(oracle(3, Subtype::Sorcerer).contains("a Sorcerer Role token"));
        assert_eq!(caption(4, Subtype::Sorcerer, "It becomes Hades, Sorcerer of Eld"), "It becomes Hades, Sorcerer of Eld");
        // A creature type of the front face's own text still changes: Emet-Selch is an Elder Wizard, and nothing in its
        // text is one; Lys Alana's Elf is (`a_worded_question_reads_through_the_words_of_the_text_asking_it`).
        assert_eq!(caption(4, Subtype::Wizard, "transform Emet-Selch?"), "transform Emet-Selch?");
    }

    fn any_card(_: &dyn Query, choice: &cantrip_engine::select::Choice, _: u32) -> cantrip_engine::select::Verdict {
        cantrip_engine::select::Verdict::each(choice, |_| true)
    }

    /// #3826: what a search or a choice of cards is "of" (`Selection::kind`, its parts' words) and what a target slot is for
    /// (`TargetSpec::label`, its rule's words) read through the words the core captured of the text asking (`Request::words`,
    /// CR 612.1) - a creature type, a basic land type, a color word and a "non" color - with the article agreeing; a card's
    /// name filled into a part's words is never changed (CR 612.2). Printed words leave each as printed.
    #[test]
    fn a_search_a_choice_and_a_target_label_read_through_the_words_of_the_text_asking() {
        use cantrip_engine::select::{SelectFn, part};
        let (game, hand) = game_with(&["Forest", "Llanowar Elves"]);
        let (source, seat) = (hand[0], game.state.seats().next().expect("a seat"));
        let elves = game.cards.get(game.chars(hand[1]).card);
        let named = part(&(any_card as SelectFn), u32::from(game.cards.id_of(elves).0), "an Elf or a card named {card}");
        let rule = |kind: &'static str| Selection::new(Count::UpTo(1)).with(named).called(kind);
        let request = |kind: RequestKind, words: Words| Request {
            id: 1, player: seat, may_cancel: false, words: (!words.is_printed()).then(|| Box::new(words)), kind,
        };
        let search = |kind: &'static str, words: Words| {
            let kind = RequestKind::SearchLibrary { source, library: hand.clone(), rule: Box::new(rule(kind)), destination: SearchDestination::Hand, zones: ZoneKinds::of(&[ZoneKind::Library]) };
            match prompt(&game, &request(kind, words), &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::SearchLibraryPromptMessage(p) => (p.kind, p.words),
                other => panic!("{other:?}"),
            }
        };
        let choose = |kind: &'static str, words: Words| {
            let kind = RequestKind::ChooseCards { source, purpose: Purpose::Choose, cards: hand.clone(), rule: Box::new(rule(kind)) };
            match prompt(&game, &request(kind, words), &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::ChooseCardsPromptMessage(p) => (p.kind, p.words),
                other => panic!("{other:?}"),
            }
        };
        let target = |label: &'static str, words: Words| {
            let kind = RequestKind::ChooseTarget { replacing: None, ability: None, source, purpose: Purpose::Targets,
                candidates: hand.iter().map(|&c| Target::Object(c)).collect(), optional: false, least: 1, count: 1, any_number: false,
                label, slot_player: None, together: Some(named) };
            match prompt(&game, &request(kind, words), &mut HandleSpace::new()).expect("a prompt").0 {
                PromptPayload::ChooseTargetPromptMessage(p) => (p.text, p.words),
                other => panic!("{other:?}"),
            }
        };
        let change = |from: Word, to: Word| Words::NONE.changed(from, to);
        let goblin = change(Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Goblin));
        let dragon = change(Word::Subtype(Subtype::Dragon), Word::Subtype(Subtype::Elf));
        let island = change(Word::Subtype(Subtype::Plains), Word::Subtype(Subtype::Island));
        let red = change(Word::Color(Color::Blue), Word::Color(Color::Red));
        let white = change(Word::Color(Color::Black), Word::Color(Color::White));
        let part_words = |s: &str| vec![s.to_string()];

        // A search: a creature type (the article agreeing), a basic land type; the card named keeps its name.
        assert_eq!(search("Angel, Demon, or Dragon creature", dragon).0, "Angel, Demon, or Elf creature");
        assert_eq!(search("basic Plains, Swamp, or Forest", island).0, "basic Island, Swamp, or Forest");
        assert_eq!(search("Elf", goblin), ("Goblin".to_string(), part_words("a Goblin or a card named Llanowar Elves")));
        assert_eq!(search("basic Plains, Swamp, or Forest", Words::NONE), ("basic Plains, Swamp, or Forest".to_string(), part_words("an Elf or a card named Llanowar Elves")));
        // A choice of cards: a color word, a "non" color.
        assert_eq!(choose("tapped blue creature", red).0, "tapped red creature");
        assert_eq!(choose("nonblack creature", white).0, "nonwhite creature");
        assert_eq!(choose("Elf", goblin), ("Goblin".to_string(), part_words("a Goblin or a card named Llanowar Elves")));
        assert_eq!(choose("tapped blue creature", Words::NONE).0, "tapped blue creature");
        // A target slot's label and its rule's words; the source's name ("Forest") is never changed.
        let for_the_dragon = "Any target for the Dragon to deal damage to";
        assert_eq!(target(for_the_dragon, dragon), ("Any target for the Elf to deal damage to".to_string(), part_words("an Elf or a card named Llanowar Elves")));
        assert_eq!(target("Nonblack creature to destroy", white).0, "Nonwhite creature to destroy");
        assert_eq!(target("Blue creature to tap", red).0, "Red creature to tap");
        assert_eq!(target(for_the_dragon, Words::NONE).0, for_the_dragon);
    }
}

/// The announcement of which symbols a static ability lets be paid with life rather than mana are paid so (CR 601.2h:
/// K'rrik, Son of Yawgmoth's "For each {B} in a cost"), worded for those symbols and the life each asks - no Phyrexian ones.
/// Otherwise:
/// The announcement of how Phyrexian symbols are paid (CR 107.4f, 601.2b, 118.13): which of them are paid with 2 life, the
/// rest with mana. Worded for the symbols alone, since the cost may be a spell's, an ability's, one paid as either resolves or
/// a cost to attack (Norn's Annex), where "an additional cost" of the source would not be true.
fn phyrexian_heading(game: &Game, source: ObjectId, modes: &[Label]) -> Option<String> {
    let first = modes.first()?;
    let name = game.name(source);
    // Symbols a static ability lets be paid with life rather than mana (CR 601.2h: K'rrik's): no Phyrexian symbols, so worded
    // for the symbols and the life they ask.
    if let Label::PayLifeFor(a, b, life) = *first
        && modes.iter().all(|l| matches!(l, Label::PayLifeFor(..)))
    {
        let alike = modes.iter().all(|l| *l == *first);
        let symbol = if a == b { format!("{{{}}}", a.symbol()) } else { format!("{{{}/{}}}", a.symbol(), b.symbol()) };
        let same_life = modes.iter().all(|l| matches!(l, Label::PayLifeFor(_, _, n) if *n == life));
        return Some(match (alike, same_life) {
            (true, _) => format!("{name}: choose which {symbol} to pay with {life} life"),
            (false, true) => format!("{name}: choose which symbols to pay with {life} life each"),
            (false, false) => format!("{name}: choose which symbols to pay with life"),
        });
    }
    if !modes.iter().all(|l| matches!(l, Label::PayLife(_) | Label::PayLifeHybrid(..))) {
        return None;
    }
    let symbols = match first {
        _ if modes.iter().any(|l| l != first) => "Phyrexian symbols".into(),
        Label::PayLife(color) => format!("{{{}/P}}", color.symbol()),
        Label::PayLifeHybrid(a, b) => format!("{{{}/{}/P}}", a.symbol(), b.symbol()),
        _ => "Phyrexian symbols".into(),
    };
    Some(format!("{name}: choose which {symbols} to pay with 2 life"))
}

/// The caption of a choice between the words a card's text offers (CR 607.2f), in its words with the card's name: "Frostcliff
/// Siege: choose Jeskai or Temur", "Mirrodin Besieged: choose Mirran or Phyrexian". The name is the card whose text it is,
/// which a permanent entering as a copy of it is not yet (CR 707.5); riot's choice (CR 702.136a), the rules' own, is "Riot:
/// choose +1/+1 counter or Haste". A choice among every card type (CR 205.2a, 607.2d) is "Serra's Emissary: choose a card
/// type", as its card says it. None when the options are anything else.
fn options_heading(game: &Game, modes: &[Label]) -> Option<String> {
    let card = match modes.first()? {
        Label::Option(card, _) | Label::WordedOption(card, _, _) => *card,
        _ => return None,
    };
    if !modes.iter().all(|l| matches!(l, Label::Option(c, _) | Label::WordedOption(c, _, _) if *c == card)) {
        return None;
    }
    let words: Vec<_> = modes.iter().map(|label| label_text_in(game.cards, label)).collect();
    let listed = match words.split_last() {
        _ if words.iter().eq(CardType::WORDS) => "a card type".to_string(),
        Some((last, [])) => last.to_string(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => return None,
    };
    // The rules' own choice between words is riot's (CR 702.136a, `intrinsic::RIOT_COUNTER`): named for the keyword.
    let name = if card == game.cards.intrinsic { "Riot" } else { game.cards.get(card).name };
    Some(format!("{name}: choose {listed}"))
}

/// What a choice of a subtype says it is for: "Choose a creature type" for one an effect names from now on (the heading the
/// bots read it by), and for a word of a text change (CR 612.1), after the spell's name, which word it is - the one replaced, or the one replacing it -
/// and its kind, a creature type or a basic land type.
fn subtype_heading(source: &str, choices: &[Subtype], purpose: WordUse) -> String {
    let kind = if !choices.is_empty() && choices.iter().all(|s| matches!(s, Subtype::Plains | Subtype::Island | Subtype::Swamp | Subtype::Mountain | Subtype::Forest)) {
        "basic land type"
    } else {
        choices.first().copied().map_or("subtype", crate::text::subtype_kind)
    };
    match purpose {
        WordUse::Chosen => format!("Choose a {kind}"),
        WordUse::FirstChosen => format!("Choose the first {kind}"),
        WordUse::SecondChosen => format!("Choose the second {kind}"),
        WordUse::Replaced => format!("{source}: choose the {kind} to replace"),
        WordUse::Replacing => format!("{source}: choose the {kind} that replaces it"),
    }
}

/// A count or mana value as the protocol's `int`: exactly, or past its range the most it holds. A count of things that
/// happen is bounded between frames by the event cap, 2^21 (`MAX_GAME_EVENTS`; `docs/rules-exceptions.md`, RX-1), and within
/// one frame only by memory; a mana value is made of a cost's symbols and its X. The bound is there so that nothing sent
/// wraps negative.
pub(crate) fn wire(n: u32) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

#[cfg(test)]
mod wire_tests {
    /// A count past the protocol's `int` is sent as the most it holds, never wrapped to a negative.
    #[test]
    fn a_count_past_the_protocols_int_stops_at_its_bound() {
        assert_eq!(super::wire(300), 300);
        assert_eq!(super::wire(i32::MAX as u32), i32::MAX);
        assert_eq!(super::wire(u32::MAX), i32::MAX);
    }
}

#[cfg(test)]
mod row_yield_tests {
    use super::*;

    fn pool(of: &[(Mana, u32)]) -> ManaPool {
        let mut p = ManaPool::default();
        for &(m, n) in of {
            p.0[m as usize] += n;
        }
        p
    }

    /// A mana ability's row under replacement effects (CR 106.12b): fixed mana as it is left, the most of several orders;
    /// "N of the color named" where every color named gives N of it, and a fixed yield if all choices produce the same.
    #[test]
    fn a_rows_yield_is_said_where_the_row_can_say_it() {
        let tomb = [(None, vec![pool(&[(Mana::C, 1)]), pool(&[(Mana::C, 2)])])];
        assert_eq!(row_yield(&tomb), Some((pool(&[(Mana::C, 2)]), 0)));
        let doubled: Vec<(Option<Mana>, Vec<ManaPool>)> = [Mana::W, Mana::U, Mana::B].into_iter().map(|m| (Some(m), vec![pool(&[(m, 2)])])).collect();
        assert_eq!(row_yield(&doubled), Some((ManaPool::default(), 2)));
        let black: Vec<(Option<Mana>, Vec<ManaPool>)> = [Mana::W, Mana::U].into_iter().map(|m| (Some(m), vec![pool(&[(Mana::B, 1)])])).collect();
        assert_eq!(row_yield(&black), Some((pool(&[(Mana::B, 1)]), 0)));
        let none: Vec<(Option<Mana>, Vec<ManaPool>)> = [Mana::W, Mana::U].into_iter().map(|m| (Some(m), vec![ManaPool::default()])).collect();
        assert_eq!(row_yield(&none), Some((ManaPool::default(), 0)));
        let missing = [(Some(Mana::W), vec![pool(&[(Mana::W, 1)])]), (Some(Mana::U), vec![])];
        assert_eq!(row_yield(&missing), None);
    }
}
