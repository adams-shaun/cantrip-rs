//! What lets a player play a card, and what forbids it (CR 601.3, 305.1): permissions, play rules, the ways and alternative costs
//! permanents give, timing and flash, and what each gives the spell that is cast by it.

use cantrip_api::*;

use crate::{Cx, static_rules};
use crate::actions::sorcery_timing;
use crate::cast::as_cast::{
    as_though_flash, as_though_flash_judged, ask_as_though_flash, AsSpell, QueryAsFace, spell_chars, WithWords, WithX,
};
use crate::layers;

/// The permissions `player` holds to play `card` from where it is (CR 601.3, 305.1), each its own: two that would both let
/// it be played are two ways of playing it, and the player chooses which is used (CR 601.2b).
pub fn permissions_for<'a>(cx: &'a Cx, card: ObjectId, player: PlayerId) -> impl Iterator<Item = &'a PlayPermission> + 'a {
    cx.s().permissions.iter().filter(move |p| p.player == player && cx.s().permission_covers(p, card) && permission_stands(cx, p, player))
}

/// Uses up the "a card" permission (`Playable::ExiledWith { one: true }`) that `player` plays or casts `card` by, as it is
/// played and while the card is still where the permission covers it: one card is all it lets be played. Of two that are
/// the same - two of one ability's triggers - one is used.
pub(crate) fn use_up_permission(cx: &mut Cx, card: ObjectId, player: PlayerId, by: Option<Grant>) {
    let Some(by) = by else { return };
    let s = cx.s();
    let Some(at) = s.permissions.iter().position(|p| {
        matches!(p.what, Playable::ExiledWith { one: true, .. }) && p.player == player && p.by == by && s.permission_covers(p, card)
    }) else {
        return;
    };
    let mut i = s.permissions.len();
    cx.st().permissions_retain(|_| {
        i -= 1;
        i != at
    });
}

/// Whether a permission lets `player` play its card now, as far as its own terms say (CR 601.3, 305.1): not on the turn it
/// was given if it is for a later turn (CR 702.185a), only while its condition holds (CR 611.2), and only while a "for as
/// long as you control" duration does (CR 611.2b; one that lapsed mid-resolution has not been dropped yet).
pub(crate) fn permission_stands(cx: &Cx, p: &PlayPermission, player: PlayerId) -> bool {
    !(p.grant.later_turns && p.turn == cx.s().turn.number)
        && p.grant.when.is_none_or(|when| play_condition_holds(cx, player, when))
        && cx.s().permission_lasts(p)
}

/// Whether the condition on a permission to play holds now (CR 611.2): asked of the history of this turn, which no later
/// event can change, so it is a creature as it was declared that counts, dead, changed or taken since; "you attacked" is
/// the declaring player's, the active player (CR 506.2, 508.1).
fn play_condition_holds(cx: &Cx, player: PlayerId, when: PlayCondition) -> bool {
    match when {
        PlayCondition::AttackedWithThisTurn(kind) => cx.history().attacked_with(player).any(|a| a.chars(cx).has_subtype(kind)),
        PlayCondition::ControlsSubtype(kind) => {
            cx.s().battlefield().iter().any(|&id| cx.s().obj(id).controller == player && cx.chars(id).has_subtype(kind))
        }
        PlayCondition::PutCounterOnThisTurn(object, kind) => cx
            .history()
            .select(EventQuery::kind(EventMask::COUNTERS).object(object).this_turn())
            .any(|r| matches!(r.event, Event::CountersPut { object: o, kind: k, by, .. } if o == object && k == kind && by == player)),
        // "During your turn" (CR 500.1): the player is the turn's active player, asked as the card would be cast.
        PlayCondition::DuringYourTurn => cx.s().turn.active == player,
    }
}

/// The effects that let `player` play lands and cast spells from their graveyard now (`EffectKind::PlayFromGraveyard`:
/// Yawgmoth's Will), and with `spells` those that let them cast spells from there but not play lands
/// (`EffectKind::CastFromGraveyard`: Forgotten Cellar), each as the `Grant` a play or cast by it is made by: the spell or
/// permanent whose effect it is. Two are two permissions, each its own option. Nothing is allocated while there is none.
pub(crate) fn graveyard_play(cx: &Cx, player: PlayerId, spells: bool) -> Vec<Grant> {
    cx.s()
        .effects
        .iter()
        .filter(|e| e.controller == player && (e.kind == EffectKind::PlayFromGraveyard || spells && e.kind == EffectKind::CastFromGraveyard))
        .map(|e| Grant { object: e.source, ability: AbilityRef::spell(cx.s().obj(e.source).card) })
        .collect()
}

