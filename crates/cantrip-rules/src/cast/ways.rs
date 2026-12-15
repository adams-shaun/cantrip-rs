//! The ways a player could cast a card (CR 601.3, 118.9): with priority (`castable_ways`), and as an effect resolves
//! (`cast_ways_during_resolution`), with the costs each may be cast for.

use cantrip_api::*;

use crate::{Cx, ops, static_rules};
use crate::actions::has_split_second;
use crate::cast::land_mana_begins;
use crate::cast::announce::x_only_zero;
use crate::cast::as_cast::{
    as_though_flash, AsFace, cast_face, cast_face_id, chars_as_cast_now, face_down_values_of, faces_to_cast,
    forbidden_as_cast, mutating_face_of, spell_chars, terms_announce_x,
};
use crate::cast::cost::{
    add_extra_totals, cost_addition_sources, granted_way_cost, least_cost, life_for_mana_value, NO_SHARE,
};
use crate::cast::payable::{
    added_life_payable, could_pay_cast, covers_total, Earlier, extra_payable, offer_costed, spell_may_tap, way_covered,
};
use crate::layers::{self, live};
use crate::mana::available::{Available, available, claims_of, TapFor};
use crate::pay::mana::{has_mana_cost_spend_rules, mana_cost_share_judged};
use crate::pay::offer::{can_pay_cast_parts, can_pay_other, imposed_payable, takes_a_permanent};
use crate::permissions::{
    Allows, alternatives_for, cast_barred, cast_only_if_met, each_play_rule_named, exile_casts_of, flash_cost_needed,
    Given, granted_ways_of, graveyard_play, judging_cast, named_exile_cast, named_way, own_zone_casts, pays_for_flash,
    permissions_for, play_rule_asker, play_rule_at, Speed, spell_alternatives_of, usable_cost,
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
    pub(super) additional: Cost,
    pub(crate) allows: Allows,
}

impl Route {
    /// The rules every player has for their own hand.
    pub(super) const RULES: Route = Route { by: None, kind: RouteKind::Permission, terms: PlayGrant::CAST, additional: Cost::NONE, allows: Allows::Any };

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
            additional: c.what.additional,
            allows: Allows::Exile(c.asker(), c.what),
            ..Route::RULES
        }
    }

    /// Retrace (CR 702.81a): a cast from the graveyard for its ordinary costs and a land card discarded.
    fn retrace(card: ObjectId, printed: CardId) -> Route {
        Route { by: Some(Grant { object: card, ability: AbilityRef::retrace(printed) }), additional: RETRACE, ..Route::RULES }
    }

    /// The ways of paying what a way a permanent or an effect gives adds, of which the caster chooses one (CR 601.2b,
    /// 118.8): Osteomancer Adept's forage.
    pub(super) fn choice(&self) -> &'static [ExtraCost] {
        match self.allows {
            Allows::Way(_, way) => way.additional_choice,
            Allows::Any | Allows::Exile(..) | Allows::Top(..) => &[],
        }
    }

    /// Whether what the permission adds could be paid: its cost, and one of its ways of paying where it names a choice.
    fn owed_payable(&self, cx: &Cx, card: ObjectId, player: PlayerId) -> bool {
        (self.by.is_none() || can_pay_other(cx, card, player, &self.additional))
            && (self.choice().is_empty() || self.choice().iter().any(|c| can_pay_other(cx, card, player, &c.cost)))
    }

    /// What mana may pay for a cast by this route (CR 609.4b).
    fn any_mana(&self) -> AnyMana {
        AnyMana::of(self.terms.any_type, self.terms.any_color)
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

/// What one pass of `castable_ways` looks up once and every card's casts read.
struct Offer<'a> {
    cx: &'a Cx<'a>,
    player: PlayerId,
    instants: bool,
    available: &'a std::cell::OnceCell<Available>,
    /// What lets the player cast spells from their graveyard (Yawgmoth's Will), each its own permission.
    graveyard: Vec<Grant>,
    granted: std::cell::OnceCell<Vec<Given<GrantedWay>>>,
    exile_casts: std::cell::OnceCell<Vec<Given<ExileCast>>>,
    alternatives: std::cell::OnceCell<Vec<Given<SpellAlternative>>>,
    /// What applies additional costs to spells (CR 118.8, `cost_addition_sources`), found when a spell is first judged.
    imposing: std::cell::OnceCell<Vec<ObjectId>>,
    /// Whether the player has a rule for paying spells' mana costs (`has_mana_cost_spend_rules`): false in nearly every game.
    mana_cost_rules: bool,
}

impl<'a> Offer<'a> {
    fn available(&self) -> &Available {
        self.available.get_or_init(|| available(self.cx, self.player))
    }

    /// Whether the additional costs static abilities apply (CR 118.8) to `card` cast as `face` could be paid
    /// (`imposed_payable`), read on the spell it would be: the face cast, or the face-down spell (CR 709.3, 716.4, 708.4).
    fn imposed_payable(&self, card: ObjectId, face: &'static CardDef) -> bool {
        let cx = self.cx;
        let sources = self.imposing.get_or_init(|| cost_addition_sources(cx));
        if sources.is_empty() {
            return true;
        }
        let paid = Some(CostFor::Spell);
        if std::ptr::eq(face, cx.card(cx.s().obj(card).card)) {
            imposed_payable(cx, sources, cx, self.player, Costed::Spell(card), paid, true)
        } else {
            imposed_payable(cx, sources, &AsFace { cx, spell: card, face: cx.card_id(face) }, self.player, Costed::Spell(card), paid, true)
        }
    }

    fn granted(&self) -> &[Given<GrantedWay>] {
        self.granted.get_or_init(|| granted_ways_of(self.cx.cards(), self.cx.s(), &self.cx.g.log))
    }

    fn exile_casts(&self) -> &[Given<ExileCast>] {
        self.exile_casts.get_or_init(|| exile_casts_of(self.cx.cards(), self.cx.s(), &self.cx.g.log))
    }

    fn alternatives(&self, card: ObjectId, face: &'static CardDef, whole: bool) -> Vec<Given<SpellAlternative>> {
        let all = self.alternatives.get_or_init(|| spell_alternatives_of(self.cx.cards(), self.cx.s(), &self.cx.g.log));
        if all.is_empty() {
            return Vec::new();
        }
        let spell = spell_chars(self.cx, card, (!whole).then(|| self.cx.card_id(face)));
        alternatives_for(self.cx, self.cx.cards(), all, self.player, card, face, whole, spell)
    }

