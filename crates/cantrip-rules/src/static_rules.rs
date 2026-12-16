//! Static abilities that change what may be cast or activated and what it costs (CR 601.2f, 602.2b, 101.2, 606.3). They
//! are found on what is on the battlefield, and on nothing else while the battlefield has none: the layers' sources for a
//! position list the permanents whose texts have each kind of these rules (`layers::rule_sources`), once per position, so
//! a question visits only those, and a game without them visits nothing.

use cantrip_api::*;
use cantrip_state::{BlockCost, ManaPart};

use crate::{Cx, R, resolve::Given};
use crate::cast::as_cast::WithWords;

/// Who asks a static ability's rule, reading the text its source has of its own for as long as it asks: an ability of the same
/// source may be being announced, paid for or resolved meanwhile, in the words of the text that gave it or that it went on the
/// stack with (CR 612.3, 113.7a), and they are not the rule's (`Query::others_text`). Every rule of this file is asked as one,
/// so none has to remember it (`tests::a_rule_is_asked_in_its_own_text`). Made where the rule is asked and dropped there: a list
/// of who will be asked later holds plain `Asker`s (`attack_restrictors`), each asked `of` then.
pub(crate) struct StaticAsker<'a> {
    asker: Asker,
    _own_text: OthersText<'a>,
}

impl<'a> StaticAsker<'a> {
    #[inline]
    pub(crate) fn of(q: &'a dyn Query, asker: Asker) -> StaticAsker<'a> {
        StaticAsker { asker, _own_text: q.others_text() }
    }
}

impl std::ops::Deref for StaticAsker<'_> {
    type Target = Asker;

    #[inline]
    fn deref(&self) -> &Asker {
        &self.asker
    }
}

/// One text of an object with rules of some kinds beside its abilities (`sources`): the object, the player who controls it,
/// the card the text is and its definition, and the link it is asked with (`CardTable::texts_linked`).
#[derive(Clone, Copy)]
pub struct RuleText {
    pub id: ObjectId,
    pub controller: PlayerId,
    pub card: CardId,
    pub def: &'static CardDef,
    pub by: Option<Linked>,
}

impl RuleText {
    /// The text `card` of `id`, with the link it is asked with.
    pub(crate) fn of(q: &dyn Query, id: ObjectId, card: CardId, by: Option<Linked>) -> RuleText {
        RuleText { id, controller: q.state().obj(id).controller, card, def: q.card(card), by }
    }

    /// Who asks the `k`th rule of `kind` this text lists: that static ability of the object, by its place in the text
    /// (`Asker::rule`).
    #[inline]
    pub(crate) fn asker<'a>(&self, q: &'a dyn Query, kind: RuleList, k: usize) -> StaticAsker<'a> {
        StaticAsker::of(q, self.plain_asker(q, kind, k))
    }

    /// `asker`, for a list of who is asked later (`attack_restrictors`), each asked `StaticAsker::of` then.
    pub(crate) fn plain_asker(&self, q: &dyn Query, kind: RuleList, k: usize) -> Asker {
        Asker::rule(q.card_table(), q.state(), self.id, self.controller, self.by, self.card, kind, k)
    }
}

/// The permanents with a static ability of one of these kinds (`RuleList`), with the player who controls each, once for each
/// definition it has one in: a merged permanent has its other components' (CR 702.140e, `CardTable::texts`). In battlefield
/// order, from the permanents the layers' sources for the position list as having such texts (`layers::rule_sources`) - the
/// ones a walk of the battlefield would find them on - each judged as it is asked (`source_texts`: abilities lost).
fn sources<'a>(cx: &'a Cx, kinds: &[RuleList]) -> impl Iterator<Item = RuleText> + 'a {
    sources_where(cx, kinds, |_| true)
}

/// `sources`, of the definitions `also` holds for besides.
fn sources_where<'a>(
    cx: &'a Cx,
    kinds: &[RuleList],
    also: impl Fn(&CardDef) -> bool + Copy + 'a,
) -> impl Iterator<Item = RuleText> + 'a {
    let kinds = RuleList::set(kinds);
    let has = move |c: CardId| cx.cards().rule_lists[c.0 as usize] & kinds != 0 && also(cx.card(c));
    crate::layers::rule_sources(cx.cards(), cx.s(), kinds, false).into_iter().flat_map(move |id| source_texts(cx, id, has))
}

/// The definitions of the permanent `id` with a static ability of this kind, as `sources` gives them for one permanent on
/// the battlefield.
fn source_texts<'a>(
    cx: &'a Cx,
    id: ObjectId,
    has: impl Fn(CardId) -> bool + Copy + 'a,
) -> impl Iterator<Item = RuleText> + 'a {
    let obj = cx.s().obj(id);
    // A permanent that has lost all its abilities has none of these rules (CR 613.1f).
    let lost = std::cell::OnceCell::new();
    // Each asked as the card it is printed on (CR 607.1): a component's other than the one it has now by its own link.
    cx.cards()
        .texts_linked(cx.s(), id)
        .filter(move |&(c, _)| has(c) && !*lost.get_or_init(|| cx.lost_all_abilities(id)))
        .map(move |(c, by)| RuleText { id, controller: obj.controller, card: c, def: cx.card(c), by })
}

/// How many times the ability `ability` of the object `id` may be activated within the span of its "only once" or "only once
/// each turn" (CR 602.5b), as the permanents with an `ActivationAllowance` for its class say, asked as it would be activated:
/// once, or the most any "rather than once" allows, plus every "additional time" (`ActivationTimes`). Only permanents on the
/// battlefield that have not lost their abilities are asked (CR 613.1f).
pub fn activations_allowed(cx: &Cx, id: ObjectId, ability: &ActivatedDef) -> u32 {
    let (mut allowed, mut additional) = (1, 0);
    for t in sources_where(cx, &[RuleList::ActivationAllowances], |d| d.activation_allowances.iter().any(|a| a.abilities.includes(ability))) {
        let applies = |(k, a): &(usize, &ActivationAllowance)| a.abilities.includes(ability) && (a.applies)(cx, &t.asker(cx, RuleList::ActivationAllowances, *k), id);
        for (_, allowance) in t.def.activation_allowances.iter().enumerate().filter(applies) {
            match allowance.times {
                ActivationTimes::Additional(n) => additional += u32::from(n),
                ActivationTimes::RatherThanOnce(n) => allowed = allowed.max(u32::from(n)),
            }
        }
    }
    allowed + additional
}

/// "During your turn, as long as you haven't activated an exhaust ability this turn, you may activate exhaust abilities as
/// though they haven't been activated" (CR 702.177a-b, 609.4, `CardDef::exhaust_as_though_unactivated`): whether `player`'s
/// exhaust abilities are, for the "activate only once" of each, not yet activated. It is their turn, a permanent they control
/// has the rule and has not lost its abilities (CR 613.1f), and they have not begun to activate an exhaust ability this
/// turn (CR 702.177b): none is in the history this turn, and none is being activated - on top of the stack, where an
/// ability that uses the stack is while its costs are paid (CR 602.2a), or a mana ability under way, which never goes there
/// (CR 605.3a; Loot, the Pathfinder's, `Frame::mana_abilities`).
pub fn exhaust_as_though_unactivated(cx: &Cx, player: PlayerId) -> bool {
    if cx.s().turn.active != player || !sources(cx, &[RuleList::ExhaustAsThoughUnactivated]).any(|t| t.controller == player) {
        return false;
    }
    let exhaust = |ability: AbilityRef| matches!(cx.cards().ability(ability), AbilityDef::Activated(a) if a.exhaust);
    let on_the_stack = cx.s().stack.last().is_some_and(|item| item.kind == StackKind::Activated && item.controller == player && exhaust(item.ability));
    let under_way = || crate::pay::window::mana_abilities_under_way(cx.s()).any(|(p, _, ability)| p == player && exhaust(ability.ability));
    !on_the_stack
        && !under_way()
        && !cx
            .history()
            .select(EventQuery::kind(EventMask::ABILITY_ACTIVATED).this_turn())
            .any(|r| matches!(r.event, Event::AbilityActivated { ability, player: p, .. } if p == player && exhaust(ability)))
}

/// The players whose unspent mana of some types a static ability keeps in their pool as steps and phases end (CR 500.5,
/// `CardDef::mana_kept`), or a resolved effect does for as long as it lasts (`EffectKind::ManaKept`): each with those types,
/// indexed by `Mana`. Empty while no permanent with its abilities has one and no such effect lasts (CR 613.1f).
pub fn mana_kept(cx: &Cx) -> Vec<(PlayerId, [bool; 6])> {
    let mut keeps: Vec<(PlayerId, Mana)> = Vec::new();
    for t in sources(cx, &[RuleList::ManaKept]) {
        let kept = |player, mana| t.def.mana_kept.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::ManaKept, k), player, mana));
        for player in cx.s().seats() {
            keeps.extend(Mana::ALL.into_iter().filter(|&mana| kept(player, mana)).map(|mana| (player, mana)));
        }
    }
    keeps.extend(cx.s().effects.iter().filter_map(|e| match e.kind {
        EffectKind::ManaKept(mana) => Some((e.controller, mana)),
        _ => None,
    }));
    let mut kept: Vec<(PlayerId, [bool; 6])> = Vec::new();
    for (player, mana) in keeps {
        match kept.iter_mut().find(|(p, _)| *p == player) {
            Some((_, k)) => k[mana as usize] = true,
            None => {
                let mut k = [false; 6];
                k[mana as usize] = true;
                kept.push((player, k));
            }
        }
    }
    kept
}

/// The static abilities that turn the unspent mana a player would lose into mana of one type instead (CR 106.4, 614.1a,
/// `CardDef::mana_lost_becomes`): each player with each type one of them names for that player's mana, and the first
/// permanent that names it. Two that name one type do the same, so it is listed once. Empty while no permanent with its
/// abilities has one (CR 613.1f).
pub fn mana_lost_becomes(cx: &Cx) -> Vec<(PlayerId, Mana, ObjectId)> {
    let mut becomes: Vec<(PlayerId, Mana, ObjectId)> = Vec::new();
    for t in sources(cx, &[RuleList::ManaLostBecomes]) {
        for player in cx.s().seats() {
            for mana in t.def.mana_lost_becomes.iter().enumerate().filter_map(|(k, rule)| rule(cx, &t.asker(cx, RuleList::ManaLostBecomes, k), player)) {
                if !becomes.iter().any(|&(p, m, _)| p == player && m == mana) {
                    becomes.push((player, mana, t.id));
                }
            }
        }
    }
    becomes
}

/// The one type `player`'s mana would become where `becomes` (`mana_lost_becomes`) names only one for them, None where it
/// names none or more than one (`choose_mana_lost_becomes` asks then).
pub(crate) fn only_mana_lost_becomes(becomes: &[(PlayerId, Mana, ObjectId)], player: PlayerId) -> Option<Mana> {
    let mut theirs = becomes.iter().filter(|&&(p, _, _)| p == player);
    match (theirs.next(), theirs.next()) {
        (Some(&(_, mana, _)), None) => Some(mana),
        _ => None,
    }
}

/// Whether `player` has more than one type their lost mana would become (`mana_lost_becomes`): a choice of which effect
/// applies (CR 616.1).
pub(crate) fn mana_lost_becomes_choice(becomes: &[(PlayerId, Mana, ObjectId)], player: PlayerId) -> bool {
    becomes.iter().filter(|&&(p, _, _)| p == player).nth(1).is_some()
}

/// What an effect turning unspent mana into mana of `mana` says it does, offered beside its source.
fn becomes_hint(mana: Mana) -> &'static str {
    match mana {
        Mana::W => "That mana becomes white instead",
        Mana::U => "That mana becomes blue instead",
        Mana::B => "That mana becomes black instead",
        Mana::R => "That mana becomes red instead",
        Mana::G => "That mana becomes green instead",
        Mana::C => "That mana becomes colorless instead",
    }
}

/// The type the unspent mana `player` would lose becomes (`mana_lost_becomes`), None where nothing turns it: with more than
/// one effect that would, the player chooses which applies (CR 616.1), and once it has the mana is no longer lost, so the
/// others have nothing to replace (CR 616.1f). The caller asks only where some of the player's mana would be lost
/// (`GameState::would_lose_mana`). A question that has no answer yet stops the run (`Cx::ask_core`).
pub(crate) fn choose_mana_lost_becomes(cx: &mut Cx, player: PlayerId, becomes: &[(PlayerId, Mana, ObjectId)]) -> R<Option<Mana>> {
    let theirs: Vec<(Mana, ObjectId)> = becomes.iter().filter(|&&(p, _, _)| p == player).map(|&(_, m, id)| (m, id)).collect();
    if theirs.len() < 2 {
        return Ok(theirs.first().map(|&(m, _)| m));
    }
    let ask = RequestKind::ChooseReplacement {
        subject: None,
        life: None,
        sources: theirs.iter().map(|&(_, id)| id).collect(),
        hints: theirs.iter().map(|&(m, _)| becomes_hint(m).into()).collect(),
        // Each says what the mana becomes, the type its effect made of it already: no words of a text to read it through.
        hint_words: Vec::new(),
        damage: None,
        turn: false,
        counters: Vec::new(),
        draw: false,
        mana: true,
    };
    // The answer is checked against the offer (`validate`): it is one of them.
    let chosen = match cx.ask_core(player, ask, false)? {
        Answer::Index(i) => theirs.get(i as usize).copied(),
        _ => None,
    };
    Ok(Some(chosen.unwrap_or(theirs[0]).0))
}

