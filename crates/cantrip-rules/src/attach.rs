//! Attachment (CR 301.5 Equipment, 301.6 Fortifications, 303.4 Auras, 701.3): what a legal host is, shared by the effect that attaches
//! (CR 701.3b: an illegal attachment does not move), the state-based actions that shake an attachment off
//! (CR 704.5m-n) and an Aura choosing its host as it enters (CR 303.4f), so they can never disagree.

use cantrip_api::*;

use crate::layers::live;
use crate::{Cx, R, ops};

/// Whether `attachment` could be attached to `host` right now (CR 701.3a-b): the host is still the object it was,
/// is not the attachment itself and does not have protection from it (CR 702.16c-d), and is one the attachment's
/// enchant abilities, Equipment's creature, or Fortification's land on the battlefield (CR 301.5c, 301.6), allow.
/// Every restriction applies when it has several attachment subtypes. An Aura that is also a creature can
/// enchant nothing (CR 303.4d). Judged without targeting, so hexproof does not matter. Not `attaching` - an attachment the
/// state-based actions judge where it is (CR 704.5m-n) - an Aura is judged only against the protection that doesn't spare
/// it (CR 702.16n, `Chars::protection_removes_aura`). An Aura is judged against what says the host can't be enchanted by it
/// (CR 303.4, `layers::enchanting_forbidden`): "can't be enchanted by other Auras" attaching or attached alike, "can't be
/// enchanted" that "doesn't remove Auras already attached" only attaching.
pub fn host_allows(q: &dyn Query, attachment: ObjectId, host: ObjectId, attaching: bool) -> bool {
    let ac = q.chars(attachment);
    host_allows_as(q, attachment, &ac, q.controller(attachment), || q.mana_value(attachment), host, attaching)
}

/// `host_allows` for `attachment` with the characteristics `ac` (and the mana value `mana_value` gives) under `controller`:
/// as it is (`host_allows`), or as it would exist on the battlefield when it is about to enter (CR 614.12,
/// `enters_attachable`).
pub(crate) fn host_allows_as(q: &dyn Query, attachment: ObjectId, ac: &Chars, controller: PlayerId, mana_value: impl FnOnce() -> u32, host: ObjectId, attaching: bool) -> bool {
    if attachment == host || !live(q.state(), host) {
        return false;
    }
    let hc = q.chars(host);
    // An Aura already attached is put into the graveyard only by protection that doesn't spare it (CR 702.16n); one being
    // attached can't be by any (CR 702.16c: "can't be enchanted"; Spectra Ward's ruling). Protection is a permanent's
    // static ability, functioning only on the battlefield (CR 113.6, 702.16c: "a permanent ... with protection"): a
    // creature card in a graveyard that an Aura enchants (Animate Dead's "enchant creature card in a graveyard") has none.
    let protected = if !q.is_on_battlefield(host) {
        false
    } else if !attaching && ac.has_subtype(Subtype::Aura) {
        hc.protection_removes_aura(attachment, ac, mana_value, controller)
    } else {
        hc.protected_from_by(ac, mana_value, controller)
    };
    if protected {
        return false;
    }
    kinds_allow(q, ac, attachment, controller, Target::Object(host), attaching)
}

/// Each subtype restricts attachment independently; Battles cannot be attached
/// at all (CR 310.10). Used for current and prospective objects and player hosts.
fn kinds_allow(q: &dyn Query, ac: &Chars, source: ObjectId, controller: PlayerId, host: Target, attaching: bool) -> bool {
    if ac.is(CardType::Battle) {
        return false;
    }
    let equipment = ac.has_subtype(Subtype::Equipment);
    let fortification = ac.has_subtype(Subtype::Fortification);
    if equipment {
        // An Equipment that's a creature can't equip unless it has reconfigure (CR 301.5c), and then only as it attaches.
        let creature_ok = attaching && q.card(ac.card).reconfigure;
        if (ac.is(CardType::Creature) && !creature_ok)
            || !host.object().is_some_and(|id| q.is_on_battlefield(id) && q.chars(id).is(CardType::Creature)) {
            return false;
        }
    }
    if fortification && (ac.is(CardType::Creature)
        || !host.object().is_some_and(|id| q.is_on_battlefield(id) && q.chars(id).is(CardType::Land))) {
        return false;
    }
    if ac.has_subtype(Subtype::Aura) {
        return !ac.is(CardType::Creature)
            && enchants_allow(q, ac, source, controller, host)
            && host.object().is_none_or(|h| !q.enchanting_forbidden(h, source, attaching));
    }
    equipment || fortification
}

