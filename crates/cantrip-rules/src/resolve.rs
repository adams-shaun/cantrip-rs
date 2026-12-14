//! Resolving the top of the stack (CR 608), and countering (CR 701.6).

use cantrip_api::*;

use crate::layers::{self, live};
use crate::{Cx, Flow, R, ops};

/// The card whose characteristics a spell on the stack has: its Adventure's or Omen's while it is cast as one (CR 716.3b,
/// 721.3b), a double-faced spell's face that is up (CR 712.6b, 712.6e).
fn face(cards: &CardTable, state: &GameState, spell: ObjectId) -> CardId {
    cards.current(state.obj(spell))
}

/// The delayed abilities the static abilities of the permanent spell `item` create as the permanent it becomes is put onto
/// the battlefield (CR 608.3g): "if this spell's dash cost was paid, return the permanent this spell becomes to its owner's
/// hand at the beginning of the next end step", blitz's sacrifice, warp's exile (CR 702.109a, 702.152a, 702.185a). Called once
/// that permanent - the card's, or the token a copy of the spell becomes (CR 608.3f, 707.10f) - is on the battlefield, so a
/// spell that never resolves (countered, CR 701.6a) or whose permanent never enters (an Aura that can't enchant what it
/// targeted, CR 303.4i; one a static ability keeps out, CR 608.3e; a replacement that puts it elsewhere, CR 614.6) creates
/// none (CR 603.7a). Their source is the spell and their controller the
/// player who controlled it as it resolved (CR 603.7d), whoever cast it and whoever controls the permanent; they are about the
/// permanent it became, which `Obj::became` follows from the spell, and only that object (CR 400.7, 603.7c).
///
/// Which: the card's own for the way its alternative cost was paid by (`CardDef::end_step_riders`, by the `cast_way` the spell
/// carries - a copy has the original's, CR 707.10), or the one a way a permanent gave it leaves (`GrantedWay::end_step_rider`,
/// Tannuk, Steadfast Second's warp), named by the cast's record (`Cast::by`). That way is the card's by an effect, kept by the
/// spell the card became (CR 400.7g); a copy has only the copiable values (CR 707.2), which are the printed text and not what
/// effects grant, and was not cast, so it has none of it.
fn end_step_riders(cx: &mut Cx, item: &StackItem) {
    let spell = item.object;
    let face = face(cx.cards(), cx.s(), spell);
    let way = cx.s().obj(spell).cast_way;
    // The card's own ways are numbered from 1 (`ways[n - 1]`); a spell cast for its mana cost, or by a way a permanent gave
    // it, has none of them.
    let own = cx.card(face).end_step_riders.iter().filter(move |&&(rider_way, _)| rider_way == way).map(move |&(_, n)| AbilityRef::delayed(face, n));
    // A spell that was cast, and not a copy (`StackItem::cast_known`, CR 707.10): a copy has no `Cast` record, so this spares
    // it a search of the whole history that would find nothing.
    let given = if item.cast_known != u32::MAX { granted_end_step_rider(cx, spell) } else { None };
    for ability in given.into_iter().chain(own) {
        let since = cx.g.log.len() as u32;
        cx.st().delayed_push(cantrip_state::Delayed { chosen: None,
            when: DelayedWhen::Step { step: Step::End, on_turn_of: None },
            source: spell,
            controller: item.controller,
            ability,
            subject: Target::Object(spell),
            members: cantrip_state::Span::default(),
            since,
            acquired: Acquired::OWN,
            words: None,
            unless: None,
        });
    }
}

/// The delayed ability the way a permanent gave the spell `spell` was cast by leaves behind (`GrantedWay::end_step_rider`):
/// that way is the grant its `Cast` record names, a way of the granting card's (`GrantedWay`, given as it is or lasting). None
/// for a spell cast by no such way.
fn granted_end_step_rider(cx: &Cx, spell: ObjectId) -> Option<AbilityRef> {
    let cast = cx.history().all().iter().rev().find_map(|r| match &r.event {
        Event::Cast(c) if c.spell == spell => Some(*c),
        _ => None,
    })?;
    let grant = cast.granted_by()?;
    let card = cx.cards().get(grant.ability.card);
    let way = match grant.ability.as_lasting_way() {
        Some(k) => card.lasting_ways.get(k),
        None => card.permanent_way(grant.ability),
    }?;
    way.end_step_rider.map(|n| AbilityRef::delayed(grant.ability.card, n))
}

fn target_specs(cards: &CardTable, state: &GameState, item: &StackItem) -> &'static [TargetSpec] {
    match item.kind {
        StackKind::Spell => {
            let def = cards.get(face(cards, state, item.object));
            // A fused split spell's (CR 702.102b), and as it resolves each half's own, on the view of the item that half's
            // instructions are followed with (`run_fused`).
            match (def.split, item.way) {
                (Some((left, _)), WAY_SPLIT_LEFT) if def.fuse => left.spell_targets(),
                (Some((_, right)), WAY_SPLIT_RIGHT) if def.fuse => right.spell_targets(),
                _ => cards.spell_targets_of(def),
            }
        }
        _ => match cards.ability(item.ability) {
            AbilityDef::Activated(a) => a.targets,
            AbilityDef::Triggered(t) => t.targets,
            AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => &[],
        },
    }
}

/// The modes an item on the stack was put there with (CR 700.2), if it is modal.
pub fn modal_of(cards: &CardTable, state: &GameState, item: &StackItem) -> Option<&'static ModalDef> {
    match item.kind {
        StackKind::Spell => cards.get(face(cards, state, item.object)).modal,
        StackKind::Activated => match cards.ability(item.ability) {
            AbilityDef::Activated(a) => a.modal,
            AbilityDef::Triggered(_) | AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => None,
        },
        StackKind::Triggered => match cards.ability(item.ability) {
            AbilityDef::Triggered(t) => t.modal,
            AbilityDef::Activated(_) | AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => None,
        },
    }
}

/// The slots a list of target specs stands for, for a spell or ability controlled by `controller` (CR 601.2c): one each,
/// except that a `TargetSpec::EACH_OPPONENT` is a slot of at most one target for each seat but the controller's, in seat
/// order, each with the opponent it is for. A player who has left keeps their seat, so the others keep their places.
/// Each slot also says the index of the spec it comes from, which is what a target chosen for it records
/// (`StackItem::spec_of`).
pub(crate) fn expand_specs(state: &GameState, controller: PlayerId, specs: &[TargetSpec]) -> Vec<(TargetSpec, Option<PlayerId>, u8)> {
    let mut out = Vec::with_capacity(specs.len());
    for (i, spec) in specs.iter().enumerate() {
        if spec.max == TargetSpec::EACH_OPPONENT {
            let each = TargetSpec { min: 0, max: 1, ..*spec };
            out.extend(state.seats().filter(|&p| p != controller).map(|p| (each, Some(p), i as u8)));
        } else {
            out.push((*spec, None, i as u8));
        }
    }
    out
}

/// The spec target `slot` of an item was chosen for, out of `specs` (CR 601.2c): the one it recorded (`StackItem::spec_of`),
/// wherever in the list a slot of several targets stands. The nth target of a `TargetSpec::EACH_OPPONENT` is a slot of at
/// most one target for the nth opponent in seat order (`expand_specs`).
fn recorded_spec(state: &GameState, item: &StackItem, specs: &[TargetSpec], slot: usize) -> Option<(TargetSpec, Option<PlayerId>)> {
    let at = state.spec(item, slot) as usize;
    let spec = specs.get(at)?;
    // "Of an opponent's choice" (CR 601.7a, 602.3a): the slot is the opponent's who chose its targets.
    if spec.opponent_chooses {
        return Some((*spec, item.opponent_choosing));
    }
    if spec.max != TargetSpec::EACH_OPPONENT {
        return Some((*spec, None));
    }
    let nth = slot - state.spec_targets(item, at).start;
    let opponent = state.seats().filter(|&p| p != item.controller).nth(nth);
    Some((TargetSpec { min: 0, max: 1, ..*spec }, opponent))
}