/// What some ability could ask, of this payment of `player`'s or of one the mana they keep makes later, about where the mana
/// came from (CR 106.3, `CardDef::mana_told_apart`). Which mana pays is chosen now (CR 601.2h), and the ability that asks may
/// be there only afterwards: a permanent spell that will enter as a copy of Bat Colony (Clever Impersonator), a permanent that
/// arrives while the mana left is still there, a land whose mana is in the pool that becomes a copy of Barracks of the
/// Thousand (Thespian's Stage). So every object in a public zone is asked, whatever its abilities can do now - whichever face
/// is up, its own card under a copy effect, one that has lost its abilities or phased out - and so is `paying`, the spell or
/// the source of the ability being paid for (`ObjectId::NONE` for none). A game with no card among them that asks, asks
/// nothing.
///
/// Whether a player is asked never turns on what is hidden (CR 400.2; owner ruling 2026-12-06, #3838): nothing here reads a
/// hand, a library, a card outside the game or what a face-down object is, which the question would give away. What a hidden
/// card may come to ask is for a seat without auto-mana to say (`Player::manual_mana`): it is asked of every kind of source a
/// printed card asks about, whatever the game holds. With auto-mana the player leaves that to the engine. Snow mana is a
/// kind of its own in every payment (`ManaGroup::snow`), and "mana produced by [this]" is printed on the back faces of
/// permanents alone, which show in no hidden zone.
fn mana_asked(s: &GameState, cards: &CardTable, player: PlayerId, paying: ObjectId) -> ManaAsked {
    let every_kind = ManaAsked { own: false, kinds: SourceKinds::ALL.but(SourceKind::Snow) };
    let asked = if s.player(player).manual_mana { every_kind } else { ManaAsked::NOTHING };
    let shared = [Zone::BATTLEFIELD, Zone::STACK, Zone::COMMAND, Zone::PHASED_OUT];
    let public = shared.into_iter().chain(s.seats().flat_map(|p| [Zone::graveyard(p), Zone::exile(p)]));
    let paid_for = (paying != ObjectId::NONE).then_some(paying);
    public.flat_map(|zone| s.zone(zone)).copied().chain(paid_for).map(|id| s.obj(id)).filter(|o| !o.face_down).fold(asked, |asked, o| {
        // Its own card's, and the texts' a copy effect or its merged components give it (CR 702.140e, 707.2).
        let asked = asked.and(cards.mana_told_apart[o.card.0 as usize]);
        if o.copy.is_none() {
            return asked;
        }
        cards.texts(s, o).fold(asked, |asked, card| asked.and(cards.mana_told_apart[card.0 as usize]))
    })
}

/// The parts of the mana in `player`'s pool told apart for its payer (CR 106.3): mana its payer chooses to spend or keep (CR
/// 601.2h, 118.3a), ordinary or restricted (CR 106.6). Each is what its source was as it produced the mana, of the kinds some
/// ability could ask about (`mana_asked`; `ManaFrom::kinds`, whatever it is by now), and the delayed ability that rides it, 0
/// for none (`ManaPart`): mana one source made as a Cave and as no Cave is two parts where Caves are asked about, and one where
/// they aren't; the mana of three Caves is one part, as nothing asks which Cave. Where "mana produced by [this]" is asked
/// about, each permanent's mana is its own (`sources_apart`); mana a "when that mana is spent" delayed ability rides (`ManaFrom::rider`, CR 603.7a) is told apart by the rules
/// themselves, wherever its source has gone, from every other mana - its own source's other mana and every other rider's,
/// the same source's included: whether it is spent decides whether that ability triggers, and two riders are two abilities,
/// each with its own words (CR 603.7, 612). Asked only while the pool holds mana that differs so, since one part's mana is all
/// alike: a pool of one land's mana searches nothing. Mana under different restrictions (CR 106.6) is told apart by them
/// already, and a creature spell may be paid with both: what its source was is said of it too, where that differs.
pub fn mana_told_apart(s: &GameState, cards: &CardTable, player: PlayerId, paying: ObjectId) -> Vec<ManaPart> {
    // Whether two entries that could pay for the same things are of different parts, where this much is asked about.
    let differ = |asked: ManaAsked| {
        s.mana_from_of(player).enumerate().any(|(i, a)| {
            let part = ManaPart::of(a.source, a.kinds, a.rider, asked.kinds, asked.own);
            s.mana_from_of(player).skip(i + 1).any(|b| if a.restriction == b.restriction { !part.holds(b) } else { part.kinds != b.kinds.among(asked.kinds) })
        })
    };
    if !differ(ManaAsked { own: true, kinds: SourceKinds::ALL }) {
        return Vec::new();
    }
    let riding = s.mana_from_of(player).any(|e| e.rider != 0);
    let about = mana_asked(s, cards, player, paying);
    let ManaAsked { own, kinds: asked } = about;
    if !own && asked.is_empty() && !riding || !differ(about) {
        return Vec::new();
    }
    let mut parts: Vec<ManaPart> = Vec::new();
    for e in s.mana_from_of(player) {
        let part = ManaPart::of(e.source, e.kinds, e.rider, asked, own);
        if (part.rider != 0 || !part.kinds.is_empty() || own && asks_own(s, cards, e.source)) && !parts.contains(&part) {
            parts.push(part);
        }
    }
    if own {
        sources_apart(s, player, asked, &mut parts);
    }
    parts
}

/// Whether the permanent `id` asks about its own mana with the text it has now ("mana produced by [this]").
fn asks_own(s: &GameState, cards: &CardTable, id: ObjectId) -> bool {
    id != ObjectId::NONE && cards.texts(s, s.obj(id)).any(|card| cards.get(card).mana_told_apart.own)
}

/// Adds to `parts` every other permanent whose mana is in `player`'s pool, where "mana produced by [this]" is asked about: any
/// of them may be a copy of the one that asks by the time its mana is spent. Where each type of the mana left over came from
/// one source, what it is called already says whose it is, and it stays the rest of the pool.
fn sources_apart(s: &GameState, player: PlayerId, asked: SourceKinds, parts: &mut Vec<ManaPart>) {
    // A source that has left is a new object wherever it goes (CR 400.7), and none of its mana is ever asked after.
    let permanent = |id: ObjectId| id != ObjectId::NONE && matches!(s.obj(id).zone.kind(), ZoneKind::Battlefield | ZoneKind::PhasedOut);
    let rest: Vec<&ManaFrom> = s.mana_from_of(player).filter(|e| !parts.iter().any(|p| p.holds(e))).collect();
    let alike = |a: &ManaFrom, b: &ManaFrom| a.source == b.source || !permanent(a.source) && !permanent(b.source);
    let one_type = |a: &ManaFrom, b: &ManaFrom| a.restriction == b.restriction && (0..6).any(|m| a.pool.0[m] > 0 && b.pool.0[m] > 0);
    if !rest.iter().enumerate().any(|(i, a)| rest[i + 1..].iter().any(|b| one_type(a, b) && !alike(a, b))) {
        return;
    }
    for e in rest.into_iter().filter(|e| permanent(e.source)) {
        let part = ManaPart::of(e.source, e.kinds, e.rider, asked, true);
        if !parts.contains(&part) {
            parts.push(part);
        }
    }
}

/// The zones one player can't cast spells from right now (`cast_barred`), each zone as itself rather than as its kind: a
/// restriction may read whose a zone is ("anywhere other than their hands": the player's own hand, and no other player's,
/// CR 109.5, 400.3). For each player, the kinds of their zones barred - their hand, graveyard and library, the exile the state
/// keeps by owner, the cards they own outside the game - by that player's index; the command zone, shared, is the first's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastBarred([ZoneKinds; MAX_SEATS]);

impl CastBarred {
    pub const NONE: CastBarred = CastBarred([ZoneKinds::NONE; MAX_SEATS]);
    /// Every zone: a player who can't cast spells at all.
    pub const ALL: CastBarred = CastBarred([ZoneKinds::ALL; MAX_SEATS]);

    pub fn contains(&self, zone: Zone) -> bool {
        self.0[zone.player.index()].contains(zone.kind())
    }

    fn add(&mut self, zone: Zone) {
        let i = zone.player.index();
        self.0[i] = self.0[i].with(zone.kind());
    }

    /// Whether every zone a spell may be cast from is barred (`cast_from_zones`).
    pub fn everywhere(&self, s: &GameState) -> bool {
        cast_from_zones(s).all(|zone| self.contains(zone))
    }
}

/// Every zone a spell may be cast from (CR 601.2a): each player's hand, graveyard and library, the exile the state keeps by
/// owner, the cards each owns outside the game, which only a permission reaches (CR 400.11b), and the command zone.
fn cast_from_zones(s: &GameState) -> impl Iterator<Item = Zone> + '_ {
    s.seats()
        .flat_map(|p| [Zone::hand(p), Zone::graveyard(p), Zone::library(p), Zone::exile(p), Zone::sideboard(p)])
        .chain([Zone::COMMAND])
}

/// The zones `player` can't cast spells from right now (CR 101.2, 601.3): those a static ability of a permanent on the
/// battlefield forbids (Voice of Victory forbids them all on its controller's turn, Drannith Magistrate every zone but the
/// player's own hand), and those an effect about the player does (`EffectKind::CantCastSpellsFrom`, Avatar's Wrath). Each
/// is asked of every zone, with whose it is. A restriction takes precedence over any permission to cast (CR 101.2).
pub fn cast_barred(cx: &Cx, player: PlayerId) -> CastBarred {
    let mut barred = CastBarred::NONE;
    for e in &cx.s().effects {
        if let EffectKind::CantCastSpellsFrom(p, zones) = e.kind
            && p == player
        {
            for zone in cast_from_zones(cx.s()).filter(|&zone| zones.contains(player, zone)) {
                barred.add(zone);
            }
        }
    }
    for t in sources(cx, &[RuleList::CastRules]) {
        for zone in cast_from_zones(cx.s()) {
            if !barred.contains(zone) && t.def.cast_rules.iter().enumerate().any(|(k, rule)| !rule(cx, &t.asker(cx, RuleList::CastRules, k), player, zone)) {
                barred.add(zone);
            }
        }
    }
    barred
}

/// What forbids one player to cast spells with certain qualities now (CR 101.2, 601.3), whatever zone they are cast from:
/// the static abilities of permanents on the battlefield that do (`CardDef::spell_rules`: Gaddock Teeg, Deafening Silence),
/// with their controllers, and the rule of the game that a player can't cast a legendary instant or sorcery spell unless
/// they control a legendary creature or a legendary planeswalker (CR 205.4e), which forbids nothing to a player who does.
/// Empty, so unallocated, in a game where the player controls a legend and nothing else forbids.
pub struct SpellBans {
    forbidders: Vec<RuleText>,
    /// The player controls no legendary creature and no legendary planeswalker (CR 205.4e).
    legendless: bool,
    /// A static ability that functions outside the battlefield exists (`layers::statics_everywhere`), so that a spell may be
    /// other than the card where it is (`cast::as_cast::SpellsAsCast`). Asked only where CR 205.4e is all that could forbid.
    everywhere: bool,
}

impl SpellBans {
    /// Nothing forbids the player any spell for its qualities.
    pub fn is_empty(&self) -> bool {
        self.forbidders.is_empty() && !self.legendless
    }

    /// Only CR 205.4e could forbid one, and then only a spell that is a legendary instant or sorcery; and no static ability
    /// that functions outside the battlefield could make a spell other than the card where it is.
    pub fn legendary_only_and_local(&self) -> bool {
        self.forbidders.is_empty() && !self.everywhere
    }
}

/// What forbids `player` to cast spells with certain qualities now (`SpellBans`): the player's legends read as they are now
/// (CR 205.4e: "controls a legendary creature or a legendary planeswalker", each a permanent with both qualities).
pub fn spell_bans(cx: &Cx, player: PlayerId) -> SpellBans {
    let legendless = !cx.s().battlefield().iter().any(|&id| {
        cx.s().obj(id).controller == player && {
            let chars = cx.chars(id);
            chars.supertypes.legendary && (chars.is(CardType::Creature) || chars.is(CardType::Planeswalker))
        }
    });
    let forbidders: Vec<_> = sources(cx, &[RuleList::SpellRules]).collect();
    let everywhere = legendless && forbidders.is_empty() && crate::layers::statics_everywhere(cx.cards(), cx.s());
    SpellBans { forbidders, legendless, everywhere }
}

/// Whether a spell with characteristics `chars` is a legendary instant or sorcery spell (CR 205.4e).
pub fn legendary_instant_or_sorcery(chars: &Chars) -> bool {
    chars.supertypes.legendary && (chars.is(CardType::Instant) || chars.is(CardType::Sorcery))
}

/// Whether `bans` (`spell_bans`, made for `player`) forbid `player` to cast `spell`, read through `q`: the card seen as the
/// face it would be cast as (CR 601.3e), or the spell on the stack once its proposal is complete (CR 601.6).
pub fn spell_forbidden(q: &dyn Query, bans: &SpellBans, player: PlayerId, spell: ObjectId) -> bool {
    (bans.legendless && legendary_instant_or_sorcery(&q.chars(spell)))
        || bans.forbidders.iter().any(|t| t.def.spell_rules.iter().enumerate().any(|(k, rule)| !rule(q, &t.asker(q, RuleList::SpellRules, k), player, spell)))
}