/// The play rules that apply to `player` now (`CardDef::play_rules`), each with the permanent whose rule it is: those of the
/// permanents they control, and with `command` of the emblems they have (CR 114.4), that have not lost their abilities (CR
/// 613.1f). A rule under "as long as" (`PlayRule::While`) applies only while its condition holds for its permanent: a
/// Case's "Solved - [static ability]" (CR 702.169b). A Room's are those of its unlocked doors: a locked door has no rules
/// text (CR 709.5). Then the play rules the permanents they control were given (`AbilityDef::PlayRule`, CR 613.1f): each
/// one the permanent has among its abilities once layer 6 is done, so one a later "loses all abilities" took is gone (CR
/// 613.7) and one given after it stays; looked for only while one might have been given
/// (`layers::play_rules_given_possible`). Last, the play rules resolved effects gave the player (`EffectKind::PlayerPlayRule`,
/// CR 611.2a), each named by its `AbilityRef::delayed` with the effect's source: about the player, whatever the source is now.
pub fn each_play_rule(q: &dyn Query, cards: &CardTable, player: PlayerId, command: bool, mut f: impl FnMut(ObjectId, &'static PlayRule)) {
    each_play_rule_named(q, cards, player, command, |source, _, rule| f(source, rule));
}

/// `each_play_rule`, each rule with the `AbilityRef` that names it (`AbilityRef::play_rule`: the card that has it, a Room's
/// door for a door's, and its place among that card's rules, those under a `While` counted whether or not it holds; a given
/// one by its `AbilityRef::delayed`, as it is among the permanent's abilities), which a `Grant` names it by.
pub fn each_play_rule_named(q: &dyn Query, cards: &CardTable, player: PlayerId, command: bool, mut f: impl FnMut(ObjectId, AbilityRef, &'static PlayRule)) {
    #[allow(clippy::too_many_arguments)]
    fn walk(q: &dyn Query, cards: &CardTable, player: PlayerId, source: ObjectId, card: CardId, rules: &'static [PlayRule], k: &mut usize, holds: bool, f: &mut impl FnMut(ObjectId, AbilityRef, &'static PlayRule)) {
        for rule in rules {
            match rule {
                PlayRule::While(condition, inner) => {
                    // Asked as the ability it is the condition of: its rules', by the number the first of them has.
                    let ability = AbilityRef::play_rule(card, *k);
                    let holds = holds && condition(q, &play_rule_asker(q, cards, player, Grant { object: source, ability }));
                    walk(q, cards, player, source, card, inner, k, holds, f);
                }
                other => {
                    if holds {
                        f(source, AbilityRef::play_rule(card, *k), other);
                    }
                    *k += 1;
                }
            }
        }
    }
    // Each rule's own text, whatever ability is being asked or resolved meanwhile.
    let _others = q.others_text();
    let s = q.state();
    if cards.any_play_rules {
        // Of the command zone, the emblems alone: a commander's play rules function on the battlefield (CR 113.6).
        let emblems: &[ObjectId] = if command { s.zone(Zone::COMMAND) } else { &[] };
        for &id in s.battlefield().iter().chain(emblems.iter().filter(|&&id| cards.is_emblem(s.obj(id)))) {
            let obj = s.obj(id);
            if obj.controller != player || !cards.texts(s, obj).any(|c| cards.play_rules[c.0 as usize]) || q.lost_all_abilities(id) {
                continue;
            }
            // A merged permanent has its other components' play rules too (CR 702.140e), and a Room its unlocked doors'
            // (CR 709.5), each named by its own card.
            for card in cards.texts(s, obj) {
                walk(q, cards, player, id, card, cards.get(card).play_rules, &mut 0, true, &mut f);
            }
        }
    }
    if layers::play_rules_given_possible(cards, s) {
        for &id in s.battlefield() {
            if s.obj(id).controller != player {
                continue;
            }
            for ability in q.chars(id).abilities.into_iter().flatten().filter(|a| a.is_delayed()) {
                if let AbilityDef::PlayRule(given) = cards.ability(ability) {
                    f(id, ability, &given.rule);
                }
            }
        }
    }
    for e in &s.effects {
        if let EffectKind::PlayerPlayRule(ability) = e.kind
            && e.controller == player
            && let AbilityDef::PlayRule(given) = cards.ability(ability)
        {
            f(e.source, ability, &given.rule);
        }
    }
}

/// `player` asking as the play rule `g` names, of a permanent they control or an effect about them.
pub(crate) fn play_rule_asker(q: &dyn Query, cards: &CardTable, player: PlayerId, g: Grant) -> Asker {
    Asker { instance: Some(AbilityInstance::new(g.ability, grant_acquired(q, cards, g))), source: g.object, controller: player, by: None, spell: false }
}

/// The timestamp of the effect of `source`'s play rule or way `ability` (CR 613.7a): its permanent's, or for one it was given
/// (`AbilityDef::PlayRule`, `AbilityDef::GrantedWay`), the later of that and the timestamp of what gave it - the latest, where it was given twice. A
/// resolved effect's grant is the layers' (`layers::effect_grants`), those a later "loses all abilities" effect took left out
/// (CR 613.7): the giver linked abilities know (`layers::ability_givers`) is none for a grant by the permanent's
/// own effect printed in its own text (CR 607.1a, Nog's), whose timestamp is still the effect's. A static ability's grant
/// is its giver's.
fn rule_timestamp(cx: &Cx, source: ObjectId, ability: AbilityRef) -> u32 {
    let own = cx.s().obj(source).timestamp;
    if !ability.is_delayed() {
        return own;
    }
    let granted = layers::effect_grants(own, cx.s().effects.iter().filter(|e| e.affected == source), |a| a == ability);
    if let Some(stamp) = granted.iter().map(|&(stamp, _, _)| stamp).max() {
        return stamp;
    }
    let chars = cx.chars(source);
    let givers = layers::ability_givers(cx.cards(), cx.s(), &cx.g.log, source);
    chars
        .abilities
        .iter()
        .zip(givers)
        .filter(|(a, _)| **a == Some(ability))
        .map(|(_, giver)| own.max(giver.timestamp))
        .max()
        .unwrap_or(own)
}

/// The play rule an `AbilityRef::play_rule` names, or the given one an `AbilityRef::delayed` names (`AbilityDef::PlayRule`),
/// read from its card whatever holds now.
pub(crate) fn play_rule_at(cards: &CardTable, ability: AbilityRef) -> Option<&'static PlayRule> {
    fn find(rules: &'static [PlayRule], k: &mut usize, want: usize) -> Option<&'static PlayRule> {
        for rule in rules {
            match rule {
                PlayRule::While(_, inner) => {
                    if let Some(found) = find(inner, k, want) {
                        return Some(found);
                    }
                }
                other => {
                    if *k == want {
                        return Some(other);
                    }
                    *k += 1;
                }
            }
        }
        None
    }
    if ability.is_delayed() {
        return match cards.ability(ability) {
            AbilityDef::PlayRule(given) => Some(&given.rule),
            _ => None,
        };
    }
    find(cards.get(ability.card).play_rules, &mut 0, ability.as_play_rule()?)
}

/// What `player`'s permanents and the effects in force let them do about land plays (CR 305.2) and the top of their
/// library (CR 305.1, 601.3).
#[derive(Clone, Default)]
pub(crate) struct LandRules {
    /// The land plays beyond the one: the static abilities' - another player's too, where it says "each player" - and the
    /// effects' together (CR 305.2).
    pub(crate) extra: u32,
    /// No limit to the land plays.
    pub(crate) unlimited: bool,
    /// What lets lands be played from the graveyard, each its own permission (Icetill Explorer's rule, Yawgmoth's Will).
    pub(crate) graveyard: Vec<Grant>,
    /// What lets lands be played from the top of the library, each its own (Bolas's Citadel; Case of the Locked Hothouse,
    /// solved).
    pub(crate) top_lands: Vec<Grant>,
}

pub(crate) fn land_rules(cx: &Cx, player: PlayerId) -> LandRules {
    // "Until end of turn, you may play lands and cast spells from your graveyard" (CR 305.1, 601.3): Yawgmoth's Will.
    let mut rules = LandRules { graveyard: graveyard_play(cx, player, false), ..LandRules::default() };
    each_play_rule_named(cx, cx.cards(), player, false, |source, ability, rule| match rule {
        PlayRule::ExtraLandPlays(n) | PlayRule::PlayersExtraLandPlays(n) => rules.extra += *n as u32,
        PlayRule::AnyNumberOfLandPlays => rules.unlimited = true,
        PlayRule::LandsFromGraveyard => {
            rules.graveyard.push(Grant { object: source, ability });
        }
        PlayRule::LibraryTop | PlayRule::LibraryTopLands => {
            rules.top_lands.push(Grant { object: source, ability });
        }
        PlayRule::HandRevealed(_) | PlayRule::LibraryTopSpells(..) | PlayRule::MaximumHandSize(_) | PlayRule::MaximumHandSizeOf(..) | PlayRule::LookAtLibraryTop | PlayRule::LibraryTopPlot | PlayRule::LookAtFaceDown(_) | PlayRule::RevealLibraryTop | PlayRule::PlayersRevealLibraryTop | PlayRule::While(..) => {}
    });
    // "Each player may play an additional land on each of their turns" (CR 305.2): another player's permanent says so of
    // this one too. Whose turn it is is not asked here: nobody plays a land on another player's turn (CR 305.3).
    for controller in cx.s().apnap().filter(|&p| p != player) {
        each_play_rule(cx, cx.cards(), controller, false, |_, rule| {
            if let PlayRule::PlayersExtraLandPlays(n) = rule {
                rules.extra += *n as u32;
            }
        });
    }
    // "You may play an additional land this turn" (CR 305.2, 611.2c): an effect a resolved spell or ability made, added to
    // the rest - the number a player can play is the sum of everything that increases it.
    for e in &cx.s().effects {
        if let EffectKind::ExtraLandPlays(n) = e.kind
            && e.controller == player
        {
            rules.extra += n;
        }
    }
    rules
}

/// `player`'s maximum hand size (CR 402.2), `None` when they have no maximum: seven unless an effect says otherwise - a
/// permanent they control, an emblem they have (CR 114.4), a permanent anyone controls that names them (Cursed Rack's
/// chosen player), or an effect a resolved spell made - the newest of those deciding, whichever way it reads (CR 613.11,
/// 613.7).
pub fn maximum_hand_size(cx: &Cx, player: PlayerId) -> Option<u32> {
    let mut newest: Option<(u32, Option<u32>)> = None;
    let mut says = |stamp: u32, maximum: Option<u32>| {
        if newest.is_none_or(|(at, _)| stamp >= at) {
            newest = Some((stamp, maximum));
        }
    };
    for e in &cx.s().effects {
        if let EffectKind::MaximumHandSize(maximum) = e.kind
            && e.controller == player
        {
            says(e.timestamp, maximum);
        }
    }
    // Each player's permanents: "your maximum hand size" of `player`'s own, and of anyone's a rule that names `player`.
    for controller in cx.s().seats() {
        each_play_rule_named(cx, cx.cards(), controller, true, |source, ability, rule| {
            let maximum = match *rule {
                PlayRule::MaximumHandSize(maximum) if controller == player => maximum,
                PlayRule::MaximumHandSizeOf(applies, maximum) => {
                    let asker = play_rule_asker(cx, cx.cards(), controller, Grant { object: source, ability });
                    if !applies(cx, &asker, player) {
                        return;
                    }
                    maximum(cx, &asker)
                }
                _ => return,
            };
            says(rule_timestamp(cx, source, ability), maximum);
        });
    }
    // With nothing saying otherwise, the player's own: seven, or what a variant set (CR 402.2, 902.5b).
    newest.map_or(Some(cx.s().player(player).maximum_hand_size), |(_, maximum)| maximum)
}

/// Whether `player` may look at the top card of their library any time (CR 401.2): a permanent they control says so (Bolas's
/// Citadel, Mystic Forge, Case of the Locked Hothouse once solved), or a resolved effect gave them that rule (Gwenom,
/// Remorseless).
pub fn may_look_at_library_top(q: &dyn Query, cards: &CardTable, player: PlayerId) -> bool {
    let mut may = false;
    each_play_rule(q, cards, player, false, |_, rule| may |= matches!(rule, PlayRule::LookAtLibraryTop));
    may
}

/// Whether `player` may look at `id`, a face-down permanent on the battlefield, as a rule says (CR 708.5,
/// `PlayRule::LookAtFaceDown`): a permanent they control (Found Footage's "you may look at face-down creatures your
/// opponents control any time") or a resolved effect that gave them the rule (Lumbering Laundry's "until end of turn"),
/// each asking of the permanent as it is now. Not one on the stack: a spell cast face down stays its controller's
/// alone to see (the rulings of both cards).
pub fn may_look_at_face_down(q: &dyn Query, cards: &CardTable, player: PlayerId, id: ObjectId) -> bool {
    let o = q.state().obj(id);
    if !o.face_down || !o.zone.is(ZoneKind::Battlefield) {
        return false;
    }
    let mut may = false;
    each_play_rule_named(q, cards, player, false, |source, ability, rule| {
        if let PlayRule::LookAtFaceDown(passes) = rule {
            may = may || passes(q, &play_rule_asker(q, cards, player, Grant { object: source, ability }), id);
        }
    });
    may
}

/// The spells `player` could begin to cast: from hand by its mana cost or an alternative cost, from a graveyard by a
/// cost that casts it from there (flashback). `instants` picks the instant-speed pass or the sorcery-speed one.
/// "Each player can't cast more than N spells each turn" (CR 101.2): the smallest limit any permanent on the
/// battlefield imposes. A restriction takes precedence over the permission to cast.
fn cast_limit(cx: &Cx) -> Option<u8> {
    if !cx.cards().any_cast_limit {
        return None;
    }
    // The permanents with a limit, in battlefield order (`layers::rule_sources`).
    layers::rule_sources(cx.cards(), cx.s(), RuleList::CastLimit.bit(), false)
        .into_iter()
        // Every rules text a permanent has: a merged permanent's other components' too (CR 702.140e), the face up (CR 712.6c-e).
        .flat_map(|id| cx.cards().texts(cx.s(), cx.s().obj(id)).map(move |card| (id, cx.card(card).cast_limit)))
        // A permanent that has lost all its abilities limits nothing (CR 613.1f).
        .filter(|&(id, n)| n > 0 && !cx.lost_all_abilities(id))
        .map(|(_, n)| n)
        .min()
}

/// The zones from which anything forbids `player` to cast a spell now, whatever the spell is (CR 101.2, 601.3): a static
/// ability that bars them from casting (Jennifer Walters) or from casting from some zones (Drannith Magistrate), an effect
/// that does (Avatar's Wrath), or a limit on the spells each player may cast in a turn (Archon of Emeria) already reached,
/// which bars every zone. Asked of every cast alike, whether it is begun with priority or as an effect resolves, with the
/// zone the card is in as it is begun, whose it is included (CR 601.2a, 400.3: a card in another player's hand is in that
/// player's hand); a copy of a card is cast from the zone it is created in (CR 707.12).
pub(crate) fn cast_barred(cx: &Cx, player: PlayerId) -> static_rules::CastBarred {
    if cast_limit(cx).is_some_and(|limit| cx.history().casts_by(player).count() >= limit as usize) {
        return static_rules::CastBarred::ALL;
    }
    static_rules::cast_barred(cx, player)
}

/// Whether the card `asker.source`, to be cast as `face`, may be begun to be cast now as far as that card goes (CR 601.3): its
/// own restriction on when it may be cast ("Cast this spell only ...") allows it, and no resolved rule forbids its caster,
/// `asker.controller`, to play that card (`static_rules::play_forbidden`: Firestorm Phoenix's "that player ... can't play it",
/// CR 101.2). Asked of every cast alike, with priority or as an effect resolves.
pub(crate) fn cast_only_if_met(cx: &Cx, face: &'static CardDef, asker: &Asker) -> bool {
    face.cast_only_if.is_none_or(|only_if| only_if(cx, asker)) && !static_rules::play_forbidden(cx, cx.cards(), asker.source, asker.controller)
}

/// One static ability of a permanent on the battlefield, of a kind its card lists apart from its `abilities`: a way it
/// gives cards to be cast (`GrantedWay`), a permission to cast cards in exile (`ExileCast`), an alternative cost it gives
/// spells (`SpellAlternative`). With the permanent, its controller ("you") and the `Grant` an action made by it names it by.
#[derive(Clone, Copy)]
pub(crate) struct Given<T: 'static> {
    pub(crate) source: ObjectId,
    pub(crate) controller: PlayerId,
    pub(crate) grant: Grant,
    /// Which instance of the ability it is (CR 113.2c, `grant_acquired`): what "once each turn" is counted for.
    pub(crate) acquired: Acquired,
    pub(crate) what: &'static T,
    /// How the ability is linked (CR 607.1), where it is one of a merged permanent's components other than the one it has
    /// now (CR 702.140e): that component's card's.
    by: Option<Linked>,
    /// The words of the text that made it, for one a resolved spell or ability made (`EffectKind::SpellAlternative`, CR
    /// 612.1, 608.2h): read in place of its source's own. None for a static ability, whose text is read as it is now.
    words: Option<Words>,
}

