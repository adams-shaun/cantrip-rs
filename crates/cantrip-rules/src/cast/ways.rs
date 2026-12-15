//! The ways a player could cast a card (CR 601.3, 118.9), one list of them (`Way`): each the face it casts, what lets it be
//! cast and what it is paid for. One producer makes it (`Ways`), with what differs between priority and a resolution decided
//! by when the card would be cast (`When`): with priority (`each_way`, which the offer reads, `castable_ways`, and an action
//! names back, `Way::named`) and as an effect resolves (`resolution_ways`, whose faces and costs the cast asks its caster to
//! choose from).

use cantrip_api::*;

use crate::{Cx, ops, static_rules};
use crate::actions::has_split_second;
use crate::cast::CastBy;
use crate::cast::announce::x_only_zero;
use crate::cast::as_cast::{
    AsFace, cast_face, cast_face_id, chars_as_cast_now, face_down_values_of, faces_to_cast, forbidden_as_cast,
    mutating_face_of, spell_chars, terms_announce_x,
};
use crate::cast::cost::granted_way_cost;
use crate::cast::payable::offer_begun;
use crate::layers::{self, live};
use crate::permissions::{
    Allows, alternatives_for, cast_barred, cast_only_if_met, each_play_rule_named, exile_casts_of, Given, grant_acquired,
    granted_ways_of, graveyard_play, judging_cast, named_alternative, named_exile_cast, named_way, own_zone_casts,
    pays_for_flash, permissions_for, play_rule_asker, play_rule_at, Speed, spell_alternatives_of, usable_cost,
};
use crate::targets::{modes_possible, slots_satisfiable};

/// Whether the face cast is an instant or a sorcery spell: what flashback asks of "the resulting spell" (CR 702.34a).
fn instant_or_sorcery(face: &CardDef) -> bool {
    face.is(CardType::Instant) || face.is(CardType::Sorcery)
}

/// What a permission lets be cast of a card (CR 601.3).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RouteKind {
    /// The card and each face of it the permission allows, for its mana cost or any alternative cost (CR 601.2b, 118.9):
    /// a hand's, a play permission's, a permanent's, a rule's, the card's own say-so, retrace.
    Permission,
    /// A card exiled on an Adventure, by the player who exiled it (CR 716.3d): the card itself, not the Adventure.
    Adventure,
    /// A prepare spell's copy, by the prepared permanent's controller (CR 723.3): the copy, for its cost.
    Prepared,
}

/// A permission a card is cast by from where it is (CR 601.3), with what it says of the cast: what `castable_ways` offers
/// each cast by, and what `act` builds again from the action's `Grant` to cast by, so the cast is made on the terms it was
/// offered on. `by` is the `Grant` (none for the rules a player has for their own hand, a card exiled on an Adventure or a
/// prepare spell's copy, and a card's own "you may cast this card from your graveyard").
#[derive(Clone, Copy)]
pub(crate) struct Route {
    pub(super) by: Option<Grant>,
    pub(super) kind: RouteKind,
    /// What the permission says of the cast (CR 601.3, 118.9, 118.8): what to pay instead, life equal to the mana value,
    /// generic mana more, mana of any type, flashback, sorcery speed, the Adventure only.
    pub(crate) terms: PlayGrant,
    /// What is owed on top of every cast by it (CR 118.8): a permanent's permission's (Dawnhand Dissident), retrace's
    /// discard.
    pub(super) additional: &'static Cost,
    pub(crate) allows: Allows,
}

impl Route {
    /// The rules every player has for their own hand.
    pub(super) const RULES: Route = Route { by: None, kind: RouteKind::Permission, terms: PlayGrant::CAST, additional: &Cost::NONE, allows: Allows::Any };

    const fn permission(by: Option<Grant>, terms: PlayGrant) -> Route {
        Route { by, terms, ..Route::RULES }
    }

    /// A permanent's permission to cast cards in exile, or a card's own to be cast from where it is (CR 601.3, 604.1, 113.6e),
    /// judged on each face: what it adds is owed with every cast by it (CR 118.8), it may let mana of any type or as though of
    /// any color pay (CR 609.4b), and it may name life equal to the mana value as the cost paid rather than the mana cost (CR
    /// 118.9, 119.4).
    fn exile_cast(c: &Given<ExileCast>) -> Route {
        Route {
            by: Some(c.grant),
            terms: PlayGrant { any_type: c.what.any_type, any_color: c.what.any_color, life_for_mana_value: c.what.life_for_mana_value, instead: c.what.instead, ..PlayGrant::CAST },
            additional: &c.what.additional,
            allows: Allows::Exile(c.asker(), c.what),
            ..Route::RULES
        }
    }

    /// The effect that has a card cast as it resolves (CR 608.2g), the one permission it is cast by (CR 601.3; Underworld Breach's
    /// ruling): for the card's own costs (`own`), or for the one the effect names (its terms', which the cast reads), standing
    /// here as what it names instead of the mana cost, so that no other alternative cost is paid with it (CR 118.9a).
    const fn effect(own: bool) -> Route {
        if own { Route::RULES } else { Route::permission(None, PlayGrant { instead: Some(ManaCost::ZERO), ..PlayGrant::CAST }) }
    }

    /// Retrace (CR 702.81a): a cast from the graveyard for its ordinary costs and a land card discarded.
    fn retrace(card: ObjectId, printed: CardId) -> Route {
        Route { by: Some(Grant { object: card, ability: AbilityRef::retrace(printed) }), additional: &RETRACE, ..Route::RULES }
    }

    /// A way a permanent gives that is a permission to cast cards from a graveyard (Lurrus of the Dream-Den) or from outside
    /// the game (The Holodeck, CR 400.11b), for the face's mana cost and what the way adds (CR 118.8).
    fn granted(way: &Given<GrantedWay>) -> Route {
        Route { by: Some(way.grant), additional: &way.what.additional, allows: Allows::Way(way.asker(), way.what), ..Route::RULES }
    }

    /// A rule that lets `player` cast spells from the top of their library (CR 601.3), named by `g`: for life rather than its mana
    /// cost (Bolas's Citadel, CR 118.9), or for its costs where the spell is one it allows (Mystic Forge). None for a rule that
    /// lets lands alone be played.
    fn library_top(q: &dyn Query, cards: &CardTable, player: PlayerId, g: Grant, rule: &PlayRule) -> Option<Route> {
        match rule {
            PlayRule::LibraryTop => Some(Route::permission(Some(g), PlayGrant { life_for_mana_value: true, ..PlayGrant::CAST })),
            PlayRule::LibraryTopSpells(f, _) => Some(Route { by: Some(g), allows: Allows::Top(play_rule_asker(q, cards, player, g), *f), ..Route::RULES }),
            _ => None,
        }
    }

    /// The ways of paying what a way a permanent or an effect gives adds, of which the caster chooses one (CR 601.2b,
    /// 118.8): Osteomancer Adept's forage.
    pub(super) fn choice(&self) -> &'static [ExtraCost] {
        match self.allows {
            Allows::Way(_, way) => way.additional_choice,
            Allows::Any | Allows::Exile(..) | Allows::Top(..) => &[],
        }
    }

    /// Life equal to the face's mana value rather than its mana cost (CR 118.9, 119.4).
    pub(crate) fn life(&self) -> bool {
        self.terms.life_for_mana_value
    }

    /// What it names to pay instead of the mana cost (CR 118.9): its own alternative cost, so no other may be paid with it
    /// (CR 118.9a). Flashback a permission gives is one too, though its cost is the mana cost (CR 702.34a; Snapcaster
    /// Mage's ruling).
    pub(super) fn imposes(&self) -> bool {
        self.terms.instead.is_some() || self.terms.life_for_mana_value || self.terms.flashback || self.terms.harmonize
    }

    /// The mana it has the face cast for, before what the cast adds: what it names instead, or the face's mana cost.
    fn base(&self, face: &CardDef) -> Option<ManaCost> {
        if self.life() {
            Some(ManaCost::ZERO)
        } else {
            self.instead(face).or(face.has_cost.then_some(face.cost))
        }
    }

    /// What it names to pay instead of the mana cost (CR 118.9) for the spell `face` is, as that spell's total cost is
    /// determined (CR 601.2f): an {X} defined as its mana value is the face's own, its X 0 (CR 107.3b, 202.3;
    /// `PlayGrant::x_is_mana_value`, Hama's), as life equal to its mana value is (`life_for_mana_value`).
    pub(crate) fn instead(&self, face: &CardDef) -> Option<ManaCost> {
        self.terms.instead_for(face.cost.mana_value())
    }
}

/// When a card would be cast (CR 601.3, 608.2g), which decides what of the ways the producer (`Ways`) lists are open, at what
/// speed, and what is asked of each spell.
#[derive(Clone, Copy)]
pub(crate) enum When {
    /// With priority (CR 117.1a), on the instant-speed pass (`instants`) or the sorcery-speed one (CR 307.1): each way at its
    /// speed, by every permission to cast the card from where it is (CR 601.3), the spell it would be judged by the offer
    /// (`SpellsAsCast`, `begun`).
    Priority { instants: bool },
    /// As an effect resolves (CR 608.2g), which is the one permission the card is cast by and says when (Underworld Breach's
    /// ruling): for the card's own costs (`own`), chosen as it is cast, or for the one the effect names (CR 118.9a). The
    /// spell each way would be is judged where the card is and on the stack (`judged_as_it_resolves`); `x`: the cost the
    /// effect names has an X to announce (`terms_announce_x`).
    Resolution { own: bool, x: bool },
}

/// The one producer of the ways a player could cast a card (CR 601.3, 118.9): the card and its faces for their mana costs,
/// the card's own ways, overload, bestow, fuse, aftermath, the ways permanents give and the alternative costs other objects
/// give, each by what lets it be cast. What differs between priority and a resolution is decided by `when`. What one pass
/// looks up once, every card's ways read.
struct Ways<'a> {
    cx: &'a Cx<'a>,
    player: PlayerId,
    when: When,
    /// What lets the player cast spells from their graveyard (Yawgmoth's Will), each its own permission: with priority.
    graveyard: Vec<Grant>,
    granted: std::cell::OnceCell<Vec<Given<GrantedWay>>>,
    exile_casts: std::cell::OnceCell<Vec<Given<ExileCast>>>,
    alternatives: std::cell::OnceCell<Vec<Given<SpellAlternative>>>,
    /// As an effect resolves, what each face of the card would be as the spell on the stack (`chars_as_cast_now`, by its way
    /// number), where an alternative cost another object gives may read it; with priority the offer's `SpellsAsCast` says.
    spells: Vec<(u8, Option<Chars>)>,
}