/// The permanents on the battlefield with a static ability that keeps cards in some zones from entering the battlefield
/// (`CardDef::enter_rules`, CR 101.2), with their controllers: empty, so unallocated, in nearly every game.
pub fn enter_bans(cx: &Cx) -> Vec<RuleText> {
    sources(cx, &[RuleList::EnterRules]).collect()
}

/// Whether one of `bans` (`enter_bans`) keeps `card` from being put onto the battlefield from where it is (CR 101.2): the card
/// judged as it exists there (`EnterRule`). A permanent spell resolving is put there from the stack, which no such ability
/// names, so it is not asked.
pub fn enter_banned(q: &dyn Query, bans: &[RuleText], card: ObjectId) -> bool {
    !q.obj(card).zone.is(ZoneKind::Stack)
        && bans.iter().any(|t| t.def.enter_rules.iter().enumerate().any(|(k, rule)| !rule(q, &t.asker(q, RuleList::EnterRules, k), card)))
}

/// The permanents on the battlefield with a static ability that keeps some permanents from entering the battlefield, judged as
/// they would exist there (`CardDef::permanent_enter_rules`, CR 101.2, 614.17d), with their controllers: empty, so
/// unallocated, in nearly every game.
pub fn permanent_enter_bans(cx: &Cx) -> Vec<RuleText> {
    sources(cx, &[RuleList::PermanentEnterRules]).collect()
}

/// Whether one of `bans` (`permanent_enter_bans`) keeps `permanent` from entering the battlefield (CR 101.2, 614.17d), read
/// through `q` - which answers of it as it would exist there (`ops::entry_forbidden`).
pub fn permanent_enter_banned(q: &dyn Query, bans: &[RuleText], permanent: ObjectId) -> bool {
    bans.iter().any(|t| {
        t.def.permanent_enter_rules.iter().enumerate().any(|(k, rule)| !rule(q, &t.asker(q, RuleList::PermanentEnterRules, k), permanent))
    })
}

/// The permanents on the battlefield with a static ability that keeps some land plays from being made: one that keeps cards
/// from entering the battlefield from where they are (`CardDef::enter_rules`, as playing a land puts it there, CR 305.1) or
/// one that forbids playing some lands (`CardDef::land_play_rules`, CR 101.2), with their controllers. One look at the
/// battlefield for both, made only where a land could be played; empty, so unallocated, in nearly every game.
pub fn land_play_bans(cx: &Cx) -> Vec<RuleText> {
    sources(cx, &[RuleList::EnterRules, RuleList::LandPlayRules]).collect()
}

/// Whether one of `bans` (`land_play_bans`) forbids `player` to play `land`, where it is now, as `face` (`LandPlayRule`, CR
/// 101.2, 305.1, 712.9). A restriction takes precedence over whatever allows the play (CR 101.2). Whether the land could
/// enter the battlefield from there is `enter_banned`'s, over the same list.
pub fn land_play_forbidden(q: &dyn Query, bans: &[RuleText], player: PlayerId, land: ObjectId, face: CardId) -> bool {
    bans.iter().any(|t| {
        t.def.land_play_rules.iter().enumerate().any(|(k, rule)| !rule(q, &t.asker(q, RuleList::LandPlayRules, k), player, land, face))
    })
}

/// Whether a static ability of a permanent on the battlefield keeps `card` from being put onto the battlefield from where it
/// is now (`enter_banned`, CR 101.2).
pub fn cant_enter(cx: &Cx, card: ObjectId) -> bool {
    let bans = enter_bans(cx);
    !bans.is_empty() && enter_banned(cx, &bans, card)
}

/// The objects with a static ability about damage, as `sources` gives them: the permanents with one, and the instant and
/// sorcery spells with one, whose abilities function on the stack (CR 113.6) - Lava Burst's "if Lava Burst would deal damage
/// to a creature, that damage can't be prevented".
fn damage_sources<'a>(cx: &'a Cx, kinds: &[RuleList]) -> impl Iterator<Item = RuleText> + 'a {
    let set = RuleList::set(kinds);
    let has = move |c: CardId| cx.cards().rule_lists[c.0 as usize] & set != 0;
    let spells = cx.s().zone(Zone::STACK).iter().copied().filter(move |&id| {
        cx.cards().texts_linked(cx.s(), id).any(|(c, _)| has(c)) && {
            let chars = cx.chars(id);
            chars.is(CardType::Instant) || chars.is(CardType::Sorcery)
        }
    });
    sources(cx, kinds).chain(spells.flat_map(move |id| source_texts(cx, id, has)))
}

/// Whether a static ability, or a resolved rule about a set that takes the recipient in (CR 611.2c,
/// `LastingRuleKind::DamageCantBePrevented`), makes the damage `source` is about to deal to `target` unpreventable (CR 615.12).
pub fn damage_cant_be_prevented(cx: &Cx, source: ObjectId, target: Target, combat: bool) -> bool {
    damage_sources(cx, &[RuleList::UnpreventableDamage]).any(|t| {
        t.def.unpreventable_damage.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::UnpreventableDamage, k), source, target, combat))
    }) || resolved_rule_on_recipient(cx, target, LastingRuleKind::DamageCantBePrevented)
}

/// Whether a static ability, or a resolved rule about a set that takes the recipient in (CR 611.2c,
/// `LastingRuleKind::DamageCantBeRedirected`), keeps the damage `source` is about to deal to `target` from being dealt instead
/// to another permanent or player (`CardDef::unredirectable_damage`): no redirection effect applies to it (CR 614.9). Asked
/// only as one would.
pub fn damage_cant_be_redirected(cx: &Cx, source: ObjectId, target: Target, combat: bool) -> bool {
    damage_sources(cx, &[RuleList::UnredirectableDamage]).any(|t| {
        t.def.unredirectable_damage.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::UnredirectableDamage, k), source, target, combat))
    }) || resolved_rule_on_recipient(cx, target, LastingRuleKind::DamageCantBeRedirected)
}

/// Whether a resolved rule of this kind about an open set takes in the permanent damage would be dealt to now (CR 611.2c): a
/// rule about permanents, so none is about a player.
fn resolved_rule_on_recipient(cx: &Cx, target: Target, rule: LastingRuleKind) -> bool {
    matches!(target, Target::Object(id) if lasting_rules_on(cx, cx.cards(), id, rule).next().is_some())
}

/// Whether a static ability of a permanent on the battlefield keeps the ability `item` from being countered (CR 101.2,
/// 701.6a, `CardDef::uncounterable_abilities`). Asked only as an effect would counter an ability, which is rare, so the
/// battlefield is searched then.
pub fn ability_cant_be_countered(cx: &Cx, item: &StackItem) -> bool {
    sources(cx, &[RuleList::UncounterableAbilities]).any(|t| {
        t.def.uncounterable_abilities.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::UncounterableAbilities, k), item))
    })
}

/// Which of the `damaged` permanents keep their damage through this cleanup step (CR 514.2): those a static ability of a
/// permanent on the battlefield says so of (`CardDef::damage_stays`), while that permanent has its abilities (CR 613.1f).
/// Asked only in a cleanup step with damage marked, so the battlefield is searched then.
pub fn damage_stays(cx: &Cx, damaged: &[ObjectId]) -> Vec<ObjectId> {
    let rules: Vec<RuleText> = sources(cx, &[RuleList::DamageStays]).collect();
    if rules.is_empty() {
        return Vec::new();
    }
    damaged
        .iter()
        .copied()
        .filter(|&object| {
            rules.iter().any(|t| t.def.damage_stays.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::DamageStays, k), object)))
        })
        .collect()
}

/// Whether the planeswalker, with 0 loyalty, stays on the battlefield (CR 704.5i): a static ability of a permanent on the
/// battlefield says it isn't put into its owner's graveyard for having 0 loyalty (`CardDef::zero_loyalty_stays`), while
/// that permanent has its abilities (CR 613.1f). Asked only of a planeswalker with no loyalty, so the battlefield is
/// searched then.
pub fn zero_loyalty_stays(cx: &Cx, planeswalker: ObjectId) -> bool {
    sources(cx, &[RuleList::ZeroLoyaltyStays]).any(|t| {
        t.def.zero_loyalty_stays.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::ZeroLoyaltyStays, k), planeswalker))
    })
}

/// How many creatures may attack each of `targets`, a player, planeswalker or battle, in a declaration of attackers (CR
/// 508.1c): the smallest a static ability of a permanent on the battlefield that has its abilities (CR 613.1f) says of
/// it (`CardDef::attack_limits`), with no entry for a target nothing caps. Asked as attackers are declared, only of the
/// players, planeswalkers and battles that may be attacked then.
pub fn attack_limits(cx: &Cx, targets: &[Target]) -> Vec<(Target, u32)> {
    let rules: Vec<RuleText> = sources(cx, &[RuleList::AttackLimits]).collect();
    if rules.is_empty() {
        return Vec::new();
    }
    targets
        .iter()
        .filter_map(|&target| {
            let mut limit = None;
            for t in &rules {
                for (k, rule) in t.def.attack_limits.iter().enumerate() {
                    if let Some(n) = rule(cx, &t.asker(cx, RuleList::AttackLimits, k), target) {
                        limit = Some(limit.map_or(n, |most: u32| most.min(n)));
                    }
                }
            }
            limit.map(|n| (target, n))
        })
        .collect()
}

/// Whether a static ability of a permanent on the battlefield says the "legend rule" doesn't apply to `legend` (CR 704.5j,
/// `CardDef::legend_rule_exempt`: Mirror Gallery), while that permanent has its abilities (CR 613.1f): once it leaves, the
/// rule applies the next time state-based actions are checked (Mirror Gallery's ruling). Asked only of a legendary
/// permanent, so the battlefield is searched then.
pub fn legend_rule_exempt(cx: &Cx, legend: ObjectId) -> bool {
    sources(cx, &[RuleList::LegendRuleExempt]).any(|t| {
        t.def.legend_rule_exempt.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::LegendRuleExempt, k), legend))
    })
}

/// Whether `player` can't gain life (CR 119.7): a resolved effect about them says so (`EffectKind::CantGainLife`, Screaming
/// Nemesis's "for the rest of the game"), or a static ability of a permanent on the battlefield does (`CardDef::cant_gain_life`,
/// Sunspine Lynx's "Players can't gain life"), which stops when the permanent leaves or loses its abilities (CR 611.3a,
/// 613.1f). Asked only when a player would gain life, so the battlefield is searched then.
pub fn cant_gain_life(q: &dyn Query, cards: &'static CardTable, player: PlayerId) -> bool {
    let s = q.state();
    if s.effects.iter().any(|e| e.kind == EffectKind::CantGainLife(player)) {
        return true;
    }
    s.battlefield().iter().any(|&id| {
        cards.texts_linked(s, id).map(|(c, by)| RuleText::of(q, id, c, by)).any(|t| {
            !t.def.cant_gain_life.is_empty() && !q.lost_all_abilities(id) && {
                t.def.cant_gain_life.iter().enumerate().any(|(k, rule)| rule(q, &t.asker(q, RuleList::CantGainLife, k), player))
            }
        })
    })
}

/// Whether `player` can't gain control of the permanent `permanent` now (CR 101.2: the "can't" wins over an effect that
/// gives control, CR 613.1b): a static ability of a permanent with its abilities says so (`CardDef::control_bans`: Guardian
/// Beast's "other players can't gain control of them"), judged on the game as it is, before the change. A source whose
/// controller has left the game protects nothing: that player's control effects end and what they still control leaves
/// (CR 800.4a), "you" being no one in the game.
///
/// What it forbids is layer 2's (`ops::control_settled`): a control-changing effect being applied - a static ability, or a
/// resolved effect, which began - that would give the permanent to `player`. That effect waits, unapplied, and applies as
/// soon as nothing forbids it; the permanent stays with the player who controls it. An effect that has applied is not
/// stopped, and one ending is no effect being applied: control goes back to whoever the effects still applying leave the
/// permanent with, the protecting player's or not (Guardian Beast, the owner's ruling of 2026-12-04; that a resolved effect
/// begins and waits, rather than never beginning, is the reading of #3075). Asked only of an effect that has never applied
/// to the permanent, as it would change its controller, so the battlefield is searched then.
pub fn cant_gain_control(q: &dyn Query, cards: &'static CardTable, permanent: ObjectId, player: PlayerId) -> bool {
    any_static(q, cards, RuleList::ControlBans, |d| d.control_bans, |rule, asker| q.state().in_game(asker.controller) && rule(q, asker, permanent, player))
}

/// Whether `player` can't lose life (CR 119.8): a static ability of a permanent with its abilities, or of an emblem, says so
/// (`CardDef::cant_lose_life`: Platinum Emperion's "your life total can't change"). Asked only when a player would lose or
/// pay life.
pub fn cant_lose_life(q: &dyn Query, cards: &'static CardTable, player: PlayerId) -> bool {
    any_static(q, cards, RuleList::CantLoseLife, |d| d.cant_lose_life, |rule, asker| rule(q, asker, player))
}