impl<T> Given<T> {
    pub(crate) fn asker(&self) -> Asker {
        Asker { instance: Some(AbilityInstance::new(self.grant.ability, self.acquired)), source: self.source, controller: self.controller, by: self.by, spell: false }
    }
}

/// Which instance of the static ability `g` names its object has now (CR 113.2c), as `layers::acquired_instance` knows any
/// other ability: one of the text the object has is that text's - its own, or each copy effect's anew (CR 707.2,
/// `GameState::copy_acquired`) - and one it was given (`AbilityRef::is_delayed`) is the effect's that gave it. What a resolved
/// spell or ability gave a player is no ability of the object.
pub(crate) fn grant_acquired(q: &dyn Query, cards: &CardTable, g: Grant) -> Acquired {
    let (s, a) = (q.state(), g.ability);
    if a.as_granted_way().or(a.as_exile_cast()).or(a.as_spell_alternative()).or(a.as_play_rule()).is_some() {
        return s.copy_acquired(g.object, cards.linked_card(a.card));
    }
    if !a.is_delayed() {
        return Acquired::OWN;
    }
    let chars = q.chars(g.object);
    match chars.abilities.iter().position(|&a| a == Some(g.ability)) {
        Some(slot) => layers::acquired_instance(cards, s, q.events(), g.object, &chars, slot).1,
        None => Acquired::OWN,
    }
}