impl<'a> Ways<'a> {
    fn new(cx: &'a Cx<'a>, player: PlayerId, when: When, spells: Vec<(u8, Option<Chars>)>) -> Ways<'a> {
        let graveyard = match when {
            When::Priority { .. } => graveyard_play(cx, player, true),
            When::Resolution { .. } => Vec::new(),
        };
        Ways {
            cx,
            player,
            when,
            graveyard,
            granted: std::cell::OnceCell::new(),
            exile_casts: std::cell::OnceCell::new(),
            alternatives: std::cell::OnceCell::new(),
            spells,
        }
    }

    fn granted(&self) -> &[Given<GrantedWay>] {
        self.granted.get_or_init(|| granted_ways_of(self.cx.cards(), self.cx.s(), &self.cx.g.log))
    }

    fn exile_casts(&self) -> &[Given<ExileCast>] {
        self.exile_casts.get_or_init(|| exile_casts_of(self.cx.cards(), self.cx.s(), &self.cx.g.log))
    }

    fn all_alternatives(&self) -> &[Given<SpellAlternative>] {
        self.alternatives.get_or_init(|| spell_alternatives_of(self.cx.cards(), self.cx.s(), &self.cx.g.log))
    }

    /// The alternative costs other objects give (CR 118.9) that apply to `card` cast as `face`, its way `way` (`whole`: the
    /// card itself), judged on the spell it would be.
    fn alternatives(&self, card: ObjectId, face: &'static CardDef, way: u8, whole: bool) -> Vec<Given<SpellAlternative>> {
        let all = self.all_alternatives();
        if all.is_empty() {
            return Vec::new();
        }
        let spell = match self.when {
            When::Priority { .. } => spell_chars(self.cx, card, (!whole).then(|| self.cx.card_id(face))),
            When::Resolution { .. } => self.spells.iter().find(|&&(w, _)| w == way).and_then(|&(_, chars)| chars),
        };
        let mut applying = alternatives_for(self.cx, self.cx.cards(), all, self.player, card, face, whole, spell);
        applying.retain(|a| self.keeps_x(face, a.what.cost.cost().mana.x));
        applying
    }

    /// Whether an alternative cost another object gives lets a spell cast for it be cast as though it had flash (Primal
    /// Prayers): a card that could not be cast on the instant-speed pass may be, for it.
    fn may_flash(&self) -> bool {
        self.all_alternatives().iter().any(|a| a.what.flash)
    }

    fn speed(&'a self, card: ObjectId) -> Speed<'a> {
        Speed { cx: self.cx, card, player: self.player }
    }

    /// Whether a way that goes at instant speed or not (`instant`) is open on this pass: with priority, only on its own pass
    /// (CR 117.1a, 307.1); as an effect resolves, whatever it is, the effect saying when (CR 608.2g).
    fn at_speed(&self, instant: bool) -> bool {
        match self.when {
            When::Priority { instants } => instant == instants,
            When::Resolution { .. } => true,
        }
    }

    /// A speed, judged only with priority (`at_speed` asks nothing of it as an effect resolves).
    fn instant(&self, judge: impl FnOnce() -> bool) -> bool {
        match self.when {
            When::Priority { .. } => judge(),
            When::Resolution { .. } => true,
        }
    }

    /// Whether a cost whose mana has `x` {X} may be paid to cast `face`: as an effect resolves, an X that can't be 0 has
    /// nothing to be for a cost with no {X} (CR 107.3a-b), so it is no choice; with priority the payability guess says
    /// (`advice`).
    fn keeps_x(&self, face: &CardDef, x: u8) -> bool {
        match self.when {
            When::Priority { .. } => true,
            When::Resolution { .. } => !x_only_zero(face.x_cant_be_zero, face.cost.x, x),
        }
    }

    /// Runs `f`, which produces casts of `card` by the way `by` names, with what it asks of the card asked of the spell it
    /// would be (`judging_cast`), as the offer judges it; as an effect resolves the spell is judged after
    /// (`judged_as_it_resolves`).
    fn judging<T>(&self, card: ObjectId, by: Option<Grant>, f: impl FnOnce() -> T) -> T {
        match self.when {
            When::Priority { .. } => judging_cast(self.cx, card, by, self.player, f),
            When::Resolution { .. } => f(),
        }
    }

    /// The way casting `face` of `card` (`way` its way number) by `route`, with `paid_by`'s cost paid instead of the mana cost
    /// where there is one, whatever it costs (the owner's decision of 2026-12-14).
    fn way(face: &'static CardDef, way: u8, route: &Route, paid_by: Option<&Given<SpellAlternative>>) -> Way {
        Way { paid_by: paid_by.copied(), ..Way::new(way, face, By::Route(*route)) }
    }

    /// Casting `face` of `card` by `route` for its mana cost (or what the route names instead), and for each alternative cost
    /// another object gives (CR 118.9) where the route names none, each at its speed: the face's own, or "as though it had
    /// flash" where an alternative cost cast says so (Primal Prayers).
    ///
    /// `instant` is `None` where whether a permission lets it be cast as though it had flash is not yet judged on the spell
    /// (`Speed::of_judged`), on the instant-speed pass: offered as though it had not, and asked for (`ask`) only where it could
    /// then be offered more - where some cast at instant speed could be begun - since a judgment puts the card on the stack
    /// for the moment (`SpellsAsCast`).
    #[allow(clippy::too_many_arguments)]
    fn offer_costs(&self, card: ObjectId, face: &'static CardDef, way: u8, route: &Route, instant: Option<bool>, ask: impl Fn(), out: &mut dyn FnMut(Way)) {
        let Some(instant) = instant else {
            let mut would = false;
            self.offer_costs_at(card, face, way, route, true, &mut |w| would |= begun(self.cx, self.player, card, &w).is_some());
            if would {
                ask();
                self.offer_costs_at(card, face, way, route, false, out);
            }
            return;
        };
        self.offer_costs_at(card, face, way, route, instant, out);
    }

    /// `offer_costs` at a known speed.
    fn offer_costs_at(&self, card: ObjectId, face: &'static CardDef, way: u8, route: &Route, instant: bool, out: &mut dyn FnMut(Way)) {
        // Cast for its mana cost or what the permission names instead, whatever it costs.
        if self.at_speed(instant) && route.base(face).is_some() {
            out(Ways::way(face, way, route, None));
        }
        if route.imposes() {
            return;
        }
        for alternative in self.alternatives(card, face, way, way == 0) {
            let flash = alternative.what.flash && !route.terms.sorcery_speed;
            if self.at_speed(instant || flash) {
                out(Ways::way(face, way, route, Some(&alternative)));
            }
        }
    }

    /// Offers the card's own alternative ways (CR 118.9) that `open` lets it be cast by from here, by `route`: those naming
    /// this zone of its owner's (flashback from a graveyard, evoke from a hand), or, by a permission to cast it from elsewhere,
    /// those that name no zone (Force of Will's, web-slinging, sneak; not warp, CR 702.185a).
    fn offer_ways(&self, card: ObjectId, def: &'static CardDef, route: &Route, open: impl Fn(&WayDef) -> bool, out: &mut dyn FnMut(Way)) {
        let (cx, player) = (self.cx, self.player);
        // Asked only of a way that is open and goes at the card's speed.
        let speed = std::cell::OnceCell::new();
        let instant = || *speed.get_or_init(|| self.speed(card).whole(def) && !route.terms.sorcery_speed);
        let asker = Asker::spell(card, player);
        for (n, way) in def.ways.iter().enumerate() {
            if !open(way) {
                continue;
            }
            // Cast face down by morph or disguise (CR 702.37c, 702.168b, 708.4), it is the face-down spell and nothing else: what
            // a permission allows (CR 601.3e), its speed - a 2/2 creature spell with no text, so with no flash of its own, or
            // one a permission judged on that spell gives it (CR 307.5) - its additional costs (none) and how its mana may
            // be paid are that spell's.
            let face_down_face = face_down_values_of(def, (n + 1) as u8);
            let face_down = face_down_face.is_some();
            // Cast for its mutate cost, it is the mutating creature spell (CR 702.140a), which needs a creature to target.
            let face = face_down_face.or_else(|| mutating_face_of(def, (n + 1) as u8)).unwrap_or(def);
            if face_down && !matches!(route.allows, Allows::Any) && !route.allows.face(&AsFace { cx, spell: card, face: cx.card_id(face) }, card, player) {
                continue;
            }
            // Sneak and the like may be used whenever an instant could be cast, whatever the card is (CR 702.190a), unless
            // the permission says when (CR 601.3).
            let on_instants = self.instant(|| {
                if way.instant_speed {
                    !route.terms.sorcery_speed
                } else if face_down {
                    self.speed(card).face(face) && !route.terms.sorcery_speed
                } else {
                    instant()
                }
            });
            if !self.at_speed(on_instants) || (way.instant_speed && route.terms.sorcery_speed) {
                continue;
            }
            if way.condition.is_some_and(|condition| !condition(cx, &asker)) {
                continue;
            }
            if !face_down && !self.keeps_x(def, way.cost.mana.x) {
                continue;
            }
            // A way of the card's own is a cost of the card (CR 118.9), but one that casts it face down casts another spell.
            let index = (n + 1) as u8;
            out(Way { face_index: if face_down { index } else { 0 }, ..Way::new(index, face, By::Route(*route)) });
        }
    }

    /// The casts a permission (`route`) lets be made of `card` from where it is (CR 601.3): the card itself and each face of
    /// it the permission allows, for the mana cost or an alternative cost (CR 118.9), and the card's own alternative ways that
    /// `ways` opens. What the permission names instead is the one alternative cost (CR 118.9a).
    fn by_route(&self, card: ObjectId, def: &'static CardDef, route: &Route, ways: impl Fn(&WayDef) -> bool, out: &mut dyn FnMut(Way)) {
        let (cx, player) = (self.cx, self.player);
        let land = def.is(CardType::Land);
        let speed = self.speed(card);
        let mut whole_allowed = false;
        for (way, face) in faces_to_cast(def) {
            // A land card is played, never cast (CR 305.1, 305.9); an aftermath half only from a graveyard (CR 702.127a), by
            // any permission to cast it from there - its own lets its owner (`aftermath`).
            if (way == 0 && land) || face.aftermath && !cx.s().obj(card).zone.is(ZoneKind::Graveyard) {
                continue;
            }
            if way != 0 && route.kind != RouteKind::Permission {
                continue;
            }
            // A permission to cast it only as its Adventure (CR 716.3) casts neither the card itself nor another face of it.
            if route.terms.adventure_only && way != WAY_ADVENTURE {
                continue;
            }
            // Flashback a permission gives casts the card only "if the resulting spell is an instant or sorcery spell" (CR
            // 702.34a): judged on the face cast (CR 709.3a, 712.6a, 716.3a).
            if route.terms.flashback && !instant_or_sorcery(face) {
                continue;
            }
            // Judged as the face cast (CR 601.3e); the card itself is read as it is.
            let allowed = if way == 0 || matches!(route.allows, Allows::Any) {
                route.allows.face(cx, card, player)
            } else {
                route.allows.face(&AsFace { cx, spell: card, face: cx.card_id(face) }, card, player)
            };
            if !allowed {
                continue;
            }
            whole_allowed |= way == 0;
            let instant = match self.when {
                When::Resolution { .. } => Some(true),
                When::Priority { .. } if route.terms.sorcery_speed => Some(false),
                When::Priority { .. } => speed.of_judged(def, way, face),
            };
            self.offer_costs(card, face, way, route, instant, || speed.ask(way, face), out);
        }
        // A way that casts the card face down is allowed by what the permission allows of the face-down spell (CR 601.3e,
        // 708.4), judged as it is offered; every other way by what it allows of the card.
        if !route.imposes() && route.kind != RouteKind::Prepared {
            self.offer_ways(card, def, route, |way| (whole_allowed || way.kind.face_down()) && ways(way), out);
            if whole_allowed {
                self.overload(card, def, route, out);
            }
        }
        self.bestow(card, def, route, out);
    }

    /// Every cast `player` may begin of `card` in `zone` on this pass: by the rules from their hand, by the card's own ways
    /// from where it is, by each permission to cast it from there, and by each way a permanent gives.
    fn card(&self, card: ObjectId, zone: Zone, out: &mut dyn FnMut(Way)) {
        let (cx, player) = (self.cx, self.player);
        // A card exiled face down is judged as the spell it would be (CR 406.3a-b).
        let _face_up = layers::judged_face_up(cx.s(), card);
        let def = cx.card(cx.s().obj(card).card);
        if let When::Resolution { own, .. } = self.when {
            // The effect is the one permission it is cast by (CR 601.3), from wherever it is: for the card's own costs, the
            // ways of its own open then (`way_open_during_resolution`) and those permanents give a card in its caster's hand.
            let route = Route::effect(own);
            self.by_route(card, def, &route, |way| way.kind.face_down() || way_open_during_resolution(way, zone, player), out);
            self.fused(card, def, zone, &route, out);
            if own && zone == Zone::hand(player) {
                self.granted_ways(card, def, zone, out);
            }
            return;
        }
        if !def.can_be_cast() {
            return;
        }
        if !cast_only_if_met(cx, def, &Asker::spell(card, player)) {
            return;
        }
        let own = zone.player == player || (zone.is(ZoneKind::Command) && cx.s().obj(card).owner == player);
        match zone.kind() {
            ZoneKind::Hand if own => {
                // From the hand, the card and its faces for their costs and the ways that name the hand (CR 601.3).
                self.by_route(card, def, &Route::RULES, |way| way.from == ZoneKind::Hand, out);
                self.fused(card, def, zone, &Route::RULES, out);
            }
            ZoneKind::Command if own && cx.s().obj(card).commander_id.is_some() => {
                self.by_route(card, def, &Route::RULES, |way| way.from == ZoneKind::Hand && !way.only_from, out);
            }
            ZoneKind::Graveyard if own => {
                // From the graveyard by the card's own ways that name it (flashback, CR 702.34a), an aftermath half (CR
                // 702.127a), bestow where it may be cast from there.
                self.offer_ways(card, def, &Route::RULES, |way| way.from == ZoneKind::Graveyard, out);
                self.aftermath(card, def, out);
                if def.bestow_from_graveyard {
                    self.bestow(card, def, &Route::RULES, out);
                }
            }
            _ => {}
        }
        for route in self.routes(card, zone, def) {
            judging_cast(cx, card, route.by, player, || self.by_route(card, def, &route, |way| way.from == ZoneKind::Hand && !way.only_from, out));
        }
        if own && matches!(zone.kind(), ZoneKind::Graveyard | ZoneKind::Hand | ZoneKind::Sideboard) {
            self.granted_ways(card, def, zone, out);
        }
    }

    /// The permissions to cast `card` from `zone` beyond its owner's hand (CR 601.3), each a route of its own: the card's own
    /// say-so or an effect's for the graveyard, retrace, a way a permanent gives that is a permission, an Adventure's exile,
    /// a prepare spell's copy, a permanent's permission to cast from exile, and each play permission an effect gave.
    fn routes(&self, card: ObjectId, zone: Zone, def: &'static CardDef) -> Vec<Route> {
        let (cx, player) = (self.cx, self.player);
        let own = zone.player == player;
        let obj = cx.s().obj(card);
        let mut routes = Vec::new();
        match zone.kind() {
            ZoneKind::Graveyard if own => {
                // The card's own say-so, for its ordinary cost (CR 113.6b): "You may cast this card from your graveyard"; or a
                // rule that lets its owner cast spells from their graveyard (Yawgmoth's Will, Forgotten Cellar), which says
                // nothing more.
                // Each is a permission of its own (two Yawgmoth's Wills are two).
                if cx.chars_ref(card).has(Keyword::CastFromYourGraveyard) {
                    routes.push(Route::RULES);
                }
                routes.extend(self.graveyard.iter().map(|&by| Route::permission(Some(by), PlayGrant::CAST)));
                // Retrace (CR 702.81a), printed or given: a permission of the card's own, for a land card discarded, which is
                // owed with the cast whatever the hand holds.
                if !def.is(CardType::Land)
                    && cx.chars_ref(card).has(Keyword::Retrace)
                    && (self.at_speed(self.speed(card).whole(def)) || (self.at_speed(true) && self.may_flash()))
                {
                    routes.push(Route::retrace(card, obj.card));
                }
                // The card's own permission there that says more of the cast (CR 113.6e-f, 118.8): "you may cast this card
                // from your graveyard by discarding a card in addition to paying its other costs" (Alien Symbiosis).
                routes.extend(own_zone_casts(cx.cards(), cx.s(), &cx.g.log, card, player).iter().map(Route::exile_cast));
            }
            ZoneKind::Exile => {
                // A prepare spell's copy, by the prepared permanent's controller (CR 723.3).
                if obj.card_copy
                    && obj.prepared_from.is_some_and(|from| {
                        let f = cx.s().obj(from);
                        live(cx.s(), from) && f.zone.is(ZoneKind::Battlefield) && f.prepared && f.controller == player
                    })
                {
                    routes.push(Route { kind: RouteKind::Prepared, ..Route::RULES });
                }
                // A card exiled on an Adventure, by the player who exiled it (CR 716.3d).
                if obj.on_adventure == Some(player) {
                    routes.push(Route { kind: RouteKind::Adventure, ..Route::RULES });
                }
                // A permanent's permission to cast cards in exile (CR 601.3, 604.1), judged on each face; what it adds is owed
                // with every cast by it (CR 118.8), and it may let mana of any type pay (CR 609.4b).
                if !obj.card_copy {
                    routes.extend(self.exile_casts().iter().map(Route::exile_cast));
                    // A card's own permission, which functions where it is (CR 113.6e): "you may cast this card from exile".
                    routes.extend(own_zone_casts(cx.cards(), cx.s(), &cx.g.log, card, player).iter().map(Route::exile_cast));
                }
            }
            _ => {}
        }
        // A way a permanent gives that is a permission to cast cards from a graveyard (Lurrus of the Dream-Den) or from outside
        // the game (The Holodeck, CR 400.11b), judged on each face: from a sideboard it is the only thing that lets a card be
        // cast (CR 601.3, 604.1).
        if own && matches!(zone.kind(), ZoneKind::Graveyard | ZoneKind::Sideboard) {
            for way in self.granted() {
                if way.what.permission && way.what.from == zone.kind() {
                    routes.push(Route::granted(way));
                }
            }
        }
        // A permission to play it from where it is (CR 601.3), each its own.
        if !zone.is(ZoneKind::Hand) && !cx.s().permissions.is_empty() {
            routes.extend(permissions_for(cx, card, player).map(|p| Route::permission(Some(p.by), p.grant)));
        }
        routes
    }

    /// Overload (CR 702.96a): an alternative cost of the card's own (CR 118.9), so any permission (`route`) to cast the card from
    /// where it is lets it be cast overloaded, where it allows the card and names no alternative cost of its own (CR 118.9a:
    /// Snapcaster Mage's ruling on flashback); what the permission adds is owed with it (CR 118.8). Paying it changes no quality
    /// of the spell, its mana value included (CR 118.9c), so what the permission allows is judged on the card (`by_route`). It
    /// has no targets (CR 702.96b), so it is offered whether or not there is anything to target. A cost of the card itself, as a
    /// choice among faces names it (face 0).
    fn overload(&self, card: ObjectId, def: &'static CardDef, route: &Route, out: &mut dyn FnMut(Way)) {
        if def.overload.is_none() {
            return;
        }
        if !self.at_speed(self.instant(|| self.speed(card).whole(def) && !route.terms.sorcery_speed)) {
            return;
        }
        out(Way { face_index: 0, ..Ways::way(def, WAY_OVERLOAD, route, None) });
    }

    /// Fuse (CR 702.102a): a split card with fuse in its owner's hand cast as both halves at once, the fused split spell -
    /// the card itself, with its combined characteristics (CR 702.102b, 709.4) - for its combined mana cost (CR 702.102c) or
    /// an alternative cost another object gives (the ruling: Omniscience casts it fused for nothing), at the card's speed;
    /// by `route`, the rules from its owner's hand with priority, or the effect that casts it as it resolves (the ruling: a
    /// fuse card cast from a hand without paying its mana cost is cast fused). Only from its owner's hand by its owner: a
    /// permission to cast it from elsewhere casts one half (the ruling).
    fn fused(&self, card: ObjectId, def: &'static CardDef, zone: Zone, route: &Route, out: &mut dyn FnMut(Way)) {
        if !def.fuse || !def.split.is_some_and(|(left, right)| left.spell.is_some() && right.spell.is_some()) {
            return;
        }
        let owner = self.cx.s().obj(card).owner;
        if zone != Zone::hand(owner) || owner != self.player {
            return;
        }
        let instant = self.instant(|| self.speed(card).whole(def));
        self.offer_costs_at(card, def, WAY_FUSED, route, instant, out);
    }

    /// Bestow (CR 702.103a): an alternative cost of the card's own (CR 118.9), by which it is cast as the Aura it becomes
    /// (CR 702.103b), which needs a creature to enchant (CR 601.2c), at the Aura's speed. Any permission (`route`) to cast
    /// the card from where it is lets it be cast bestowed (CR 601.3, 118.9: Muldrotha, the Gravetide's ruling, "you can cast
    /// a card with bestow as an enchantment spell"), where it allows the Aura spell the card would be - judged on that spell,
    /// an enchantment and no creature (CR 601.3e, 702.103b) - and names no alternative cost of its own (CR 118.9a); what the
    /// permission adds is owed with it (CR 118.8).
    fn bestow(&self, card: ObjectId, def: &'static CardDef, route: &Route, out: &mut dyn FnMut(Way)) {
        let Some(bestow) = def.bestow else { return };
        if route.kind != RouteKind::Permission || route.imposes() || route.terms.adventure_only {
            return;
        }
        let (cx, player) = (self.cx, self.player);
        if !self.at_speed(self.instant(|| self.speed(card).face(bestow) && !route.terms.sorcery_speed)) {
            return;
        }
        if !matches!(route.allows, Allows::Any) && !route.allows.face(&AsFace { cx, spell: card, face: cx.card_id(bestow) }, card, player) {
            return;
        }
        out(Ways::way(bestow, WAY_BESTOW, route, None));
    }

    /// A split card's aftermath half (CR 702.127a): from its owner's graveyard, by the card's own say-so, at its own speed.
    fn aftermath(&self, card: ObjectId, def: &'static CardDef, out: &mut dyn FnMut(Way)) {
        let Some((left, right)) = def.split else { return };
        for (way, half) in [(WAY_SPLIT_LEFT, left), (WAY_SPLIT_RIGHT, right)] {
            if half.aftermath {
                let instant = self.speed(card).face(half);
                self.offer_costs_at(card, half, way, &Route::RULES, instant, out);
            }
        }
    }

    /// The ways a permanent gives a card in its owner's graveyard or hand to be cast that are its cost as well (CR 604,
    /// 118.9: Underworld Breach's escape, mayhem, Iroh's flashback): each judged on the face that would be cast, the only
    /// spell it would be on the stack (CR 709.3, 716.4, 712.6a), so a Room's door is chosen here and a restriction on the
    /// spell ("mana value 3 or less") reads that door's characteristics. A way that is a permission is a route. As an effect
    /// resolves, which is the permission (CR 601.3), only those given to cards in a hand are costs (Tannuk's warp: CR
    /// 702.185a, 400.7g), and not one paid "any time you could cast an instant" (CR 702.190a), as no player could then; one
    /// given to cards in a graveyard (Underworld Breach's escape, Lier's flashback) is a permission to cast them from there.
    fn granted_ways(&self, card: ObjectId, def: &'static CardDef, zone: Zone, out: &mut dyn FnMut(Way)) {
        let (cx, player) = (self.cx, self.player);
        let ways = self.granted();
        // A permission is offered by its route (CR 601.3), not here.
        let open = |w: &Given<GrantedWay>| {
            !w.what.permission && w.what.from == zone.kind() && !(matches!(self.when, When::Resolution { .. }) && w.what.instant_speed)
        };
        if !ways.iter().any(open) {
            return;
        }
        let land = def.is(CardType::Land);
        let speed = self.speed(card);
        // A land card is played, never cast (CR 305.1, 305.9); an aftermath half is cast only from a graveyard (CR 702.127a).
        for (way_number, face) in faces_to_cast(def).filter(|&(w, face)| !(land && w == 0) && (!face.aftermath || zone.is(ZoneKind::Graveyard))) {
            let view = (way_number != 0).then(|| AsFace { cx, spell: card, face: cx.card_id(face) });
            let q: &dyn Query = match &view {
                Some(view) => view,
                None => cx,
            };
            for way in ways {
                if !open(way) {
                    continue;
                }
                // Flashback a permanent gives: only if the resulting spell is an instant or sorcery spell (CR 702.34a).
                if way.what.flashback && !instant_or_sorcery(face) {
                    continue;
                }
                // The spell it would be is the one this way casts: its speed and its total cost read it.
                self.judging(card, Some(way.grant), || {
                    // A way for any time an instant could be cast (sneak, CR 702.190a) is offered then, whatever the card is;
                    // the card's own "as though it had flash if you pay {2} more" goes with the instants, its cost owed below
                    // (CR 601.2b).
                    let instant = way.what.instant_speed || self.instant(|| speed.of(def, way_number, face) || way_number == 0 && pays_for_flash(def));
                    if !self.at_speed(instant) {
                        return;
                    }
                    let Some(cost) = usable_cost(way.what, q, &way.asker(), card, player) else { return };
                    if !self.keeps_x(face, cost.mana.x) {
                        return;
                    }
                    out(Way::new(way_number, face, By::Way(*way)));
                });
            }
        }
    }
}