/// The spec of an item's target `slot`, and the opponent the slot is for if it is one of an each-opponent spec: the slot the
/// target was chosen for (`recorded_spec`), among the item's printed specs or, for a modal item, the specs of its chosen modes
/// in printed order (CR 700.2c, 601.2c).
pub(crate) fn slot_spec(cards: &CardTable, state: &GameState, item: &StackItem, slot: usize) -> Option<(TargetSpec, Option<PlayerId>)> {
    if let Some(modal) = modal_of(cards, state, item) {
        return recorded_spec(state, item, &crate::actions::mode_specs(modal, item.modes), slot);
    }
    let specs = target_specs(cards, state, item);
    // CR 702.47c: the slots of spliced text follow the spell's own, in the order the cards were spliced, and are numbered on
    // from them (`StackItem::spec_of`).
    if item.kind == StackKind::Spell && state.spec(item, slot) as usize >= specs.len() && item.data[0] > 0 {
        let mut all = specs.to_vec();
        for spliced in spliced(state, item) {
            all.extend_from_slice(cards.get(spliced).spell.map_or(&[][..], |s| s.targets));
        }
        return recorded_spec(state, item, &all, slot);
    }
    recorded_spec(state, item, specs, slot)
}

/// Every target spec a spell on the stack chose its targets for, numbered as `StackItem::spec_of` records them (CR 601.2c):
/// a modal spell's are those of the modes it was cast with, in printed order, a mode chosen twice twice (CR 700.2c-d), each
/// spec that has no words of its own labelled with its mode's text, so that whoever chooses its targets again knows which
/// mode they are for; any other spell's are those of the face it is on the stack as (CR 716.3b, 721.3b, 709.3b), an
/// Aura's its enchant ability (CR 303.4a), followed by those of the cards spliced onto it (CR 702.47c). A copy of a spell
/// has the same modes and spliced text (CR 707.10, 707.10c), so its targets are read the same way.
pub(crate) fn spell_specs(cards: &CardTable, state: &GameState, item: &StackItem) -> Vec<TargetSpec> {
    if let Some(modal) = modal_of(cards, state, item) {
        let mut specs = Vec::new();
        for (i, mode) in modal.modes.iter().enumerate() {
            for _ in 0..modal.times(item.modes, i) {
                specs.extend(mode.targets.iter().map(|s| if s.label.is_empty() { s.labelled(mode.text) } else { *s }));
            }
        }
        return specs;
    }
    let mut specs = target_specs(cards, state, item).to_vec();
    for spliced in spliced(state, item) {
        specs.extend_from_slice(cards.get(spliced).spell.map_or(&[][..], |s| s.targets));
    }
    specs
}

/// The cards spliced onto a spell (CR 702.47a-c), in the order they were spliced, any number of them: the first
/// `data[0]` objects its announcement chose (`StackItem::members`), as they were in the hand. A copy of the spell has the
/// same (CR 707.10c). None for an ability.
pub(crate) fn spliced(state: &GameState, item: &StackItem) -> Vec<CardId> {
    if item.kind != StackKind::Spell {
        return Vec::new();
    }
    let members = state.members(item.members);
    members[..(item.data[0] as usize).min(members.len())].iter().map(|&o| state.obj(o).card).collect()
}

/// Runs the chosen modes of a modal item in printed order (CR 608.2c), each as if it were a spell of its own with
/// its own targets in slot 0 onward. A mode whose targets have all become illegal is still carried out, as long as the
/// item resolves for another mode's legal target: only the parts of it that would act on an illegal target are not
/// done, and its other instructions are (CR 608.2b; the rulings on the Commands and on escalate), so each mode's effect
/// checks its own targets (`targets::object`, `Game::target_legal`).
pub fn run_modes(cx: &mut Cx, item: &StackItem, modal: &ModalDef) -> Result<(), Suspend> {
    let mut next = 0usize;
    let mut spec_at = 0usize;
    for (i, mode) in modal.modes.iter().enumerate() {
        // A mode chosen more than once is that many instances in sequence, each with targets of its own (CR 700.2d).
        for _ in 0..modal.times(item.modes, i) {
            // The targets recorded for this instance's slots (`StackItem::spec_of`), their slots renumbered from its first.
            let ends = spec_at + mode.targets.len();
            let n = (next..item.target_count as usize).take_while(|&t| (cx.s().spec(item, t) as usize) < ends).count();
            let mut sub = *item;
            sub.modes = modal.once(i);
            let of: Vec<u8> = (0..n).map(|t| cx.s().spec(item, next + t) - spec_at as u8).collect();
            let targets = cx.s().targets(item)[next..next + n].to_vec();
            let shares: Vec<u32> = (next..next + n).map(|t| cx.s().share(item, t)).collect();
            cx.st().set_item_targets(&mut sub, &targets, &of, &shares);
            spec_at = ends;
            next += n;
            // Each mode's instructions follow the last mode's (CR 608.2c), which the state triggers have seen done.
            cx.judge_if_due();
            (mode.effect)(cx, &sub)?;
        }
    }
    // An instruction printed ahead of the modes that they share is done once, after them, to all their targets (CR 700.2).
    if let Some(shared) = modal.shared {
        cx.judge_if_due();
        shared(cx, item)?;
    }
    Ok(())
}

/// Follows a fused split spell's instructions (CR 702.102d): the left half's, then the right half's, each on a view of the
/// item that is that half cast alone - its own targets in slot 0 onward, read by its own specs (`target_specs`, the item's
/// way naming the half). A half whose target has become illegal does nothing to it, as for any spell (CR 608.2b, the
/// ruling: "an illegal target can't perform any actions or have any actions performed on it").
fn run_fused(cx: &mut Cx, item: &StackItem, left: &'static CardDef, right: &'static CardDef) -> Result<(), Suspend> {
    let split = left.spell_targets().len();
    let count = item.target_count as usize;
    // The targets recorded for the left half's specs come first (`StackItem::spec_of`), then the right half's.
    let first = (0..count).take_while(|&t| (cx.s().spec(item, t) as usize) < split).count();
    for (way, half, from, to, base) in [(WAY_SPLIT_LEFT, left, 0, first, 0), (WAY_SPLIT_RIGHT, right, first, count, split)] {
        let Some(spell) = half.spell else { continue };
        let mut sub = *item;
        sub.way = way;
        let of: Vec<u8> = (from..to).map(|t| cx.s().spec(item, t) - base as u8).collect();
        // Shares are kept only where a divided total was announced.
        let shares = cx.s().shares(item);
        let shares = if shares.is_empty() { Vec::new() } else { shares[from..to].to_vec() };
        let targets = cx.s().targets(item)[from..to].to_vec();
        cx.st().set_item_targets(&mut sub, &targets, &of, &shares);
        // The right half's instructions follow the left half's (CR 608.2c), which the state triggers have seen done.
        cx.judge_if_due();
        (spell.effect)(cx, &sub)?;
    }
    Ok(())
}

/// The ability `item` is, as its targets are judged (`Asker::targeting`): none for a spell, which is its own object.
pub(crate) fn item_instance(item: &StackItem) -> Option<AbilityInstance> {
    (item.kind != StackKind::Spell).then_some(AbilityInstance { ability: item.ability, acquisition: item.instance })
}

/// The asker `item`'s targets are changed or chosen anew with (CR 115.7, 707.10c): `Query::item_asker`, naming the ability
/// it is (`item_instance`).
pub(crate) fn item_targeting_asker(q: &dyn Query, item: &StackItem) -> Asker {
    Asker { instance: item_instance(item), ..q.item_asker(item, item.controller) }
}