impl Given<ExileCast> {
    /// Whether the permission lets `player` play `card` (`ExileCast::allows`), asked in its own text whatever ability is being
    /// asked or resolved meanwhile.
    pub(crate) fn allows(&self, q: &dyn Query, card: ObjectId, player: PlayerId) -> bool {
        let _others = q.others_text();
        (self.what.allows)(q, &self.asker(), card, player)
    }
}

/// Every one of a kind of listed static ability the permanents on the battlefield and the emblems in the command zone have
/// now (CR 114.4: an emblem's abilities function there, Tamiyo, Field Researcher's "You may cast spells from your hand
/// without paying their mana costs"), those of a permanent that has lost its abilities left out (CR 613.1f). Nothing is
/// allocated while nothing has one.
fn given<T>(
    cards: &CardTable,
    s: &GameState,
    log: &[Record],
    kind: RuleList,
    list: fn(&'static CardDef) -> &'static [T],
    name: fn(CardId, usize) -> AbilityRef,
) -> Vec<Given<T>> {
    let mut all = Vec::new();
    // Of the command zone, the emblems alone (`CardTable::is_emblem`): anything else there (a commander) has these abilities
    // function on the battlefield only (CR 113.6). Those of both whose texts list `kind`, in the order a walk of the
    // battlefield and the command zone finds them (`layers::rule_sources`).
    for id in layers::rule_sources(cards, s, kind.bit(), true) {
        let obj = s.obj(id);
        // A merged permanent's other components' are its own (CR 702.140e), each named by the card it is printed on.
        for (card, by) in cards.texts_linked(s, id) {
            let items = list(cards.get(card));
            if items.is_empty() || crate::layers::lost_all_abilities(cards, s, log, id) {
                continue;
            }
            let acquired = s.copy_acquired(id, cards.linked_card(card));
            for (k, what) in items.iter().enumerate() {
                all.push(Given { source: id, controller: obj.controller, grant: Grant { object: id, ability: name(card, k) }, acquired, what, by, words: None });
            }
        }
    }
    all
}

/// The cost `player` may cast `card` for by a way a permanent gives it now (CR 118.9, 601.3): its cost, where its condition
/// holds (`GrantedWay::condition`: mayhem for a card discarded this turn, sneak in the declare blockers step).
pub(crate) fn usable_cost(way: &GrantedWay, q: &dyn Query, asker: &Asker, card: ObjectId, player: PlayerId) -> Option<Cost> {
    let _others = q.others_text();
    if way.condition.is_some_and(|holds| !holds(q, asker, card, player)) {
        return None;
    }
    (way.cost)(q, asker, card, player)
}

/// `Query::has_granted_way`: a way a permanent or an emblem gives `card` that is no permission (`GrantedWay::permission`),
/// from the zone the card is in, whose cost the card has there - asked with its owner as the one who would cast it, as "your
/// graveyard" and "your hand" are its owner's (CR 404.1, 402.1). Of a spell, the one it was cast by (CR 400.7g,
/// `EffectKind::GivenWay`), or an alternative cost given to it as the spell its caster cast (`spell_has_given_alternative`).
pub(crate) fn has_granted_way(q: &dyn Query, cards: &CardTable, card: ObjectId) -> bool {
    let obj = q.state().obj(card);
    let zone = obj.zone.kind();
    if zone == ZoneKind::Stack {
        // A copy was cast by nobody (CR 707.10), and from no zone.
        return q.state().effects.iter().any(|e| e.affected == card && matches!(e.kind, EffectKind::GivenWay(_)))
            || obj.cast_from.is_some() && {
                let caster = q.history().cast_of(card).map_or(obj.controller, |c| c.player);
                spell_has_given_alternative(q, cards, card, None, caster, None)
            };
    }
    let _others = q.others_text();
    granted_ways_of(cards, q.state(), q.events())
        .iter()
        .any(|w| !w.what.permission && w.what.from == zone && (w.what.cost)(q, &w.asker(), card, obj.owner).is_some())
}

/// `Query::has_granted_way` of `card` while a cast of it is judged (`judging_cast`), before it is made: as the spell it would
/// be, which has the ability given to its card that it is cast by and none other the card has where it is (CR 400.7g), so a
/// card Underworld Breach gives escape is judged without it where Yawgmoth's Will has it cast. `face`: the face it would be
/// cast as (`None`: the card itself), which what is given to spells is judged on (CR 601.3e): a legendary card cast face down
/// is no legendary spell Amazing Spider-Man gives web-slinging. `None` at any other time.
pub(crate) fn has_granted_way_as_cast(cx: &Cx, card: ObjectId, face: Option<CardId>) -> Option<bool> {
    let (way, player) = {
        let t = cx.g.spells_as_cast.borrow();
        if t.casting != Some(card) {
            return None;
        }
        (t.way, t.player)
    };
    Some(given_way_cast_by(cx, way, player, card).is_some() || spell_has_given_alternative(cx, cx.cards(), card, face, player, spell_chars(cx, card, face)))
}

/// Whether a permanent gives `card`, as the spell `caster` casts, an alternative cost that is an ability of the spell's: "each
/// legendary spell you cast that's one or more colors has web-slinging {G}{W}{U}" (Amazing Spider-Man; CR 702.188a, 113.6d).
/// One a permanent lets its controller pay ("you may cast spells ... without paying their mana costs", Omniscience) is the
/// permanent's ability (`WayKind::Other`). `face`, `spell`: the face it would be cast as (`None`: as it is) and the
/// characteristics the spell would have, as `alternatives_for` reads them.
fn spell_has_given_alternative(q: &dyn Query, cards: &CardTable, card: ObjectId, face: Option<CardId>, caster: PlayerId, spell: Option<Chars>) -> bool {
    let mut given = spell_alternatives_of(cards, q.state(), q.events());
    given.retain(|a| a.what.kind != WayKind::Other);
    let judged = cards.get(face.unwrap_or(q.state().obj(card).card));
    !given.is_empty() && !alternatives_for(q, cards, &given, caster, card, judged, face.is_none(), spell).is_empty()
}

/// Runs `f`, which judges casts `player` may make of `card` by the way `by` names (`None`: by the rules, a permission of the
/// rules' or the effect that has it cast), with what it asks of the card asked of the spell it would be cast that way: the
/// layer effects the way gives it as it is cast (`GrantedWay::spell_effects`, Herald's Horn's "creature spells you cast of the
/// chosen type", CR 601.2f), and the ability the way is (CR 400.7g) - as the cast puts them on it (`give_way_spell_effects`).
pub(crate) fn judging_cast<T>(cx: &Cx, card: ObjectId, by: Option<Grant>, player: PlayerId, f: impl FnOnce() -> T) -> T {
    let way = way_of_spell(cx, cx.cards(), by, player);
    let set = |casting, way, player| {
        let mut t = cx.g.spells_as_cast.borrow_mut();
        (std::mem::replace(&mut t.casting, casting), std::mem::replace(&mut t.way, way), std::mem::replace(&mut t.player, player))
    };
    let (casting, outer, asked) = set(Some(card), way, player);
    let done = f();
    set(casting, outer, asked);
    done
}

/// The ways the permanents on the battlefield give cards in graveyards and hands to be cast (CR 604, 118.9): those their
/// cards print, and those they were given (`AbilityDef::GrantedWay`, CR 613.1f) - each one a permanent has among its
/// abilities once layer 6 is done, so one a later "loses all abilities" took is gone and one given after an older loss stays
/// (CR 613.7; Exploration Broodship's 8+ striation under an older Dress Down, CR 613.6, 722.2b), looked for only while one
/// might have been given (`layers::ways_given_possible`). Then those a resolved spell or ability gave a player for a duration
/// (`EffectKind::LastingWay`, CR 611.2a): the latter belong to the player, whatever has become of their source.
pub(crate) fn granted_ways_of(cards: &CardTable, s: &GameState, log: &[Record]) -> Vec<Given<GrantedWay>> {
    let mut all = given(cards, s, log, RuleList::GrantedWays, |d| d.granted_ways, AbilityRef::granted_way);
    if layers::ways_given_possible(cards, s) {
        for &id in s.battlefield() {
            let chars = layers::chars(cards, s, log, id);
            for (slot, ability) in chars.abilities.iter().enumerate().filter_map(|(slot, a)| a.filter(|a| a.is_delayed()).map(|a| (slot, a))) {
                let Some(what) = cards.get(ability.card).permanent_way(ability) else { continue };
                let grant = Grant { object: id, ability };
                // A way is offered once by the `Grant` that names it: the same way of the same card given to one permanent by two
                // effects would be two instances (CR 113.2c), which no printed card makes - a way is given only by its own card's
                // static ability to its own permanent.
                if !all.iter().any(|w| w.grant == grant) {
                    let acquired = layers::acquired_instance(cards, s, log, id, &chars, slot).1;
                    all.push(Given { source: id, controller: s.obj(id).controller, grant, acquired, what, by: None, words: None });
                }
            }
        }
    }
    for e in &s.effects {
        if let EffectKind::LastingWay { card, index, player, words, .. } = e.kind {
            let ability = AbilityRef::lasting_way(card, index as usize);
            let what = &cards.get(card).lasting_ways[index as usize];
            let grant = Grant { object: e.source, ability };
            // Each activation of an ability makes its own effect, and each is a way to cast one card: they are offered as one way.
            if !all.iter().any(|w| w.grant == grant && w.controller == player) {
                all.push(Given { source: e.source, controller: player, grant, acquired: Acquired::OWN, what, by: None, words: Some(words) });
            }
        }
    }
    all
}

/// The permissions the permanents on the battlefield give to cast cards in exile (CR 601.3, 604.1).
pub(crate) fn exile_casts_of(cards: &CardTable, s: &GameState, log: &[Record]) -> Vec<Given<ExileCast>> {
    let mut all = given(cards, s, log, RuleList::ExileCasts, |d| d.exile_casts, AbilityRef::exile_cast);
    // A card's own permission to cast it from its owner's graveyard is no permanent's to cast cards in exile by.
    all.retain(|c| c.what.from == ZoneKind::Exile);
    all
}

/// The permission a card in exile or in a graveyard gives itself there, "you may cast this card from exile" (Khan, Vengeful
/// Heart) or "you may cast this card from your graveyard by discarding a card in addition to paying its other costs" (Alien
/// Symbiosis) (CR 113.6e-f, 601.3): a static ability that functions while the card is in that zone, so it is read off the
/// card there - each entry whose `from` is the zone the card is in - where `given` reads only the battlefield's and the
/// emblems' - with the card's controller (its owner, CR 108.4a) as "you" and the card as the object the grant is made by, so
/// the permission is the card's own and not another card's in exile (`named_exile_cast` reads it back off the same card). A
/// card exiled face down (hideaway, foretell) has no characteristics and so no abilities while it is (CR 406.3a, 708.2):
/// it gives itself none (`cards.current` reads only a face-down permanent's face-down values). A copy of a card is cast only as the prepare spell it is, never by a permission of the card it copies.
/// `player` is who would cast it: "you" on the card is its controller (CR 109.5), so no other player is offered it.
pub(crate) fn own_zone_casts(cards: &CardTable, s: &GameState, log: &[Record], card: ObjectId, player: PlayerId) -> Vec<Given<ExileCast>> {
    let obj = s.obj(card);
    let zone = obj.zone.kind();
    if obj.card_copy || obj.face_down_card() || !matches!(zone, ZoneKind::Exile | ZoneKind::Graveyard) || obj.controller != player {
        return Vec::new();
    }
    let printed = cards.current(obj);
    let items = cards.get(printed).exile_casts;
    if !items.iter().any(|c| c.from == zone) || crate::layers::lost_all_abilities(cards, s, log, card) {
        return Vec::new();
    }
    items
        .iter()
        .enumerate()
        .filter(|(_, what)| what.from == zone)
        .map(|(k, what)| Given { source: card, controller: obj.controller, grant: Grant { object: card, ability: AbilityRef::exile_cast(printed, k) }, acquired: s.copy_acquired(card, cards.linked_card(printed)), what, by: None, words: None })
        .collect()
}

/// The alternative costs the permanents on the battlefield give the spells players cast (CR 118.9, 601.2b), and those a
/// resolved spell or ability gave the next spell of a player for a duration (`EffectKind::SpellAlternative`, CR 611.2c): the
/// latter belong to the player, whatever has become of their source.
pub(crate) fn spell_alternatives_of(cards: &CardTable, s: &GameState, log: &[Record]) -> Vec<Given<SpellAlternative>> {
    let mut all = given(cards, s, log, RuleList::SpellAlternatives, |d| d.spell_alternatives, AbilityRef::spell_alternative);
    for e in &s.effects {
        if let EffectKind::SpellAlternative { card, index, words, .. } = e.kind {
            let ability = AbilityRef::lasting_spell_alternative(card, index as usize);
            let what = &cards.get(card).lasting_spell_alternatives[index as usize];
            let words = Some(words);
            all.push(Given { source: e.source, controller: e.controller, grant: Grant { object: e.source, ability }, acquired: Acquired::OWN, what, by: None, words });
        }
    }
    all
}

/// The listed static ability a `Grant` names, read from its card: what an action made by it is made by, whatever else the
/// battlefield holds. The action was offered as it stands, so it is there.
fn named<T>(q: &dyn Query, cards: &CardTable, g: Grant, list: fn(&'static CardDef) -> &'static [T], k: Option<usize>) -> Option<Given<T>> {
    let what = list(cards.get(g.ability.card)).get(k?)?;
    let s = q.state();
    Some(Given { source: g.object, controller: s.obj(g.object).controller, grant: g, acquired: grant_acquired(q, cards, g), what, by: cards.link_of_text(s, g.object, g.ability.card), words: None })
}

/// The way `g` names that `player` casts by. One a resolved spell or ability gave is the effect's that gave it to `player`
/// (CR 611.2a): one source can have given the way to two players (The Tomb of Aclazotz activated by each of two controllers).
pub(crate) fn named_way(q: &dyn Query, cards: &CardTable, g: Grant, player: PlayerId) -> Option<Given<GrantedWay>> {
    let s = q.state();
    if let Some(k) = g.ability.as_lasting_way() {
        let what = cards.get(g.ability.card).lasting_ways.get(k)?;
        let words = s.effects.iter().find_map(|e| match e.kind {
            EffectKind::LastingWay { card, index, player: p, words, .. } if e.source == g.object && card == g.ability.card && usize::from(index) == k && p == player => Some(words),
            _ => None,
        })?;
        return Some(Given { source: g.object, controller: player, grant: g, acquired: Acquired::OWN, what, by: None, words: Some(words) });
    }
    // One the permanent was given (`AbilityDef::GrantedWay`): of the card that lists it, linked to nothing of a component's.
    if g.ability.is_delayed() {
        let what = cards.get(g.ability.card).permanent_way(g.ability)?;
        return Some(Given { source: g.object, controller: s.obj(g.object).controller, grant: g, acquired: grant_acquired(q, cards, g), what, by: None, words: None });
    }
    named(q, cards, g, |d| d.granted_ways, g.ability.as_granted_way())
}

/// Whether the way `g` names that `player` casts by puts layer effects on the spell (`GrantedWay::spell_effects`, `gains`).
pub(crate) fn way_changes_spell(q: &dyn Query, cards: &CardTable, g: Grant, player: PlayerId) -> bool {
    named_way(q, cards, g, player).is_some_and(|w| !w.what.spell_effects.is_empty() || w.what.gains.is_some())
}

/// Whether the way `g` names that `player` casts a card by is an ability the card was given (CR 400.7g): a way a permanent or
/// an effect gives that is no permission (`GrantedWay::permission`), and a retrace the card does not print (Wrenn and Six).
fn way_given_to_card(q: &dyn Query, cards: &CardTable, g: Grant, player: PlayerId) -> bool {
    if g.ability.is_retrace() {
        return !cards.get(g.ability.card).printed_keywords().has(Keyword::Retrace);
    }
    named_way(q, cards, g, player).is_some_and(|w| !w.what.permission)
}

/// The way `by` names that `player` casts by, where the spell has something of it: what it makes the spell
/// (`way_changes_spell`) or the ability it is (`way_given_to_card`). `by` itself, as `SpellsAsCast` tells the spells it judges
/// apart. `None` for any other way and for a cast by none.
pub(crate) fn way_of_spell(q: &dyn Query, cards: &CardTable, by: Option<Grant>, player: PlayerId) -> Option<Grant> {
    by.filter(|&g| way_changes_spell(q, cards, g, player) || way_given_to_card(q, cards, g, player))
}

/// The ability given to `card` that `player` casts it by (CR 400.7g): the way `by` names (`way_given_to_card`), or the one
/// whose own instruction has the card cast as it resolves - the miracle a permanent gave it (CR 702.94a: Molecule Man) or the
/// suspend an effect did (CR 702.62a: Taigam, Master Opportunist). An ability the card prints is in the spell's text.
fn given_way_cast_by(cx: &Cx, by: Option<Grant>, player: PlayerId, card: ObjectId) -> Option<AbilityRef> {
    if let Some(g) = by {
        return way_given_to_card(cx, cx.cards(), g, player).then_some(g.ability);
    }
    let item = cx.instructing().filter(|i| i.kind == StackKind::Triggered && i.object == card)?;
    let suspend = AbilityRef { card: cx.cards().intrinsic, index: cantrip_api::intrinsic::SUSPEND_CAST };
    let given = if item.ability.is_miracle() {
        Miracle::of_data(cx, card, item.data).is_some_and(|m| m.granter.is_some())
    } else {
        item.ability == suspend && cx.card(cx.s().obj(card).card).suspend.is_none()
    };
    given.then_some(item.ability)
}

/// "If you cast a spell this way, it is a [subtype] in addition to its other types" (`GrantedWay::spell_effects`, CR 613.1d,
/// 611.2a) and "if you do, it gains [ability]" (`GrantedWay::gains`, CR 611.3d): puts the layer effects the way `by` names
/// gives the spell on `spell`, cast by `player` - a permanent spell's carried to the permanent it becomes (CR 400.7a-b),
/// whether or not the permanent that gave the way is still there. One effect, of one timestamp (`way_timestamp`). Put on it
/// as it is cast (`cast`), and on the spell it would be as it is judged before (`ops::as_cast`), so the offer, the cost
/// changes it reads (CR 601.2f: Herald's Horn) and the spell cast agree. Whether there were any.
///
/// And the ability itself by which it is cast, where its card (`card`, which became `spell`) was given one (CR 400.7g,
/// `given_way_cast_by`, `EffectKind::GivenWay`).
///
/// Each names the words of the text that gives the way (CR 612.1, 612.2, `EffectKind::worded`): a way a resolved ability
/// gave, that ability's as it resolved (`Given::words`: a text change on the Tomb of Aclazotz before it is activated
/// changes the Vampire it names, one after changes nothing the ability did, CR 113.7a, 611.2c); a static ability's, its
/// source's as the spell is cast. Made as it is cast, the effect then names the type it names for good. An ability it gives
/// keeps those words with it (`ContinuousEffect::words`).
pub(crate) fn give_way_spell_effects(cx: &mut Cx, by: Option<Grant>, player: PlayerId, card: ObjectId, spell: ObjectId) -> bool {
    let given = given_way_cast_by(cx, by, player, card);
    if let Some(ability) = given {
        let (source, timestamp) = (by.map_or(card, |g| g.object), cx.st().timestamp());
        let kind = EffectKind::GivenWay(ability);
        cx.st().effect_push(ContinuousEffect { source, controller: player, timestamp, affected: spell, kind, duration: Duration::Indefinite, words: Words::NONE });
    }
    let Some(g) = by else { return given.is_some() };
    let Some(way) = named_way(cx, cx.cards(), g, player) else { return given.is_some() };
    if way.what.spell_effects.is_empty() && way.what.gains.is_none() {
        return given.is_some();
    }
    let words = way_words(cx, &way);
    let timestamp = way_timestamp(cx, &way);
    for &kind in way.what.spell_effects {
        let kind = kind.worded(words);
        cx.st().effect_push(ContinuousEffect { source: g.object, controller: player, timestamp, affected: spell, kind, duration: Duration::Indefinite, words: Words::NONE });
    }
    if let Some(n) = way.what.gains {
        give_ability(cx, g.object, player, spell, AbilityRef::delayed(g.ability.card, n), timestamp, words);
    }
    true
}

/// The words of the text that gives `way`: a resolved ability's as it resolved, a static ability's source's now.
pub(crate) fn way_words(cx: &Cx, way: &Given<GrantedWay>) -> Words {
    way.words.unwrap_or_else(|| cantrip_api::words(cx.cards(), cx.s(), way.source))
}

/// The timestamp of what `way` does to a spell cast or a land played by it. A static ability's is a continuous effect from
/// that ability (CR 611.3d), so it has that ability's timestamp (CR 613.7a, `rule_timestamp`), and a new one with it
/// (`GameState::give_new_timestamp`) - Titania's Song newer than Serra Paragon takes the ability from a Mox cast by it.
/// A resolved ability's begins as the spell is put on the stack (CR 611.2f, 601.2a).
pub(crate) fn way_timestamp(cx: &mut Cx, way: &Given<GrantedWay>) -> u32 {
    if way.words.is_some() {
        return cx.st().timestamp();
    }
    rule_timestamp(cx, way.source, way.grant.ability)
}

/// "[Such] spells you cast gain [ability] as you cast them" (`CardDef::spell_gains`, CR 610.5, 601.2a): `spell`, put on the
/// stack by `player` as the face it is cast as, gains each such ability a permanent gives it now - before its modes, costs
/// and targets are announced, and whatever it is then cast for. It keeps them, and so does the permanent it becomes (CR
/// 400.7a-b, `ops::carry_effects`), whether or not what gave them is still there. Given as it is cast (`cast`), and to the
/// spell it would be as it is judged before (`ops::as_cast`). One-shot effects (CR 610.5), so they are as old as the cast, not
/// as what made them. Whether there were any.
pub(crate) fn give_spell_gains(cx: &mut Cx, player: PlayerId, spell: ObjectId) -> bool {
    let gained: Vec<(ObjectId, PlayerId, AbilityRef)> = static_rules::spell_gainers(cx)
        .flat_map(|t| {
            let cx = &*cx;
            let (source, controller, def) = (t.id, t.controller, t.def);
            def.spell_gains
                .iter()
                .enumerate()
                .filter(move |&(k, gain)| (gain.gains)(cx, &t.plain_asker(cx, RuleList::SpellGains, k), spell, player))
                .map(move |(_, gain)| (source, controller, AbilityRef::delayed(cx.card_id(def), gain.ability)))
        })
        .collect();
    for &(source, controller, ability) in &gained {
        let words = cantrip_api::words(cx.cards(), cx.s(), source);
        let timestamp = cx.st().timestamp();
        give_ability(cx, source, controller, spell, ability, timestamp, words);
    }
    !gained.is_empty()
}

/// `affected`, a spell being cast or a land played, gains `ability` from `source`, controlled by `controller`, whose text has
/// `words`: with no duration stated, it lasts for the rest of the game (CR 611.3d), on a spell and the permanent it becomes.
pub(crate) fn give_ability(cx: &mut Cx, source: ObjectId, controller: PlayerId, affected: ObjectId, ability: AbilityRef, timestamp: u32, words: Words) {
    let kind = EffectKind::AddAbility(ability);
    cx.st().effect_push(ContinuousEffect { source, controller, timestamp, affected, kind, duration: Duration::Indefinite, words });
    // A static ability given to it that affects other objects makes it, as a permanent, a source of static abilities.
    if matches!(cx.cards().ability(ability), AbilityDef::Static(s) if !s.own) {
        cx.st().see_statics();
    }
}

pub(crate) fn named_exile_cast(q: &dyn Query, cards: &CardTable, g: Grant) -> Option<Given<ExileCast>> {
    named(q, cards, g, |d| d.exile_casts, g.ability.as_exile_cast())
}

pub(crate) fn named_alternative(q: &dyn Query, cards: &CardTable, g: Grant) -> Option<Given<SpellAlternative>> {
    // One a resolved spell or ability gave a player's next spell is its effect's, whose controller is "you" (CR 611.2c).
    if let Some(k) = g.ability.as_lasting_spell_alternative() {
        let what = cards.get(g.ability.card).lasting_spell_alternatives.get(k)?;
        let (e, words) = q.state().effects.iter().find_map(|e| match e.kind {
            EffectKind::SpellAlternative { card, index, words, .. } if e.source == g.object && card == g.ability.card && usize::from(index) == k => Some((e, words)),
            _ => None,
        })?;
        return Some(Given { source: g.object, controller: e.controller, grant: g, acquired: Acquired::OWN, what, by: None, words: Some(words) });
    }
    named(q, cards, g, |d| d.spell_alternatives, g.ability.as_spell_alternative())
}

/// The permissions that let `card`, a card in exile, be cast as itself right now (CR 601.3): a permanent's, and the card's
/// own (CR 113.6e); each with the player it lets cast it and what it is called, for the card's face to say.
pub fn exile_cast_texts(game: &crate::Game, card: ObjectId) -> Vec<(PlayerId, &'static str)> {
    let (q, cards, log): (&dyn Query, &CardTable, &[Record]) = (game, game.cards, &game.log);
    let s = q.state();
    if !s.obj(card).zone.is(ZoneKind::Exile) {
        return Vec::new();
    }
    let _face_up = layers::judged_face_up(s, card);
    // The permanents' permissions, and the card's own (CR 113.6e), with its controller as "you".
    exile_casts_of(cards, s, log)
        .into_iter()
        .chain(own_zone_casts(cards, s, log, card, s.obj(card).controller))
        .filter(|c| c.allows(q, card, c.controller))
        .map(|c| (c.controller, c.what.text))
        .collect()
}

/// Whether a card, or the face of it that would be cast, may be cast whenever its caster could cast an instant (CR 307.5,
/// 702.8): an instant, a spell with flash, or one a permission lets them cast as though it had flash - an effect's for some
/// card types, a static ability's (Sigarda's Aid, Valley Floodcaller, Rattlechains) - judged on the spell it would be on
/// the stack (`as_though_flash`): the face alone (CR 709.3a, 712.6a, 716.3a, 721.3a, 702.103b), so "noncreature spells" finds
/// a creature's sorcery Adventure and a bestowed Aura is an Aura spell, under its caster.
pub(crate) struct Speed<'a> {
    pub(crate) cx: &'a Cx<'a>,
    pub(crate) card: ObjectId,
    /// The player who would cast the card, whom a conditional permission of its own is judged for.
    pub(crate) player: PlayerId,
}

impl Speed<'_> {
    /// The card cast as itself, with the card's own "you may cast this spell as though it had flash".
    pub(crate) fn whole(&self, def: &'static CardDef) -> bool {
        def.cast_as_though_flash || own_speed(def) || flash_if_met(self.cx, def, self.card, self.player) || as_though_flash(self.cx, self.card, None)
    }

    /// The card cast as `face`: a split card's half or a Room's door, an Adventure or an Omen, a back face, a bestowed Aura.
    pub(crate) fn face(&self, face: &'static CardDef) -> bool {
        own_speed(face) || as_though_flash(self.cx, self.card, Some(self.cx.card_id(face)))
    }

    /// The card cast as the face a way number names.
    pub(crate) fn of(&self, whole: &'static CardDef, way: u8, face: &'static CardDef) -> bool {
        if way == 0 { self.whole(whole) } else { self.face(face) }
    }

    /// `of`, or `None` where a permission is not yet judged on the spell the card would be (`as_though_flash_judged`): asked
    /// for (`ask`) only where it would change what is offered.
    pub(crate) fn of_judged(&self, whole: &'static CardDef, way: u8, face: &'static CardDef) -> Option<bool> {
        if way == 0 && (flash_of_its_own(self.cx, whole, self.card, self.player) || pays_for_flash(whole)) || way != 0 && own_speed(face) {
            return Some(true);
        }
        as_though_flash_judged(self.cx, self.card, self.face_id(way, face))
    }

    /// Asks for `of_judged` to be judged.
    pub(crate) fn ask(&self, way: u8, face: &'static CardDef) {
        ask_as_though_flash(self.cx, self.card, self.face_id(way, face));
    }

    /// The face a way number names, as `as_though_flash` names it: `None` for the card itself.
    fn face_id(&self, way: u8, face: &'static CardDef) -> Option<CardId> {
        (way != 0).then(|| self.cx.card_id(face))
    }
}