/// The casts `player` may begin on this pass (`instants`: the instant-speed one or the sorcery-speed one): from their hand,
/// their graveyard, any player's exile and the top of their library, each by everything that lets it be cast from there
/// (CR 601.3), every permission an option of its own.
/// A cast a static ability forbids for the qualities of its spell is left out after (`casts_forbidden_on_the_stack`).
pub(crate) fn castable_ways(cx: &Cx, player: PlayerId, instants: bool, options: &mut Vec<ActionOption>) {
    each_way(cx, player, instants, &mut |card, way| {
        if let Some(option) = begun(cx, player, card, &way) {
            options.push(option);
        }
    });
}

/// The action that casts `card` by `way` with priority, where its modes and targets could be announced (CR 601.2b-c,
/// `offer_begun`), whatever it costs (the owner's decision of 2026-12-14): whether it can be paid is the payment's to find
/// (CR 601.2g-h, 734.1).
fn begun(cx: &Cx, player: PlayerId, card: ObjectId, way: &Way) -> Option<ActionOption> {
    let mut option = way.option(card);
    offer_begun(cx, &Asker::spell(card, player), way.face, &mut option).then_some(option)
}

/// Each way `player` could cast a card on this pass (`instants`: the instant-speed one or the sorcery-speed one), with the
/// card, given to `f` as it is judged as the spell it would be cast that way (`judging_cast`): from their hand, their
/// graveyard, any player's exile, outside the game and the top of their library, each by everything that lets it be cast
/// from there (CR 601.3), every permission a way of its own.
fn each_way(cx: &Cx, player: PlayerId, instants: bool, f: &mut dyn FnMut(ObjectId, Way)) {
    let barred = cast_barred(cx, player);
    if barred.everywhere(cx.s()) {
        return;
    }
    let ways = Ways::new(cx, player, When::Priority { instants }, Vec::new());
    for zone in cast_zones(cx, player, barred) {
        for &card in cx.s().zone(zone) {
            if zone.is(ZoneKind::Command) && (cx.s().obj(card).owner != player || !cx.s().obj(card).commander) {
                continue;
            }
            judging_cast(cx, card, None, player, || ways.card(card, zone, &mut |way| f(card, way)));
        }
    }
    // The cards outside the game a way a permanent gives reaches (CR 400.11b, 604.1).
    if !barred.contains(Zone::sideboard(player)) {
        for card in outside_reached(cx, player) {
            judging_cast(cx, card, None, player, || ways.card(card, Zone::sideboard(player), &mut |way| f(card, way)));
        }
    }
    // The top card of the library, for a player a permanent or a resolved effect lets cast spells from there (CR 601.3): for
    // life rather than its mana cost (Bolas's Citadel, Gwenom, Remorseless, CR 118.9), or for its costs (Mystic Forge, Case
    // of the Locked Hothouse), each its own.
    if let Some(top) = library_top_castable(cx, player, barred) {
        let mut routes = Vec::new();
        each_play_rule_named(cx, cx.cards(), player, false, |source, ability, rule| {
            routes.extend(Route::library_top(cx, cx.cards(), player, Grant { object: source, ability }, rule));
        });
        if !routes.is_empty() {
            let def = cx.card(cx.s().obj(top).card);
            if def.can_be_cast() && cast_only_if_met(cx, def, &Asker::spell(top, player)) {
                for route in &routes {
                    judging_cast(cx, top, route.by, player, || ways.by_route(top, def, route, |way| way.from == ZoneKind::Hand && !way.only_from, &mut |way| f(top, way)));
                }
            }
        }
    }
}