/// Whether target `slot` of an item is still legal (CR 608.2b): the target is still what it was, the slot's filter
/// still takes it, nothing forbids the source to target it, and for a slot whose targets together are judged
/// (`TargetSpec::together`), the rule still allows the slot's targets together - each read as it is, or as it last was if
/// it has left (Run Away Together's ruling) - or none of them is legal (Nethroi, Apex of Death's ruling).
pub fn target_legal(cards: &'static CardTable, state: &GameState, events: &[Record], item: &StackItem, slot: usize) -> bool {
    let target = state.target(item, slot);
    // A slot that chose no target (an "up to" slot) has nothing to be legal (CR 601.2c).
    if target == Target::None {
        return false;
    }
    let Some((spec, slot_player)) = slot_spec(cards, state, item, slot) else {
        return false;
    };
    // Asked as the spell or ability it is (CR 607.5): one an effect gave its source reads only its own links.
    let by = Linked { object: item.object, text: cards.linked_card(item.ability.card), acquired: item.acquired };
    // Asked as the very ability it is (`Asker::targeting`), whatever has become of its source (CR 113.7a).
    let asker = Asker {
        instance: item_instance(item),
        source: item.object,
        controller: item.controller,
        by: Some(by).filter(|&by| by != cards.linked_to(state, item.object)),
        spell: item.kind == StackKind::Spell,
    };
    if let Target::Object(id) = target
        && !live(state, id)
    {
        return false;
    }
    let q = Reader { cards, state, events };
    // A slot of its own sees what the slots before it chose (CR 601.2c).
    let earlier = if item.target_count > 1 { &state.targets(item)[..slot] } else { &[][..] };
    // An ability's targets are judged by its own text, as it was put on the stack (CR 113.7a, `StackItem::words`).
    let text = item_text(item);
    let given = Given { q: &q, earlier, subject: item.subject, slot_player, gift: false, x: announced_x(item), data: item.data, text, chosen: item.chosen };
    (spec.filter)(&given, &asker, target)
        && layers::can_target(cards, state, events, &asker, target)
        && (spec.together.is_none()
            || together_legal(&Given { q: &q, earlier: &[], subject: Target::None, slot_player: None, gift: false, x: None, data: [u32::MAX; 2], text, chosen: item.chosen }, state, item, slot, &spec))
}

/// Whether the targets of the slot target `slot` of `item` was chosen for are still allowed together by `spec`'s rule
/// (`TargetSpec::together`, CR 608.2b), its numbers read with the count its targets were chosen with (`StackItem::counted`).
fn together_legal(q: &dyn Query, state: &GameState, item: &StackItem, slot: usize, spec: &TargetSpec) -> bool {
    let run = state.spec_targets(item, state.spec(item, slot) as usize);
    let targets: Vec<Target> = state.targets(item)[run].iter().copied().filter(|&t| t != Target::None).collect();
    select::targets_together(q, spec.together_at(u32::from(item.counted)).as_slice(), item.controller, item.object, &targets)
}

/// The text an item on the stack judges its targets by, where it is not its source's now: an ability's source and the words
/// it was put on the stack with (`StackItem::words`, CR 113.7a). None for a spell, which reads its own words.
pub fn item_text(item: &StackItem) -> Option<(ObjectId, Words)> {
    (item.kind != StackKind::Spell).then_some((item.object, item.words))
}

/// `q` reading `item`'s source's words as `item`'s own text has them (`item_text`): what the rule of its targets together is
/// judged with as they are changed or chosen anew (CR 115.7, 601.2c).
pub fn as_item<'a>(q: &'a dyn Query, item: &StackItem) -> Given<'a> {
    Given { q, earlier: &[], subject: Target::None, slot_player: None, gift: false, x: None, data: [u32::MAX; 2], text: item_text(item), chosen: item.chosen }
}

/// The X announced for a spell or an activated ability on the stack (CR 107.3a, 601.2b, 602.2b), its own (CR 107.3k): what
/// its targets are judged with (`Query::announced_x`). A triggered ability announces none.
pub fn announced_x(item: &StackItem) -> Option<u32> {
    (item.kind != StackKind::Triggered).then_some(item.x)
}

/// A `Query` that also says what the earlier target slots chose, for the filter of a later one.
pub struct Given<'a> {
    pub q: &'a dyn Query,
    pub earlier: &'a [Target],
    /// The subject of the event the ability triggered on.
    pub subject: Target,
    /// The opponent the slot is for, when it is one of a `TargetSpec::EACH_OPPONENT`.
    pub slot_player: Option<PlayerId>,
    /// The targets are judged as if the spell's gift were promised (`Query::gift_assumed`).
    pub gift: bool,
    /// The X announced for the spell or ability whose targets these are (`Query::announced_x`, `announced_x`).
    pub x: Option<u32>,
    /// What the event a triggered ability triggered on carried (`StackItem::data`, `Query::event_data`); `[u32::MAX; 2]` for none.
    pub data: [u32; 2],
    /// For an ability on the stack, its source and the words of its text as it was put there (`StackItem::words`): what
    /// `Query::words` of that source answers, the source's text since notwithstanding (CR 113.7a). None otherwise.
    pub text: Option<(ObjectId, Words)>,
    /// For a delayed triggered ability, the value it carries (`Delayed::chosen`, `Query::delayed_chosen`). None otherwise.
    pub chosen: Option<ChosenValue>,
}

impl<'a> Given<'a> {
    /// `q`, reading `text`'s words of its source (`Given::text`), and saying nothing else.
    pub(crate) fn worded(q: &'a dyn Query, text: Option<(ObjectId, Words)>) -> Given<'a> {
        Given { q, earlier: &[], subject: Target::None, slot_player: None, gift: false, x: None, data: [u32::MAX; 2], text, chosen: None }
    }
}

impl Query for Given<'_> {
    fn can_attach_to(&self, attachment: ObjectId, host: ObjectId) -> bool {
        crate::attach::host_allows(self, attachment, host, true)
    }

    fn enchanting_forbidden(&self, host: ObjectId, aura: ObjectId, attaching: bool) -> bool {
        self.q.enchanting_forbidden(host, aura, attaching)
    }

    fn ability_giver(&self, asker: &Asker) -> Option<ObjectId> {
        self.q.ability_giver(asker)
    }

    fn can_untap(&self, permanent: ObjectId) -> bool {
        self.q.can_untap(permanent)
    }

    fn goaders(&self, creature: ObjectId) -> Vec<PlayerId> {
        self.q.goaders(creature)
    }

    fn colorless_as_damage_source(&self, source: ObjectId, colors: ColorSet) -> bool {
        self.q.colorless_as_damage_source(source, colors)
    }

    fn has_granted_way(&self, card: ObjectId) -> bool {
        self.q.has_granted_way(card)
    }

    fn mana_could_pay(&self, mana: &[(Mana, u32, bool)], at_most: u32, cost: &ManaCost) -> bool {
        crate::actions::mana_could_pay(mana, at_most, cost)
    }

    fn producible_types(&self, permanent: ObjectId) -> (ColorSet, bool) {
        self.q.producible_types(permanent)
    }

    fn seen_by_all(&self, id: ObjectId) -> bool {
        self.q.seen_by_all(id)
    }

    fn speculate_resolution(&self, item: Target, settled: &dyn Fn(&cantrip_api::Speculated<'_>) -> bool, visit: &mut dyn FnMut(&cantrip_api::Speculated<'_>) -> std::ops::ControlFlow<()>) -> cantrip_api::Speculation<()> {
        self.q.speculate_resolution(item, settled, visit)
    }

    fn linked_card(&self, card: CardId) -> CardId {
        self.q.linked_card(card)
    }

    fn names_its_source(&self, waiting: Waiting) -> bool {
        self.q.names_its_source(waiting)
    }

    fn text_linked(&self, source: ObjectId) -> Linked {
        self.q.text_linked(source)
    }

    fn state(&self) -> &GameState {
        self.q.state()
    }

    fn instructing(&self) -> Option<&StackItem> {
        self.q.instructing()
    }

    fn activation_under_way(&self) -> Option<ActivationUnderWay> {
        self.q.activation_under_way()
    }

    fn effect_controller(&self) -> Option<PlayerId> {
        self.q.effect_controller()
    }

    fn events(&self) -> &[Record] {
        self.q.events()
    }

    fn card_id(&self, def: &'static CardDef) -> CardId {
        self.q.card_id(def)
    }