/// Whether `creature` may attack `defender` - a player, planeswalker or battle (CR 508.1b) - as though it didn't have
/// defender (CR 702.3b, 609.4): a resolved effect says it can attack this turn so, whatever it attacks
/// (`EffectKind::CanAttackDespiteDefender`, Assault Formation's {G} ability), or a static ability of a permanent on the
/// battlefield says so of that attack (`CardDef::attacks_despite_defender`: Demon Wall's "as long as this creature has a
/// counter on it", of every attack; Weathered Sentinels' "players who attacked you during their last turn", of those players
/// alone), which stops when the permanent leaves or loses its abilities (CR 611.3a, 613.1f). It is a permission about
/// attacking alone: the creature keeps defender, which everything else still sees (CR 609.4), it may make only the attacks
/// some permission names, and nothing here lifts any other restriction on attacking (CR 508.1a, 508.1c). Asked only of a
/// creature with defender, so the battlefield is searched then.
pub fn may_attack_despite_defender(q: &dyn Query, cards: &'static CardTable, creature: ObjectId, defender: Target) -> bool {
    let s = q.state();
    if s.effects.iter().any(|e| e.affected == creature && e.kind == EffectKind::CanAttackDespiteDefender) {
        return true;
    }
    s.battlefield().iter().any(|&id| {
        cards.texts_linked(s, id).map(|(c, by)| RuleText::of(q, id, c, by)).any(|t| {
            !t.def.attacks_despite_defender.is_empty() && !q.lost_all_abilities(id) && {
                t.def.attacks_despite_defender.iter().enumerate().any(|(k, rule)| rule(q, &t.asker(q, RuleList::AttacksDespiteDefender, k), creature, defender))
            }
        })
    })
}

/// Live sources of attack-only summoning-sickness exceptions (CR 302.6, 609.4).
/// Asked lazily only when an otherwise eligible creature is summoning sick.
/// Empty sources allocate nothing and read no extra characteristics.
pub(crate) fn attack_haste_sources(cx: &Cx) -> Vec<RuleText> {
    sources(cx, &[RuleList::AttacksAsThoughHaste]).collect()
}

/// A rule a resolved spell or ability made that attacking a player costs mana (CR 508.1d, 508.1h, 611.2c;
/// `LastingRuleKind::AttackingYouCosts`): the effect, the player it protects (named as it resolved), its cost for each
/// creature, and the set of creatures it takes in.
struct LastingAttackCost<'a> {
    effect: &'a ContinuousEffect,
    /// The card whose `lasting_rules` hold the rule, and which of them it is.
    card: CardId,
    index: u8,
    player: PlayerId,
    cost: ManaCost,
    applies: OpenSet,
}

impl LastingAttackCost<'_> {
    /// Whether `attacker` attacking `target` pays this rule's cost: an attack on the protected player itself (never one on
    /// their planeswalkers or battles), by a creature the rule's set takes in as attackers are declared (CR 611.2c).
    fn taxes(&self, q: &dyn Query, attacker: ObjectId, target: Target) -> bool {
        target == Target::Player(self.player) && {
            let reads = WithWords::effect(q, self.effect);
            (self.applies)(&reads, &self.asker(q), Target::Player(self.player), attacker)
        }
    }

    /// Who asks it: the rule its card lists (`lasting_asker`).
    fn asker(&self, q: &dyn Query) -> Asker {
        lasting_asker(q, self.effect, RuleList::LastingRules, self.card, usize::from(self.index))
    }
}

/// The rules resolved spells and abilities made that attacking a player costs mana, in force now: one for each such effect,
/// so two of them add up. A scan of the game's continuous effects, empty (and unallocated) in nearly every game.
fn lasting_attack_costs<'a>(q: &'a dyn Query, cards: &'static CardTable) -> Vec<LastingAttackCost<'a>> {
    q.state()
        .effects
        .iter()
        .filter_map(|effect| match effect.kind {
            EffectKind::LastingRule { card, index, about: Target::Player(player) } => match cards.get(card).lasting_rules.get(index as usize) {
                Some(&LastingRule { rule: LastingRuleKind::AttackingYouCosts(cost), applies, .. }) => {
                    Some(LastingAttackCost { effect, card, index, player, cost, applies })
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// What each attack open to the active player's creatures costs to declare (CR 508.1d, 508.1h): for each of `eligible`
/// and each of `targets`, every static ability of a permanent on the battlefield that makes that attack cost something
/// (`CardDef::attack_costs`: Propaganda's "creatures can't attack you unless their controller pays {2} for each creature
/// they control that's attacking you"), and every rule a resolved spell or ability made that does (CR 611.2c,
/// `LastingRuleKind::AttackingYouCosts`: Summon: Yojimbo's), added up, with the first such permanent - or the first such
/// rule's source - named as the cost's source. Attacks that cost nothing have no entry. A board with no such permanent and
/// a game with no such rule, nearly every game, makes no list.
pub fn attack_costs(cx: &Cx, eligible: &[ObjectId], targets: &[Target]) -> Vec<AttackCost> {
    let taxes: Vec<RuleText> = sources(cx, &[RuleList::AttackCosts, RuleList::AttackCostRules]).collect();
    let lasting = lasting_attack_costs(cx, cx.cards());
    if taxes.is_empty() && lasting.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for &attacker in eligible {
        for &target in targets {
            let mut total = ManaCost::ZERO;
            let mut first = None;
            for t in &taxes {
                for (k, rule) in t.def.attack_costs.iter().enumerate() {
                    if let Some(cost) = rule(cx, &t.asker(cx, RuleList::AttackCosts, k), attacker, target)
                        && !cost.is_zero()
                    {
                        total = total.plus(&cost);
                        first.get_or_insert(t.id);
                    }
                }
                for (k, rule) in t.def.attack_cost_rules.iter().enumerate() {
                    if (rule.applies)(cx, &t.asker(cx, RuleList::AttackCostRules, k), attacker, target) {
                        total = total.plus(&rule.cost.total_mana());
                        // A zero mana total can still owe a nonmana cost.
                        first.get_or_insert(t.id);
                    }
                }
            }
            for rule in &lasting {
                if rule.taxes(cx, attacker, target) {
                    total = total.plus(&rule.cost);
                    first.get_or_insert(rule.effect.source);
                }
            }
            if let Some(source) = first {
                // What it comes to: an {X} its text defines is in the generic mana already (`ManaCost::comes_to`), and
                // whether it was one is the payment's to know (`lock_attack_costs`, `pay::executor::pay_combat_costs`) and the
                // advice's (`AttackCost::contains_x`: mana for "costs that contain {X}" may pay a total with it, CR 106.6).
                out.push(AttackCost { attacker, target, cost: total.comes_to(), source, contains_x: total.x > 0 });
            }
        }
    }
    out
}

/// What each block the restrictions allow costs to declare (CR 509.1d): for each of `allowed`, every static ability of a
/// permanent on the battlefield that makes that block cost something (`CardDef::block_costs`: Hipparion's "this creature
/// can't block creatures with power 3 or greater unless you pay {1}"), an entry for each, numbered for the ability it is
/// (`BlockCost::ability`) so that each ability is paid once for each creature it taxes, however many attackers that creature
/// blocks. Blocks that cost nothing have no entry. A board with no such permanent, nearly every board, makes no list.
pub fn block_costs(cx: &Cx, allowed: &[(ObjectId, ObjectId)]) -> Vec<BlockCost> {
    let taxes: Vec<RuleText> = sources(cx, &[RuleList::BlockCosts]).collect();
    if taxes.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut ability = 0u32;
    for t in &taxes {
        for (k, rule) in t.def.block_costs.iter().enumerate() {
            let asker = t.asker(cx, RuleList::BlockCosts, k);
            for &(blocker, attacker) in allowed {
                if let Some(cost) = rule(cx, &asker, blocker, attacker)
                    && !cost.is_zero()
                {
                    out.push(BlockCost { blocker, attacker, cost, source: t.id, ability });
                }
            }
            ability += 1;
        }
    }
    out
}

/// The static ability a cost to block of `block_costs` is (`BlockCost::ability`, its place among them all as they are
/// counted there), by its place in its source's text: what its payment is asked as. None where the board no longer has it.
pub(crate) fn block_cost_asks(cx: &Cx, cost: &BlockCost) -> Option<Asking> {
    let mut first = 0;
    for t in sources(cx, &[RuleList::BlockCosts]) {
        let n = t.def.block_costs.len();
        let at = cost.ability as usize;
        if t.id == cost.source && (first..first + n).contains(&at) {
            return Some(t.plain_asker(cx, RuleList::BlockCosts, at - first).asks());
        }
        first += n;
    }
    None
}

/// Each fixed rule contributes separately for each chosen attack. Keep the
/// provider and its linked text after locking, even if payment removes it.
pub(crate) struct LockedAttackPayment {
    pub source: ObjectId,
    /// What asks for it: the rule of `source` that imposes it, or the attacker's ability that offered it (enlist, exert).
    pub asks: Asking,
    pub attacker: ObjectId,
    pub chosen: Option<ObjectId>,
    pub by: Option<Linked>,
    pub cost: Cost,
    /// Each permanent in a grouped component is attributed to its corresponding attack.
    pub grouped_attackers: Vec<ObjectId>,
    pub group_rule: Option<&'static AttackPayment>,
}

pub(crate) struct LockedAttackCosts {
    pub mana: ManaCost,
    /// The first permanent (or effect's source) whose rule taxes an attack, named as the total's source, with that rule.
    pub source: Option<(ObjectId, Asking)>,
    pub fixed: Vec<LockedAttackPayment>,
    pub attackers: Vec<ObjectId>,
}

pub(crate) fn lock_attack_costs(cx: &Cx, attacks: &[(ObjectId, Target)]) -> LockedAttackCosts {
    let mut total = LockedAttackCosts { mana: ManaCost::ZERO, source: None, fixed: Vec::new(), attackers: Vec::new() };
    // No live source means no allocation, even when the card table contains
    // thousands of unused taxing cards. Read only chosen attack/defender pairs.
    for t in sources(cx, &[RuleList::AttackCostRules, RuleList::AttackCosts]) {
        let (source, by) = (t.id, t.by);
        for &(attacker, target) in attacks {
            let mut taxed = None;
            for (k, rule) in t.def.attack_costs.iter().enumerate() {
                let asker = t.asker(cx, RuleList::AttackCosts, k);
                if let Some(cost) = rule(cx, &asker, attacker, target) && !cost.is_zero() {
                    total.mana = total.mana.plus(&cost);
                    taxed = taxed.or(Some(asker.asks()));
                }
            }
            for (k, rule) in t.def.attack_cost_rules.iter().enumerate() {
                let asker = t.asker(cx, RuleList::AttackCostRules, k);
                let asks = asker.asks();
                if (rule.applies)(cx, &asker, attacker, target) {
                    if rule.grouped && let Some(part) = rule.cost.parts.chosen_permanents() {
                        let per = part.n;
                        if let Some(group) = total.fixed.iter_mut().find(|p| p.source == source && p.by == by
                            && p.group_rule.is_some_and(|r| std::ptr::eq(r, rule))) {
                            group.cost.parts = group.cost.parts.map(|p| if p.rule.does.chooses_permanents() { cantrip_api::pay::PayPart { n: p.n + per, ..p } } else { p });
                            group.grouped_attackers.extend(std::iter::repeat_n(attacker, per as usize));
                        } else {
                            total.fixed.push(LockedAttackPayment { source, asks, attacker, chosen: None, by, cost: rule.cost,
                                grouped_attackers: vec![attacker; per as usize], group_rule: Some(rule) });
                        }
                    } else {
                        total.fixed.push(LockedAttackPayment { source, asks, attacker, chosen: None, by, cost: rule.cost,
                            grouped_attackers: Vec::new(), group_rule: None });
                    }
                    total.mana = total.mana.plus(&rule.cost.total_mana());
                    taxed = taxed.or(Some(asks));
                }
            }
            if let Some(asks) = taxed {
                total.source.get_or_insert((source, asks));
                if !total.attackers.contains(&attacker) { total.attackers.push(attacker); }
            }
        }
    }
    // The rules resolved spells and abilities made (`LastingRuleKind::AttackingYouCosts`), each its own cost for each creature
    // it taxes, locked in with the rest (CR 508.1h): the rule ending, or its source leaving, while mana is made changes nothing.
    for rule in lasting_attack_costs(cx, cx.cards()) {
        for &(attacker, target) in attacks {
            if rule.taxes(cx, attacker, target) {
                total.mana = total.mana.plus(&rule.cost);
                total.source.get_or_insert((rule.effect.source, rule.asker(cx).asks()));
                if !total.attackers.contains(&attacker) { total.attackers.push(attacker); }
            }
        }
    }
    total
}

/// The permanents each attack of `eligible` on `targets` would cost the active player (CR 508.1h), one entry for each rule
/// that asks some (`CardDef::attack_cost_rules`, each a mana cost and one sacrifice), with the permanents that could pay it
/// now: what `AttackRules::unpaid` judges a declaration payable by (CR 508.1j, 118.3). Each rule's candidates are found
/// once, by the filter the payment chooses them with (`pay::offer::sacrifice_candidates`), from that rule's source.
pub(crate) fn attack_sacrifices(cx: &Cx, eligible: &[ObjectId], targets: &[Target]) -> Vec<cantrip_state::AttackSacrifice> {
    let active = cx.s().turn.active;
    let mut out = Vec::new();
    for t in sources(cx, &[RuleList::AttackCostRules]) {
        let (source, by) = (t.id, t.by);
        // The words the rule reads its permanents by (CR 612.1), for its caption (`AttackSacrifice::words`): looked up only
        // once a text-changing effect has been made in the game (`GameState::text_changed`).
        let words = if cx.s().text_changed { Query::words(cx, source) } else { Words::NONE };
        for (k, rule) in t.def.attack_cost_rules.iter().enumerate() {
            let Some(p) = rule.cost.parts.chosen_permanents() else { continue };
            let asker = t.asker(cx, RuleList::AttackCostRules, k);
            let mut candidates = None;
            for &attacker in eligible {
                for &target in targets {
                    if (rule.applies)(cx, &asker, attacker, target) {
                        let candidates = candidates.get_or_insert_with(|| crate::pay::offer::sacrifice_candidates(cx, active, source, by, asker.asks(), &rule.cost)).clone();
                        out.push(cantrip_state::AttackSacrifice { attacker, target, source, count: p.n, candidates, one: rule.one, many: rule.many, words });
                    }
                }
            }
        }
    }
    out
}

/// What `player` may spend as though it were mana of another kind to pay a cost for `source` (CR 609.4b): mana of any color,
/// or of any type, to activate an ability of it, to cast it (a spell on the stack), or anything else (`purpose`, worked out
/// only where a permanent has such a rule: nearly never).
pub fn spend_any_mana_for(cx: &Cx, player: PlayerId, source: ObjectId, purpose: impl FnOnce() -> SpendingFor) -> AnyMana {
    let spenders = any_mana_spenders(cx);
    if spenders.is_empty() {
        return AnyMana::No;
    }
    lets_spend_any_mana(cx, &spenders, &SpendingAsked { player, source: Some(source), purpose: purpose() })
}

/// What `player` may spend as though it were mana of another kind for every payment, whatever it is for (CR 609.4b:
/// Mycosynth Lattice), of the `spenders` (from `any_mana_spenders`): what the advice of what can be paid reads once
/// (`Available`).
pub fn spend_any_mana_always(cx: &Cx, spenders: &[RuleText], player: PlayerId) -> AnyMana {
    lets_spend_any_mana(cx, spenders, &SpendingAsked { player, source: None, purpose: SpendingFor::Other })
}

/// The permanents whose static abilities may let a player spend mana as though it were mana of another kind (CR 609.4b): found
/// from the battlefield, and empty (so unallocated) in nearly every game. Asked once, then `lets_spend_any_mana` per payment,
/// and `spend_as_though` where it is not empty.
pub fn any_mana_spenders(cx: &Cx) -> Vec<RuleText> {
    sources(cx, &[RuleList::SpendAnyMana, RuleList::SpendAsThough]).collect()
}

/// For each type of mana (as `Mana` orders them), the other types the `spenders` (from `any_mana_spenders`) let `player`
/// spend a unit of it as though it were, for every payment (CR 609.4b, `CardDef::spend_as_though`: Sunglasses of Urza's white
/// as though red), a bit for each `Mana`. One that satisfies another applies with it (CR 609.4a): white as though red, and
/// red as though green, let white be spent as though green. All zero where no such rule applies - and never asked then.
pub fn spend_as_though(q: &dyn Query, spenders: &[RuleText], player: PlayerId) -> [u8; 6] {
    let mut extra = [0u8; 6];
    for t in spenders {
        for (k, rule) in t.def.spend_as_though.iter().enumerate() {
            let asker = t.asker(q, RuleList::SpendAsThough, k);
            for mana in Mana::ALL {
                for other in Mana::ALL.into_iter().filter(|&t| t != mana) {
                    if rule(q, &asker, player, mana, other) {
                        extra[mana as usize] |= 1 << other as u8;
                    }
                }
            }
        }
    }
    // Spent as though it were a type that may in turn be spent as though it were another (CR 609.4a).
    loop {
        let before = extra;
        for m in 0..6 {
            for t in (0..6).filter(|&t| before[m] & (1 << t) != 0) {
                extra[m] |= before[t] & !(1 << m);
            }
        }
        if extra == before {
            return extra;
        }
    }
}

/// What the `spenders` (from `any_mana_spenders`) let the payment `spending` be made with, as though the mana spent were of
/// another kind (CR 609.4b): the widest any rule gives - mana of any type over any color over none. `q` is what the rule
/// reads the payment's source through: a view of the face a card would be cast as, where its castability is judged as a
/// face other than the card itself (CR 712.8c, 709.3a, 716.4).
pub fn lets_spend_any_mana(q: &dyn Query, spenders: &[RuleText], spending: &SpendingAsked) -> AnyMana {
    spenders
        .iter()
        .flat_map(|t| t.def.spend_any_mana.iter().enumerate().map(move |(k, rule)| rule(q, &t.asker(q, RuleList::SpendAnyMana, k), spending)))
        .max()
        .unwrap_or(AnyMana::No)
}

/// Whether `player` may activate the abilities of `creature` as though it had haste (CR 302.6): a static ability of a
/// permanent `player` controls says so.
pub fn activates_as_though_haste(cx: &Cx, player: PlayerId, creature: ObjectId) -> bool {
    sources(cx, &[RuleList::ActivateAsThoughHaste]).any(|t| {
        t.controller == player && t.def.activate_as_though_haste.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::ActivateAsThoughHaste, k), creature))
    })
}

/// Whether `creature` stations permanents using its toughness rather than its power (CR 702.184c): a static ability of a
/// permanent on the battlefield says so (`CardDef::stations_by_toughness`), asked as the station ability resolves, of the
/// creature as it last existed on the battlefield if it has left.
pub fn stations_by_toughness(cx: &Cx, creature: ObjectId) -> bool {
    sources(cx, &[RuleList::StationsByToughness]).any(|t| {
        t.def.stations_by_toughness.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::StationsByToughness, k), creature))
    })
}