/// The zones `player` may cast from other than a library (CR 601.3): any player's exile, for a card a permission lets them
/// cast from there; their own hand and graveyard; and another player's graveyard when an explicit permission covers a
/// card there (Havengul Lich, CR 601.3). A zone a rule forbids them to cast from (`barred`, CR 101.2) is not looked in.
fn cast_zones<'a>(cx: &'a Cx, player: PlayerId, barred: static_rules::CastBarred) -> impl Iterator<Item = Zone> + 'a {
    let borrowed = (!cx.s().permissions.is_empty()).then(|| {
        cx.s().seats().filter(move |&owner| {
            owner != player && cx.s().permissions.iter().any(|p| {
                p.player == player && matches!(p.what, Playable::Card(card) if cx.s().obj(card).zone == Zone::graveyard(owner))
            })
        }).map(Zone::graveyard)
    }).into_iter().flatten();
    [Zone::hand(player), Zone::graveyard(player), Zone::COMMAND].into_iter().chain(cx.s().seats().map(Zone::exile)).chain(borrowed)
        .filter(move |&zone| !barred.contains(zone))
}

/// The cards `player` owns outside the game (`Query::outside_the_game`: none in a Commander game, CR 903.11, nor while
/// another player controls them, CR 724.4) when a way a permanent gives names them (CR 400.11b, 604.1): The Holodeck's "you
/// may play a permanent card you own from outside the game or from your graveyard". The sideboard is not a zone a card is
/// cast or played from by any rule (CR 601.3, 305.1): only such a way reaches it. Nothing when none does.
pub(crate) fn outside_reached(cx: &Cx, player: PlayerId) -> Vec<ObjectId> {
    let outside = Query::outside_the_game(cx, player);
    if outside.is_empty() || !granted_ways_of(cx.cards(), cx.s(), &cx.g.log).iter().any(|w| w.what.from == ZoneKind::Sideboard) {
        return Vec::new();
    }
    outside
}

/// The top card of `player`'s library, where a permanent or a resolved effect may let them cast spells from there (CR 601.3)
/// and no rule forbids them to cast from a library (`barred`, CR 101.2).
fn library_top_castable(cx: &Cx, player: PlayerId, barred: static_rules::CastBarred) -> Option<ObjectId> {
    if !(cx.cards().any_play_rules || cx.cards().any_granted_play_rules) || barred.contains(Zone::library(player)) {
        return None;
    }
    cx.s().library_top(player)
}

/// What lets a card be cast one way (CR 601.3): a permission's route - the rules', the card's own, a permanent's, an effect's -
/// or a way a permanent gives that is the cast's cost as well (CR 118.9: escape, mayhem, Iroh's flashback).
#[derive(Clone, Copy)]
pub(crate) enum By {
    Route(Route),
    Way(Given<GrantedWay>),
}

/// One way a player could cast a card now (CR 601.2a-b, 601.3, 118.9): the face it casts, what lets it be cast, and what it
/// is paid for. The list of them (`Ways`, with priority or as an effect resolves: `each_way`, `resolution_ways`) is what every reader
/// takes: the priority offer and the action it makes (`option`, `named`), the cast and what it is made by (`made_by`), the
/// faces and costs a cast as an effect resolves is asked to choose from (`CastWay`, `cost_label`), and the words of a menu
/// row (`advice::describe`).
#[derive(Clone, Copy)]
pub(crate) struct Way {
    /// What the cast names it by (`ActionOption::index`, `cast`'s `way`): the face (0, `WAY_ADVENTURE`, a split half, ...), a
    /// way of the card's own (its number), `WAY_OVERLOAD`, `WAY_BESTOW`, `WAY_FUSED`.
    pub(crate) index: u8,
    /// The face a choice among faces names it by (`CastWay::way`, `CastTerms::way`): `index`, but the card itself (0) for a
    /// way of its own that casts it as itself - an alternative cost (CR 118.9) - and for overload.
    pub(crate) face_index: u8,
    /// The face cast: what its modes and targets are judged on (CR 601.2b-c, 601.3e).
    pub(crate) face: &'static CardDef,
    /// What lets it be cast.
    pub(crate) by: By,
    /// An alternative cost another object gives that it is paid for rather than the mana cost (CR 118.9, `ActionOption::paid_by`).
    pub(crate) paid_by: Option<Given<SpellAlternative>>,
}

impl Way {
    fn new(index: u8, face: &'static CardDef, by: By) -> Way {
        Way { index, face_index: index, face, by, paid_by: None }
    }

    /// Where it comes among the costs of a face its caster is asked to choose from as an effect resolves (CR 601.2b, 118.9):
    /// the face's mana cost, the card's own ways, its overload cost, those permanents give it, then the alternative costs other
    /// objects give.
    fn order(&self) -> u8 {
        match () {
            _ if self.paid_by.is_some() => 4,
            _ if matches!(self.by, By::Way(_)) => 3,
            _ if self.index == WAY_OVERLOAD => 2,
            _ if self.index != self.face_index => 1,
            _ => 0,
        }
    }

    /// The grant an action made by it names it by (`ActionOption::granted_by`): the permission's, or the way's.
    pub(crate) fn grant(&self) -> Option<Grant> {
        match &self.by {
            By::Route(route) => route.by,
            By::Way(way) => Some(way.grant),
        }
    }

    /// The route it is cast by: the permission, or the rules' for a way a permanent gives (named by its grant).
    pub(crate) fn route(&self) -> Route {
        match &self.by {
            By::Route(route) => *route,
            By::Way(way) => Route { by: Some(way.grant), ..Route::RULES },
        }
    }

    /// The action that casts `card` this way with priority.
    pub(crate) fn option(&self, card: ObjectId) -> ActionOption {
        ActionOption { granted_by: self.grant(), paid_by: self.paid_by.map(|alt| alt.grant), ..ActionOption::on(ActionKind::CastSpell, card, self.index) }
    }

    /// The way an action names (`ActionOption::index`, `granted_by`, `paid_by`) that `player` casts `card` by, read back from what
    /// it names: the permission's route, or the way a permanent gives that is the cast's cost, and the alternative cost another
    /// object gives. `None` where the grant names nothing that lets the card be cast now.
    pub(crate) fn named(q: &dyn Query, cards: &CardTable, player: PlayerId, card: ObjectId, index: u8, granted_by: Option<Grant>, paid_by: Option<Grant>) -> Option<Way> {
        let by = by_named(q, cards, player, card, granted_by)?;
        let face = cast_face(cards.get(q.state().obj(card).card), index);
        let paid_by = paid_by.and_then(|g| named_alternative(q, cards, g));
        Some(Way { paid_by, ..Way::new(index, face, by) })
    }

    /// What a cast this way is made by, as `cast` makes it (CR 601.2b, 601.3, 118.9): the permission's terms - from where it
    /// lets the card be cast, what it names instead of the mana cost or adds - and the alternative cost it is paid for, if
    /// any. An effect that has the card cast as it resolves sets terms of its own, which take the place of these.
    pub(crate) fn made_by(&self, q: &dyn Query, cards: &CardTable) -> (CastTerms, CastBy) {
        let (route, way) = match self.by {
            By::Route(route) => (route, None),
            By::Way(way) => (self.route(), Some(way)),
        };
        let paid_by = self.paid_by;
        // Another object's alternative cost is offered only where the cast pays no other (CR 118.9a).
        debug_assert!(paid_by.is_none() || (!route.imposes() && way.is_none()), "an alternative cost beside another");
        // What it names instead, for the face cast (CR 601.2b, 601.2f): "waterbending {X} ..., where X is its mana value" is
        // that face's mana value (Hama, the Bloodbender, CR 107.3c, 709.3a).
        let terms = CastTerms {
            instead: if route.life() { Some(ManaCost::ZERO) } else { route.instead(self.face) },
            instead_x: route.terms.x_is_mana_value && !route.life(),
            any_type: route.terms.any_type,
            any_color: route.terms.any_color,
            more: u32::from(route.terms.more),
            // A flashback a permission gives (Snapcaster Mage, CR 702.34a).
            flashback: route.terms.flashback,
            // A harmonize a permission gives (Songcrafter Mage, CR 702.180a).
            harmonize: route.terms.harmonize,
            // "By waterbending {X} rather than paying its mana cost" (Hama, the Bloodbender, CR 701.67a).
            waterbend: route.terms.waterbend,
            // "If that spell would be put into your graveyard, exile it instead" (Jace, Telepath Unbound's).
            exile_instead: route.terms.exile_instead,
            ..CastTerms::default()
        };
        let by = CastBy {
            by: route.by,
            way,
            additional: *route.additional,
            additional_choice: route.choice(),
            life_for_mana_value: route.life(),
            alternative: paid_by.map(|a| a.what.cost.cost()),
            paid_by: paid_by.map(|a| (a.grant, a.acquired)),
            flash_alternative: paid_by.filter(|a| a.what.flash).map(|a| a.grant),
            acquired: match way {
                Some(way) => way.acquired,
                None => route.by.map_or(Acquired::OWN, |g| grant_acquired(q, cards, g)),
            },
        };
        (terms, by)
    }