    fn card(&self, id: CardId) -> &'static CardDef {
        self.q.card(id)
    }

    fn card_table(&self) -> &CardTable {
        self.q.card_table()
    }

    fn chars(&self, id: ObjectId) -> Chars {
        self.q.chars(id)
    }

    fn mana_value(&self, id: ObjectId) -> u32 {
        self.q.mana_value(id)
    }

    fn token_chars(&self, card: CardId, copy: Option<Copiable>) -> Chars {
        self.q.token_chars(card, copy)
    }

    fn copiable_colors(&self, id: ObjectId) -> ColorSet {
        self.q.copiable_colors(id)
    }

    fn lost_all_abilities(&self, id: ObjectId) -> bool {
        self.q.lost_all_abilities(id)
    }

    fn can_target(&self, asker: &Asker, target: Target) -> bool {
        self.q.can_target(asker, target)
    }

    fn chosen_targets(&self) -> &[Target] {
        self.earlier
    }

    fn event_subject(&self) -> Target {
        self.subject
    }

    fn delayed_chosen(&self) -> Option<ChosenValue> {
        self.chosen
    }

    fn slot_opponent(&self) -> Option<PlayerId> {
        self.slot_player
    }

    fn gift_assumed(&self) -> bool {
        self.gift
    }

    fn announced_x(&self) -> Option<u32> {
        self.x.map(u32::from)
    }

    fn event_data(&self) -> [u32; 2] {
        self.data
    }

    fn words(&self, id: ObjectId) -> Words {
        match self.text {
            Some((source, words)) if source == id => words,
            _ => self.q.words(id),
        }
    }

    /// As the game it wraps has it: a spell judged as announced has the X and kicker announced (`actions::Announcing`).
    fn obj(&self, id: ObjectId) -> &Obj {
        self.q.obj(id)
    }
}

/// A read-only `Query` over a state, for checks made outside a frame's run.
pub struct Reader<'a> {
    pub cards: &'static CardTable,
    pub state: &'a GameState,
    pub events: &'a [Record],
}

impl Query for Reader<'_> {
    fn can_attach_to(&self, attachment: ObjectId, host: ObjectId) -> bool {
        crate::attach::host_allows(self, attachment, host, true)
    }

    fn enchanting_forbidden(&self, host: ObjectId, aura: ObjectId, attaching: bool) -> bool {
        layers::enchanting_forbidden(self.cards, self.state, self.events, host, aura, attaching)
    }

    fn ability_giver(&self, asker: &Asker) -> Option<ObjectId> {
        layers::ability_giver(self.cards, self.state, self.events, asker.by?)
    }

    fn can_untap(&self, permanent: ObjectId) -> bool {
        crate::ops::can_untap(self, self.cards, permanent)
    }

    fn goaders(&self, creature: ObjectId) -> Vec<PlayerId> {
        crate::static_rules::goaders(self, self.cards, creature)
    }

    fn colorless_as_damage_source(&self, source: ObjectId, colors: ColorSet) -> bool {
        crate::static_rules::colorless_as_damage_source(self, self.cards, source, colors)
    }

    fn has_granted_way(&self, card: ObjectId) -> bool {
        crate::actions::has_granted_way(self, self.cards, card)
    }

    fn mana_could_pay(&self, mana: &[(Mana, u32, bool)], at_most: u32, cost: &ManaCost) -> bool {
        crate::actions::mana_could_pay(mana, at_most, cost)
    }

    fn producible_types(&self, permanent: ObjectId) -> (ColorSet, bool) {
        crate::actions::producible_types_on(self.cards, self.state, self.events, permanent)
    }

    fn linked_card(&self, card: CardId) -> CardId {
        self.cards.linked_card(card)
    }

    fn names_its_source(&self, waiting: Waiting) -> bool {
        self.cards.names_its_source(waiting)
    }

    fn text_linked(&self, source: ObjectId) -> Linked {
        self.cards.linked_to(self.state, source)
    }

    fn state(&self) -> &GameState {
        self.state
    }

    fn events(&self) -> &[Record] {
        self.events
    }

    fn card_id(&self, def: &'static CardDef) -> CardId {
        self.cards.id_of(def)
    }

    fn card(&self, id: CardId) -> &'static CardDef {
        self.cards.get(id)
    }

    fn card_table(&self) -> &CardTable {
        self.cards
    }

    /// As the game's own queries read it (`Game`, `Cx`): a phased-out permanent as it last existed phased in, which is
    /// what a target's filter re-checked on resolution reads of a source that has phased out (CR 608.2b, 608.2h, 113.7a,
    /// 702.26b) - not the live projection, which other permanents' static abilities still change.
    fn chars(&self, id: ObjectId) -> Chars {
        layers::source_chars(self.cards, self.state, self.events, id)
    }

    fn token_chars(&self, card: CardId, copy: Option<Copiable>) -> Chars {
        layers::token_chars(self.cards, card, copy)
    }

    fn copiable_colors(&self, id: ObjectId) -> ColorSet {
        layers::copiable_colors(self.cards, self.state(), id)
    }

    fn lost_all_abilities(&self, id: ObjectId) -> bool {
        layers::lost_all_abilities(self.cards, self.state, self.events, id)
    }

    fn can_target(&self, asker: &Asker, target: Target) -> bool {
        layers::can_target(self.cards, self.state, self.events, asker, target)
    }
}

/// Where a spell goes as it leaves the stack other than to the battlefield: its owner's graveyard (CR 608.2n, 701.6a,
/// 608.2b), unless a replacement effect sends it elsewhere. Among them are the spell's own (`its_own_exile`) and, as it
/// resolves, the rules' "instead of putting it into its owner's graveyard as it resolves" for how it was cast: an Adventure's
/// exile (CR 716.3d), an Omen's shuffle into its owner's library (CR 721.3d) and rebound's exile (CR 702.88a). Each is a
/// replacement effect (CR 614.1a), ordered by the spell's controller with the others that would change the move (CR 616.1,
/// `replace`); what follows one - the card on an Adventure, rebound's delayed trigger - follows only if it applied.
///
/// `items` leave together, as one instruction makes them (CR 608.2c: "counter all spells", `counter_items`): their moves are one
/// batch, so an ability that triggers on "one or more" of them triggers once (CR 603.2c), and the copies among them cease to
/// exist at once. Abilities among them are already gone.
fn leave_stack(cx: &mut Cx, items: &[StackItem], reason: ZoneReason) {
    let resolving = reason == ZoneReason::Resolve;
    let mut ceasing = Vec::new();
    let mut moves = Vec::new();
    for item in items.iter().filter(|i| i.kind == StackKind::Spell) {
        let obj = *cx.s().obj(item.object);
        // A copy of a card leaves the stack for nowhere: it ceases to exist (CR 707.10a, 723.3c). A copy of an Omen is an Omen
        // too (CR 721.3c): resolving, its owner's library is still shuffled, though the copy, in no zone it can be in, is not
        // put there (CR 707.10a, 704.5e).
        if obj.card_copy {
            ceasing.push(item.object);
            if item.way == WAY_OMEN && resolving {
                crate::turn::shuffle_library(cx, obj.owner);
            }
            continue;
        }
        let def = cx.card(obj.card);
        // Paradigm (CR 702.192a): "exile this spell" as it resolves, an instruction of the spell; a spell that is countered or
        // fizzles is not exiled.
        if def.paradigm.is_some() && resolving {
            ops::move_to_for(cx, item.object, Zone::exile(obj.owner), reason);
            continue;
        }
        let moving = ops::Moving {
            adventure: resolving && item.way == WAY_ADVENTURE,
            omen: resolving && item.way == WAY_OMEN,
            // "If this spell was cast from your hand" (CR 702.88a, 109.5): "your" is this spell's controller.
            // Hands belong to their cards' owners (CR 400.3), including a card another player casts from that hand.
            rebound: resolving && cx.chars(item.object).keywords.has(Keyword::Rebound) && obj.cast_from == Some(ZoneKind::Hand) && obj.owner == item.controller,
            ..ops::Moving::to(item.object, Zone::graveyard(obj.owner))
        };
        moves.push(its_own_exile(cx, item, moving, reason));
    }
    if !ceasing.is_empty() {
        ops::copies_leave_the_stack(cx, &ceasing);
    }
    if !moves.is_empty() {
        ops::move_together(cx, &moves, reason);
    }
}