/// What `creature` assigns as combat damage (CR 510.1a): its power, or its toughness if it has the ability to
/// (`Keyword::AssignsDamageByToughness`, printed or granted, as the layers left it), a static ability of a permanent says so
/// (`CardDef::damage_by_toughness`), or an effect about its controller does (`EffectKind::CreaturesAssignDamageByToughness`).
/// An "as though its power were positive" rule (CR 609.4) uses negative power's magnitude only when assigning by power;
/// every other procedure still reads its actual negative power (CR 107.1b).
pub fn combat_damage_of(cx: &Cx, creature: ObjectId) -> u32 {
    let c = cx.chars(creature);
    let by_toughness = c.has(Keyword::AssignsDamageByToughness) || sources(cx, &[RuleList::DamageByToughness]).any(|t| {
        t.def.damage_by_toughness.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::DamageByToughness, k), creature))
    }) || (c.toughness.unwrap_or(0) > c.power.unwrap_or(0)
        && cx.s().effects.iter().any(|e| e.kind == EffectKind::CreaturesAssignDamageByToughness && e.controller == cx.s().obj(creature).controller));
    if by_toughness {
        return c.toughness.unwrap_or(0).max(0) as u32;
    }
    let power = c.power.unwrap_or(0);
    if power < 0 && sources(cx, &[RuleList::DamageByAbsolutePower]).any(|t| {
        t.def.damage_by_absolute_power.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::DamageByAbsolutePower, k), creature))
    }) {
        return power.unsigned_abs();
    }
    power.max(0) as u32
}

/// What `creature`, with `power`, counts as towards a crew, saddle or station cost of `permanent` (CR 702.122b, 702.171a,
/// 702.184a): its power, or what a static ability of its own makes it count as - "Sulu stations Spacecraft and crews
/// Vehicles as though his power were tripled" (Sulu, Heroic Helmsman, `CardDef::tap_power`). Such an ability is about the
/// creature that has it and no other, so only `creature`'s own are asked, while it is on the battlefield with its abilities
/// (CR 613.1f). Asked of each creature tapped for such a cost.
pub fn tapped_power(cx: &Cx, creature: ObjectId, power: i32, permanent: ObjectId) -> i32 {
    let obj = cx.s().obj(creature);
    if !obj.zone.is(ZoneKind::Battlefield) || obj.became.is_some() || obj.last_known.is_some() {
        return power;
    }
    source_texts(cx, creature, |c| !cx.card(c).tap_power.is_empty()).fold(power, |power, t| {
        t.def.tap_power.iter().enumerate().fold(power, |power, (k, rule)| rule(cx, &t.asker(cx, RuleList::TapPower, k), power, permanent))
    })
}

/// The card types `player` may cast as though they had flash (CR 307.5, 702.8): from effects that gave them that.
pub fn flash_types(cx: &Cx, player: PlayerId) -> TypeSet {
    flash_type_grants(cx, player).fold(TypeSet::NONE, |types, (_, t)| TypeSet(types.0 | t.0))
}

/// Each effect that lets `player` cast spells of some card types as though they had flash (CR 307.5, 702.8): its source and
/// the types.
pub fn flash_type_grants<'a>(cx: &'a Cx, player: PlayerId) -> impl Iterator<Item = (ObjectId, TypeSet)> + 'a {
    cx.s().effects.iter().filter_map(move |e| match e.kind {
        EffectKind::CastAsThoughFlash(t) if e.controller == player => Some((e.source, t)),
        _ => None,
    })
}

/// The permanents whose static abilities let their controller cast some spells as though they had flash (CR 307.5): found
/// from the battlefield, and empty (so unallocated) in nearly every game. Asked once per question, then `grants_flash` per card.
pub fn flash_granters(cx: &Cx) -> Vec<RuleText> {
    sources(cx, &[RuleList::FlashRules]).collect()
}

/// The permanents whose static abilities give spells abilities as they are cast (`CardDef::spell_gains`, CR 610.5): found from
/// the battlefield, as `flash_granters` are, and empty in nearly every game.
pub fn spell_gainers<'a>(cx: &'a Cx) -> impl Iterator<Item = RuleText> + 'a {
    sources(cx, &[RuleList::SpellGains])
}

/// Whether one of the `granters` (from `flash_granters`) lets `player` cast `spell` as though it had flash (CR 307.5, 601.3b,
/// 702.8), asked of the spell it would be on the stack under `player` (CR 601.3e, `cast::as_cast::SpellsAsCast`).
pub fn grants_flash(q: &dyn Query, granters: &[RuleText], player: PlayerId, spell: ObjectId) -> bool {
    granters.iter().any(|t| t.def.flash_rules.iter().enumerate().any(|(k, rule)| rule(q, &t.asker(q, RuleList::FlashRules, k), spell, player)))
}

/// The permanents on the battlefield with a static ability that lets a player pay another cost rather than an activated
/// ability's activation cost (`CardDef::ability_alternatives`, CR 118.9, 602.2b), with their controllers: empty, so unallocated,
/// in nearly every game.
pub fn activation_alternative_sources(cx: &Cx) -> Vec<RuleText> {
    sources(cx, &[RuleList::AbilityAlternatives]).collect()
}

/// Each cost one of `alternative_sources` lets `player` pay rather than the activation cost of this ability of `permanent`
/// (CR 118.9, 602.2b), with the `Grant` that names it (the permanent and `AbilityRef::ability_alternative`): each a way of
/// activating it of its own.
pub fn activation_alternatives(
    cx: &Cx,
    alternative_sources: &[RuleText],
    player: PlayerId,
    permanent: ObjectId,
    def: &ActivatedDef,
) -> Vec<(Grant, ManaCost)> {
    let mut all = Vec::new();
    for t in alternative_sources {
        for (k, rule) in t.def.ability_alternatives.iter().enumerate() {
            if let Some(cost) = rule(cx, &t.asker(cx, RuleList::AbilityAlternatives, k), player, permanent, def) {
                all.push((Grant { object: t.id, ability: AbilityRef::ability_alternative(t.card, k) }, cost));
            }
        }
    }
    all
}

/// The cost the alternative `grant` names (`activation_alternatives`) lets `player` pay for this ability of `permanent`
/// now, read from the permanent's card: none where it no longer offers one.
pub fn named_activation_alternative(q: &dyn Query, grant: Grant, player: PlayerId, permanent: ObjectId, def: &ActivatedDef) -> Option<ManaCost> {
    let k = grant.ability.as_ability_alternative()?;
    let rule = q.card(grant.ability.card).ability_alternatives.get(k)?;
    let obj = q.state().obj(grant.object);
    if !obj.zone.is(ZoneKind::Battlefield) || q.lost_all_abilities(grant.object) {
        return None;
    }
    // Asked as the card it is printed on: a merged permanent's component's by its own link (CR 607.1, 702.140e).
    let by = q.state().merge_of(grant.object).map(|_| Linked { object: grant.object, text: q.linked_card(grant.ability.card), acquired: Acquired::OWN }).filter(|&l| l != q.text_linked(grant.object));
    let t = RuleText { id: grant.object, controller: obj.controller, card: grant.ability.card, def: q.card(grant.ability.card), by };
    rule(q, &t.asker(q, RuleList::AbilityAlternatives, k), player, permanent, def)
}

/// Whether a static ability lets `player` activate this sorcery-speed ability whenever they could cast an instant.
pub fn instant_activation(cx: &Cx, player: PlayerId, source: ObjectId, index: u8) -> bool {
    for t in sources(cx, &[RuleList::InstantActivation]) {
        if t.def.instant_activation.iter().enumerate().any(|(k, rule)| rule(cx, &t.asker(cx, RuleList::InstantActivation, k), source, index, player)) {
            return true;
        }
    }
    false
}