    /// What a choice among the costs of a cast as an effect resolves names it by (CR 601.2b, 118.9): the mana cost, a way of
    /// the card's own, its overload or bestow cost, a way a permanent gives (with its cost, `granted`), an alternative cost
    /// another object gives.
    fn cost_label(&self, printed: CardId, whole: &CardDef, granted: impl FnOnce(&Given<GrantedWay>) -> Option<Cost>) -> Label {
        if let Some(a) = self.paid_by {
            // A permanent's alternative cost and one a resolved spell or ability gave (CR 611.2c) are in two lists of the card.
            return match a.grant.ability.as_lasting_spell_alternative() {
                Some(k) => Label::LastingAlternativeCost(a.grant.ability.card, k as u8),
                None => Label::AlternativeCost(a.grant.ability.card, a.grant.ability.as_spell_alternative().unwrap_or(0) as u8),
            };
        }
        if let By::Way(given) = &self.by {
            return Label::GivenWay(given.grant.ability, granted(given).map_or(ManaCost::ZERO, |c| c.mana));
        }
        match self.index {
            WAY_BESTOW => Label::Bestow(printed),
            WAY_OVERLOAD => Label::Overload(printed),
            // A way of the card's own: an alternative cost, or one that casts it face down (CR 702.37c, 702.168b).
            n if (1..=whole.ways.len()).contains(&usize::from(n)) => Label::Way(printed, n - 1),
            _ => Label::ManaCost,
        }
    }
}

/// What lets `player` cast `card` by the grant `by` names (`Way::named`).
fn by_named(q: &dyn Query, cards: &CardTable, player: PlayerId, card: ObjectId, by: Option<Grant>) -> Option<By> {
    let s = q.state();
    let Some(g) = by else {
        let obj = s.obj(card);
        let kind = if obj.zone.is(ZoneKind::Exile) && obj.on_adventure == Some(player) {
            RouteKind::Adventure
        } else if obj.zone.is(ZoneKind::Exile) && obj.card_copy && obj.prepared_from.is_some() {
            RouteKind::Prepared
        } else {
            RouteKind::Permission
        };
        return Some(By::Route(Route { kind, ..Route::RULES }));
    };
    if g.ability.is_retrace() {
        return Some(By::Route(Route::retrace(card, g.ability.card)));
    }
    if let Some(way) = named_way(q, cards, g, player) {
        return Some(if way.what.permission { By::Route(Route::granted(&way)) } else { By::Way(way) });
    }
    if let Some(c) = named_exile_cast(q, cards, g) {
        return Some(By::Route(Route::exile_cast(&c)));
    }
    if let Some(rule) = play_rule_at(cards, g.ability) {
        return Route::library_top(q, cards, player, g, rule).map(By::Route);
    }
    if let Some(p) = s.permissions.iter().find(|p| p.player == player && p.by == g && s.permission_covers(p, card)) {
        return Some(By::Route(Route::permission(by, p.grant)));
    }
    s.effects
        .iter()
        .any(|e| matches!(e.kind, EffectKind::PlayFromGraveyard | EffectKind::CastFromGraveyard) && e.source == g.object && e.controller == player)
        .then_some(By::Route(Route::permission(by, PlayGrant::CAST)))
}

fn is_land(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Land)
}

/// The additional cost of retrace (CR 702.81a): discard a land card.
const RETRACE: Cost = Cost { discard: Discards::one(1, Some(is_land)), ..Cost::NONE };

/// Whether `player` could cast `card` now as the resolving effect has them (CR 608.2g): it is not a land and every target
/// it needs has a legal choice for them. `player` is the effect's controller, or the player it names
/// (`CastTerms::caster`). `x`: the cast announces an X (`terms_announce_x`), as `cast_ways_during_resolution` judges it.
pub fn could_cast_during_resolution(cx: &mut Cx, card: ObjectId, player: PlayerId, x: bool) -> bool {
    !cast_ways_during_resolution(cx, card, player, x).is_empty()
}

/// Each way `player` (the resolving effect's controller, or the player it names: `CastTerms::caster`) could cast `card` now (CR 608.2g), each face judged alone (CR 709.3a, 716.3a,
/// 712.6a): the card itself unless it is a land or a split card (whose halves are what is cast, CR 709.3), a split card's two
/// halves (an aftermath half only from a graveyard, CR 702.127a), an Adventurer's Adventure, an omen card's Omen (CR 721.3a),
/// a modal double-faced card's back face, and a prototype card's prototyped face (CR 719.3, `WAY_PROTOTYPE`, its mana value
/// the prototype's, CR 719.3b). A fused cast (CR 702.102a: a fuse split card cast from its owner's hand, both halves at once, its mana value the
/// sum of theirs, CR 702.102c, 709.4b) is a way too, from a hand only: the ruling has a fuse card cast from a hand without
/// paying its mana cost cast fused.
///
/// A static ability that forbids casting spells with some qualities (CR 101.2, 601.3), the legendary spell restriction (CR
/// 205.4e) and what may be targeted are judged on
/// the spell each would be on the stack (CR 601.3e, `ops::as_cast`). `x`: the cast pays a cost with an X to announce
/// (`terms_announce_x`), so a ban some X lifts does not keep it from being begun (CR 601.3a, `forbidden_as_cast`); one
/// without paying its mana cost has X 0 (CR 107.3b).
pub fn cast_ways_during_resolution(cx: &mut Cx, card: ObjectId, player: PlayerId, x: bool) -> Vec<CastWay> {
    let ways = ways_as_it_resolves(cx, card, player, false, x);
    faces_of(cx, card, &ways)
}

/// Each way `player` could cast `card` now as an effect resolves (CR 608.2g), the effect the one permission it is cast by:
/// the producer's (`Ways`, `When::Resolution`), for the card's own costs (`own`) or the one the effect names, each judged as
/// the spell it would be (`judged_as_it_resolves`). None where nothing may be cast from where it is
/// (`castable_from_where_it_is`).
fn ways_as_it_resolves(cx: &mut Cx, card: ObjectId, player: PlayerId, own: bool, x: bool) -> Vec<Way> {
    if !castable_from_where_it_is(cx, card, player) {
        return Vec::new();
    }
    let when = When::Resolution { own, x };
    let spells = if own { spells_of_faces(cx, card, player) } else { Vec::new() };
    let mut ways = Vec::new();
    let zone = cx.s().obj(card).zone;
    Ways::new(cx, player, when, spells).card(card, zone, &mut |way| ways.push(way));
    judged_as_it_resolves(cx, card, player, when, &mut ways);
    ways
}

/// What each face of `card` would be as the spell `player` casts on the stack (`chars_as_cast_now`), by its way number, where
/// an alternative cost another object gives may read it (`Ways::alternatives`): nothing where none is given.
fn spells_of_faces(cx: &mut Cx, card: ObjectId, player: PlayerId) -> Vec<(u8, Option<Chars>)> {
    if spell_alternatives_of(cx.cards(), cx.s(), &cx.g.log).is_empty() {
        return Vec::new();
    }
    let whole = cx.card(cx.s().obj(card).card);
    let faces: Vec<u8> = faces_to_cast(whole).map(|(way, _)| way).chain(whole.fuse.then_some(WAY_FUSED)).collect();
    faces
        .into_iter()
        .map(|way| {
            let face = cast_face_id(cx, card, way);
            (way, chars_as_cast_now(cx, card, face, player))
        })
        .collect()
}

/// Keeps of `ways` those whose spell could be begun as an effect resolves (CR 608.2g, 601.2a-c), each face judged once, alone
/// (CR 709.3a, 716.3a, 712.6a): what its text says of when it may be cast is met (`cast_only_if_met`), no static ability
/// forbids the spell it would be on the stack (CR 101.2, 601.3, 205.4e: `forbidden_as_cast`, which an X announced may lift, CR
/// 601.3a), and it has the modes and targets it needs (CR 601.2b-c), judged where the card is and, where something reads the
/// spell that would target, as that spell (`targets_as_cast`). Overloaded it has no target (CR 702.96b), so only its targets
/// keep it from nothing. Cast face down (CR 702.37c, 702.168b, 708.4) it is the face-down spell and not the card that is
/// judged: a 2/2 with no text and no mana cost, so no X.
fn judged_as_it_resolves(cx: &mut Cx, card: ObjectId, player: PlayerId, when: When, ways: &mut Vec<Way>) {
    let When::Resolution { x, .. } = when else { return };
    if ways.is_empty() {
        return;
    }
    let whole = cx.card(cx.s().obj(card).card);
    let forbidders = static_rules::spell_bans(cx, player);
    let mut judged: Vec<(u8, bool, bool)> = Vec::new();
    for way in ways.iter() {
        let f = way.face_index;
        if judged.iter().any(|&(j, ..)| j == f) {
            continue;
        }
        let face_id = cast_face_id(cx, card, f);
        let (cast, targets) = if face_down_values_of(whole, f).is_some() {
            (forbidders.is_empty() || !forbidden_as_cast(cx, &forbidders, card, face_id, None, player, false), true)
        } else {
            let face = cast_face(whole, f);
            let (met, here) = {
                // A card exiled face down is judged as the spell it would be (CR 406.3a-b).
                let _face_up = layers::judged_face_up(cx.s(), card);
                let asker = Asker::spell(card, player);
                let met = cast_only_if_met(cx, face, &asker);
                (met, met && modes_or_targets_here(cx, &asker, face))
            };
            let cast = met && (forbidders.is_empty() || !forbidden_as_cast(cx, &forbidders, card, face_id, None, player, x));
            (cast, cast && here && targets_as_cast(cx, card, f, player))
        };
        judged.push((f, cast, targets));
    }
    ways.retain(|way| {
        let &(_, cast, targets) = judged.iter().find(|&&(j, ..)| j == way.face_index).expect("each face judged");
        cast && (targets || way.index == WAY_OVERLOAD)
    });
}

/// The faces `ways` cast `card` as, in the order they first come, as a choice among faces names them (`CastWay`): each with its
/// mana value as the spell on the stack - the card's own where it is cast as itself, a face's its cost's (CR 202.3, 709.3a,
/// 716.3a, 719.3b), the face-down spell's 0 (CR 708.2a).
fn faces_of(cx: &Cx, card: ObjectId, ways: &[Way]) -> Vec<CastWay> {
    let printed = cx.s().obj(card).card;
    let whole = cx.card(printed);
    let mut faces: Vec<CastWay> = Vec::new();
    for way in ways {
        if faces.iter().any(|f| f.way == way.face_index) {
            continue;
        }
        let face = cast_face(whole, way.face_index);
        faces.push(if std::ptr::eq(face, whole) {
            // A card exiled face down is judged as the spell it would be (CR 406.3a-b).
            let _face_up = layers::judged_face_up(cx.s(), card);
            let mana_value = if way.face_index == 0 { cx.mana_value(card) } else { face.cost.mana_value() };
            CastWay { way: way.face_index, face: printed, mana_value }
        } else {
            CastWay { way: way.face_index, face: cx.card_id(face), mana_value: face.cost.mana_value() }
        });
    }
    faces
}