/// `moving`, the spell `item`'s move off the stack, with the spell's own replacement effects of that move (CR 614.1a), which
/// the core orders with the others that would change it by the spell's controller (CR 616.1, `replace`): flashback's
/// "exile this card instead of putting it anywhere else any time it would leave the stack" (CR 702.34a) - printed, given by a
/// permission or a permanent - harmonize's (CR 702.180a) and aftermath's (CR 702.127a), of a move anywhere but exile; and
/// "if that spell would be put into your graveyard, exile it instead", which the effect that had it cast made
/// (`StackItem::exile_instead`), of a move to the graveyard alone.
pub(crate) fn its_own_exile(cx: &Cx, item: &StackItem, moving: ops::Moving, reason: ZoneReason) -> ops::Moving {
    let card = cx.s().obj(item.object).card;
    let flashback = item.flashback || (item.way > 0 && cx.card(card).ways.get(item.way as usize - 1).is_some_and(|w| w.exile_after));
    // "Instead of putting it into your graveyard as it resolves" (Goliath Daydreamer, Lilah) is of the resolution alone: a spell
    // that is countered does not resolve and goes to the graveyard (CR 701.6a).
    let exile_instead = if reason == ZoneReason::Resolve { item.exile_instead } else { item.exile_instead.without(ExileInstead::Dream).without(ExileInstead::Plot) };
    ops::Moving { flashback, exile_instead, ..moving }
}

pub fn resolve(cx: &mut Cx) -> R<Flow> {
    let flow = resolve_inner(cx, false);
    // Only a run that made such a control has one to end (`Takeback::controls_until_resolved`).
    if cx.g.takeback.controls_until_resolved && matches!(flow, Ok(Flow::Done)) {
        end_resolving_control(cx);
    }
    flow
}

/// The resolving item has finished resolving in a run that made a control of a player until then: it ends
/// (`end_resolution_control`), off the ordinary path.
#[cold]
#[inline(never)]
fn end_resolving_control(cx: &mut Cx) {
    if let Some(serial) = cx.resolving().map(|i| i.serial) {
        end_resolution_control(cx, serial);
    }
}

/// The normal resolver, allowed to summarize only a declared terminal mana instruction for
/// CR 106.7. Opaque effects and all preparation instructions still execute normally.
pub(crate) fn resolve_for_mana_capability(cx: &mut Cx) -> R<Flow> {
    resolve_inner(cx, true)
}

/// Who controls each seat now (CR 724), in seat order: what `ops::record_player_control` compares with afterwards.
pub(crate) fn player_controllers(s: &GameState) -> Vec<PlayerId> {
    s.seats().map(|p| s.player_controller(p)).collect()
}

/// The spell `item` begins to resolve (CR 608.2): every effect waiting to control a player while it resolves
/// (`ControlWindow::Resolution`, CR 724.2) becomes the control of that player until it finishes (`Duration::UntilResolved`),
/// with the timestamp it was created with (CR 724.1a). One whose controller has left the game gives none (CR 800.4a).
#[inline]
fn begin_resolution_control(cx: &mut Cx, item: &StackItem) {
    if cx.s().effects.iter().any(|e| waits_on_resolution(e, item)) {
        begin_resolution_control_now(cx, item);
    }
}

/// Whether `e` waits to control a player while `item` resolves (`ControlWindow::Resolution`).
#[inline]
fn waits_on_resolution(e: &ContinuousEffect, item: &StackItem) -> bool {
    matches!(e.kind, EffectKind::ControlNext { window: ControlWindow::Resolution, .. }) && e.affected == item.object
}

/// `begin_resolution_control` where some effect waits on `item`, off the ordinary path.
#[cold]
#[inline(never)]
fn begin_resolution_control_now(cx: &mut Cx, item: &StackItem) {
    let waiting = |e: &ContinuousEffect| waits_on_resolution(e, item);
    let controllers = player_controllers(cx.s());
    let pending: Vec<ContinuousEffect> = cx.s().effects.iter().copied().filter(waiting).collect();
    cx.st().effects_retain(|e| !waiting(e));
    for e in pending {
        if let EffectKind::ControlNext { player, .. } = e.kind
            && cx.s().in_game(e.controller)
        {
            cx.st().effect_push(ContinuousEffect { kind: EffectKind::ControlsPlayer(player), duration: Duration::UntilResolved(item.serial), ..e });
            cx.g.takeback.controls_until_resolved = true;
        }
    }
    // An effect that begins changes the game with no event (CR 603.8).
    cx.state_changed();
    ops::record_player_control(cx, &controllers);
}

/// The stack item with `serial` has finished resolving (CR 608.2n, 608.3): the control of a player that lasted until then
/// ends (`Duration::UntilResolved`, CR 724.2).
fn end_resolution_control(cx: &mut Cx, serial: u32) {
    let ends = |e: &ContinuousEffect| e.duration == Duration::UntilResolved(serial);
    if !cx.s().effects.iter().any(ends) {
        return;
    }
    let controllers = player_controllers(cx.s());
    cx.st().effects_retain(|e| !ends(e));
    cx.state_changed();
    ops::record_player_control(cx, &controllers);
}

/// Executes the generated effect itself, in play and in hypothetical resolution. Summarization
/// is requested only for the outer ability in a capability query, never for nested callbacks.
pub(crate) fn triggered_effect(cx: &mut Cx, item: &StackItem, def: &TriggeredDef, summarize: bool) -> Result<(), Suspend> {
    let Some(combination) = def.mana_combination else { return (def.effect)(cx, item); };
    let count = (combination.prepare)(cx, item)?;
    // Only a capability advice copy summarizes: for any positive fixed total, every listed color can occur and no
    // other color can. Record types, never invented representative amounts or partial game-state output.
    if summarize && let Some(chance) = cx.g.hypothetical_chance.as_mut() {
        if count > 0 { chance.terminal_types |= combination.colors.0; }
        Ok(())
    } else {
        Game::add_mana_in_any_combination(cx,
            &Asker::new(item.object, item.controller), combination.colors, count)
    }
}