/// "You may cast this spell as though it had flash if [condition]" (CR 307.5, 702.8): the card's own conditional permission
/// (`CardDef::flash_if`), judged for `player`, who would cast it, now - as the casting would start (the rulings: losing what the
/// condition asks for during the casting, or in response to the spell, changes nothing).
pub(crate) fn flash_if_met(cx: &Cx, def: &CardDef, card: ObjectId, player: PlayerId) -> bool {
    def.flash_if.is_some_and(|condition| condition(cx, &Asker::spell(card, player)))
}

/// An instant, or a spell with flash (CR 307.5, 702.8).
fn own_speed(def: &CardDef) -> bool {
    def.is(CardType::Instant) || def.keywords.has(Keyword::Flash)
}

/// "You may cast this spell as though it had flash if you pay {2} more to cast it" (CR 307.5, 601.2b, 118.8): the card's own
/// permission, bought with its optional cost (`OptionalCost::flash`). It is offered whenever an instant could be cast; the
/// cost is owed only if the cast could not be made without it (`flash_cost_needed`).
pub(crate) fn pays_for_flash(def: &CardDef) -> bool {
    def.optional_cost.is_some_and(|o| o.flash)
}

/// Whether `player` casting `card` (its card `whole`, by its own way 0) now needs the card's own "you may cast this spell as
/// though it had flash if you pay {2} more" (CR 601.2b, 118.8): no sorcery could be cast now (CR 307.1) and nothing of the
/// card's own lets it be cast now (`flash_of_its_own`). Its cost is owed where, besides, no permission another object gives
/// and no alternative cost that says so (Primal Prayers) lets the cast be made, which the offer judges on the spell the card
/// would be and the cast on the spell it is. Read before the spell goes on the stack. Where it is not owed, the cost may still
/// be paid or not, as any optional cost is announced (Oakshade Stalker's 2021-11-19 ruling: "even if it's night").
pub(crate) fn flash_cost_needed(cx: &Cx, whole: &CardDef, card: ObjectId, player: PlayerId) -> bool {
    pays_for_flash(whole) && !sorcery_timing(cx, player) && !flash_of_its_own(cx, whole, card, player)
}