/// Whether `player` may cast a spell from where `card` is as an effect resolves, whatever the spell would be (CR 608.2g): they
/// are still in the game, for nothing is put onto the stack under the control of a player who has left (CR 800.4b: it stays
/// in the zone it is in), whoever answers in their place (CR 800.4g); the card is there to be cast and is no token that left
/// the battlefield, which moves no more, to the stack either (CR 111.8: a token Siege, defeated), nothing bars them from casting from there (`cast_barred`), no resolved rule says they can't play
/// that card, face down or not (`static_rules::play_forbidden`: Firestorm Phoenix's, CR 101.2, 701.18b), and there is no split
/// second on the stack under what resolves (CR 702.61a; Krosan Grip's ruling: "If the resolution of a triggered ability
/// involves casting a spell, that spell can't be cast if a spell with split second is on the stack"). Asked of every cast an
/// effect makes, before what is asked of the spell it would be.
fn castable_from_where_it_is(cx: &Cx, card: ObjectId, player: PlayerId) -> bool {
    let Some(serial) = cx.resolving().map(|i| i.serial) else { return false };
    let zone = cx.s().obj(card).zone;
    cx.s().in_game(player)
        && live(cx.s(), card)
        && !cx.s().obj(card).left_battlefield_token()
        && !matches!(zone.kind(), ZoneKind::Battlefield | ZoneKind::Stack)
        && !cx.s().stack.iter().any(|i| i.serial != serial && i.kind == StackKind::Spell && has_split_second(cx, i.object))
        && !cast_barred(cx, player).contains(zone)
        && !static_rules::play_forbidden(cx, cx.cards(), card, player)
}

/// Whether `card` cast by `player` its way `way` could announce its modes and targets as the spell it would be on the stack
/// (CR 601.2a-c, `ops::as_cast`), where something reads the spell that would target (`layers::targeting_readers`):
/// judged where the card is, it was judged on everything else.
fn targets_as_cast(cx: &mut Cx, card: ObjectId, way: u8, player: PlayerId) -> bool {
    let whole = cx.card(cx.s().obj(card).card);
    let face = cast_face(whole, way);
    if way == WAY_OVERLOAD || (face.modal.is_none() && cx.cards().spell_targets_of(face).is_empty()) || layers::targeting_readers(cx.cards(), cx.s(), &cx.g.log).is_none() {
        return true;
    }
    let face_id = (!std::ptr::eq(face, whole)).then(|| cx.card_id(face));
    let asker = Asker::spell(card, player);
    ops::as_cast(cx, card, face_id, None, player, |cx| match face.modal {
        Some(modal) => modes_possible(cx, &asker, modal),
        None => slots_satisfiable(cx, &asker, cx.cards().spell_targets_of(face)),
    })
}

/// Whether `face` has the modes and targets a cast needs (CR 601.2b-c), judged where the card is (`layers::can_target`).
fn modes_or_targets_here(cx: &Cx, asker: &Asker, face: &'static CardDef) -> bool {
    match face.modal {
        Some(modal) => modes_possible(cx, asker, modal),
        None => slots_satisfiable(cx, asker, cx.cards().spell_targets_of(face)),
    }
}

/// Whether the card's own way `w` is a cost open to an effect that has `player` cast the card from `zone` as it resolves (CR
/// 608.2g, 118.9). The effect is the one permission the card is cast by (CR 601.3; Underworld Breach's ruling: "you choose which
/// one to apply. The others have no effect"), so a way that is itself a permission to cast it from its owner's graveyard is
/// none: flashback (CR 702.34a), escape (702.138a), harmonize (702.180a), mayhem (702.187b). A cost paid as the spell is cast is
/// (CR 113.6d: evoke, Force of Will's), warp's from its owner's hand alone (702.185a). Sneak's is paid "any time you could cast
/// an instant" (702.190a), which is while its caster has priority (CR 304.5), and no player has as an effect resolves.
fn way_open_during_resolution(w: &WayDef, zone: Zone, player: PlayerId) -> bool {
    w.from == ZoneKind::Hand && (!w.only_from || zone == Zone::hand(player)) && !w.instant_speed
}

/// What a choice among the costs of `card` cast `way` as an effect resolves names it by (`Way::cost_label`).
pub(super) fn cost_label(cx: &Cx, card: ObjectId, player: PlayerId, way: &Way) -> Label {
    let printed = cx.cards().current(cx.s().obj(card));
    let face = cx.card_id(way.face);
    way.cost_label(printed, cx.card(cx.s().obj(card).card), |given| granted_way_cost(cx, given, card, face, way.face_index, player))
}

/// The labels of the costs the caster of `card` cast as the face `face_index` names as an effect resolves for its own costs is
/// offered to pay.
#[cfg(test)]
pub(crate) fn cost_labels(cx: &mut Cx, card: ObjectId, player: PlayerId, face_index: u8) -> Vec<Label> {
    let (_, ways) = resolution_ways(cx, card, player, &CastTerms::default());
    ways.iter().filter(|way| way.face_index == face_index).map(|way| cost_label(cx, card, player, way)).collect()
}

/// Whether a cast by `terms` is made for the card's own costs (CR 601.2b, 118.9a): neither without paying its mana cost nor for
/// another cost, so for its mana cost or an alternative cost it has or is given, chosen as it is cast (`resolution_ways`).
pub(super) fn pays_its_own_costs(terms: &CastTerms) -> bool {
    terms.instead.is_none() && terms.life == 0 && terms.discard == 0 && !terms.flashback && !terms.harmonize
}

/// Each way `player` could cast `card` by `terms` as an effect resolves (CR 608.2g), whatever its cost: one that can't be paid
/// is tried and taken back (CR 734.1). For the card's own costs (`pays_its_own_costs`), each cost of each face it may be cast
/// for - a face with none is no way to cast it (CR 118.6a) - with face down by a way of its own, bestowed and overloaded;
/// else each face, for the one cost the terms name (CR 118.9a). With the faces, as a choice among them names them
/// (`CastWay`). A face's costs, as its caster is asked to choose one, come in one order (`Way::order`).
pub(crate) fn resolution_ways(cx: &mut Cx, card: ObjectId, player: PlayerId, terms: &CastTerms) -> (Vec<CastWay>, Vec<Way>) {
    let mut ways = ways_as_it_resolves(cx, card, player, pays_its_own_costs(terms), terms_announce_x(terms));
    let faces = faces_of(cx, card, &ways);
    ways.sort_by_key(Way::order);
    (faces, ways)
}

/// The ways `card` could be cast by `terms` as an effect resolves (CR 608.2g), by the player they name (`CastTerms::caster`) or
/// the effect's controller: `resolution_ways`.
pub fn cast_ways_as(cx: &mut Cx, card: ObjectId, terms: CastTerms) -> Vec<CastWay> {
    let Some(item) = cx.resolving().copied() else { return Vec::new() };
    let player = terms.caster.unwrap_or(item.controller);
    resolution_ways(cx, card, player, &terms).0
}

/// Whether the resolving effect's controller could cast `card` transformed now (CR 608.2g, 712.8a): a double-faced
/// card that is not modal (CR 712.8c-d: its back face has no mana cost of its own), judged as that back face alone.
pub fn could_cast_transformed_during_resolution(cx: &mut Cx, card: ObjectId) -> bool {
    let Some(player) = cx.resolving().map(|i| i.controller) else { return false };
    if !could_cast_transformed_where_it_is(cx, card) {
        return false;
    }
    // A ban on spells like it is judged on the back face as the spell it would be (CR 601.3e, 712.6a, `ops::as_cast`).
    let forbidders = static_rules::spell_bans(cx, player);
    // Cast transformed, it has only its back face's characteristics, no mana cost among them: no {X} to announce (CR 712.6b).
    if !forbidders.is_empty() && forbidden_as_cast(cx, &forbidders, card, cast_face_id(cx, card, WAY_TRANSFORMED), None, player, false) {
        return false;
    }
    targets_as_cast(cx, card, WAY_TRANSFORMED, player)
}

/// `could_cast_transformed_during_resolution` judged where the card is (`layers::can_target`), but for what static abilities
/// forbid.
fn could_cast_transformed_where_it_is(cx: &Cx, card: ObjectId) -> bool {
    let Some(player) = cx.resolving().map(|i| i.controller) else { return false };
    if !castable_from_where_it_is(cx, card, player) {
        return false;
    }
    let Some(back) = cx.card(cx.s().obj(card).card).back else { return false };
    if back.has_cost {
        return false;
    }
    let _face_up = layers::judged_face_up(cx.s(), card);
    let asker = Asker { instance: None, source: card, controller: player, by: None, spell: true };
    if !cast_only_if_met(cx, back, &asker) {
        return false;
    }
    if let Some(modal) = back.modal {
        return modes_possible(cx, &asker, modal);
    }
    slots_satisfiable(cx, &asker, back.spell_targets())
}