    /// Whether an alternative cost another object gives lets a spell cast for it be cast as though it had flash (Primal
    /// Prayers): a card that could not be cast on the instant-speed pass may be, for it.
    fn may_flash(&self) -> bool {
        self.alternatives.get_or_init(|| spell_alternatives_of(self.cx.cards(), self.cx.s(), &self.cx.g.log)).iter().any(|a| a.what.flash)
    }

    fn speed(&'a self, card: ObjectId) -> Speed<'a> {
        Speed { cx: self.cx, card, player: self.player }
    }

    fn asker(&self, card: ObjectId) -> Asker {
        Asker { instance: None, source: card, controller: self.player, by: None, spell: true }
    }

    /// Offers casting `face` of `card` (`way` its way number) by `route`, for `base` mana, with `paid_by`'s cost paid
    /// instead of the mana cost where there is one, whatever it costs, with how payable it looks (advice, CR 601.2g-h): what
    /// the route adds is owed with it (CR 118.8), and the cost changes apply to it (CR 601.2f). `prior`: whether its costs
    /// other than the total look payable.
    #[allow(clippy::too_many_arguments)]
    fn offer(&self, card: ObjectId, face: &'static CardDef, way: u8, route: &Route, base: ManaCost, paid_by: Option<&Given<SpellAlternative>>, prior: bool, options: &mut Vec<ActionOption>) {
        let (cx, player) = (self.cx, self.player);
        // The permanents its additional costs tap are kept for them out of what pays its mana (`Claim`): the card's own and what
        // the permission adds (CR 118.8).
        let own_additional = face.additional_cost.unwrap_or(Cost::NONE);
        let claims = claims_of(&[&own_additional, &route.additional], card, None);
        let claimed = if claims.is_empty() { None } else { self.available().claiming(cx, player, &claims, spell_may_tap(cx, self.available(), player, card, face)) };
        let a = claimed.as_ref().unwrap_or_else(|| self.available());
        // A waterbend cost the route names instead of the mana cost (CR 701.67a-b, 118.9): an untapped artifact or creature may
        // be tapped for each generic mana of it, and for no other mana (CR 701.67b).
        let bending;
        let a = if route.terms.waterbend {
            bending = a.tapping(cx, player, TapFor::bending(base.generic));
            &bending
        } else {
            a
        };
        // What the permission adds is part of the total before the cost changes apply, as the cast adds it (CR 118.8, 601.2f).
        // The share of the total that is the face's mana cost, where it is cast for it - no alternative cost another object
        // gives, none the permission names, no bestow or overload (CR 118.9) - for a rule of the caster's that reaches only it
        // (CR 609.4b).
        let pays_mana_cost = paid_by.is_none() && !route.imposes() && !route.terms.waterbend && !matches!(way, WAY_BESTOW | WAY_OVERLOAD);
        let share = if pays_mana_cost && self.mana_cost_rules { mana_cost_share_judged(cx, player, card, face, &face.cost) } else { NO_SHARE };
        let mut base = base;
        base.generic += u32::from(route.terms.more);
        let base = base.plus(&route.additional.mana);
        // The costs of this cast beside the card's own that may take a permanent (`spell_takes`): what the permission adds
        // (Exploration Broodship's land), an alternative cost another object gives (web-slinging's creature returned).
        let taking = || takes_a_permanent(&route.additional) || paid_by.is_some_and(|alt| takes_a_permanent(&alt.what.cost.cost()));
        let covered = |targets: &[Target], earlier: &Earlier| {
            // The permission that casts it says what mana may pay it (CR 609.4b).
            (if route.terms.harmonize {
                // Harmonize (CR 702.180a): covered too once some untapped creature is tapped for its power, as a harmonize way of
                // the card's own is.
                let harmonize = Cost { tap_to_reduce: true, ..Cost::NONE };
                way_covered(cx, a, player, card, face, &Cost { mana: base, exile_from_graveyard: route.additional.exile_from_graveyard, ..harmonize }, &harmonize, route.any_mana(), targets, earlier, &taking)
            } else {
                least_cost(cx, a, player, card, face, base, share, targets, earlier, &taking, &mut |least| {
                    covers_total(cx, a, player, card, face, least, route.additional.exile_from_graveyard, route.any_mana(), share, route.terms.x_is_mana_value && !route.life(), earlier.x, &taking)
                })
            }) && added_life_payable(cx, a, player, card, face, targets, earlier, &taking)
        };
        let mut option = ActionOption { granted_by: route.by, paid_by: paid_by.map(|alt| alt.grant), ..ActionOption::on(ActionKind::CastSpell, card, way) };
        // The cost of the card's own "you may cast this spell as though it had flash if you pay {2} more" (CR 601.2b), owed where
        // that permission is all that lets it be cast now: judged for the cast offered (an alternative cost may give flash).
        let owed = way == 0 && flash_cost_needed(cx, face, card, player) && !paid_by.is_some_and(|alt| alt.what.flash) && !as_though_flash(cx, card, None);
        if offer_costed(cx, a, &self.asker(card), face, base.x, owed, prior, &mut option, covered) {
            options.push(option);
        }
    }

    /// Offers casting `face` of `card` by `route` for its mana cost (or what the route names instead), and for each
    /// alternative cost another object gives (CR 118.9) where the route names none, each at its speed: the face's own, or
    /// "as though it had flash" where an alternative cost cast says so (Primal Prayers).
    ///
    /// `instant` is `None` where whether a permission lets it be cast as though it had flash is not yet judged on the spell
    /// (`Speed::of_judged`), on the instant-speed pass: offered as though it had not, and asked for (`ask`) only where it could
    /// then be offered more - where some cast at instant speed could be paid - since a judgment puts the card on the stack
    /// for the moment (`SpellsAsCast`).
    #[allow(clippy::too_many_arguments)]
    fn offer_costs(&self, card: ObjectId, face: &'static CardDef, way: u8, route: &Route, instant: Option<bool>, prior: bool, ask: impl Fn(), options: &mut Vec<ActionOption>) {
        let Some(instant) = instant else {
            let mut would = Vec::new();
            self.offer_costs_at(card, face, way, route, true, prior, &mut would);
            if !would.is_empty() {
                ask();
                self.offer_costs_at(card, face, way, route, false, prior, options);
            }
            return;
        };
        self.offer_costs_at(card, face, way, route, instant, prior, options);
    }

    /// `offer_costs` at a known speed.
    fn offer_costs_at(&self, card: ObjectId, face: &'static CardDef, way: u8, route: &Route, instant: bool, prior: bool, options: &mut Vec<ActionOption>) {
        // What a permission adds is owed with the mana cost (CR 118.8): it is part of how payable the cast looks.
        if instant == self.instants
            && let Some(base) = route.base(face)
        {
            let owed = prior && route.owed_payable(self.cx, card, self.player);
            self.offer(card, face, way, route, base, None, owed, options);
        }
        if route.imposes() {
            return;
        }
        for alternative in self.alternatives(card, face, way == 0) {
            let flash = alternative.what.flash && !route.terms.sorcery_speed;
            let cost = alternative.what.cost.cost();
            if (instant || flash) == self.instants {
                let parts = prior && can_pay_cast_parts(self.cx, card, self.player, &cost, &route.additional);
                self.offer(card, face, way, route, cost.mana, Some(&alternative), parts, options);
            }
        }
    }

    /// Offers the card's own alternative ways (CR 118.9) that `open` lets it be cast by from here, by `route`: those naming
    /// this zone of its owner's (flashback from a graveyard, evoke from a hand), or, by a permission to cast it from elsewhere,
    /// those that name no zone (Force of Will's, web-slinging, sneak; not warp, CR 702.185a).
    fn offer_ways(&self, card: ObjectId, def: &'static CardDef, route: &Route, open: impl Fn(&WayDef) -> bool, options: &mut Vec<ActionOption>) {
        let (cx, player) = (self.cx, self.player);
        // Asked only of a way that is open and goes at the card's speed.
        let speed = std::cell::OnceCell::new();
        let instant = || *speed.get_or_init(|| self.speed(card).whole(def) && !route.terms.sorcery_speed);
        let asker = self.asker(card);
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
            let on_instants = if way.instant_speed {
                !route.terms.sorcery_speed
            } else if face_down {
                self.speed(card).face(face) && !route.terms.sorcery_speed
            } else {
                instant()
            };
            if on_instants != self.instants || (way.instant_speed && route.terms.sorcery_speed) {
                continue;
            }
            if way.condition.is_some_and(|condition| !condition(cx, &asker)) {
                continue;
            }
            // An additional cost is owed with every way of casting it (CR 118.8, 601.2f): part of how payable it looks.
            let prior = can_pay_cast_parts(cx, card, player, &way.cost, &route.additional) && extra_payable(cx, card, player, face) && self.imposed_payable(card, face);
            let mut cost = add_extra_totals(way.cost, route.additional);
            cost.mana.generic += u32::from(route.terms.more);
            // The permanents the way taps are kept for it out of what pays its mana (Sephara's fliers, `Claim`).
            let claims = claims_of(&[&way.cost, &route.additional], card, None);
            let claimed = if claims.is_empty() { None } else { self.available().claiming(cx, player, &claims, spell_may_tap(cx, self.available(), player, card, face)) };
            // The way's cost and what the permission adds may take a permanent (emerge's sacrifice, `spell_takes`): each read
            // on its own, since their total keeps no permanents (`add_extra_totals`).
            let taking = || takes_a_permanent(&way.cost) || takes_a_permanent(&route.additional);
            let a = claimed.as_ref().unwrap_or_else(|| self.available());
            let covered = |targets: &[Target], earlier: &Earlier| {
                way_covered(cx, a, player, card, face, &cost, &way.cost, route.any_mana(), targets, earlier, &taking) && added_life_payable(cx, a, player, card, face, targets, earlier, &taking)
            };
            let mut option = ActionOption { granted_by: route.by, ..ActionOption::on(ActionKind::CastSpell, card, (n + 1) as u8) };
            if offer_costed(cx, a, &asker, face, cost.mana.x, false, prior, &mut option, covered) {
                options.push(option);
            }
        }
    }