/// Whether an effect lets `player` activate the loyalty abilities of `planeswalker`, a permanent they control, any time they
/// could cast an instant (`EffectKind::InstantLoyalty`, CR 606.3, 611.2c). Read from the effects in force, so a game with
/// none pays one pass over them, and only when a loyalty ability is asked about outside sorcery timing.
pub fn instant_loyalty(cx: &Cx, player: PlayerId, planeswalker: ObjectId) -> bool {
    cx.s().effects.iter().any(|e| match e.kind {
        EffectKind::InstantLoyalty(kind) if e.controller == player => {
            let c = cx.chars(planeswalker);
            c.is(CardType::Planeswalker) && kind.is_none_or(|t| c.has_subtype(t))
        }
        _ => false,
    })
}

/// The permanents whose cards forbid activating abilities (CR 602.5): found from the board, not the card table, and empty
/// (so unallocated) in nearly every game. Asked once per question, then `activation_barred` per ability.
pub fn activation_forbidders(cx: &Cx) -> Vec<ObjectId> {
    cx.s()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| {
            let obj = cx.s().obj(id);
            cx.cards().texts(cx.s(), obj).any(|c| cx.cards().activation_rules[c.0 as usize]) && !cx.lost_all_abilities(id)
        })
        .collect()
}

/// Whether one of the `forbidders` (from `activation_forbidders`) stops `activator` activating `source`'s ability `def` (CR 602.5).
pub fn activation_barred(cx: &Cx, forbidders: &[ObjectId], activator: PlayerId, source: ObjectId, def: &ActivatedDef) -> bool {
    // A special action is no activated ability (CR 116.2, 602.1): what forbids activating abilities (CR 602.5) - an effect on
    // the object, a static ability's rule - forbids none of them. Turning a face-down creature face up, foretelling,
    // suspending, plotting and unlocking a door stay allowed; what stops the cast suspend needs is judged as a cast is.
    if def.special_action {
        return false;
    }
    // "Its activated abilities can't be activated", from a resolved effect on the object itself, and "power-up abilities can't be
    // activated", from one on the game, in the extra turn it is about and no other (CR 602.5, 611.2).
    let extra = cx.s().turn.extra;
    let barred = |e: &ContinuousEffect| match e.kind {
        EffectKind::CantActivateAbilities => e.affected == source,
        EffectKind::CantActivatePowerUp => def.power_up && e.duration == Duration::EndOfExtraTurn(extra),
        _ => false,
    };
    if cx.s().effects.iter().any(barred) {
        return true;
    }

    forbidders.iter().any(|&id| {
        cx.cards().texts_linked(cx.s(), id).any(|(c, by)| {
            let t = RuleText::of(cx, id, c, by);
            t.def.activation_rules.iter().enumerate().any(|(k, rule)| !rule(cx, &t.asker(cx, RuleList::ActivationRules, k), activator, source, def))
        })
    })
}

/// Whether `source` is a land `player` controls on the battlefield (CR 205.2a, 108.4): what a mana ability must be of while
/// `player` plays a card with the mana of their lands alone (`EffectKind::LandManaOnly`).
#[cold]
#[inline(never)]
pub(crate) fn land_of(cx: &Cx, source: ObjectId, player: PlayerId) -> bool {
    let obj = cx.s().obj(source);
    obj.zone.is(ZoneKind::Battlefield) && obj.controller == player && cx.chars(source).is(CardType::Land)
}

/// Whether `player` is playing a card with the mana of their lands alone (`EffectKind::LandManaOnly`, Word of Command): the
/// mana abilities they have of their own (CR 605.1a, 611.2a) are no land's, and may not be activated meanwhile.
#[inline]
pub fn land_mana_only(cx: &Cx, player: PlayerId) -> bool {
    // Only a resolution makes such a play: `cast::cast_during_resolution` makes the effect and ends it within its frame, so
    // while any other frame runs there is none to look for - the priority offers' advice among it. Asked outside a run (a
    // question waiting: the resolution's own), it is looked for.
    let in_frame = cx.s().agenda.get(cx.frame).map(|f| f.kind);
    !matches!(in_frame, Some(k) if !matches!(k, cantrip_state::FrameKind::Resolve { .. })) && land_mana_only_effect(cx, player)
}

/// Whether an effect has `player` play a card with the mana of their lands alone (`land_mana_only`), looked for only where one
/// could be: out of line, as nearly every frame never looks.
#[inline(never)]
fn land_mana_only_effect(cx: &Cx, player: PlayerId) -> bool {
    cx.s().effects.iter().any(|e| matches!(e.kind, EffectKind::LandManaOnly { player: p, .. } if p == player))
}

/// The permanents on the battlefield with a static ability that restricts attacking and their abilities (CR 508.1c, 613.1f;
/// `CardDef::attack_rules`), each text that has one. Nearly every board has none.
fn attack_restrictors(q: &dyn Query, cards: &CardTable) -> Vec<RuleText> {
    q.state()
        .battlefield()
        .iter()
        .flat_map(|&id| {
            cards
                .texts_linked(q.state(), id)
                .filter(move |(card, _)| cards.attack_rules[card.0 as usize] && !q.lost_all_abilities(id))
                .map(move |(card, by)| RuleText::of(q, id, card, by))
        })
        .collect()
}

/// The permanents on the battlefield with a static ability that goads creatures (`CardDef::goads`, CR 701.15a), each text
/// that has one: every text the permanent has (CR 707.2, 613.2a: a copy's, a merged permanent's components', an exception's),
/// and none of one that has lost its abilities (CR 613.1f). Nearly every board has none.
pub fn goad_sources(q: &dyn Query, cards: &CardTable) -> Vec<RuleText> {
    q.state()
        .battlefield()
        .iter()
        .flat_map(|&id| {
            cards
                .texts_linked(q.state(), id)
                .filter(move |(card, _)| cards.goads[card.0 as usize] && !q.lost_all_abilities(id))
                .map(move |(card, by)| RuleText::of(q, id, card, by))
        })
        .collect()
}

/// Every player goading `creature` (CR 701.15a), in seat order, each once (CR 701.15d): the goader of a resolved goad effect,
/// and the controller of a source among `sources` (`goad_sources`) whose static ability says the creature is goaded (CR
/// 701.15b).
pub fn goaders_among(q: &dyn Query, sources: &[RuleText], creature: ObjectId) -> Vec<PlayerId> {
    let effects = q.state().effects.iter().filter(|e| e.affected == creature && e.kind == EffectKind::Goaded).map(|e| e.controller);
    let statics = sources.iter().filter(|t| t.def.goads.iter().enumerate().any(|(k, rule)| rule(q, &t.asker(q, RuleList::Goads, k), creature))).map(|t| t.controller);
    let mut goaders: Vec<PlayerId> = effects.chain(statics).collect();
    goaders.sort_unstable_by_key(|p| p.0);
    goaders.dedup();
    goaders
}

/// Every player goading `creature` now (`goaders_among` the battlefield's `goad_sources`).
pub fn goaders(q: &dyn Query, cards: &CardTable, creature: ObjectId) -> Vec<PlayerId> {
    goaders_among(q, &goad_sources(q, cards), creature)
}

/// Whether every restriction of `restrictors` lets `creature` attack `at` (CR 508.1c).
fn restrictors_allow(q: &dyn Query, restrictors: &[RuleText], creature: ObjectId, at: Target) -> bool {
    restrictors.iter().all(|t| t.def.attack_rules.iter().enumerate().all(|(k, rule)| rule(q, &t.asker(q, RuleList::AttackRules, k), creature, at)))
}

/// What the static abilities of the permanents on the battlefield forbid `creatures` to attack among `targets` (CR 508.1c):
/// each attack some attack rule of a permanent that has not lost its abilities (CR 613.1f) says no to, asked with that
/// permanent's `Asker` ("this creature can't attack unless ...", Patchwork Beastie; "creatures with flying can't attack
/// you", Storm, Windrider). A creature none of whose attacks is left can't attack at all.
pub fn attacks_barred(q: &dyn Query, cards: &CardTable, creatures: &[ObjectId], targets: &[Target]) -> Vec<(ObjectId, Target)> {
    let restrictors = attack_restrictors(q, cards);
    let mut barred = lasting_rules_barring_attacks(q, cards, creatures, targets);
    if restrictors.is_empty() {
        return barred;
    }
    for &creature in creatures {
        for &at in targets {
            if !restrictors_allow(q, &restrictors, creature, at) && !barred.contains(&(creature, at)) {
                barred.push((creature, at));
            }
        }
    }
    barred
}

/// Attacks forbidden by resolved rules (CR 508.1c, 611.2c): Chronomantic Escape's open set is asked
/// as attackers are declared; Promise of Loyalty names individual objects. Neither grants an ability,
/// and both outlive their source. The named player is fixed on resolution; their planeswalkers, if the
/// wording includes them, are read under their current controller and types. Battles are not included.
pub fn lasting_rules_barring_attacks(q: &dyn Query, cards: &CardTable, creatures: &[ObjectId], targets: &[Target]) -> Vec<(ObjectId, Target)> {
    let mut barred = Vec::new();
    for e in &q.state().effects {
        let (player, planeswalkers) = match e.kind {
            EffectKind::CantAttackPlayer { player, planeswalkers } => (player, planeswalkers),
            EffectKind::LastingRule { card, index, about: Target::Player(player) } => match cards.get(card).lasting_rules.get(index as usize).map(|r| r.rule) {
                Some(LastingRuleKind::CantAttackYou) => (player, false),
                Some(LastingRuleKind::CantAttackYouOrPlaneswalkers) => (player, true),
                _ => continue,
            },
            _ => continue,
        };
        for &creature in creatures {
            let applies = match e.kind {
                EffectKind::CantAttackPlayer { .. } => e.affected == creature,
                EffectKind::LastingRule { card, index, about } => {
                    let reads = WithWords::effect(q, &e);
                    (cards.get(card).lasting_rules[index as usize].applies)(&reads, &lasting_asker(q, e, RuleList::LastingRules, card, usize::from(index)), about, creature)
                },
                _ => unreachable!(),
            };
            if !applies { continue; }
            for &at in targets {
                let protected = match at {
                    Target::Player(p) => p == player,
                    Target::Object(id) => planeswalkers && q.controller(id) == player && q.chars(id).is(CardType::Planeswalker),
                    _ => false,
                };
                if protected && !barred.contains(&(creature, at)) { barred.push((creature, at)); }
            }
        }
    }
    barred
}

/// Whether the static abilities of the permanents on the battlefield let `creature` attack any of `targets` (CR 508.1c),
/// or `targets` is empty; the targets are worked out only where some permanent restricts attacking.
pub fn attack_rules_allow_any(q: &dyn Query, cards: &CardTable, creature: ObjectId, targets: impl FnOnce() -> Vec<Target>) -> bool {
    let restrictors = attack_restrictors(q, cards);
    if restrictors.is_empty() && q.state().effects.is_empty() {
        return true;
    }
    let targets = targets();
    let barred = lasting_rules_barring_attacks(q, cards, &[creature], &targets);
    targets.is_empty() || targets.iter().any(|&at| !barred.contains(&(creature, at)) && restrictors_allow(q, &restrictors, creature, at))
}

/// The requirements to block that the static abilities of the permanents on the battlefield with their abilities (CR 613.1f)
/// put on the blocks among `allowed` (CR 509.1c, `CardDef::block_requirements`: Lure's "all creatures able to block enchanted
/// creature do so"): one for each permanent and each block it requires, so two Lures on a creature make two of each creature
/// able to block it. A board with no such permanent, nearly every board, makes none.
pub fn block_requirements(cx: &Cx, allowed: &[(ObjectId, ObjectId)]) -> Vec<RequiredBlock> {
    let rules: Vec<RuleText> =
        sources(cx, &[RuleList::BlockRequirements, RuleList::MustBeBlocked]).collect();
    let mut required = Vec::new();
    for t in &rules {
        // Each read in its own text (`StaticAsker`), though its rules are given only their source.
        let _own_text = cx.others_text();
        for &(blocker, attacker) in allowed {
            if t.def.block_requirements.iter().any(|rule| rule(cx, t.id, blocker, attacker)) {
                required.push(RequiredBlock { blocker: Some(blocker), attacker: Some(attacker) });
            }
        }
        // "Must be blocked if able" (`CardDef::must_be_blocked`): one requirement on an attacker some block is allowed for,
        // however many creatures may block it.
        let mut asked: Vec<ObjectId> = Vec::new();
        for &(_, attacker) in allowed {
            if !asked.contains(&attacker) {
                asked.push(attacker);
                if t.def.must_be_blocked.iter().any(|rule| rule(cx, t.id, attacker)) {
                    required.push(RequiredBlock { blocker: None, attacker: Some(attacker) });
                }
            }
        }
    }
    // "Must be blocked this turn if able" from a resolved rule about an open set (`LastingRuleKind::MustBeBlocked`): one requirement
    // for each such effect that takes in an attacker some block is allowed for, as the static one above (CR 509.1c, 611.2c).
    let mut asked: Vec<ObjectId> = Vec::new();
    for &(_, attacker) in allowed {
        if !asked.contains(&attacker) {
            asked.push(attacker);
            for _ in lasting_rules_on(cx, cx.cards(), attacker, LastingRuleKind::MustBeBlocked) {
                required.push(RequiredBlock { blocker: None, attacker: Some(attacker) });
            }
        }
    }
    required
}