fn resolve_inner(cx: &mut Cx, summarize_terminal_mana: bool) -> R<Flow> {
    // The item this frame resolves (`Cx::resolving`), wherever it is: what it cast or copied as it resolved went above it.
    let Some(&item) = cx.resolving() else { return Ok(Flow::Done) };
    // Nothing of the ability's own text is read yet (`Cx::own_text`), whatever a run cut short by a panic left.
    cx.g.own_text.set(false);
    let on_stack = |cx: &Cx| cx.s().stack.iter().rposition(|i| i.serial == item.serial);

    // CR 608.2b: a spell or ability whose every target has become illegal does nothing.
    let count = item.target_count as usize;
    let chose_any = cx.s().targets(&item).iter().any(|&t| t != Target::None);
    let mut fizzles = chose_any && (0..count).all(|slot| !target_legal(cx.cards(), cx.s(), &cx.g.log, &item, slot));
    // CR 702.103e: a bestowed Aura spell whose target is illegal does not fizzle: it ceases to be bestowed and resolves as
    // the creature spell it is.
    if fizzles && item.kind == StackKind::Spell && item.way == WAY_BESTOW {
        cx.st().update_obj(item.object, |o| o.copy = None);
        fizzles = false;
    }
    // CR 702.140b, 608.3b: a mutating creature spell whose target is illegal ceases to be one, and resolves as the creature
    // spell it is, put onto the battlefield under its controller's control.
    let mutating = item.kind == StackKind::Spell && crate::merge::mutating(cx, item.object);
    if fizzles && mutating {
        crate::merge::cease_mutating(cx, item.object);
        fizzles = false;
    }

    match item.kind {
        StackKind::Spell => {
            let def = cx.card(face(cx.cards(), cx.s(), item.object));
            if fizzles {
                if let Some(at) = on_stack(cx) {
                    cx.st().stack_remove(at);
                }
                leave_stack(cx, std::slice::from_ref(&item), ZoneReason::Counter);
                return Ok(Flow::Done);
            }
            // It resolves (CR 608.2): who controls a player while it does (CR 724.2) is settled first.
            begin_resolution_control(cx, &item);
            // Gift (CR 702.174b, 702.174j): the chosen opponent gets it before any of the spell's other effects, and
            // only as the spell resolves. A spell that was countered or fizzled gave nothing. Whoever left the game
            // gets nothing (CR 800.4a). A permanent spell gives it when it enters (`cantrip_mechanics::gift`).
            if let (Some(gift), Some(to)) = (def.gift, item.gift)
                && (cx.chars(item.object).is(CardType::Instant) || cx.chars(item.object).is(CardType::Sorcery))
            {
                if !cx.s().player(to).lost {
                    (gift.give)(cx, to)?;
                }
                cx.emit(Event::GaveGift { player: item.controller, to, gift: gift.kind });
            }
            let fused = if item.way == WAY_FUSED && def.fuse { def.split } else { None };
            if def.spell.is_some() || fused.is_some() {
                match (def.modal, def.spell, fused) {
                    (_, _, Some((left, right))) => run_fused(cx, &item, left, right)?,
                    (Some(modal), _, None) => run_modes(cx, &item, modal)?,
                    (None, Some(spell), None) => (spell.effect)(cx, &item)?,
                    (None, None, None) => {}
                };
                // Paradigm's spell ability that makes its delayed trigger follows the card's own text (CR 702.192a); "exile
                // this spell" is `leave_stack`'s.
                if let Some(paradigm) = def.paradigm {
                    paradigm(cx, &item)?;
                }
                // The spell abilities spliced onto it follow its own (CR 702.47c).
                for spliced in spliced(cx.s(), &item) {
                    if let Some(added) = cx.card(spliced).spell {
                        (added.effect)(cx, &item)?;
                    }
                }
                // CR 608.2m: a spell that put itself somewhere as an instruction (Time Spiral exiles itself, Green Sun's
                // Zenith shuffles itself into its library) has left the stack already, and goes nowhere more.
                if let Some(at) = cx.s().stack.iter().position(|i| i.kind == StackKind::Spell && i.object == item.object) {
                    cx.st().stack_remove(at);
                    leave_stack(cx, std::slice::from_ref(&item), ZoneReason::Resolve);
                }
            } else if mutating && let Some(target) = item.target(0).object().filter(|_| crate::merge::mutating(cx, item.object)) {
                // CR 702.140c, 608.3d: with its target legal, it merges with it rather than entering.
                crate::merge::merge(cx, &item, target)?;
            } else if cx.s().obj(item.object).card_copy {
                // A copy of a permanent spell becomes a token as it resolves (CR 707.10f).
                if let Some(at) = on_stack(cx) {
                    ops::resolve_copy_as_token(cx, &item, at)?;
                    if cx.s().obj(item.object).became.is_some_and(|token| cx.s().obj(token).zone.is(ZoneKind::Battlefield)) {
                        end_step_riders(cx, &item);
                    }
                    gained_as_cast(cx, item.object);
                }
            } else {
                // A permanent spell whose sneak cost was paid enters tapped and attacking what the creature returned to
                // pay it was attacking (CR 702.190b), which the cast kept in `subject`.
                let attacking = item.attacking;
                // A face-down spell (CR 708.4) enters with the same characteristics it had as a spell (CR 702.37c,
                // 702.168b): it is a face-down permanent as it arrives, so what replaces its entering judges that, and its
                // card's own "enters" replacements do not apply (CR 708.3), as for a card put onto the battlefield face down.
                if let Some(values) = cx.s().obj(item.object).face_down_values() {
                    cx.st().update_obj(item.object, |o| o.copy = Some(Copiable::of(values)));
                }
                // A permanent spell becomes a permanent (CR 608.3), its entering replacements applied first, while it
                // is still on the stack (CR 614.12).
                let mut entering = Entering {
                    object: item.object,
                    controller: item.controller,
                    tapped: attacking,
                    counters: [0; CounterKind::COUNT],
                    // A bestowed spell is the Aura it was cast as, until it ceases to be bestowed (CR 702.103b); a prototyped
                    // spell becomes a permanent with the same prototyped characteristics (CR 719.3b), which are its copiable
                    // values (CR 719.2a) until it leaves the battlefield (CR 719.4).
                    copy: if item.way == WAY_BESTOW || item.way == WAY_PROTOTYPE { cx.s().obj(item.object).copy } else { None },
                    copy_counters: [0; CounterKind::COUNT],
                    prepared: false,
                    chosen_color: None,
                    chosen_subtype: None, chosen_subtype_pair: None,
                    chosen_player: None,
                    chosen_card: None,
                    chosen_option: None,
                    chosen_number: None,
                    chosen_object: None, emblem: None,
                    // An Aura spell enters attached to what it targeted (CR 303.4f, 608.3b).
                    attach: if def.enchant.is_some() { item.target(0).object() } else { None },
                    attach_player: if def.enchant.is_some() { item.target(0).player() } else { None },
                    x: item.x,
                    // It enters with the face up that was face up on the stack (CR 712.10): cast as its back face, or
                    // transformed, that one (CR 712.8a-b).
                    transformed: cx.s().obj(item.object).transformed,
                    protector: None, read_ahead: None, riot_haste: false,
                    instead: None,
                    becomes: None,
                    own: None,
                    melded: None,
                    counters_if: None,
                };
                ops::prepare_entry(cx, &mut entering)?;
                // CR 303.4i, 608.3c: an Aura spell whose target is still legal, but which as it would exist on the
                // battlefield (CR 614.12) can't legally enchant it, doesn't enter, and is put into its owner's graveyard
                // instead - what its target check doesn't ask: "can't be enchanted by other Auras" (CR 303.4), an Aura that
                // would be a creature (CR 303.4d). Protection from the Aura made its target illegal, so it didn't resolve
                // (CR 702.16b, 608.3b).
                let cant_enchant = (entering.attach.is_some() || entering.attach_player.is_some())
                    && ops::attached_entry(cx, &entering, &[item.object]) == ops::AttachedEntry::Stays;
                if let Some(at) = on_stack(cx) {
                    cx.st().stack_remove(at);
                }
                // CR 701.27j: one that would enter with an instant or sorcery face up - turned over as it enters, by its
                // daybound at night (CR 702.145b) - doesn't enter, and is put into its owner's graveyard instead (CR 304.4,
                // 307.4).
                if cant_enchant || ops::instant_or_sorcery_entering(cx, item.object, entering.transformed) {
                    leave_stack(cx, std::slice::from_ref(&item), ZoneReason::Resolve);
                    let card = cx.s().obj(item.object).card;
                    let resolved = record_resolved(cx, &item, AbilityRef::spell(card));
                    resolution_triggers(cx, resolved);
                    return Ok(Flow::Done);
                }
                ops::move_together(
                    cx,
                    &[ops::Moving {
                        entering: Some(entering),
                        attacking: attacking.then_some(item.subject),
                        ..ops::Moving::to(item.object, Zone::BATTLEFIELD)
                    }],
                    ZoneReason::Resolve,
                );
                // CR 608.3e: one a static ability keeps from entering, as it would exist there with what the replacement
                // effects made of its entry (CR 614.17c-d), was not put onto the battlefield: its controller puts it into its
                // owner's graveyard - the example of CR 608.3e, a Clone entering as a copy of Dryad Arbor under Worms of the
                // Earth.
                if live(cx.s(), item.object) && cx.s().obj(item.object).zone.is(ZoneKind::Stack) {
                    leave_stack(cx, std::slice::from_ref(&item), ZoneReason::Resolve);
                }
                if let Some(new) = cx.s().obj(item.object).became
                    && cx.s().obj(new).zone.is(ZoneKind::Battlefield)
                {
                    end_step_riders(cx, &item);
                    // "If you cast it any time a sorcery couldn't have been cast, the controller of the permanent it becomes
                    // sacrifices it at the beginning of the next cleanup step": a static ability that functions on the stack
                    // creates the rules' delayed triggered ability as the permanent is put onto the battlefield (CR 608.3g,
                    // 603.7a), about that permanent, controlled by the spell's controller (CR 603.7d) - if the spell was cast
                    // at such a time by its own permission (`cast`).
                    if def.untimely_cleanup_rider
                        && cx.s().obj(item.object).marks.untimely_by_own_flash
                    {
                        let since = cx.g.log.len() as u32;
                        let ability = AbilityRef { card: cx.cards().intrinsic, index: cantrip_api::intrinsic::UNTIMELY_SACRIFICE };
                        cx.st().delayed_push(cantrip_state::Delayed { chosen: None,
                            when: DelayedWhen::Step { step: Step::Cleanup, on_turn_of: None },
                            source: item.object,
                            controller: item.controller,
                            ability,
                            subject: Target::Object(new),
                            members: cantrip_state::Span::default(),
                            since,
                            acquired: Acquired::OWN,
                            words: None,
                            unless: None,
                        });
                    }
                }
                gained_as_cast(cx, item.object);
            }
            // It has resolved (CR 608.2, 608.3), for the history: paradigm's "the first time a spell you control with this
            // spell's name has resolved this game" (CR 702.192a).
            let card = cx.s().obj(item.object).card;
            let resolved = record_resolved(cx, &item, AbilityRef::spell(card));
            resolution_triggers(cx, resolved);
        }
        StackKind::Activated | StackKind::Triggered => {
            // The ability's condition and instructions are its own text, as it was put on the stack (CR 113.7a,
            // `StackItem::words`), whatever has changed its source's since.
            // An intervening "if" no longer true: the ability does nothing (CR 603.4).
            let holds = item.kind != StackKind::Triggered || cx.own_text(true, |cx| crate::settle::still_holds(cx, &item));
            let mut resolved = None;
            if !fizzles && holds {
                cx.own_text(true, |cx| match cx.cards().ability(item.ability) {
                    AbilityDef::Activated(ActivatedDef { modal: Some(modal), .. }) => run_modes(cx, &item, modal),
                    AbilityDef::Activated(a) => (a.effect)(cx, &item),
                    AbilityDef::Triggered(TriggeredDef { modal: Some(modal), .. }) => run_modes(cx, &item, modal),
                    AbilityDef::Triggered(t) => triggered_effect(cx, &item, t, summarize_terminal_mana),
                    AbilityDef::Static(_) | AbilityDef::PlayRule(_) | AbilityDef::RegenerationBan(_) | AbilityDef::BlockAllowance(_) | AbilityDef::BandsWithOthers(_) | AbilityDef::TriggersAgain(_) | AbilityDef::GrantedWay(_) => unreachable!("a static ability is never on the stack"),
                })?;
                // It has resolved (CR 608.2m: "the first time this ability has resolved this turn").
                resolved = Some(record_resolved(cx, &item, item.ability));
            }
            // It leaves the stack as it finishes resolving (CR 608.2n), found by its serial: what it did may have taken an
            // item below it off the stack (Ertai Resurrected countering an ability), moving it down. An ability that ended
            // the turn has left the stack already, with everything else on it (CR 725.1b).
            if let Some(now) = on_stack(cx) {
                cx.st().stack_remove(now);
            }
            if let Some(resolved) = resolved {
                resolution_triggers(cx, resolved);
            }
        }
    }
    Ok(Flow::Done)
}