/// Whether the resolving effect's controller could cast `card` face down as a 2/2 creature spell now, from where it is
/// (CR 608.2g, 708.4): a card not on the battlefield or the stack, cast with no way of its own to be face down (Illusionary
/// Mask's "you may cast that card face down as a 2/2 creature spell"), judged as the face-down spell it would be - a 2/2 with
/// no text, no name, no subtypes and no mana cost (CR 708.2a, `intrinsic::MORPHED`) - and not as the card (CR 708.4): a
/// ban on spells like the card need not be one on it. Split second on the stack forbids it (CR 702.61a).
pub fn could_cast_face_down_during_resolution(cx: &mut Cx, card: ObjectId) -> bool {
    let Some(player) = cx.resolving().map(|i| i.controller) else { return false };
    if !castable_from_where_it_is(cx, card, player) {
        return false;
    }
    let forbidders = static_rules::spell_bans(cx, player);
    // The face-down spell has no mana cost, so no X (CR 708.2, 702.37c).
    forbidders.is_empty() || !forbidden_as_cast(cx, &forbidders, card, cast_face_id(cx, card, WAY_FACE_DOWN), None, player, false)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::stack_item;
    use crate::advice::describe;
    use crate::cast::{cast, cast_during_resolution, CastBy};
    use crate::Game;

    pub(crate) const ME: PlayerId = PlayerId(0);
    pub(crate) const THEM: PlayerId = PlayerId(1);

    /// "You may cast Dragon spells without paying their mana costs" (Dracogenesis): spells "you" cast, judged on the face.
    fn dragon_spells_you_cast(q: &dyn Query, asker: &Asker, spell: ObjectId, player: PlayerId) -> bool {
        player == asker.controller && q.chars(spell).has_subtype(Subtype::Dragon)
    }
    /// "You may pay {W}{U}{B}{R}{G} rather than pay the mana cost for spells that you cast" (Jodah, Archmage Eternal).
    fn spells_you_cast(_: &dyn Query, asker: &Asker, _: ObjectId, player: PlayerId) -> bool {
        player == asker.controller
    }
    fn any_card(_: &dyn Query, _: &Asker, _: ObjectId, _: PlayerId) -> bool {
        true
    }
    fn any_spell(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
        true
    }

    static GENESIS: CardDef = CardDef {
        name: "Alternative Test Genesis",
        types: TypeSet::of(&[CardType::Enchantment]),
        spell_alternatives: &[SpellAlternative { text: "Without paying its mana cost", applies: dragon_spells_you_cast, cost: InsteadOfManaCost::WithoutPaying, flash: false, kind: WayKind::Other }],
        ..CardDef::BLANK
    };
    static ARCHMAGE: CardDef = CardDef {
        name: "Alternative Test Archmage",
        types: TypeSet::of(&[CardType::Enchantment]),
        spell_alternatives: &[SpellAlternative { text: "Pay {W}{U}{B}{R}{G} rather than pay its mana cost", applies: spells_you_cast, cost: InsteadOfManaCost::Mana(mana("{W}{U}{B}{R}{G}")), flash: false, kind: WayKind::Other }],
        ..CardDef::BLANK
    };
    /// "You may cast spells from among cards in exile" (a permanent's permission, CR 601.3).
    pub(crate) static EXILER: CardDef = CardDef {
        name: "Alternative Test Exiler",
        types: TypeSet::of(&[CardType::Enchantment]),
        exile_casts: &[ExileCast { text: "Cast from exile", from: ZoneKind::Exile, allows: any_card, additional: Cost::NONE, any_type: false, any_color: false, lands: false, life_for_mana_value: false, instead: None, spell_replacement: None }],
        ..CardDef::BLANK
    };
    /// "You may cast spells from the top of your library" (CR 601.3).
    static FORGE: CardDef = CardDef {
        name: "Alternative Test Forge",
        types: TypeSet::of(&[CardType::Artifact]),
        play_rules: &[PlayRule::LibraryTopSpells(any_spell, None)],
        ..CardDef::BLANK
    };
    static DRAGON: CardDef = CardDef {
        name: "Alternative Test Dragon",
        types: TypeSet::of(&[CardType::Creature]),
        subtypes: SubtypeSet::of(&[Subtype::Dragon]),
        cost: mana("{6}{R}{R}"),
        has_cost: true,
        power: Some(5),
        toughness: Some(5),
        ..CardDef::BLANK
    };
    /// A Dragon with no mana cost (CR 118.6a, 202.1b).
    static COSTLESS: CardDef = CardDef {
        name: "Alternative Test Costless Dragon",
        types: TypeSet::of(&[CardType::Creature]),
        subtypes: SubtypeSet::of(&[Subtype::Dragon]),
        has_cost: false,
        power: Some(4),
        toughness: Some(4),
        ..CardDef::BLANK
    };
    pub(crate) static BEAR: CardDef = CardDef {
        name: "Alternative Test Bear",
        types: TypeSet::of(&[CardType::Creature]),
        cost: mana("{1}{G}"),
        has_cost: true,
        power: Some(2),
        toughness: Some(2),
        ..CardDef::BLANK
    };

    /// A game in the first player's precombat main phase, the stack empty, with each of `cards` in the zone beside it and
    /// owned by the player beside it, nothing else anywhere and no mana: what each is, in order.
    pub(crate) fn table(cards: &[(&'static CardDef, Zone, PlayerId)]) -> (Game, Vec<ObjectId>) {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&GENESIS, &ARCHMAGE, &EXILER, &FORGE, &DRAGON, &COSTLESS, &BEAR])));
        let mut game = Game::new(table, &crate::Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        game.state.update_turn(|t| {
            t.number = 2;
            t.active = ME;
            t.priority = ME;
            t.set_step(Step::PrecombatMain);
        });
        let ids = cards
            .iter()
            .map(|&(def, zone, owner)| {
                let id = game.state.push_obj(Obj::new(table.id_of(def), owner, zone));
                game.state.zone_push(zone, id);
                id
            })
            .collect();
        (game, ids)
    }

    pub(crate) fn cx(game: &mut Game) -> Cx<'_> {
        Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
    }

    static PREPARE_SPELL: CardDef = CardDef {
        name: "Preparation Test Spell",
        types: TypeSet::of(&[CardType::Instant]),
        has_cost: true,
        ..CardDef::BLANK
    };
    static PREPARATION: CardDef = CardDef { name: "Preparation Test Creature", prepare: Some(&PREPARE_SPELL), ..BEAR };

    fn preparation() -> (Game, ObjectId, ObjectId) {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&PREPARATION, &PREPARE_SPELL, &BEAR])));
        let mut game = Game::new(table, &crate::Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        game.state.update_turn(|t| {
            t.number = 2;
            t.set_step(Step::PrecombatMain);
        });
        let creature = game.state.push_obj(Obj::new(table.id_of(&PREPARATION), ME, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, creature);
        cantrip_api::Game::become_prepared(&mut cx(&mut game), creature);
        let copy = game.state.zone(Zone::exile(ME))[0];
        (game, creature, copy)
    }

    /// CR 723.3b/c, 704.5e: becoming unprepared ends only this permanent's copy's permission and exemption, without
    /// performing state-based actions in the middle of an effect: its link to the permanent is severed, so a new
    /// preparation cannot revive the expired copy. Both changes to the object rows undo and redo together.
    #[test]
    fn becoming_unprepared_expires_the_old_copy_even_if_the_permanent_prepares_again_before_state_based_actions() {
        let (mut game, creature, copy) = preparation();
        let other = game.state.push_obj(Obj::new(game.cards.id_of(&PREPARATION), THEM, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, other);
        cantrip_api::Game::become_prepared(&mut cx(&mut game), other);
        let other_copy = game.state.zone(Zone::exile(THEM))[0];
        assert_eq!(casts(&mut game, ME, copy), [(0, None)]);
        let mark = game.state.mark();
        cantrip_api::Game::become_unprepared(&mut cx(&mut game), creature);
        assert!(!game.state.obj(creature).prepared && game.state.obj(copy).prepared_from.is_none());
        assert_eq!(game.state.zone(Zone::exile(ME)), &[copy]);
        assert!(casts(&mut game, ME, copy).is_empty());
        let redos = game.state.step_back(mark);
        assert!(game.state.obj(creature).prepared && game.state.obj(copy).prepared_from == Some(creature));
        game.state.step_forward(redos);
        assert!(!game.state.obj(creature).prepared && game.state.obj(copy).prepared_from.is_none());
        let mark = game.state.mark();
        cantrip_api::Game::become_unprepared(&mut cx(&mut game), creature);
        assert_eq!(game.state.mark(), mark);
        cantrip_api::Game::become_prepared(&mut cx(&mut game), creature);
        let new_copy = game.state.zone(Zone::exile(ME))[1];
        assert!(casts(&mut game, ME, copy).is_empty());
        assert_eq!(casts(&mut game, ME, new_copy), [(0, None)]);
        crate::settle::state_based_actions_alone(&mut cx(&mut game)).expect("no choices");
        assert_eq!(game.state.zone(Zone::exile(ME)), &[new_copy]);
        assert!(!live(&game.state, copy));
        assert!(game.state.obj(other).prepared && game.state.obj(other_copy).prepared_from == Some(other));
        assert_eq!(game.state.zone(Zone::exile(THEM)), &[other_copy]);
    }

    /// CR 723.3b: removing the designation does not ask whether the permanent still has a prepare spell or abilities.
    #[test]
    fn becoming_unprepared_works_after_a_copy_effect_removes_the_prepare_spell() {
        let (mut game, creature, copy) = preparation();
        let bear = game.cards.id_of(&BEAR);
        game.state.update_obj(creature, |o| o.copy = Some(Copiable::of(bear)));
        cantrip_api::Game::add_effect(&mut cx(&mut game), creature, creature, EffectKind::LoseAllAbilities, Duration::Indefinite);
        assert_eq!(cx(&mut game).chars(creature).card, bear);
        assert!(cx(&mut game).lost_all_abilities(creature));
        cantrip_api::Game::become_unprepared(&mut cx(&mut game), creature);
        assert!(!game.state.obj(creature).prepared && game.state.obj(copy).prepared_from.is_none());
        crate::settle::state_based_actions_alone(&mut cx(&mut game)).expect("no choices");
        assert!(game.state.zone(Zone::exile(ME)).is_empty());
    }

    /// CR 400.7, 702.26b: neither a stale reference nor an object treated as absent can be made unprepared.
    #[test]
    fn becoming_unprepared_ignores_a_previous_object_and_a_phased_out_permanent() {
        let (mut game, creature, _) = preparation();
        let held = ops::return_to_hand(&mut cx(&mut game), &[creature])[0];
        let returned = ops::put_onto_battlefield(&mut cx(&mut game), &[(held, ME, false)], ZoneReason::Other).expect("no choices")[0];
        cantrip_api::Game::become_prepared(&mut cx(&mut game), returned);
        let mark = game.state.mark();
        cantrip_api::Game::become_unprepared(&mut cx(&mut game), creature);
        cantrip_api::Game::become_unprepared(&mut cx(&mut game), held);
        assert_eq!(game.state.mark(), mark);
        assert!(game.state.obj(returned).prepared);
        crate::phasing::phase_out(&mut cx(&mut game), &[returned], None, false);
        let mark = game.state.mark();
        cantrip_api::Game::become_unprepared(&mut cx(&mut game), returned);
        assert_eq!(game.state.mark(), mark);
        assert!(game.state.obj(returned).prepared);
    }

    fn cost_while_prepared(q: &dyn Query, _: &Asker, _: &[Target]) -> Cost {
        assert!(q.state().battlefield().iter().any(|&id| q.obj(id).prepared), "its permanent is still prepared during CR 601.2f");
        Cost::NONE
    }
    static COST_CHECKED_PREPARE: CardDef = CardDef { name: "Preparation Cost Test Spell", cost_of_targets: Some(cost_while_prepared), ..PREPARE_SPELL };
    static COST_CHECKED_CREATURE: CardDef = CardDef { name: "Preparation Cost Test Creature", prepare: Some(&COST_CHECKED_PREPARE), ..BEAR };

    /// CR 723.3c, 601.2i: the designation stays through cost determination and payment, and is gone by the cast event.
    /// The cast copy remains a spell on the stack when state-based actions check the now-unprepared permanent.
    #[test]
    fn casting_a_prepare_copy_unprepares_its_permanent_only_after_paying_its_costs() {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&COST_CHECKED_CREATURE, &COST_CHECKED_PREPARE])));
        let mut game = Game::new(table, &crate::Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
        let creature = game.state.push_obj(Obj::new(table.id_of(&COST_CHECKED_CREATURE), ME, Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, creature);
        let mut cx = cx(&mut game);
        cantrip_api::Game::become_prepared(&mut cx, creature);
        let copy = cx.s().zone(Zone::exile(ME))[0];
        cast(&mut cx, ME, copy, 0, &[], CastTerms::default(), CastBy::default(), false).expect("cast");
        assert!(!cx.s().obj(creature).prepared);
        assert_eq!(cx.s().stack.len(), 1);
        let spell = cx.s().stack[0].object;
        crate::settle::state_based_actions_alone(&mut cx).expect("no choices");
        assert!(live(cx.s(), spell) && cx.s().obj(spell).zone.is(ZoneKind::Stack));
    }

    /// The casts `player` is offered of `card` now that look payable (`advice::looks_payable`): each one's way number, and the
    /// permanent whose alternative cost it pays.
    fn casts(game: &mut Game, player: PlayerId, card: ObjectId) -> Vec<(u8, Option<ObjectId>)> {
        let mut cx = cx(game);
        crate::actions::payable_options(&mut cx, player)
            .into_iter()
            .filter(|o| o.kind == ActionKind::CastSpell && o.source == Some(card))
            .map(|o| (o.index, o.paid_by.map(|g| g.object)))
            .collect()
    }

    /// The cast of `card` for the first alternative cost `by` gives (`ActionOption::paid_by`).
    fn paying(game: &Game, card: ObjectId, by: ObjectId) -> ActionOption {
        let grant = Grant { object: by, ability: AbilityRef::spell_alternative(game.state.obj(by).card, 0) };
        ActionOption { paid_by: Some(grant), ..ActionOption::on(ActionKind::CastSpell, card, 0) }
    }

    /// What a cast for an alternative cost of no mana is made by.
    fn for_nothing() -> CastBy {
        CastBy { alternative: Some(Cost::NONE), ..CastBy::default() }
    }

    /// A permission an effect gave.
    fn permission(card: ObjectId, grant: PlayGrant) -> PlayPermission {
        PlayPermission { what: Playable::Card(card), player: ME, grant, by: Grant { object: card, ability: AbilityRef::default() }, turn: 2 }
    }

    /// CR 118.9, 601.2b: a Dragon in hand that no mana could pay for is offered without paying its mana cost, and only that;
    /// a spell that is no Dragon is offered nothing (and its mana cost can't be paid either).
    #[test]
    fn an_alternative_cost_is_offered_for_a_spell_whose_mana_cost_cannot_be_paid() {
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::hand(ME), ME), (&BEAR, Zone::hand(ME), ME)]);
        assert_eq!(casts(&mut game, ME, ids[1]), vec![(0, Some(ids[0]))]);
        assert!(casts(&mut game, ME, ids[2]).is_empty());
        let option = paying(&game, ids[1], ids[0]);
        let cx = cx(&mut game);
        assert_eq!(describe(cx.cards(), cx.s(), &cx.g.log, &option), "Without paying its mana cost");
    }

    /// CR 118.9: "spells you cast" is its controller's alone; the opponent's Dragon is offered nothing by it.
    #[test]
    fn an_alternative_cost_is_its_controllers_alone() {
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, THEM), (&DRAGON, Zone::hand(ME), ME)]);
        assert!(casts(&mut game, ME, ids[1]).is_empty());
    }

    /// Only the alternative costs that apply to the cast are offered: an opponent's four Genesis give the player nothing; and
    /// two of the player's give one choice, by the first, paying it once, not two.
    #[test]
    fn alternative_costs_are_numbered_among_those_that_apply_once_each() {
        let opponents = [(&GENESIS, Zone::BATTLEFIELD, THEM); 4];
        let mut cards = opponents.to_vec();
        cards.extend([(&GENESIS, Zone::BATTLEFIELD, ME), (&GENESIS, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::hand(ME), ME)]);
        let (mut game, ids) = table(&cards);
        assert_eq!(casts(&mut game, ME, ids[6]), vec![(0, Some(ids[4]))]);
        let option = paying(&game, ids[6], ids[4]);
        let mut cx = cx(&mut game);
        assert_eq!(describe(cx.cards(), cx.s(), &cx.g.log, &option), "Without paying its mana cost");
        cast(&mut cx, ME, ids[6], 0, &[], CastTerms::default(), for_nothing(), false).expect("cast");
        assert_eq!(cx.s().stack.len(), 1);
    }

    /// CR 601.3, 118.9: it gives no permission. A Dragon in a graveyard nothing lets be cast is offered nothing; one a
    /// permission lets be cast from there ("you may cast it") is offered for the alternative cost, beside nothing else, the
    /// mana cost being unpayable.
    #[test]
    fn an_alternative_cost_grants_no_permission_and_stands_beside_one() {
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::graveyard(ME), ME)]);
        assert!(casts(&mut game, ME, ids[1]).is_empty());
        game.state.permission_push(permission(ids[1], PlayGrant::CAST));
        assert_eq!(casts(&mut game, ME, ids[1]), vec![(0, Some(ids[0]))]);
    }

    /// CR 118.9a: a cast already for an alternative cost - a permission's "without paying its mana cost", flashback, life
    /// for its mana value - is not offered for another.
    #[test]
    fn an_alternative_cost_is_not_combined_with_another() {
        for grant in [
            PlayGrant { instead: Some(ManaCost::ZERO), ..PlayGrant::CAST },
            PlayGrant { flashback: true, ..PlayGrant::CAST },
            PlayGrant { life_for_mana_value: true, ..PlayGrant::CAST },
        ] {
            let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::graveyard(ME), ME)]);
            game.state.permission_push(permission(ids[1], grant));
            assert!(!casts(&mut game, ME, ids[1]).contains(&(0, Some(ids[0]))), "{grant:?}");
        }
    }

    /// CR 601.3, 604.1: a permanent's permission to cast cards in exile, and its rule to cast spells from the top of a
    /// library, are casts the alternative cost stands beside as well.
    #[test]
    fn an_alternative_cost_stands_beside_a_cast_from_exile_and_from_a_library() {
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&EXILER, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::exile(ME), ME)]);
        assert_eq!(casts(&mut game, ME, ids[2]), vec![(0, Some(ids[0]))]);
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::library(ME), ME)]);
        assert!(casts(&mut game, ME, ids[1]).is_empty());
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&FORGE, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::library(ME), ME)]);
        assert_eq!(casts(&mut game, ME, ids[2]), vec![(0, Some(ids[0]))]);
    }

    /// CR 118.9: a mana cost to pay rather than the mana cost is offered as its own cast once that mana could be paid,
    /// beside the ordinary cast, and each of two such costs is a cast of its own.
    #[test]
    fn a_mana_alternative_is_offered_when_its_mana_can_be_paid() {
        let (mut game, ids) = table(&[(&ARCHMAGE, Zone::BATTLEFIELD, ME), (&GENESIS, Zone::BATTLEFIELD, ME), (&BEAR, Zone::hand(ME), ME), (&DRAGON, Zone::hand(ME), ME)]);
        assert!(casts(&mut game, ME, ids[2]).is_empty());
        assert_eq!(casts(&mut game, ME, ids[3]), vec![(0, Some(ids[1]))]);
        game.state.update_player(ME, |p| p.pool = ManaPool([1, 1, 1, 1, 2, 0]));
        assert_eq!(casts(&mut game, ME, ids[2]), vec![(0, None), (0, Some(ids[0]))]);
        assert_eq!(casts(&mut game, ME, ids[3]), vec![(0, Some(ids[0])), (0, Some(ids[1]))]);
        let option = paying(&game, ids[2], ids[0]);
        let cx = cx(&mut game);
        assert_eq!(describe(cx.cards(), cx.s(), &cx.g.log, &option), "Pay {W}{U}{B}{R}{G} rather than pay its mana cost");
    }

    /// CR 118.9, 601.2f-h: cast for the alternative cost, the Dragon goes on the stack with nothing paid, from the graveyard a
    /// permission casts it from, and the permission is used up.
    #[test]
    fn a_spell_cast_for_an_alternative_cost_pays_it_rather_than_its_mana_cost() {
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::graveyard(ME), ME)]);
        game.state.permission_push(permission(ids[1], PlayGrant::CAST));
        let mut cx = cx(&mut game);
        cast(&mut cx, ME, ids[1], 0, &[], CastTerms::default(), for_nothing(), false).expect("cast");
        let s = cx.s();
        assert_eq!(s.stack.len(), 1);
        let spell = s.stack[0].object;
        assert_eq!(s.obj(spell).card, cx.cards().id_of(&DRAGON));
        assert_eq!(s.obj(spell).cast_from, Some(ZoneKind::Graveyard));
        assert_eq!(s.stack[0].way, 0);
        assert!(s.permissions.is_empty());
    }

    /// CR 608.2g, 601.2b, 118.9: an effect that has a card cast as it resolves, paying its costs ("you may cast that card"),
    /// lets it be cast for the alternative cost, which is announced as it is cast: its caster is asked whether to pay the mana
    /// cost or that, and the Dragon cast for that goes on the stack above the resolving ability with nothing paid.
    #[test]
    fn a_cast_made_as_an_effect_resolves_may_be_for_an_alternative_cost() {
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::exile(ME), ME)]);
        let genesis = game.cards.id_of(&GENESIS);
        game.state.stack_push(stack_item(StackKind::Triggered, ids[0], AbilityRef { card: genesis, index: 0 }, ME, &[]));
        let serial = game.state.stack.last().expect("the resolving ability").serial;
        game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Resolve { serial }));
        let frame = game.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        assert!(cast_during_resolution(&mut cx, ids[1], CastTerms::default()).is_err(), "the cost is asked for");
        let Some(Request { kind: RequestKind::ChooseModes { modes, .. }, .. }) = cx.s().agenda[frame].pending.clone() else { panic!("a choice of costs") };
        assert_eq!(modes, vec![Label::ManaCost, Label::AlternativeCost(genesis, 0)]);
        cx.st().update_frame(frame, |f| {
            f.pending = None;
            f.answers = vec![(None, Answer::Modes(vec![1]))];
        });
        let mut cx = Cx { g: &mut game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        assert_eq!(cast_during_resolution(&mut cx, ids[1], CastTerms::default()).ok(), Some(true));
        let s = cx.s();
        assert_eq!(s.stack.len(), 2);
        assert_eq!(s.obj(s.stack[1].object).card, cx.cards().id_of(&DRAGON));
        // Cast without paying its mana cost by the effect itself, it is asked nothing.
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&DRAGON, Zone::exile(ME), ME)]);
        game.state.stack_push(stack_item(StackKind::Triggered, ids[0], AbilityRef { card: genesis, index: 0 }, ME, &[]));
        let serial = game.state.stack.last().expect("the resolving ability").serial;
        game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Resolve { serial }));
        let frame = game.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let free = CastTerms { instead: Some(ManaCost::ZERO), ..CastTerms::default() };
        assert_eq!(cast_during_resolution(&mut cx, ids[1], free).ok(), Some(true));
    }

    /// CR 118.6a: a card with no mana cost cast as an effect resolves, paying its costs, is cast only for an alternative cost:
    /// its mana cost is not among the costs it is asked to choose from, and with no alternative it is not cast.
    #[test]
    fn a_card_with_no_mana_cost_is_cast_as_an_effect_resolves_only_for_an_alternative_cost() {
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, ME), (&COSTLESS, Zone::exile(ME), ME)]);
        let genesis = game.cards.id_of(&GENESIS);
        game.state.stack_push(stack_item(StackKind::Triggered, ids[0], AbilityRef { card: genesis, index: 0 }, ME, &[]));
        let serial = game.state.stack.last().expect("the resolving ability").serial;
        game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Resolve { serial }));
        let frame = game.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        assert!(cast_during_resolution(&mut cx, ids[1], CastTerms::default()).is_err(), "the cost is asked for");
        let Some(Request { kind: RequestKind::ChooseModes { modes, .. }, .. }) = cx.s().agenda[frame].pending.clone() else { panic!("a choice of costs") };
        assert_eq!(modes, vec![Label::AlternativeCost(genesis, 0)]);
        // Under an opponent's Genesis, nothing lets it be cast.
        let (mut game, ids) = table(&[(&GENESIS, Zone::BATTLEFIELD, THEM), (&COSTLESS, Zone::exile(ME), ME)]);
        game.state.stack_push(stack_item(StackKind::Triggered, ids[0], AbilityRef { card: genesis, index: 0 }, ME, &[]));
        let serial = game.state.stack.last().expect("the resolving ability").serial;
        game.state.frame_push(cantrip_state::Frame::new(cantrip_state::FrameKind::Resolve { serial }));
        let frame = game.state.agenda.len() - 1;
        let mut cx = Cx { g: &mut game, frame, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        assert_eq!(cast_during_resolution(&mut cx, ids[1], CastTerms::default()).ok(), Some(false));
        assert!(cx.s().stack.len() == 1);
    }

    static CLAIM: CardDef = CardDef { name: "Aftermath Test Claim", types: TypeSet::of(&[CardType::Sorcery]), cost: mana("{B}"), has_cost: true, ..CardDef::BLANK };
    static FAME: CardDef = CardDef { name: "Aftermath Test Fame", cost: mana("{1}{R}"), aftermath: true, ..CLAIM };
    static CLAIM_FAME: CardDef = CardDef { name: "Aftermath Test Claim // Aftermath Test Fame", cost: mana("{1}{B}{R}"), split: Some((&CLAIM, &FAME)), ..CLAIM };

    /// CR 702.127a, 601.3: an aftermath half is cast from a graveyard and from nowhere else, by any permission to cast the card
    /// from there. Its own lets its owner cast it from their graveyard; a permission to cast the card ("you may cast target
    /// instant or sorcery card from your graveyard this turn") lets either half be cast from there by it, from another
    /// player's graveyard too; from exile or a hand only the other half is cast.
    #[test]
    fn an_aftermath_half_is_cast_from_a_graveyard_by_any_permission_to_cast_it_from_there() {
        let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&CLAIM, &FAME, &CLAIM_FAME])));
        let offered = |zone: Zone, permitted: bool| -> Vec<(u8, bool)> {
            let mut game = Game::new(table, &crate::Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
            game.state.update_turn(|t| {
                t.number = 2;
                t.active = ME;
                t.priority = ME;
                t.set_step(Step::PrecombatMain);
            });
            let card = game.state.push_obj(Obj::new(table.id_of(&CLAIM_FAME), zone.player, zone));
            game.state.zone_push(zone, card);
            if permitted {
                game.state.permission_push(permission(card, PlayGrant::CAST));
            }
            crate::actions::priority_options(&mut cx(&mut game), ME)
                .into_iter()
                .filter(|o| o.kind == ActionKind::CastSpell && o.source == Some(card))
                .map(|o| (o.index, o.granted_by.is_some()))
                .collect()
        };
        assert_eq!(offered(Zone::graveyard(ME), false), [(WAY_SPLIT_RIGHT, false)]);
        assert_eq!(offered(Zone::graveyard(ME), true), [(WAY_SPLIT_RIGHT, false), (WAY_SPLIT_LEFT, true), (WAY_SPLIT_RIGHT, true)]);
        assert_eq!(offered(Zone::graveyard(THEM), true), [(WAY_SPLIT_LEFT, true), (WAY_SPLIT_RIGHT, true)]);
        assert_eq!(offered(Zone::exile(ME), true), [(WAY_SPLIT_LEFT, true)]);
        assert_eq!(offered(Zone::hand(ME), false), [(WAY_SPLIT_LEFT, false)]);
    }
}