    /// The casts a permission (`route`) lets be made of `card` from where it is (CR 601.3): the card itself and each face of
    /// it the permission allows, for the mana cost or an alternative cost (CR 118.9), and the card's own alternative ways that
    /// `ways` opens. What the permission names instead is the one alternative cost (CR 118.9a).
    fn by_route(&self, card: ObjectId, def: &'static CardDef, route: &Route, ways: impl Fn(&WayDef) -> bool, options: &mut Vec<ActionOption>) {
        let (cx, player) = (self.cx, self.player);
        let land = def.is(CardType::Land);
        let speed = self.speed(card);
        let mut whole_allowed = false;
        for (way, face) in faces_to_cast(def) {
            // A land card is played, never cast (CR 305.1, 305.9); an aftermath half only from a graveyard by its own say-so
            // (CR 702.127a).
            if (way == 0 && land) || face.aftermath {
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
            // Life equal to the face's own mana value (CR 118.9, 119.4), and the additional costs: how payable it looks.
            let prior = !(route.life() && !can_pay_other(cx, card, player, &life_for_mana_value(face)))
                && extra_payable(cx, card, player, face)
                && self.imposed_payable(card, face);
            let instant = if route.terms.sorcery_speed { Some(false) } else { speed.of_judged(def, way, face) };
            self.offer_costs(card, face, way, route, instant, prior, || speed.ask(way, face), options);
        }
        // A way that casts the card face down is allowed by what the permission allows of the face-down spell (CR 601.3e,
        // 708.4), judged as it is offered; every other way by what it allows of the card.
        if !route.imposes() && route.kind != RouteKind::Prepared {
            self.offer_ways(card, def, route, |way| (whole_allowed || way.kind.face_down()) && ways(way), options);
            if whole_allowed {
                self.overload(card, def, route, options);
            }
        }
        self.bestow(card, def, route, options);
    }

    /// Every cast `player` may begin of `card` in `zone` on this pass: by the rules from their hand, by the card's own ways
    /// from where it is, by each permission to cast it from there, and by each way a permanent gives.
    fn card(&self, card: ObjectId, zone: Zone, options: &mut Vec<ActionOption>) {
        let (cx, player) = (self.cx, self.player);
        // A card exiled face down is judged as the spell it would be (CR 406.3a-b).
        let _face_up = layers::judged_face_up(cx.s(), card);
        let def = cx.card(cx.s().obj(card).card);
        if !def.can_be_cast() {
            return;
        }
        if !cast_only_if_met(cx, def, &self.asker(card)) {
            return;
        }
        let own = zone.player == player || (zone.is(ZoneKind::Command) && cx.s().obj(card).owner == player);
        match zone.kind() {
            ZoneKind::Hand if own => {
                // From the hand, the card and its faces for their costs and the ways that name the hand (CR 601.3).
                self.by_route(card, def, &Route::RULES, |way| way.from == ZoneKind::Hand, options);
                self.fused(card, def, options);
            }
            ZoneKind::Command if own && cx.s().obj(card).commander_id.is_some() => {
                self.by_route(card, def, &Route::RULES, |way| way.from == ZoneKind::Hand && !way.only_from, options);
            }
            ZoneKind::Graveyard if own => {
                // From the graveyard by the card's own ways that name it (flashback, CR 702.34a), an aftermath half (CR
                // 702.127a), bestow where it may be cast from there.
                self.offer_ways(card, def, &Route::RULES, |way| way.from == ZoneKind::Graveyard, options);
                self.aftermath(card, def, options);
                if def.bestow_from_graveyard {
                    self.bestow(card, def, &Route::RULES, options);
                }
            }
            _ => {}
        }
        for route in self.routes(card, zone, def) {
            judging_cast(cx, card, route.by, player, || self.by_route(card, def, &route, |way| way.from == ZoneKind::Hand && !way.only_from, options));
        }
        if own && matches!(zone.kind(), ZoneKind::Graveyard | ZoneKind::Hand | ZoneKind::Sideboard) {
            self.granted_ways(card, def, zone, options);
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
                if cx.chars(card).has(Keyword::CastFromYourGraveyard) {
                    routes.push(Route::RULES);
                }
                routes.extend(self.graveyard.iter().map(|&by| Route::permission(Some(by), PlayGrant::CAST)));
                // Retrace (CR 702.81a), printed or given: a permission of the card's own, for a land card discarded, which is
                // owed with the cast whatever the hand holds: how payable it looks (`Route::owed_payable`).
                if !def.is(CardType::Land)
                    && cx.chars(card).has(Keyword::Retrace)
                    && (self.speed(card).whole(def) == self.instants || (self.instants && self.may_flash()))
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
                    routes.push(Route { by: Some(way.grant), additional: way.what.additional, allows: Allows::Way(way.asker(), way.what), ..Route::RULES });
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
    /// has no targets (CR 702.96b), so it is offered whether or not there is anything to target.
    fn overload(&self, card: ObjectId, def: &'static CardDef, route: &Route, options: &mut Vec<ActionOption>) {
        let Some(overload) = def.overload else { return };
        let (cx, player) = (self.cx, self.player);
        let instant = self.speed(card).whole(def) && !route.terms.sorcery_speed;
        if instant != self.instants {
            return;
        }
        let prior = extra_payable(cx, card, player, def) && route.owed_payable(cx, card, player) && self.imposed_payable(card, def);
        self.offer(card, def, WAY_OVERLOAD, route, overload, None, prior, options);
    }

    /// Fuse (CR 702.102a): a split card with fuse in its owner's hand cast as both halves at once, the fused split spell -
    /// the card itself, with its combined characteristics (CR 702.102b, 709.4) - for its combined mana cost (CR 702.102c) or
    /// an alternative cost another object gives (the ruling: Omniscience casts it fused for nothing), at the card's speed.
    /// Only by the rules from a hand: a permission to cast it from elsewhere casts one half (the ruling).
    fn fused(&self, card: ObjectId, def: &'static CardDef, options: &mut Vec<ActionOption>) {
        if !def.fuse || !def.split.is_some_and(|(left, right)| left.spell.is_some() && right.spell.is_some()) {
            return;
        }
        let instant = self.speed(card).whole(def);
        self.offer_costs_at(card, def, WAY_FUSED, &Route::RULES, instant, true, options);
    }

    /// Bestow (CR 702.103a): an alternative cost of the card's own (CR 118.9), by which it is cast as the Aura it becomes
    /// (CR 702.103b), which needs a creature to enchant (CR 601.2c), at the Aura's speed. Any permission (`route`) to cast
    /// the card from where it is lets it be cast bestowed (CR 601.3, 118.9: Muldrotha, the Gravetide's ruling, "you can cast
    /// a card with bestow as an enchantment spell"), where it allows the Aura spell the card would be - judged on that spell,
    /// an enchantment and no creature (CR 601.3e, 702.103b) - and names no alternative cost of its own (CR 118.9a); what the
    /// permission adds is owed with it (CR 118.8).
    fn bestow(&self, card: ObjectId, def: &'static CardDef, route: &Route, options: &mut Vec<ActionOption>) {
        let Some(bestow) = def.bestow else { return };
        if route.kind != RouteKind::Permission || route.imposes() || route.terms.adventure_only {
            return;
        }
        let (cx, player) = (self.cx, self.player);
        let instant = self.speed(card).face(bestow) && !route.terms.sorcery_speed;
        if instant != self.instants {
            return;
        }
        if !matches!(route.allows, Allows::Any) && !route.allows.face(&AsFace { cx, spell: card, face: cx.card_id(bestow) }, card, player) {
            return;
        }
        let prior = extra_payable(cx, card, player, bestow) && route.owed_payable(cx, card, player) && self.imposed_payable(card, bestow);
        // The Aura's target is announced with it, and the total cost follows from it (CR 601.2c, 601.2f): judged for each.
        self.offer(card, bestow, WAY_BESTOW, route, def.bestow_cost, None, prior, options);
    }

    /// A split card's aftermath half (CR 702.127a): from its owner's graveyard, by the card's own say-so, at its own speed.
    fn aftermath(&self, card: ObjectId, def: &'static CardDef, options: &mut Vec<ActionOption>) {
        let Some((left, right)) = def.split else { return };
        for (way, half) in [(WAY_SPLIT_LEFT, left), (WAY_SPLIT_RIGHT, right)] {
            if half.aftermath {
                let instant = self.speed(card).face(half);
                self.offer_costs_at(card, half, way, &Route::RULES, instant, true, options);
            }
        }
    }

    /// The ways a permanent gives a card in its owner's graveyard or hand to be cast that are its cost as well (CR 604,
    /// 118.9: Underworld Breach's escape, mayhem, Iroh's flashback): each judged on the face that would be cast, the only
    /// spell it would be on the stack (CR 709.3, 716.4, 712.6a), so a Room's door is chosen here and a restriction on the
    /// spell ("mana value 3 or less") reads that door's characteristics. A way that is a permission is a route.
    fn granted_ways(&self, card: ObjectId, def: &'static CardDef, zone: Zone, options: &mut Vec<ActionOption>) {
        let (cx, player) = (self.cx, self.player);
        let ways = self.granted();
        // A permission is offered by its route (CR 601.3), not here.
        let open = |w: &Given<GrantedWay>| !w.what.permission;
        if !ways.iter().any(|w| open(w) && w.what.from == zone.kind()) {
            return;
        }
        let land = def.is(CardType::Land);
        let speed = self.speed(card);
        for (way_number, face) in faces_to_cast(def).filter(|&(w, _)| !(land && w == 0)) {
            let view = (way_number != 0).then(|| AsFace { cx, spell: card, face: cx.card_id(face) });
            let q: &dyn Query = match &view {
                Some(view) => view,
                None => cx,
            };
            for way in ways {
                if !open(way) || way.what.from != zone.kind() {
                    continue;
                }
                // Flashback a permanent gives: only if the resulting spell is an instant or sorcery spell (CR 702.34a).
                if way.what.flashback && !instant_or_sorcery(face) {
                    continue;
                }
                // The spell it would be is the one this way casts: its speed and its total cost read it.
                judging_cast(cx, card, Some(way.grant), player, || {
                    // A way for any time an instant could be cast (sneak, CR 702.190a) is offered then, whatever the card is;
                    // the card's own "as though it had flash if you pay {2} more" goes with the instants, its cost owed below
                    // (CR 601.2b).
                    let at_its_speed = || (speed.of(def, way_number, face) || way_number == 0 && pays_for_flash(def)) == self.instants;
                    if !(if way.what.instant_speed { self.instants } else { at_its_speed() }) {
                        return;
                    }
                    let Some(cost) = usable_cost(way.what, q, &way.asker(), card, player) else { return };
                    let prior = can_pay_other(cx, card, player, &cost) && extra_payable(cx, card, player, face) && self.imposed_payable(card, face);
                    let a = self.available();
                    // The way's cost may take a permanent (Scotty, Miracle Worker's returned ones, `spell_takes`).
                    let taking = || takes_a_permanent(&cost);
                    let covered = |targets: &[Target], earlier: &Earlier| {
                        least_cost(cx, a, player, card, face, cost.mana, NO_SHARE, targets, earlier, &taking, &mut |least| covers_total(cx, a, player, card, face, least, cost.exile_from_graveyard, AnyMana::No, NO_SHARE, false, earlier.x, &taking))
                            && added_life_payable(cx, a, player, card, face, targets, earlier, &taking)
                    };
                    let mut option = ActionOption { granted_by: Some(way.grant), ..ActionOption::on(ActionKind::CastSpell, card, way_number) };
                    // The card's own "as though it had flash if you pay {2} more" owes its cost here as by the card's own ways
                    // (CR 601.2b): escape (Underworld Breach) lets it be cast from the graveyard, not at instant speed; a way
                    // for any time an instant could be cast (sneak) is a permission of its own.
                    let owed = way_number == 0 && !way.what.instant_speed && flash_cost_needed(cx, face, card, player) && !as_though_flash(cx, card, None);
                    if offer_costed(cx, a, &self.asker(card), face, cost.mana.x, owed, prior, &mut option, covered) {
                        options.push(option);
                    }
                });
            }
        }
    }
}

/// The casts `player` may begin on this pass (`instants`: the instant-speed one or the sorcery-speed one): from their hand,
/// their graveyard, any player's exile and the top of their library, each by everything that lets it be cast from there
/// (CR 601.3), every permission an option of its own.
/// A cast a static ability forbids for the qualities of its spell is left out after (`casts_forbidden_on_the_stack`).
pub(crate) fn castable_ways(cx: &Cx, player: PlayerId, available: &std::cell::OnceCell<Available>, instants: bool, options: &mut Vec<ActionOption>) {
    let barred = cast_barred(cx, player);
    if barred.everywhere(cx.s()) {
        return;
    }
    let offer = Offer {
        cx,
        player,
        instants,
        available,
        graveyard: graveyard_play(cx, player, true),
        granted: std::cell::OnceCell::new(),
        exile_casts: std::cell::OnceCell::new(),
        alternatives: std::cell::OnceCell::new(),
        imposing: std::cell::OnceCell::new(),
        mana_cost_rules: has_mana_cost_spend_rules(cx.s(), player),
    };
    for zone in cast_zones(cx, player, barred) {
        for &card in cx.s().zone(zone) {
            if zone.is(ZoneKind::Command) && (cx.s().obj(card).owner != player || !cx.s().obj(card).commander) {
                continue;
            }
            judging_cast(cx, card, None, player, || offer.card(card, zone, options));
        }
    }
    // The cards outside the game a way a permanent gives reaches (CR 400.11b, 604.1).
    if !barred.contains(Zone::sideboard(player)) {
        for card in outside_reached(cx, player) {
            judging_cast(cx, card, None, player, || offer.card(card, Zone::sideboard(player), options));
        }
    }
    // The top card of the library, for a player a permanent or a resolved effect lets cast spells from there (CR 601.3): for
    // life rather than its mana cost (Bolas's Citadel, Gwenom, Remorseless, CR 118.9), or for its costs (Mystic Forge, Case
    // of the Locked Hothouse), each its own.
    if let Some(top) = library_top_castable(cx, player, barred) {
        let mut routes = Vec::new();
        each_play_rule_named(cx, cx.cards(), player, false, |source, ability, rule| {
            let by = Some(Grant { object: source, ability });
            match rule {
                PlayRule::LibraryTop => routes.push(Route::permission(by, PlayGrant { life_for_mana_value: true, ..PlayGrant::CAST })),
                PlayRule::LibraryTopSpells(f, _) => {
                    let asker = play_rule_asker(cx, cx.cards(), player, Grant { object: source, ability });
                    routes.push(Route { by, allows: Allows::Top(asker, *f), ..Route::RULES })
                }
                _ => {}
            }
        });
        if !routes.is_empty() {
            let def = cx.card(cx.s().obj(top).card);
            if def.can_be_cast() && cast_only_if_met(cx, def, &offer.asker(top)) {
                for route in &routes {
                    judging_cast(cx, top, route.by, player, || offer.by_route(top, def, route, |way| way.from == ZoneKind::Hand && !way.only_from, options));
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

/// What a cast is made by, as `act` reads it back from the action's `Grant` (`ActionOption::granted_by`): a permission's
/// route, or a way a permanent gives that is the cast's cost (escape, mayhem, Iroh's flashback). `None` where the grant names
/// nothing that lets the card be cast now.
pub(crate) enum Through {
    Route(Route),
    Way(Given<GrantedWay>),
}

pub(crate) fn through(q: &dyn Query, cards: &CardTable, player: PlayerId, card: ObjectId, by: Option<Grant>) -> Option<Through> {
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
        return Some(Through::Route(Route { kind, ..Route::RULES }));
    };
    if g.ability.is_retrace() {
        return Some(Through::Route(Route::retrace(card, g.ability.card)));
    }
    if let Some(way) = named_way(q, cards, g, player) {
        return Some(if way.what.permission {
            Through::Route(Route { by, additional: way.what.additional, allows: Allows::Way(way.asker(), way.what), ..Route::RULES })
        } else {
            Through::Way(way)
        });
    }
    if let Some(c) = named_exile_cast(q, cards, g) {
        return Some(Through::Route(Route::exile_cast(&c)));
    }
    if let Some(rule) = play_rule_at(cards, g.ability) {
        let asker = play_rule_asker(q, cards, player, g);
        return match rule {
            PlayRule::LibraryTop => Some(Through::Route(Route::permission(by, PlayGrant { life_for_mana_value: true, ..PlayGrant::CAST }))),
            PlayRule::LibraryTopSpells(f, _) => Some(Through::Route(Route { by, allows: Allows::Top(asker, *f), ..Route::RULES })),
            _ => None,
        };
    }
    if let Some(p) = s.permissions.iter().find(|p| p.player == player && p.by == g && s.permission_covers(p, card)) {
        return Some(Through::Route(Route::permission(by, p.grant)));
    }
    s.effects
        .iter()
        .any(|e| matches!(e.kind, EffectKind::PlayFromGraveyard | EffectKind::CastFromGraveyard) && e.source == g.object && e.controller == player)
        .then_some(Through::Route(Route::permission(by, PlayGrant::CAST)))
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
    let ways = cast_ways_where_it_is(cx, card, player);
    if ways.is_empty() {
        return ways;
    }
    let forbidders = static_rules::spell_bans(cx, player);
    let mut kept = Vec::with_capacity(ways.len());
    for way in ways {
        let face = cast_face_id(cx, card, way.way);
        if (forbidders.is_empty() || !forbidden_as_cast(cx, &forbidders, card, face, None, player, x)) && targets_as_cast(cx, card, way.way, player) {
            kept.push(way);
        }
    }
    kept
}

/// The card's own ways that cast it face down (morph, megamorph, disguise: CR 702.37c, 702.168b), each a way of its own for an
/// effect that has it cast for its costs (an alternative cost, so none for one that names another, CR 118.9a). It is the
/// face-down spell and not the card (CR 601.3e, 708.4) that is judged - by a static ability that forbids it (CR 601.3), by
/// what the effect says of the spell (`Game::chars_as_cast`), by its mana value, 0 - so a land card is cast this way though it
/// never is as itself (CR 305.1), and a card the effect or a ban refuses may be.
fn face_down_ways_during_resolution(cx: &mut Cx, card: ObjectId, player: PlayerId) -> Vec<CastWay> {
    let whole = cx.card(cx.s().obj(card).card);
    let mut ways = Vec::new();
    for n in 1..=whole.ways.len() as u8 {
        let Some(face) = face_down_values_of(whole, n) else { continue };
        if !castable_from_where_it_is(cx, card, player) {
            continue;
        }
        let face = cx.card_id(face);
        let forbidders = static_rules::spell_bans(cx, player);
        // The face-down spell has no mana cost, so no X (CR 708.2, 702.37c).
        if forbidders.is_empty() || !forbidden_as_cast(cx, &forbidders, card, Some(face), None, player, false) {
            ways.push(CastWay { way: n, face, mana_value: 0 });
        }
    }
    ways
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

/// Whether `face` of `card` has the modes and targets a cast as an effect resolves needs (CR 601.2b-c), judged where the card is
/// (`layers::can_target`), and what its text says of when it may be cast is met.
fn castable_where_it_is(cx: &Cx, asker: &Asker, face: &'static CardDef) -> bool {
    cast_only_if_met(cx, face, asker)
        && match face.modal {
            Some(modal) => modes_possible(cx, asker, modal),
            None => slots_satisfiable(cx, asker, cx.cards().spell_targets_of(face)),
        }
}

/// The ways the overload and bestow costs of `card` open beside `ways`, the ones it has without them, to an effect that has it
/// cast for its own costs (alternative costs, so none for an effect that names another, CR 118.9a). Overloaded it is the card
/// itself with no target (CR 702.96b), so way 0 is open where only its targets kept it out, and its costs are chosen as it is
/// cast (`cost_choices`). Bestowed it is another spell, the Aura (CR 702.103b), so it is a way of its own, judged as that spell
/// (CR 601.3e). `x` as `cast_ways_during_resolution` has it.
fn overload_and_bestow_ways(cx: &mut Cx, card: ObjectId, player: PlayerId, x: bool, ways: &mut Vec<CastWay>) {
    let (printed, whole) = (cx.s().obj(card).card, cx.card(cx.s().obj(card).card));
    let overload = whole.overload.is_some() && !ways.iter().any(|w| w.way == 0);
    if !overload && whole.bestow.is_none() || !castable_from_where_it_is(cx, card, player) {
        return;
    }
    let asker = Asker { instance: None, source: card, controller: player, by: None, spell: true };
    let mut open = Vec::new();
    {
        // A card exiled face down is judged as the spell it would be (CR 406.3a-b).
        let _face_up = layers::judged_face_up(cx.s(), card);
        if overload && cast_only_if_met(cx, whole, &asker) {
            open.push((WAY_OVERLOAD, CastWay { way: 0, face: printed, mana_value: cx.mana_value(card) }));
        }
        if let Some(aura) = whole.bestow.filter(|aura| castable_where_it_is(cx, &asker, aura)) {
            open.push((WAY_BESTOW, CastWay { way: WAY_BESTOW, face: cx.card_id(aura), mana_value: aura.cost.mana_value() }));
        }
    }
    let forbidders = static_rules::spell_bans(cx, player);
    for (cast, way) in open {
        let face = cast_face_id(cx, card, cast);
        if (forbidders.is_empty() || !forbidden_as_cast(cx, &forbidders, card, face, None, player, x)) && targets_as_cast(cx, card, cast, player) {
            ways.push(way);
        }
    }
}

/// `cast_ways_during_resolution` judged where the card is (`layers::can_target`), but for what static abilities forbid.
fn cast_ways_where_it_is(cx: &Cx, card: ObjectId, player: PlayerId) -> Vec<CastWay> {
    if !castable_from_where_it_is(cx, card, player) {
        return Vec::new();
    }
    let obj = cx.s().obj(card);
    // A card exiled face down is judged as the spell it would be (CR 406.3a-b).
    let _face_up = layers::judged_face_up(cx.s(), card);
    let def = cx.card(obj.card);
    let asker = Asker { instance: None, source: card, controller: player, by: None, spell: true };
    let castable = |face: &'static CardDef| castable_where_it_is(cx, &asker, face);
    let mut ways = Vec::new();
    if let Some((left, right)) = def.split {
        for (way, half) in [(WAY_SPLIT_LEFT, left), (WAY_SPLIT_RIGHT, right)] {
            if (!half.aftermath || obj.zone.is(ZoneKind::Graveyard)) && castable(half) {
                ways.push(CastWay { way, face: cx.card_id(half), mana_value: half.cost.mana_value() });
            }
        }
        if def.fuse && obj.zone == Zone::hand(obj.owner) && obj.owner == player && castable(def) {
            ways.push(CastWay { way: WAY_FUSED, face: obj.card, mana_value: def.cost.mana_value() });
        }
        return ways;
    }
    if !def.is(CardType::Land) && castable(def) {
        ways.push(CastWay { way: 0, face: obj.card, mana_value: cx.mana_value(card) });
    }
    // Its other faces, as a cast with priority offers them (`faces_to_cast`): an Adventure, an Omen, a modal double-faced
    // card's back face and a prototype card's prototyped face, each judged alone (CR 716.3a, 721.3, 712.6a, 719.3a) with its
    // own mana value - the prototyped spell's is its prototype's (CR 719.3b). Casting prototyped is no alternative cost, so
    // an effect that casts the card "without paying its mana cost" may cast it either way (the ruling).
    for (way, face) in faces_to_cast(def).filter(|&(way, _)| way != 0) {
        if castable(face) {
            ways.push(CastWay { way, face: cx.card_id(face), mana_value: face.cost.mana_value() });
        }
    }
    ways
}

/// What gives the cost a cast during a resolution is made for (`cost_choices`).
#[derive(Clone, Copy)]
pub(super) enum CostFrom {
    /// The card: its mana cost, or an alternative cost it has.
    Card,
    /// Another object, an alternative cost for the spells a player casts (CR 118.9: Jodah's, Primal Prayers').
    Alternative(Given<SpellAlternative>),
    /// A permanent, a way it gives the cards in a hand to be cast (CR 400.7g: the warp Tannuk, Steadfast Second gives).
    Way(Given<GrantedWay>),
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

/// The ways permanents give `card`, in `player`'s hand, whose cost is open to an effect that has `player` cast it as `face`, its
/// way `way`, as it resolves, with that cost: those given to cards in a hand that are no permission (`GrantedWay::permission`),
/// as `way_open_during_resolution` has the card's own. Warp given to a card works as one it has (CR 702.185a, 400.7g). A way
/// given to cards in a graveyard (Underworld Breach's escape, Lier's flashback) is a permission to cast them from there. Each
/// whatever its cost, but for a cast the effect requires (`required`), which only one whose other parts could be paid is.
fn given_ways_during_resolution(cx: &Cx, card: ObjectId, player: PlayerId, way: u8, required: bool) -> Vec<(Given<GrantedWay>, Cost)> {
    if cx.s().obj(card).zone != Zone::hand(player) {
        return Vec::new();
    }
    let whole = cx.card(cx.s().obj(card).card);
    let Some((_, face)) = faces_to_cast(whole).find(|&(w, _)| w == way) else { return Vec::new() };
    granted_ways_of(cx.cards(), cx.s(), &cx.g.log)
        .into_iter()
        .filter(|w| w.what.from == ZoneKind::Hand && !w.what.permission && !w.what.instant_speed)
        .filter_map(|w| granted_way_cost(cx, &w, card, cx.card_id(face), way, player).map(|cost| (w, cost)))
        .filter(|(_, cost)| (!required || can_pay_other(cx, card, player, cost)) && !x_only_zero(face.x_cant_be_zero, face.cost.x, cost.mana.x))
        .collect()
}

/// The costs `card` may be cast for as `player` casts it as an effect resolves its way `way` paying its costs (CR 601.2b,
/// 118.9): its mana cost, where the face has one and it may be cast as itself; a way of the card's own that is open then
/// (`way_open_during_resolution`); a way a permanent gives it (`given_ways_during_resolution`); an alternative cost another
/// object gives (Jodah's). Each with its label, the way it casts the card by and what gives the cost, whatever that cost is: one
/// that can't be paid is tried and taken back (CR 734.1). Where the effect requires the cast (`CastTerms::if_able`), only those
/// `player` could pay for (CR 608.2g, 601.2f-h): the caster must pick one the cast can be made for.
pub(super) fn cost_choices(cx: &mut Cx, card: ObjectId, player: PlayerId, way: u8, terms: CastTerms) -> Vec<(Label, u8, CostFrom)> {
    let whole = cx.card(cx.s().obj(card).card);
    let face = cast_face(whole, way);
    // Cast face down by a way of its own, that way's is the one alternative cost of the cast (CR 118.9a, 702.37c, 702.168b).
    let face_down = face_down_values_of(whole, way).is_some();
    // So is the bestow cost of one cast bestowed (CR 702.103a).
    if way == WAY_BESTOW {
        let open = !terms.if_able || could_pay_cast(cx, card, player, face, way, None, whole.bestow_cost, false, terms, false);
        return if open { vec![(Label::Bestow(cx.cards().current(cx.s().obj(card))), way, CostFrom::Card)] } else { Vec::new() };
    }
    // Only its overload cost casts the card where it has no legal target (CR 702.96b, 601.2c).
    let targeted = way != 0 || whole.overload.is_none() || {
        let there = {
            let _face_up = layers::judged_face_up(cx.s(), card);
            castable_where_it_is(cx, &Asker { instance: None, source: card, controller: player, by: None, spell: true }, whole)
        };
        there && targets_as_cast(cx, card, 0, player)
    };
    // What the alternative costs read of the spell is the spell it would be on the stack (`SpellsAsCast`).
    let all = if face_down || !targeted { Vec::new() } else { spell_alternatives_of(cx.cards(), cx.s(), &cx.g.log) };
    let spell = if all.is_empty() { None } else { chars_as_cast_now(cx, card, cast_face_id(cx, card, way), player) };
    // A card exiled face down is judged as the spell it would be (CR 406.3a-b); the question below is asked of the
    // card, and `cast` turns it face up.
    let (ways, alternatives) = {
        let _face_up = layers::judged_face_up(cx.s(), card);
        let obj = cx.s().obj(card);
        let asker = Asker { instance: None, source: card, controller: player, by: None, spell: true };
        let ways: Vec<u8> = if face_down {
            vec![way]
        } else if way == 0 && targeted {
            whole
                .ways
                .iter()
                .enumerate()
                .filter(|&(n, w)| {
                    way_open_during_resolution(w, obj.zone, player)
                        && face_down_values_of(whole, (n + 1) as u8).is_none()
                        && w.condition.is_none_or(|c| c(&*cx, &asker))
                        && (!terms.if_able || can_pay_other(cx, card, player, &w.cost))
                        && !x_only_zero(face.x_cant_be_zero, face.cost.x, w.cost.mana.x)
                })
                .map(|(n, _)| (n + 1) as u8)
                .collect()
        } else {
            Vec::new()
        };
        let alternatives: Vec<Given<SpellAlternative>> = alternatives_for(&*cx, cx.cards(), &all, player, card, face, way == 0, spell)
            .into_iter()
            .filter(|a| !terms.if_able || can_pay_other(cx, card, player, &a.what.cost.cost()))
            // An X that can't be 0 has nothing to be for a cost with no {X} (CR 107.3a-b): not a choice.
            .filter(|a| !x_only_zero(face.x_cant_be_zero, face.cost.x, a.what.cost.cost().mana.x))
            .collect();
        (ways, alternatives)
    };
    let given_ways = if face_down || !targeted { Vec::new() } else { given_ways_during_resolution(cx, card, player, way, terms.if_able) };
    // The choices: the mana cost's own, where the face has one, then the card's ways, those it is given, then each
    // alternative cost.
    let mut choices: Vec<(Label, u8, CostFrom)> = Vec::new();
    if face.has_cost && targeted {
        choices.push((Label::ManaCost, way, CostFrom::Card));
    }
    let printed = cx.cards().current(cx.s().obj(card));
    for &n in &ways {
        choices.push((Label::Way(printed, n - 1), n, CostFrom::Card));
    }
    if way == 0 && whole.overload.is_some() {
        choices.push((Label::Overload(printed), WAY_OVERLOAD, CostFrom::Card));
    }
    for (given, cost) in given_ways {
        choices.push((Label::GivenWay(given.grant.ability, cost.mana), way, CostFrom::Way(given)));
    }
    for &a in &alternatives {
        // A permanent's alternative cost and one a resolved spell or ability gave (CR 611.2c) are in two lists of the card.
        let label = match a.grant.ability.as_lasting_spell_alternative() {
            Some(k) => Label::LastingAlternativeCost(a.grant.ability.card, k as u8),
            None => Label::AlternativeCost(a.grant.ability.card, a.grant.ability.as_spell_alternative().unwrap_or(0) as u8),
        };
        choices.push((label, way, CostFrom::Alternative(a)));
    }
    if terms.if_able {
        choices.retain(|(label, way, given)| {
            // Only the face's mana cost is a mana cost a rule for paying one spell's mana cost reaches (CR 601.2f, 609.4b,
            // 118.9): an alternative cost, of the card's own or another object's, is none.
            // And whether that cost takes a permanent beside the card's own costs (`spell_takes`): emerge's, web-slinging's.
            let (mana, mana_cost, taking) = match (given, label) {
                (CostFrom::Alternative(a), _) => (a.what.cost.cost().mana, false, takes_a_permanent(&a.what.cost.cost())),
                (CostFrom::Way(w), _) => match granted_way_cost(cx, w, card, cx.card_id(face), *way, player) {
                    Some(cost) => (cost.mana, false, takes_a_permanent(&cost)),
                    None => return false,
                },
                (CostFrom::Card, &Label::Way(_, n)) => (whole.ways.get(n as usize).map_or(face.cost, |w| w.cost.mana), false, whole.ways.get(n as usize).is_some_and(|w| takes_a_permanent(&w.cost))),
                (CostFrom::Card, Label::Overload(_)) => (whole.overload.unwrap_or(face.cost), false, false),
                _ => (face.cost, true, false),
            };
            let by = if let CostFrom::Way(w) = given { Some(w.grant) } else { None };
            could_pay_cast(cx, card, player, face, *way, by, mana, mana_cost, terms, taking)
        });
    }
    choices
}

/// Whether a cast by `terms` is made for the card's own costs (CR 601.2b, 118.9a): neither without paying its mana cost nor for
/// another cost, so for its mana cost or an alternative cost it has or is given, chosen as it is cast (`cost_choices`).
pub(super) fn pays_its_own_costs(terms: &CastTerms) -> bool {
    terms.instead.is_none() && terms.life == 0 && terms.discard == 0 && !terms.flashback && !terms.harmonize
}

/// The ways `player` could cast `card` by `terms` as an effect resolves (`cast_ways_during_resolution`), and face down by a way
/// of its own where it is cast for its own costs (`face_down_ways_during_resolution`); where the effect requires the cast
/// (`CastTerms::if_able`), only those some cost could be paid for (CR 608.2g, 601.2f-h).
pub(super) fn payable_ways(cx: &mut Cx, card: ObjectId, player: PlayerId, terms: CastTerms) -> Vec<CastWay> {
    let mut ways = cast_ways_during_resolution(cx, card, player, terms_announce_x(&terms));
    if pays_its_own_costs(&terms) {
        overload_and_bestow_ways(cx, card, player, terms_announce_x(&terms), &mut ways);
        ways.extend(face_down_ways_during_resolution(cx, card, player));
    }
    if terms.if_able {
        let whole = cx.card(cx.s().obj(card).card);
        ways.retain(|w| {
            if pays_its_own_costs(&terms) {
                !cost_choices(cx, card, player, w.way, terms).is_empty()
            } else {
                let face = cast_face(whole, w.way);
                // A cost paid instead of the mana cost is no mana cost (CR 118.9); with none instead, it is the face's own.
                could_pay_cast(cx, card, player, face, w.way, None, terms.instead.unwrap_or(face.cost), terms.instead.is_none(), terms, false)
            }
        });
    }
    ways
}

/// The ways `card` could be cast by `terms` as an effect resolves (CR 608.2g), by the player they name (`CastTerms::caster`) or
/// the effect's controller: `cast_ways_during_resolution`, and for a cast the effect requires (`CastTerms::if_able`) only those
/// some cost could be paid for - with the mana of the caster's lands alone, where the terms say so (`land_mana_only`).
pub fn cast_ways_as(cx: &mut Cx, card: ObjectId, terms: CastTerms) -> Vec<CastWay> {
    let Some(item) = cx.resolving().copied() else { return Vec::new() };
    let player = terms.caster.unwrap_or(item.controller);
    let limited = terms.land_mana_only.then(|| land_mana_begins(cx, &item, player, card));
    let ways = payable_ways(cx, card, player, terms);
    if let Some(kind) = limited {
        cx.st().effects_retain(|e| e.kind != kind);
    }
    ways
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
    use crate::actions::{priority_options, stack_item};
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

    /// The casts `player` is offered of `card` now that look payable (`ActionOption::looks`): each one's way number, and the
    /// permanent whose alternative cost it pays.
    fn casts(game: &mut Game, player: PlayerId, card: ObjectId) -> Vec<(u8, Option<ObjectId>)> {
        let mut cx = cx(game);
        priority_options(&mut cx, player)
            .into_iter()
            .filter(|o| o.looks.worth_trying() && o.kind == ActionKind::CastSpell && o.source == Some(card))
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
}