/// The card's own permission to be cast whenever an instant could be: it is an instant or has flash, or prints "you may cast
/// this spell as though it had flash" (`cast_as_though_flash`) or a condition for it that holds (`flash_if`).
fn flash_of_its_own(cx: &Cx, def: &CardDef, card: ObjectId, player: PlayerId) -> bool {
    def.cast_as_though_flash || own_speed(def) || flash_if_met(cx, def, card, player)
}

/// The alternative costs among `all` (`spell_alternatives_of`) that `player` may pay rather than the mana cost of `card` cast
/// as `face` (CR 118.9, 601.2b), `whole` when that is the card itself: judged on that face (CR 709.3a, 716.3a, 712.6a), in
/// the zone the card is in, the spell's characteristics those it would have on the stack under `player` where they are not
/// the card's there (`spell`, `SpellsAsCast`: Dracogenesis's "Dragon spells" finds an opponent's creature card the caster's
/// Arcane Adaptation makes a Dragon as their spell). One that two permanents of a player give (two copies of a card) is offered once, by the first,
/// since paying it is one choice.
#[allow(clippy::too_many_arguments)]
pub(crate) fn alternatives_for(
    q: &dyn Query,
    cards: &CardTable,
    all: &[Given<SpellAlternative>],
    player: PlayerId,
    card: ObjectId,
    face: &'static CardDef,
    whole: bool,
    spell: Option<Chars>,
) -> Vec<Given<SpellAlternative>> {
    if all.is_empty() {
        return Vec::new();
    }
    let _others = q.others_text();
    let view = (!whole).then(|| QueryAsFace { q, cards, spell: card, face: cards.id_of(face) });
    let at_face: &dyn Query = match &view {
        Some(view) => view,
        None => q,
    };
    let as_spell = spell.map(|chars| AsSpell { q: at_face, spell: card, chars });
    let judged: &dyn Query = match &as_spell {
        Some(view) => view,
        None => at_face,
    };
    let mut applying: Vec<Given<SpellAlternative>> = Vec::new();
    for given in all {
        if applying.iter().any(|a| a.controller == given.controller && std::ptr::eq(a.what, given.what)) {
            continue;
        }
        // One a resolved spell or ability made reads its source's text through the words it was made with (CR 612.1, 608.2h).
        let with_words = given.words.map(|words| WithWords { q: judged, source: given.source, words, into: Target::None, value: 0, player: None });
        let reads: &dyn Query = match &with_words {
            Some(view) => view,
            None => judged,
        };
        if (given.what.applies)(reads, &given.asker(), card, player) {
            applying.push(*given);
        }
    }
    applying
}