/// Whether an object about to enter the battlefield attached to `host` - put there by an effect that names the host, so
/// nothing is chosen (CR 303.4f) - would enter attached to it: judged on it as it would exist there (`it`, CR 614.12) under
/// `controller`, against the game as it is before it moves. An Aura must be able to enchant `host` as `aura_hosts` would offer
/// it (CR 303.4i: otherwise it stays where it is), so not itself nor anything in `entering`, the objects entering with it; an
/// Equipment must be able to equip it (CR 301.5e: otherwise it enters unattached). What the move
/// (`ops::put_all_onto_battlefield_attached`) and the question before it (`ops::could_enter_attached`) both judge by.
pub(crate) fn enters_attachable(cx: &Cx, id: ObjectId, it: &Chars, controller: PlayerId, mana_value: u32, host: ObjectId, entering: &[ObjectId]) -> bool {
    if entering.contains(&host) { return false; }
    if it.has_subtype(Subtype::Aura) {
        aura_hosts(cx, id, it, controller, mana_value, entering).contains(&Target::Object(host))
    } else {
        (it.has_subtype(Subtype::Equipment) || it.has_subtype(Subtype::Fortification))
            && host_allows_as(cx, id, it, controller, || mana_value, host, true)
    }
}

/// The enchant abilities an Aura has (CR 702.5a): among its abilities as the layers leave them (`AbilityRef::enchant`), its
/// card's printed one and each an effect gave it (`EffectKind::Enchant`: Necromancy, `EntersAs::aura`). A "loses all
/// abilities" takes them as it takes any ability (CR 613.1f).
fn enchants<'a>(q: &'a dyn Query, chars: &'a Chars) -> impl Iterator<Item = (usize, AbilityRef, TargetSpec)> + 'a {
    chars.abilities.iter().enumerate().filter_map(move |(slot, a)| {
        let a = (*a)?;
        match a.index {
            AbilityRef::ENCHANT => q.card(a.card).enchant,
            AbilityRef::ENCHANT_GIVEN => q.card(a.card).becomes_aura_enchant,
            _ => None,
        }.map(|spec| (slot, a, spec))
    })
}

/// Whether an Aura with these characteristics may enchant `what` (CR 303.4a, 303.4c, 704.5m): each of its enchant
/// abilities allows it, as each restricts what it can enchant (CR 702.5c). One that has lost its enchant abilities is
/// restricted by none: what it is attached to is not illegal on that ground.
fn enchants_allow(q: &dyn Query, chars: &Chars, source: ObjectId, controller: PlayerId, what: Target) -> bool {
    // An enchant ability reads its Aura's own text, not that of another ability of it being read.
    let _others = q.others_text();
    enchants(q, chars).all(|(slot, ability, spec)| {
        // Asked as that enchant ability, `source`'s under `controller` (CR 113.2c).
        let acquisition = crate::layers::instance(q.card_table(), q.state(), q.events(), source, chars, slot);
        let asker = Asker::ability(source, controller, AbilityInstance { ability, acquisition }, None);
        (spec.filter)(q, &asker, what)
    })
}