/// What a permanent spell gained as it was cast, the permanent it became has (CR 400.7a): a card's, or a token's, of a copy that
/// was cast (CR 707.12).
fn gained_as_cast(cx: &mut Cx, spell: ObjectId) {
    // A creature spell paid for with mana that gives it haste has it until end of turn (CR 106.6).
    if cx.s().obj(spell).marks.gains_haste
        && let Some(new) = cx.s().obj(spell).became
        && cx.s().obj(new).zone.is(ZoneKind::Battlefield)
    {
        Game::add_effect(cx, new, new, EffectKind::AddKeywords(Keywords::of(&[Keyword::Haste])), Duration::EndOfTurn);
    }
    // A granted way's "if you do, it gains ...": the permanent has the ability from then on.
    if let Some(ability) = cx.s().obj(spell).marks.gains
        && let Some(new) = cx.s().obj(spell).became
        && cx.s().obj(new).zone.is(ZoneKind::Battlefield)
    {
        Game::add_effect(cx, new, new, EffectKind::AddAbility(ability), Duration::Indefinite);
    }
}

/// Records that `item` has resolved (CR 608.2n, 608.3), as the last thing it did, with it as the record's cause; where in the
/// history, for `resolution_triggers`.
fn record_resolved(cx: &mut Cx, item: &StackItem, ability: AbilityRef) -> usize {
    let at = cx.g.log.len();
    cx.record(Event::Resolved { source: item.object, ability, serial: item.serial });
    at
}

/// What the resolution recorded at `resolved` triggers (CR 603.2), looked for once the spell or ability has left the stack,
/// which is the end of its resolution (CR 608.2n): "an ability that triggers when another ability resolves ... triggers when all
/// of its instructions ... have been followed and it has been removed from the stack" (Tom Bombadil's ruling). So a permanent the
/// resolution itself put onto the battlefield is there to see it, and no state-based action has been checked since (CR 704.3).
/// Nothing is looked for while no ability in the game could trigger on it (`settle::listened`).
fn resolution_triggers(cx: &mut Cx, resolved: usize) {
    if crate::settle::listened(cx, &cx.cards().resolved) {
        ops::settle_at_once(cx);
        crate::library_visibility::sync(cx);
        let event = cx.g.log[resolved].event;
        crate::settle::collect_triggers(cx, &event, None, resolved);
    }
}

/// Counters a spell (CR 701.6) with "if that spell is countered this way, put it [`to`] instead of into that player's graveyard"
/// (Remand's hand, Memory Lapse's library top, Force of Negation's exile). The countered spell is put into its owner's
/// graveyard (CR 701.6a), and the counterspell's "instead" is a replacement of that move (CR 614.1a,
/// `ZoneChange::countered_to`): its controller orders it with the spell's own - a cast's "put it on the bottom of its owner's
/// library instead", flashback's exile - and the others that would change the move (CR 616.1). A spell that can't be countered
/// stays.
pub fn counter_to(cx: &mut Cx, spell: ObjectId, to: CounterTo) {
    let Some(at) = cx.s().stack.iter().position(|i| i.kind == StackKind::Spell && i.object == spell) else {
        return;
    };
    if !can_be_countered(cx, spell) {
        return;
    }
    cx.emit(Event::Countered { spell });
    let item = cx.st().stack_remove(at);
    let obj = *cx.s().obj(item.object);
    if obj.card_copy {
        ops::copies_leave_the_stack(cx, &[item.object]);
        return;
    }
    let moving = ops::Moving { countered_to: Some(to), ..ops::Moving::to(item.object, Zone::graveyard(obj.owner)) };
    ops::move_together(cx, &[its_own_exile(cx, &item, moving, ZoneReason::Counter)], ZoneReason::Counter);
}

/// A spell leaves the stack without being countered (CR 400.3): "return target spell to its owner's hand" (Sink
/// into Stupor), "its owner puts it on their choice of the top or bottom of their library" (Subtlety). Nothing says
/// "counter", so it works on a spell that can't be countered and no one sees it countered.
pub fn remove_spell(cx: &mut Cx, spell: ObjectId, to: CounterTo) {
    if let Some(at) = cx.s().stack.iter().position(|i| i.kind == StackKind::Spell && i.object == spell) {
        send_spell(cx, at, to, ZoneReason::Other);
    }
}

/// Takes the spell at `at` off the stack and into the zone `to` names, its owner's.
fn send_spell(cx: &mut Cx, at: usize, to: CounterTo, reason: ZoneReason) {
    let item = cx.st().stack_remove(at);
    let obj = *cx.s().obj(item.object);
    if obj.card_copy {
        ops::copies_leave_the_stack(cx, &[item.object]);
        return;
    }
    let zone = match to {
        CounterTo::Hand => Zone::hand(obj.owner),
        CounterTo::LibraryTop | CounterTo::LibraryBottom => Zone::library(obj.owner),
        CounterTo::Exile => Zone::exile(obj.owner),
    };
    // Flashback's "instead of putting it anywhere else" (CR 702.34a) replaces a move to a hand or a library too, as the
    // replacement effects of the spell's own do (`its_own_exile`); a cast's "if that spell would be put into your
    // graveyard" does not.
    let new = ops::move_together(cx, &[its_own_exile(cx, &item, ops::Moving::to(item.object, zone), reason)], reason).first().copied().unwrap_or(item.object);
    if to == CounterTo::LibraryBottom && cx.s().obj(new).zone.is(ZoneKind::Library) {
        cx.st().zone_remove(zone, new);
        cx.st().zone_push(zone, new);
    }
}