/// Which faces a permission lets be cast (CR 601.3e): each is judged as the spell it would be (CR 709.3a, 716.3a, 712.6a).
#[derive(Clone, Copy)]
pub(crate) enum Allows {
    /// Every face.
    Any,
    /// A permanent's permission to cast cards in exile (Dawnhand Dissident's "creature spells").
    Exile(Asker, &'static ExileCast),
    /// A permanent's rule for the top of the library (Mystic Forge's "artifact spells and colorless spells").
    Top(Asker, fn(&dyn Query, &Asker, ObjectId) -> bool),
    /// A way a permanent gives that is a permission for the face's mana cost (Lurrus's "a permanent spell with mana value 2
    /// or less").
    Way(Asker, &'static GrantedWay),
}

impl Allows {
    pub(crate) fn face(&self, q: &dyn Query, card: ObjectId, player: PlayerId) -> bool {
        let _others = q.others_text();
        match *self {
            Allows::Any => true,
            Allows::Exile(asker, c) => (c.allows)(q, &asker, card, player),
            Allows::Top(asker, f) => allowed_with_some_x(q, &asker, f, card),
            Allows::Way(asker, w) => usable_cost(w, q, &asker, card, player).is_some(),
        }
    }
}

/// The most mana value a spell's X is tried up to before it is cast (`allowed_with_some_x`, `deltas_by_x`): no permission and no
/// cost change printed asks for a spell of a mana value past it.
pub(crate) const MOST_MANA_VALUE_TRIED: u32 = 64;

/// Whether a permission for spells of some quality (`f`) lets `card` be begun to be cast (CR 601.3): where the X the spell
/// will be announced with could give it the quality, it may be - Glarb, Calamity's Augur's "spells with mana value 4 or
/// greater" lets an {X} spell be cast with an X that makes its mana value 4 or greater (its ruling), as a choice made in the
/// proposal lifts a ban (CR 601.3a). The spell with its X announced is judged again once its proposal is complete, and the
/// cast taken back if the X chosen does not give it the quality (CR 601.6, `cast`). X is read through the spell's mana value
/// alone (CR 202.3e), so a permission that never asks it is judged once, with X as 0 off the stack (CR 107.3).
fn allowed_with_some_x(q: &dyn Query, asker: &Asker, f: fn(&dyn Query, &Asker, ObjectId) -> bool, card: ObjectId) -> bool {
    let as_zero = WithX { q, spell: card, more: 0, read: std::cell::Cell::new(false) };
    if f(&as_zero, asker, card) {
        return true;
    }
    let per = u32::from(q.mana_cost(card).x);
    if !as_zero.read.get() || per == 0 {
        return false;
    }
    let least = q.mana_value(card);
    (1..)
        .map(|x| per * x)
        .take_while(|more| least + more <= MOST_MANA_VALUE_TRIED)
        .any(|more| f(&WithX { q, spell: card, more, read: std::cell::Cell::new(false) }, asker, card))
}

/// The permissions other than the card's own "you may cast this spell as though it had flash" that let `player` cast
/// `spell` (`whole`, cast by `way` as itself) now, at a time a sorcery couldn't have been cast (CR 601.3, 307.5): each by the
/// card that gives it - an effect's (`static_rules::flash_type_grants`), a permanent's static ability (Valley Floodcaller),
/// an alternative cost that says so (Primal Prayers) - or none for a rule of the spell's own (an instant, flash, a way of its
/// own cast whenever an instant could be). One entry for each card. A permission for "a spell with certain qualities" is
/// judged on the spell as it is on the stack, under its caster, with the effects that apply to it there (CR 601.2a,
/// 601.3b): an opponent's card cast from exile is an artifact spell under Encroaching Mycosynth's "nonland permanents you
/// control are artifacts in addition to their other types, and the same is true for permanent spells you control".
pub(crate) fn other_flash_permissions(cx: &Cx, player: PlayerId, spell: ObjectId, whole: &'static CardDef, way: u8, alternative: Option<Grant>) -> Vec<Option<CardId>> {
    let mut others: Vec<Option<CardId>> = Vec::new();
    let mut add = |by: Option<CardId>| {
        if !others.contains(&by) {
            others.push(by);
        }
    };
    let own_way_at_instant_speed = way > 0 && whole.ways.get(way as usize - 1).is_some_and(|w| w.instant_speed);
    let chars = cx.chars(spell);
    if chars.is(CardType::Instant) || chars.has(Keyword::Flash) || own_way_at_instant_speed {
        add(None);
    }
    for source in flash_permissions(cx, cx, &static_rules::flash_granters(cx), player, spell) {
        add(Some(cx.cards().current(cx.s().obj(source))));
    }
    if let Some(grant) = alternative {
        add(Some(grant.ability.card));
    }
    others
}

/// The sources of the permissions that let `player` cast `spell` as though it had flash (CR 307.5, 601.3b, 702.8a), read
/// through `q`: an effect's for some card types (`static_rules::flash_type_grants`: Teferi, Time Raveler's "sorcery
/// spells"), and one of the `granters`' static abilities (`static_rules::flash_granters`: Valley Floodcaller's "noncreature
/// spells", Rattlechains's "Spirit spells"). Asked of the spell on the stack, as it is cast (`other_flash_permissions`) or as
/// it would be (`SpellsAsCast`), or of the card where it is where that is the same.
pub(crate) fn flash_permissions(cx: &Cx, q: &dyn Query, granters: &[crate::static_rules::RuleText], player: PlayerId, spell: ObjectId) -> Vec<ObjectId> {
    let types = q.chars(spell).types;
    let mut by: Vec<ObjectId> = static_rules::flash_type_grants(cx, player).filter(|&(_, t)| types.0 & t.0 != 0).map(|(source, _)| source).collect();
    by.extend(granters.iter().filter(|&&granter| static_rules::grants_flash(q, &[granter], player, spell)).map(|t| t.id));
    by
}