/// Whether an Aura with "enchant player" can enchant `player` right now (CR 303.4, 704.5m): a player still in the game,
/// without protection from it (CR 702.16c: from what it is, CR 702.16a, from everything, 702.16j, or from its controller,
/// 702.16k), whom its enchant abilities allow. An Aura that is also a creature can enchant no one (CR 303.4d).
pub fn player_allows(cx: &Cx, aura: ObjectId, player: PlayerId) -> bool {
    let q: &dyn Query = cx;
    player_allows_as(cx, aura, &q.chars(aura), q.controller(aura), || q.mana_value(aura), player)
}

/// `player_allows` for the Aura `aura` with the characteristics `ac` (and the mana value `mana_value` gives) under
/// `controller`: as it is (`player_allows`), or as it would exist on the battlefield when it is about to enter
/// (`enters_attachable_to_player`, `aura_hosts`). Attached or attaching is one question: no Aura gives the player it
/// enchants a protection that spares an Aura (CR 702.16n is about an enchanted creature).
fn player_allows_as(cx: &Cx, aura: ObjectId, ac: &Chars, controller: PlayerId, mana_value: impl Fn() -> u32, player: PlayerId) -> bool {
    if cx.s().player(player).lost
        || crate::layers::player_protection(cx.cards(), cx.s(), &cx.g.log, player, controller, || (*ac, mana_value())).is_some()
    {
        return false;
    }
    kinds_allow(cx, ac, aura, controller, Target::Player(player), false)
}

/// Whether an Aura about to enter the battlefield attached to `player` - an Aura spell resolving, which names the player it
/// targeted (CR 608.3c) - could enchant them: judged on it as it would exist there (`it`, CR 614.12) under `controller`
/// (`player_allows`). Otherwise it doesn't enter (CR 303.4i).
pub(crate) fn enters_attachable_to_player(cx: &Cx, id: ObjectId, it: &Chars, controller: PlayerId, mana_value: u32, player: PlayerId) -> bool {
    it.has_subtype(Subtype::Aura) && player_allows_as(cx, id, it, controller, || mana_value, player)
}

/// What an Aura card about to enter would enchant (CR 303.4f: "a legal object or player"): the battlefield, then the
/// graveyards, as the C# engine lists them, leaving out itself and everything entering with it; then the players, in turn
/// order, still in the game and without protection from it (CR 702.16c). Judged on the Aura as it would exist there
/// (`aura_chars`, CR 614.12) under `controller`: each of its enchant abilities allows it, and it has no protection from the
/// Aura. An Aura that would be a creature can enchant nothing (CR 303.4d).
pub(crate) fn aura_hosts(cx: &Cx, aura: ObjectId, aura_chars: &Chars, controller: PlayerId, mana_value: u32, entering: &[ObjectId]) -> Vec<Target> {
    if aura_chars.is(CardType::Creature) {
        return Vec::new();
    }
    let state = cx.s();
    let mut zones = vec![Zone::BATTLEFIELD];
    zones.extend(state.seats().map(Zone::graveyard));
    let mut hosts = Vec::new();
    for zone in zones {
        for &id in state.zone(zone) {
            let target = Target::Object(id);
            if entering.contains(&id) || !host_allows_as(cx, aura, aura_chars, controller, || mana_value, id, true) {
                continue;
            }
            hosts.push(target);
        }
    }
    for p in state.apnap() {
        if player_allows_as(cx, aura, aura_chars, controller, || mana_value, p) {
            hosts.push(Target::Player(p));
        }
    }
    hosts
}

/// Whether a card about to enter may do so as an Aura that chooses what it enchants (CR 303.4f): one that prints an enchant
/// ability, or one the effect putting it there makes an Aura (`EntersAs::aura`). Whether it is an Aura as it enters is
/// judged on it as it would exist there (`choose_aura_hosts`, CR 614.12).
fn enters_as_aura(cx: &Cx, m: &ops::Moving) -> bool {
    let Some(e) = m.entering else { return false };
    cx.card(ops::entering_card(cx, &e)).enchant.is_some() || e.becomes.is_some_and(|b| b.what.aura)
}