pub fn counter(cx: &mut Cx, spell: ObjectId) {
    if let Some(at) = cx.s().stack.iter().position(|i| i.kind == StackKind::Spell && i.object == spell) {
        counter_at(cx, &[at]);
    }
}

/// Counters a spell or an ability on the stack (CR 701.6): `hint` is where the item was when it was announced, tried
/// first so that two items of one source are told apart; a countered ability just ceases to exist.
pub fn counter_item(cx: &mut Cx, object: ObjectId, hint: usize) {
    counter_items(cx, &[(object, hint)]);
}

/// Counters spells and abilities on the stack with one instruction (CR 701.6, 608.2c), each found as `counter_item` finds it:
/// "counter all spells your opponents control and all abilities your opponents control" (Glen Elendra's Answer), Counterflux's
/// overloaded "counter each spell you don't control". Returns how many were countered.
pub fn counter_items(cx: &mut Cx, items: &[(ObjectId, usize)]) -> u32 {
    let stack = &cx.s().stack;
    let mut at: Vec<usize> = Vec::with_capacity(items.len());
    for &(object, hint) in items {
        let found = if stack.get(hint).is_some_and(|i| i.object == object) { Some(hint) } else { stack.iter().rposition(|i| i.object == object) };
        if let Some(found) = found.filter(|f| !at.contains(f)) {
            at.push(found);
        }
    }
    counter_at(cx, &at)
}

/// Whether a spell can be countered (CR 101.2, 701.6a): not one that "can't be countered", printed or given (Frenzied Baloth),
/// nor the one a "the next spell you cast this turn can't be countered" effect marked as it was cast (Mistrise Village), nor
/// one a resolved rule about spells takes in now (`LastingRuleKind::CantBeCountered`, CR 611.2c: Veil of Summer's "spells you
/// control can't be countered this turn").
fn can_be_countered(cx: &Cx, spell: ObjectId) -> bool {
    !cx.chars(spell).keywords.has(Keyword::CantBeCountered)
        && !cx.s().obj(spell).marks.cant_be_countered
        && crate::static_rules::lasting_rules_on(cx, cx.cards(), spell, LastingRuleKind::CantBeCountered).next().is_none()
}

/// Whether countering what `countered` names would counter it now (`Game::can_be_countered`): a spell on the stack that
/// `can_be_countered`, an ability on the stack (by its serial) no static ability keeps from being countered - the judgments
/// `counter_to` and `counter_at` make - and nothing that has left the stack.
pub fn would_counter(cx: &Cx, countered: Target) -> bool {
    match countered {
        Target::Object(spell) => cx.s().stack.iter().any(|i| i.kind == StackKind::Spell && i.object == spell) && can_be_countered(cx, spell),
        Target::Ability(serial) => cx
            .s()
            .stack
            .iter()
            .find(|i| i.kind != StackKind::Spell && i.serial == serial)
            .is_some_and(|item| !crate::static_rules::ability_cant_be_countered(cx, item)),
        _ => false,
    }
}

/// Counters the items at `at` on the stack together (CR 701.6, 608.2c): what can't be countered stays (CR 101.2, 701.6a; a
/// spell's own characteristics or a static ability's say so of an ability, `static_rules::ability_cant_be_countered`); a
/// countered ability ceases to exist; the countered spells are announced as one batch and leave the stack for their owners'
/// graveyards in one move (`leave_stack`), so an ability that triggers on "one or more" of either triggers once (CR 603.2c).
/// Returns how many were countered.
fn counter_at(cx: &mut Cx, at: &[usize]) -> u32 {
    let mut at: Vec<usize> = at
        .iter()
        .copied()
        .filter(|&a| {
            let item = cx.s().stack[a];
            match item.kind {
                StackKind::Spell => can_be_countered(cx, item.object),
                StackKind::Activated | StackKind::Triggered => !crate::static_rules::ability_cant_be_countered(cx, &item),
            }
        })
        .collect();
    // Announced before they leave the stack: what triggers on a spell being countered looks back on the game as it was just
    // before (CR 603.10e), the spells still on the stack.
    let countered: Vec<Event> =
        at.iter().map(|&a| cx.s().stack[a]).filter(|i| i.kind == StackKind::Spell).map(|i| Event::Countered { spell: i.object }).collect();
    match countered.len() {
        0 => {}
        1 => cx.emit(countered[0]),
        _ => cx.emit_batch(&countered, None),
    }
    // Taken off from the top down, so the places below stay where they were found.
    at.sort_unstable_by(|a, b| b.cmp(a));
    let leaving: Vec<StackItem> = at.iter().map(|&a| cx.st().stack_remove(a)).collect();
    leave_stack(cx, &leaving, ZoneReason::Counter);
    leaving.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn never(_: &dyn Query, _: ObjectId, _: &Event) -> Option<Fired> {
        None
    }

    fn nothing(_: &mut dyn Game, _: &StackItem) -> Result<(), Suspend> {
        Ok(())
    }

    fn anything(_: &dyn Query, _: &Asker, _: Target) -> bool {
        true
    }

    /// Thorin, Mountain-king's shape ("attach any number of target Equipment you control to target creature you control"): a
    /// slot of any number of targets before a slot of one, then an "up to one" slot.
    static SPECS: [TargetSpec; 3] = [
        up_to(TargetSpec::ANY_NUMBER, anything).labelled("any number"),
        target(anything).labelled("one"),
        up_to_one(anything).labelled("up to one"),
    ];
    static CARD: CardDef = CardDef {
        name: "Slot Order Test",
        abilities: &[triggered(when(EventMask::ZONE_CHANGE, never), nothing, "").targets(&SPECS)],
        ..CardDef::BLANK
    };

    fn labels(table: &CardTable, state: &GameState, item: &StackItem) -> Vec<&'static str> {
        (0..item.target_count as usize).map(|slot| slot_spec(table, state, item, slot).expect("a slot").0.label).collect()
    }

    /// CR 601.2c, 115.1d: each target is judged by the slot it was chosen for, wherever a slot of several targets stands in
    /// the list; the slot recorded with it (`StackItem::spec_of`) says which.
    #[test]
    fn a_slot_of_any_number_of_targets_may_come_before_a_slot_of_one() {
        let table = CardTable::new([&CARD]);
        let mut state = GameState::new(2, 0);
        let ability = AbilityRef { card: table.id_of(&CARD), index: 0 };
        let t = |n: u32| Target::Object(ObjectId(n));
        let item_of = |state: &mut GameState, targets: &[Target], of: &[u8]| {
            let mut item = crate::actions::stack_item(StackKind::Triggered, ObjectId(0), ability, PlayerId(0), &[]);
            state.set_item_targets(&mut item, targets, of, &[]);
            item
        };

        // Two for the first slot, one for the second, one for the third.
        let item = item_of(&mut state, &[t(1), t(2), t(3), t(4)], &[0, 0, 1, 2]);
        assert_eq!(labels(&table, &state, &item), ["any number", "any number", "one", "up to one"]);
        assert_eq!((state.spec_targets(&item, 0), state.spec_targets(&item, 1), state.spec_targets(&item, 2)), (0..2, 2..3, 3..4));

        // None for the first slot: the first target is the second slot's, not the first's.
        let item = item_of(&mut state, &[t(3)], &[1]);
        assert_eq!(labels(&table, &state, &item), ["one"]);
        assert_eq!((state.spec_targets(&item, 0), state.spec_targets(&item, 1), state.spec_targets(&item, 2)), (0..0, 0..1, 1..1));

        // Three for the first slot and the "up to one" left unchosen at the end, where no place is kept for it.
        let item = item_of(&mut state, &[t(1), t(2), t(5), t(3)], &[0, 0, 0, 1]);
        assert_eq!(labels(&table, &state, &item), ["any number", "any number", "any number", "one"]);
        assert_eq!(state.spec_targets(&item, 2), 4..4);
    }
}