/// Whether a static ability of a permanent with its abilities (CR 613.1f), or an emblem in the command zone
/// (CR 114.4), says `test` of its own rules. Gideon of the Trials and Platinum Angel both forbid losing and winning.
/// Asked only when the rules need the answer: losing or winning, damage, or counters about to be put.
fn any_static<R: Copy + 'static>(q: &dyn Query, cards: &CardTable, kind: RuleList, rules: fn(&CardDef) -> &'static [R], test: impl Fn(R, &Asker) -> bool) -> bool {
    let s = q.state();
    // As in `permissions::given`, commanders have no functioning abilities here (CR 113.6): the emblems alone. Those of both
    // with rules of this kind, in the order a walk of the battlefield and the command zone finds them (`layers::rule_sources`).
    crate::layers::rule_sources(cards, s, kind.bit(), true).into_iter().any(|id| {
        cards.texts_linked(s, id).any(|(card, by)| {
            let list = rules(cards.get(card));
            !list.is_empty() && !q.lost_all_abilities(id) && {
                let t = RuleText::of(q, id, card, by);
                list.iter().enumerate().any(|(k, &rule)| test(rule, &t.asker(q, kind, k)))
            }
        })
    })
}

/// Whether `player` doesn't lose the game for `reason` (CR 104.3, 704.5a-c): a static ability says so (`CardDef::loss_rules`:
/// Platinum Angel's "you can't lose the game", Phyrexian Unlife's "you don't lose the game for having 0 or less life").
pub fn doesnt_lose(q: &dyn Query, cards: &'static CardTable, player: PlayerId, reason: LossReason) -> bool {
    any_static(q, cards, RuleList::LossRules, |d| d.loss_rules, |rule, asker| rule(q, asker, player, reason))
}

/// Every miracle ability a card in its owner's hand has (CR 702.94a): its own first, then those the permanents on the
/// battlefield give it (`CardDef::granted_miracles`: Lorehold, the Historian), in the battlefield's order, each rules text of
/// a merged permanent's included (CR 702.140e), each named by the card it is printed on.
pub fn miracles(q: &dyn Query, cards: &'static CardTable, card: ObjectId) -> Vec<Miracle> {
    let mut all: Vec<Miracle> = q.card(q.obj(card).card).miracle.map(|cost| Miracle { granter: None, cost: Some(cost) }).into_iter().collect();
    let s = q.state();
    for &id in s.battlefield() {
        for (granter, by) in cards.texts_linked(s, id) {
            let def = cards.get(granter);
            // A permanent that has lost all its abilities gives nothing (CR 613.1f).
            if def.granted_miracles.is_empty() || q.lost_all_abilities(id) {
                continue;
            }
            let t = RuleText::of(q, id, granter, by);
            for (i, grant) in def.granted_miracles.iter().enumerate() {
                if (grant.has)(q, &t.asker(q, RuleList::GrantedMiracles, i), card) {
                    all.push(Miracle { granter: Some((granter, i as u8)), cost: (grant.cost)(q, q.obj(card).card).map(|c| reduced_by(c, u32::from(grant.less)).0) });
                }
            }
        }
    }
    all
}

/// Whether `player` can't draw `n` more cards right now (CR 121.2b, 121.3, 614.17, `Game::cant_draw`): "each player can't
/// draw more than one card each turn" (`CardDef::cant_draw`: Spirit of the Labyrinth).
pub fn cant_draw(q: &dyn Query, cards: &'static CardTable, player: PlayerId, n: u32) -> bool {
    any_static(q, cards, RuleList::CantDraw, |d| d.cant_draw, |rule, asker| rule(q, asker, player, n))
}

/// Whether the coins `player` is about to flip together come up heads and are won (CR 705.3): a static ability of a permanent
/// with its abilities, or of an emblem, says so (`CardDef::coin_flip_rules`: Edgar, King of Figaro's "the first time you flip
/// one or more coins each turn, those coins come up heads and you win those flips").
pub fn coin_flips_won_on_heads(q: &dyn Query, cards: &'static CardTable, player: PlayerId) -> bool {
    any_static(q, cards, RuleList::CoinFlipRules, |d| d.coin_flip_rules, |rule, asker| rule(q, asker, player))
}

/// Whether `player` can't win the game (CR 104.2b): Platinum Angel's "your opponents can't win the game" (`CardDef::win_rules`).
pub fn cant_win(q: &dyn Query, cards: &'static CardTable, player: PlayerId) -> bool {
    any_static(q, cards, RuleList::WinRules, |d| d.win_rules, |rule, asker| rule(q, asker, player))
}

/// Whether damage dealt to `player` now is dealt as though its source had infect (CR 702.90b): Phyrexian Unlife's
/// (`CardDef::infect_damage_to`).
pub fn damage_as_though_infect(q: &dyn Query, cards: &'static CardTable, player: PlayerId) -> bool {
    any_static(q, cards, RuleList::InfectDamageTo, |d| d.infect_damage_to, |rule, asker| rule(q, asker, player))
}

/// Whether `source`, whose own colors are `colors`, is colorless as a source of damage now (CR 609.7, 702.16e,
/// `CardDef::colorless_damage_sources`): Ghostly Flame's "Black and/or red permanents and spells are colorless sources of
/// damage", of a permanent with its abilities (CR 613.1f). The rule is told where the source is, or last was: a permanent
/// phased out is one as it last existed phased in (CR 702.26b, 608.2h), and an object that has left keeps the zone it left
/// (CR 113.7a). A colorless source has nothing to lose, so nothing is looked for; otherwise the battlefield is, only when
/// something asks about a source of damage's color.
pub fn colorless_as_damage_source(q: &dyn Query, cards: &CardTable, source: ObjectId, colors: ColorSet) -> bool {
    if colors.is_empty() {
        return false;
    }
    let zone = match q.state().obj(source).zone.kind() {
        ZoneKind::PhasedOut => ZoneKind::Battlefield,
        zone => zone,
    };
    any_static(q, cards, RuleList::ColorlessDamageSources, |d| d.colorless_damage_sources, |rule, asker| rule(q, asker, colors, zone))
}

/// Whether `object`, controlled by `controller` (as it enters, the player it enters under), can't have `kind` counters put on
/// it (CR 122.6, 101.2): Melira, Sylvok Outcast's "creatures you control can't have -1/-1 counters put on them"
/// (`CardDef::counter_bans`).
pub fn counters_banned(q: &dyn Query, cards: &'static CardTable, object: ObjectId, controller: PlayerId, kind: CounterKind) -> bool {
    any_static(q, cards, RuleList::CounterBans, |d| d.counter_bans, |rule, asker| rule(q, asker, object, controller, kind))
}

/// Whether a permanent on the battlefield has a rule about the counters a permanent can't have put on it
/// (`CardDef::counter_bans`), whatever its abilities: the guard of judging a permanent about to enter with counters as it
/// would exist on the battlefield (CR 614.12, 122.6).
pub fn counter_bans_possible(state: &GameState, cards: &'static CardTable) -> bool {
    state.battlefield().iter().any(|&id| cards.texts(state, state.obj(id)).any(|c| !cards.get(c).counter_bans.is_empty()))
}

/// Whether `player` can't get `kind` counters (CR 122.1, 101.2): Melira's "you can't get poison counters"
/// (`CardDef::player_counter_bans`).
pub fn player_counters_banned(q: &dyn Query, cards: &'static CardTable, player: PlayerId, kind: PlayerCounter) -> bool {
    any_static(q, cards, RuleList::PlayerCounterBans, |d| d.player_counter_bans, |rule, asker| rule(q, asker, player, kind))
}

/// The life a static ability lets a player pay rather than the mana of each colored symbol in a cost (CR 601.2h,
/// `CardDef::life_for_symbols`: K'rrik, Son of Yawgmoth's 2 life for each {B}), by color in WUBRG order: 0 where no ability
/// lets them. Several abilities for one color give a symbol one choice, the least life any of them asks, never two payments.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SymbolLife(pub [u8; 5]);

impl SymbolLife {
    pub const NONE: SymbolLife = SymbolLife([0; 5]);

    pub fn is_none(&self) -> bool {
        self.0 == [0; 5]
    }

    /// The life a symbol of `mana` may be paid with: none for {C} (no color, CR 105.1) or a color no ability reaches.
    pub fn of(&self, mana: Mana) -> Option<u8> {
        mana.color().map(|c| self.0[c as usize]).filter(|&n| n > 0)
    }

    /// The life the symbol paid with either of `a` and `b` (the colored symbol {a} where they are alike, a hybrid one
    /// otherwise) may be paid with: as the half a rule reaches, the least where both are (CR 601.2h).
    pub fn of_symbol(&self, (a, b): (Mana, Mana)) -> Option<u8> {
        match (self.of(a), self.of(b)) {
            (Some(x), Some(y)) => Some(x.min(y)),
            (x, y) => x.or(y),
        }
    }

    /// Whether some symbol of `cost` may be paid with life: a colored one, a hybrid one with a half, or a monocolored hybrid one
    /// still to be announced (a {2/B}, which may be announced as {B}), of a color reached. Generic mana never is (K'rrik's
    /// ruling), nor {C}, {S} or {X}.
    pub fn reaches(&self, cost: &ManaCost) -> bool {
        !self.is_none()
            && (Mana::ALL.iter().any(|&m| cost.symbols[m as usize] > 0 && self.of(m).is_some())
                || cost.hybrid.iter().any(|pair| self.of_symbol(pair).is_some())
                || (0..5).any(|c| cost.twobrid[c] > 0 && self.0[c] > 0))
    }

    /// The most life the symbols of `cost` could be paid with: every symbol a rule reaches paid so.
    pub fn most(&self, cost: &ManaCost) -> u64 {
        if self.is_none() {
            return 0;
        }
        let colored: u64 = Mana::ALL.iter().filter_map(|&m| self.of(m).map(|life| u64::from(cost.symbols[m as usize]) * u64::from(life))).sum();
        let twobrid: u64 = (0..5).map(|c| u64::from(cost.twobrid[c]) * u64::from(self.0[c])).sum();
        colored + twobrid + cost.hybrid.kinds().filter_map(|(pair, n)| self.of_symbol(pair).map(|life| u64::from(n) * u64::from(life))).sum::<u64>()
    }

    /// The life `symbols` - the symbols chosen to be paid with life, as a cost - come to under these rules: `None` where one
    /// of them may no longer be paid so.
    pub fn life_of(&self, symbols: &ManaCost) -> Option<u32> {
        let mut life = 0u32;
        for m in Mana::ALL {
            let n = symbols.symbols[m as usize];
            if n > 0 {
                life += n * u32::from(self.of(m)?);
            }
        }
        for (pair, n) in symbols.hybrid.kinds() {
            life += n * u32::from(self.of_symbol(pair)?);
        }
        Some(life)
    }
}

/// What the static abilities on the battlefield let `player` pay with life rather than the mana of a colored symbol
/// (`SymbolLife`, `CardDef::life_for_symbols`), asked as the symbols are announced and again as the life is paid: each
/// ability whose `payer` says `player`, of a permanent that has not lost its abilities (CR 613.1f). One table lookup per
/// permanent where none has such an ability.
pub fn symbol_life(cx: &Cx, player: PlayerId) -> SymbolLife {
    let mut out = SymbolLife::NONE;
    for t in sources(cx, &[RuleList::LifeForSymbols]) {
        let pays = |&(k, r): &(usize, &LifeForSymbol)| r.life > 0 && (r.payer)(cx, &t.asker(cx, RuleList::LifeForSymbols, k), player);
        for (_, rule) in t.def.life_for_symbols.iter().enumerate().filter(pays) {
            let at = &mut out.0[rule.color as usize];
            *at = if *at == 0 { rule.life } else { (*at).min(rule.life) };
        }
    }
    out
}

/// The permanents whose static abilities let `player` pay life rather than the mana of a colored symbol (`symbol_life`): what
/// a payment that pays some symbol so needs to stay where it is until that symbol is paid, for the order of a payment's steps
/// (CR 601.2h, `pay::executor::order_matters`).
pub fn symbol_life_sources(cx: &Cx, player: PlayerId) -> Vec<ObjectId> {
    let mut out: Vec<ObjectId> = Vec::new();
    for t in sources(cx, &[RuleList::LifeForSymbols]) {
        if t.def.life_for_symbols.iter().enumerate().any(|(k, r)| r.life > 0 && (r.payer)(cx, &t.asker(cx, RuleList::LifeForSymbols, k), player)) && !out.contains(&t.id) {
            out.push(t.id);
        }
    }
    out
}

/// Whether a static ability forbids `player` to make `payment` for a cost paid for `paid_for` (CR 101.2, 118.3, 601.2h,
/// 602.2b, `CardDef::cost_bans`): Yasharn, Implacable Earth's "players can't pay life or sacrifice nonland permanents to cast
/// spells or activate abilities". Asked of life, sacrifice and beam-up payments as a spell is cast or an ability activated.
pub fn cost_banned(q: &dyn Query, cards: &'static CardTable, player: PlayerId, paid_for: CostFor, payment: CostPayment) -> bool {
    any_static(q, cards, RuleList::CostBans, |d| d.cost_bans, |rule, asker| rule(q, asker, player, paid_for, payment))
}