/// Auras entering without being cast choose what they enchant, in turn order (CR 303.4f, 101.4); a choice made for
/// one is no target (hexproof does not matter), and an Aura with nothing to enchant does not enter (CR 303.4g). A card an
/// effect puts there as an Aura (`EntersAs::aura`) is one as it enters.
pub fn choose_aura_hosts(cx: &mut Cx, moves: &mut Vec<ops::Moving>) -> R<()> {
    let mut auras: Vec<usize> = (0..moves.len()).filter(|&i| enters_as_aura(cx, &moves[i])).collect();
    if auras.is_empty() {
        return Ok(());
    }
    let entering: Vec<ObjectId> = moves.iter().map(|m| m.id).collect();
    let apnap: Vec<PlayerId> = cx.s().apnap().collect();
    auras.sort_by_key(|&i| {
        let controller = moves[i].entering.map(|e| e.controller);
        apnap.iter().position(|&p| Some(p) == controller)
    });
    let mut dropped = Vec::new();
    for i in auras {
        let Some(mut e) = moves[i].entering else { continue };
        // Judged on the Aura as it would be on the battlefield (CR 614.12): its enchant abilities as the layers leave them,
        // and a creature card an effect returns as an Aura enchantment no creature.
        let prospective = ops::as_it_would_exist(cx, &e);
        // Only an Aura entering chooses, or stays where it is with nothing to enchant (CR 303.4f-g): an Aura card the effect
        // puts there as a non-Aura (Takklemaggot's "as a non-Aura enchantment") is no Aura as it enters, and enters unattached.
        if !prospective.chars.has_subtype(Subtype::Aura) {
            continue;
        }
        // One that can't enter stays where it is (`ops::entry_forbidden`: under a player who has left the game, CR 800.4b; kept
        // out by a static ability, CR 614.17d), and nothing is chosen for it.
        if ops::entry_forbidden(cx, &e) {
            continue;
        }
        let hosts = aura_hosts(cx, moves[i].id, &prospective.chars, e.controller, prospective.mana_value, &entering);
        let chosen = match choose_among_hosts(cx, moves[i].id, e.controller, hosts)? {
            HostChoice::None => {
                dropped.push(i);
                continue;
            }
            HostChoice::Unanswered => continue,
            HostChoice::Host(host) => host,
        };
        e.attach = chosen.object();
        e.attach_player = chosen.player();
        moves[i].entering = Some(e);
    }
    dropped.sort_unstable();
    for i in dropped.into_iter().rev() {
        moves.remove(i);
    }
    Ok(())
}

/// What `choose_among_hosts` came to: no legal host, one chosen, or a question the player left unanswered.
pub(crate) enum HostChoice {
    None,
    Unanswered,
    Host(Target),
}

/// The host an Aura entering without being cast enchants (CR 303.4f): the only one there is without asking, otherwise the one its
/// controller chooses (no target, so hexproof does not matter). No host at all means it does not enter (CR 303.4g).
pub(crate) fn choose_among_hosts(cx: &mut Cx, aura: ObjectId, controller: PlayerId, hosts: Vec<Target>) -> R<HostChoice> {
    Ok(match hosts.len() {
        0 => HostChoice::None,
        1 => HostChoice::Host(hosts[0]),
        _ => {
            let ask = RequestKind::ChooseTarget { replacing: None, ability: None, label: "", slot_player: None, together: None,
                source: aura,
                purpose: Purpose::Attach,
                candidates: hosts,
                optional: false,
                least: 1,
                count: 1,
                any_number: false,
            };
            match cx.ask_core(controller, ask, false)? {
                Answer::Targets(t) if t.len() == 1 => HostChoice::Host(t[0]),
                // All it could enchant left with a player who left as this was asked (CR 800.4a, 303.4g).
                Answer::Targets(_) => HostChoice::None,
                _ => HostChoice::Unanswered,
            }
        }
    })
}