/// Whether a static ability of a permanent or of an emblem says the permanent `id` doesn't untap during its controller's
/// untap step (CR 502.3, `CardDef::untap_bans`: Intruder Alarm, Infinite Coursework). No ability of `id`'s, so it holds
/// whatever abilities `id` has lost (CR 613.1f); its own "doesn't untap" is `Keyword::DoesNotUntap`.
pub fn untap_banned(q: &dyn Query, cards: &'static CardTable, id: ObjectId) -> bool {
    any_static(q, cards, RuleList::UntapBans, |d| d.untap_bans, |rule, asker| rule(q, asker, id))
}

/// Whether a static ability of a permanent on the battlefield says the permanent `id` can't phase in (CR 702.26a, 101.2,
/// `CardDef::phase_in_bans`: The City on the Edge of Forever's "Permanents can't phase in"). No ability of `id`'s, so it
/// holds whatever abilities `id` has lost (CR 613.1f), and it keeps `id` phased out rather than phasing it in and out
/// again.
pub fn phase_in_banned(q: &dyn Query, cards: &'static CardTable, id: ObjectId) -> bool {
    any_static(q, cards, RuleList::PhaseInBans, |d| d.phase_in_bans, |rule, asker| rule(q, asker, id))
}

/// The rules about an open set of objects that resolved spells and abilities made (CR 611.2c, `EffectKind::LastingRule`) that
/// say `rule` of the object `id` now (a permanent, or a card for a rule about cards): one for each such effect whose set takes in `id` as it is now, asked as the effect's
/// source and controller with what its words named (`OpenSet`). A rule of the game, not an ability of `id` or of the source,
/// so it holds whatever abilities either has lost (CR 613.1f), and it outlives the source (CR 611.2a).
pub fn lasting_rules_on<'a>(
    q: &'a dyn Query,
    cards: &'static CardTable,
    id: ObjectId,
    rule: LastingRuleKind,
) -> impl Iterator<Item = &'a ContinuousEffect> + 'a {
    q.state().effects.iter().filter(move |e| match e.kind {
        EffectKind::LastingRule { card, index, about } => cards
            .get(card)
            .lasting_rules
            .get(index as usize)
            .is_some_and(|r| {
                let reads = WithWords::effect(q, &e);
                r.rule == rule && (r.applies)(&reads, &lasting_asker(q, e, RuleList::LastingRules, card, usize::from(index)), about, id)
            }),
        _ => false,
    })
}

/// Who asks a rule a resolved spell or ability made for a duration (CR 611.2a): the `k`th of `kind` that `card`, the card whose
/// spell or ability made `effect`, lists, as the effect's source and controller. Named by its place in that card's text, which
/// is the text the effect was made by whatever its source is now, so no object's acquisition of it (`Acquired::OWN`).
pub(crate) fn lasting_asker(q: &dyn Query, effect: &ContinuousEffect, kind: RuleList, card: CardId, k: usize) -> Asker {
    Asker::ability(effect.source, effect.controller, lasting_instance(q, kind, card, k), None)
}

/// The instance `lasting_asker` names.
pub(crate) fn lasting_instance(q: &dyn Query, kind: RuleList, card: CardId, k: usize) -> AbilityInstance {
    AbilityInstance::new(q.card_table().rule(card, kind, k), Acquired::OWN)
}

/// Whether a resolved rule about an open set forbids `player` to play the card `card` where it is now (CR 101.2, 601.3, 305.1,
/// 701.18b; `LastingRuleKind::CantBePlayed`): to cast it as a spell or play it as a land, whatever permission they have. The
/// rule binds the player its words named (`about`: Firestorm Phoenix's "that player"), or every player where they named none.
/// Asked as a cast or a land play is offered or begun; one look at the effects, which is all it costs where none is such a rule.
pub fn play_forbidden(q: &dyn Query, cards: &'static CardTable, card: ObjectId, player: PlayerId) -> bool {
    lasting_rules_on(q, cards, card, LastingRuleKind::CantBePlayed)
        .any(|e| !matches!(e.kind, EffectKind::LastingRule { about: Target::Player(bound), .. } if bound != player))
}

/// Whether a resolved effect says the permanent `id`, which `active` controls, doesn't untap during `active`'s untap step
/// (CR 502.3, 611.2c): one on `id` (`EffectKind::DoesntUntap`: Tangle, Frost Breath) or a rule about an open set that takes it
/// in (`LastingRuleKind::DoesntUntap`: Exhaustion), for as long as it lasts - one "during [a player's] next untap step"
/// (`Duration::DuringNextUntapStepOf`) only in that player's (the Exhaustion ruling). No ability of `id`'s, so it holds
/// whatever abilities `id` has lost (CR 613.1f).
pub fn untap_step_skips(q: &dyn Query, cards: &'static CardTable, id: ObjectId, active: PlayerId) -> bool {
    let this_step = |e: &ContinuousEffect| !matches!(e.duration, Duration::DuringNextUntapStepOf(p) if p != active);
    q.state().effects.iter().any(|e| e.affected == id && e.kind == EffectKind::DoesntUntap && this_step(e))
        || lasting_rules_on(q, cards, id, LastingRuleKind::DoesntUntap).any(this_step)
}

/// Whether the permanent `id` can't become untapped (CR 101.2, 701.26b): a resolved effect says so
/// (`EffectKind::CantBecomeUntapped`: Spider-Woman, Secret Agent), or a static ability of a permanent with its abilities, or
/// of an emblem, does (`CardDef::cant_become_untapped`: Frozen in Ice, Blossombind). No ability of `id`'s, so it holds
/// whatever abilities `id` has lost (CR 613.1f). Asked only where a tapped permanent would untap.
pub fn cant_become_untapped(q: &dyn Query, cards: &CardTable, id: ObjectId) -> bool {
    q.state().effects.iter().any(|e| e.affected == id && e.kind == EffectKind::CantBecomeUntapped)
        || any_static(q, cards, RuleList::CantBecomeUntapped, |d| d.cant_become_untapped, |rule, asker| rule(q, asker, id))
}

/// Whether the face-down permanent `id` can't be turned face up (CR 101.2, 708.7): a static ability of a permanent or of
/// an emblem says so (`CardDef::face_up_bans`: Unable to Scream's enchanted creature, Karlov Watchdog's "permanents your
/// opponents control ... during your turn"). No ability of `id`'s, so it holds whatever abilities `id` has lost (CR 613.1f).
/// Asked where a face-down permanent would be turned face up - as its special actions are offered (CR 116.2b) and as it is
/// turned up, by them or by an effect - so it stops every way, and lifts the moment the ban does.
pub fn cant_be_turned_face_up(q: &dyn Query, cards: &'static CardTable, id: ObjectId) -> bool {
    any_static(q, cards, RuleList::FaceUpBans, |d| d.face_up_bans, |rule, asker| rule(q, asker, id))
}

/// Whether the permanent `id` can't become suspected (CR 701.60, 101.2): a static ability of a permanent or of an emblem
/// says so (`CardDef::suspect_bans`: Airtight Alibi's enchanted creature). No ability of `id`'s, so it holds whatever
/// abilities `id` has lost (CR 613.1f). Asked where a permanent would be suspected (`ops::suspect`).
pub fn cant_become_suspected(q: &dyn Query, cards: &'static CardTable, id: ObjectId) -> bool {
    any_static(q, cards, RuleList::SuspectBans, |d| d.suspect_bans, |rule, asker| rule(q, asker, id))
}

/// Whether the permanent `id` can't be sacrificed (CR 101.2, 701.21a), for any reason and by anyone: it has "this permanent
/// can't be sacrificed" (`Keyword::CantBeSacrificed`, printed or granted, so losing its abilities ends it), a resolved effect
/// says so (`EffectKind::CantBeSacrificed`, which it keeps whatever abilities it loses), or a static ability of a permanent or
/// of an emblem does (`CardDef::sacrifice_bans`: Assault Suit's equipped creature). Asked only where a sacrifice would be
/// made, chosen or paid.
pub fn cant_be_sacrificed(q: &dyn Query, cards: &'static CardTable, id: ObjectId) -> bool {
    q.chars(id).has(Keyword::CantBeSacrificed)
        || q.state().effects.iter().any(|e| e.affected == id && e.kind == EffectKind::CantBeSacrificed)
        || any_static(q, cards, RuleList::SacrificeBans, |d| d.sacrifice_bans, |rule, asker| rule(q, asker, id))
}

/// Whether a continuous effect or a functioning static ability forbids
/// regenerating `id` (CR 101.2, 701.19b-c). Asked when destruction would be
/// replaced, not when a spell or ability creates a regeneration shield. A
/// resolved rule about an open set that takes `id` in forbids it too (CR
/// 611.2c, `LastingRuleKind::CantBeRegenerated`).
pub fn cant_be_regenerated(q: &dyn Query, cards: &'static CardTable, id: ObjectId) -> bool {
    q.state().effects.iter().any(|e| e.affected == id && e.kind == EffectKind::CantBeRegenerated)
        || lasting_rules_on(q, cards, id, LastingRuleKind::CantBeRegenerated).next().is_some()
        || any_static(q, cards, RuleList::RegenerationBans, |d| d.regeneration_bans, |rule, asker| rule(q, asker, id))
        // A granted ability has the holder as its source, and the layer-6
        // result decides whether it survived a later loss of abilities. Do not
        // reject all grants merely because the holder lost its printed ones.
        || q.state().battlefield().iter().any(|&source| {
            let chars = q.chars(source);
            chars.abilities.iter().enumerate().filter_map(|(slot, a)| a.filter(|a| a.is_delayed()).map(|a| (slot, a))).any(|(slot, ability)| {
                match cards.ability(ability) {
                    AbilityDef::RegenerationBan(ban) => {
                        // In the words of the text that gave it (CR 612.3).
                        let text = granted_text(q, cards, source, &chars, slot);
                        let instance = AbilityInstance { ability, acquisition: crate::layers::instance(cards, q.state(), q.events(), source, &chars, slot) };
                        (ban.rule)(&Given::worded(q, text), &StaticAsker::of(q, Asker::ability(source, q.controller(source), instance, None)), id)
                    }
                    _ => false,
                }
            })
        })
}


/// What a function of the ability in `slot` of `chars`, `id`'s characteristics now, reads of `id`'s words where an effect gave
/// the ability (`resolve::Given::text`, CR 612.3): the words of the text that gave it. None, at no cost while no text has been
/// changed, where the words are `id`'s own.
pub(crate) fn granted_text(q: &dyn Query, cards: &CardTable, id: ObjectId, chars: &Chars, slot: usize) -> Option<(ObjectId, Words)> {
    let state = q.state();
    if !state.text_changed {
        return None;
    }
    crate::layers::granted_words_at(cards, state, q.events(), id, chars, slot).map(|words| (id, words))
}

/// Whether a live static ability skips this step (CR 500.11, 614.10).
/// Reads only sources actually on the battlefield; copies and component links count,
/// and a source that lost all its abilities does not. No candidate list is allocated.
pub(crate) fn skips_step(cx: &Cx, player: PlayerId, step: Step) -> bool {
    sources(cx, &[RuleList::SkipSteps]).any(|t| {
        t.def.skip_steps.iter().enumerate().any(|(k, rule)| rule.step == step && (rule.applies)(cx, &t.asker(cx, RuleList::SkipSteps, k), player))
    })
}

/// Materialize complete-declaration restrictions from live static sources.
pub fn combat_groups(cx: &Cx, role: CombatRole, eligible: &[ObjectId]) -> Vec<CombatGroup> {
    let mut groups: Vec<CombatGroup> = Vec::new();
    for t in sources(cx, &[RuleList::CombatGroups]) {
        for (k, rule) in t.def.combat_groups.iter().enumerate().filter(|(_, r)| r.role == role) {
            let asker = t.asker(cx, RuleList::CombatGroups, k);
            let subjects: Vec<ObjectId> = match rule.about {
                None => eligible.to_vec(),
                Some(about) => eligible.iter().copied().filter(|&id| about(cx, &asker, id)).collect(),
            };
            if subjects.is_empty() {
                continue;
            }
            // Two of the same restriction are one.
            let group = CombatGroup { subjects, members: eligible.to_vec(), at_least: rule.at_least, at_most: rule.at_most };
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    /// Every rule of this file is asked by a `StaticAsker`, so that it reads its own text though an ability of its source is
    /// being announced, paid for or resolved (CR 612.3, 113.7a): a rule asked by a bare `Asker` would read that ability's
    /// words in silence. A bare one is only made for a resolved effect, which reads the words it was made with
    /// (`WithWords::effect`, `lasting_asker`), or to name what is asking (`Asker::asks`).
    #[test]
    fn a_rule_is_asked_in_its_own_text() {
        let file = include_str!("static_rules.rs");
        let (_, rules) = file.split_once("\n/// The permanents with a static ability of one of these kinds").expect("the first of the rules");
        let (rules, _) = rules.split_once("#[cfg(test)]").expect("this module");
        for line in rules.lines().map(str::trim) {
            let made = ["Asker::new(", "Asker::ability(", "Asker::asking(", "Asker::rule(", "plain_asker("];
            let bare = made.iter().any(|m| line.replace("StaticAsker::", "").contains(m)) || line.contains("Asker {") && !line.contains("-> Asker {");
            // A `StaticAsker` made of one, a rule's place asked for (`block_cost_asks`), or a resolved effect's (`lasting_asker`).
            let allowed = line.contains("StaticAsker::of(q, Asker") || line.contains(".asks()") || line.contains("lasting_instance(q, kind, card, k)");
            assert!(!bare || allowed, "asked by a bare `Asker`, not a `StaticAsker`: {line}");
        }
    }
}
