//! Playing a land (CR 305): which a player may play now and from where, and playing one as an effect resolves.

use cantrip_api::*;

use crate::{Cx, ops, R};
use crate::cast::as_cast::QueryAsFace;
use crate::cast::ways::outside_reached;
use crate::layers::{self, live};
use crate::permissions::{
    exile_casts_of, Given, granted_ways_of, land_rules, LandRules, own_zone_casts, permission_stands, usable_cost,
};

/// The land plays `player` may make now (CR 305.1, 305.2), each by what lets the land be played from where it is: the rules
/// from a hand and from exile on an Adventure, a rule a permanent has from the graveyard or the top of the library, a way a
/// permanent gives, or a permission an effect gave. Each permission is an option of its own (`granted_by`), so the player
/// chooses which one a land is played by: what that one says of it applies (`PlayGrant::enters_tapped`, Serra Paragon's
/// "it gains").
pub(crate) fn land_plays(cx: &Cx, player: PlayerId, options: &mut Vec<ActionOption>) {
    let LandRules { extra, unlimited, graveyard, top_lands, .. } = land_rules(cx, player);
    if !unlimited && cx.s().player(player).lands_played >= 1 + extra {
        return;
    }
    // Playing a land puts it onto the battlefield (CR 305.1): one a static ability keeps from entering from where it is
    // can't be played (CR 101.2), judged as the card it is there - a modal double-faced card by its front face. And a static
    // ability may forbid the play itself, whatever allows it (CR 101.2, `LandPlayRule`). One look at the battlefield finds both.
    let bans = crate::static_rules::land_play_bans(cx);
    let forbidden = |id: ObjectId, face: CardId| !bans.is_empty() && crate::static_rules::land_play_forbidden(cx, &bans, player, id, face);
    // A land card is played as itself; a modal double-faced card whose back face is a land may be played as that
    // (CR 712.9), from wherever a land could be played. A card a resolved rule says this player can't play isn't, as either
    // (CR 101.2, 701.18b: Firestorm Phoenix).
    let offer = |id: ObjectId, by: Option<Grant>, options: &mut Vec<ActionOption>| {
        if (!bans.is_empty() && crate::static_rules::enter_banned(cx, &bans, id)) || crate::static_rules::play_forbidden(cx, cx.cards(), id, player) {
            return;
        }
        // A card exiled face down is judged as the land it would be (CR 406.3a).
        let _face_up = layers::judged_face_up(cx.s(), id);
        let card = cx.s().obj(id).card;
        if cx.chars(id).is(CardType::Land) && !forbidden(id, card) {
            options.push(ActionOption { granted_by: by, ..ActionOption::on(ActionKind::PlayLand, id, 0) });
        }
        if let Some(back) = cx.card(card).back
            && cx.card(card).back_land
            && !forbidden(id, cx.card_id(back))
        {
            options.push(ActionOption { granted_by: by, ..ActionOption::on(ActionKind::PlayLand, id, WAY_BACK_FACE) });
        }
    };
    if let Some(top) = cx.s().library_top(player) {
        for &by in &top_lands {
            offer(top, Some(by), options);
        }
    }
    for &id in cx.s().zone(Zone::hand(player)) {
        offer(id, None, options);
    }
    for &by in &graveyard {
        for &id in cx.s().zone(Zone::graveyard(player)) {
            offer(id, Some(by), options);
        }
    }
    // A land card this player exiled on an Adventure (CR 716.3d), in whichever player's exile zone it is: "for as long as
    // that card remains exiled, that player may play it" - as a land play, at the time and within the number of land plays
    // the rules allow (CR 305.1, 305.2).
    for zone in cx.s().seats().map(Zone::exile) {
        for &id in cx.s().zone(zone) {
            if cx.s().obj(id).on_adventure == Some(player) {
                offer(id, None, options);
            }
        }
    }
    // A land card in exile a permanent lets this player play (CR 305.1, 604.1): "you may play cards exiled with this", each
    // permission its own. Looked for only when exile holds a card.
    let mut exile_casts: Option<Vec<Given<ExileCast>>> = None;
    for zone in cx.s().seats().map(Zone::exile) {
        for &id in cx.s().zone(zone) {
            if cx.s().obj(id).card_copy {
                continue;
            }
            for c in exile_casts.get_or_insert_with(|| exile_casts_of(cx.cards(), cx.s(), &cx.g.log)).iter() {
                if c.what.lands && c.allows(cx, id, player) {
                    offer(id, Some(c.grant), options);
                }
            }
        }
    }
    // A land card in exile or in the player's graveyard its own static ability lets be played there (CR 113.6e, 305.1):
    // Valgavoth's lets a land card in exile, Oscorp Industries' mayhem "play this card from your graveyard if you discarded
    // it this turn".
    for zone in cx.s().seats().map(Zone::exile).chain([Zone::graveyard(player)]) {
        for &id in cx.s().zone(zone) {
            for c in own_zone_casts(cx.cards(), cx.s(), &cx.g.log, id, player).iter() {
                if c.what.lands && c.allows(cx, id, player) {
                    offer(id, Some(c.grant), options);
                }
            }
        }
    }
    // The land cards in the graveyard that a way a permanent gives lets the player play (CR 305.1, 604): once during each of
    // their turns, say. Looked for only when the graveyard holds a land card.
    // A modal double-faced card whose back face is a land is played as that face (CR 712.9) by such a way as well, the way
    // judging the card as that face (CR 712.6a: "play a land" asks of the face that is played).
    let mut granted: Option<Vec<Given<GrantedWay>>> = None;
    let mut by_way = |id: ObjectId, from: ZoneKind, options: &mut Vec<ActionOption>| {
        if (!bans.is_empty() && crate::static_rules::enter_banned(cx, &bans, id)) || crate::static_rules::play_forbidden(cx, cx.cards(), id, player) {
            return;
        }
        let card = cx.s().obj(id).card;
        let front = cx.chars(id).is(CardType::Land) && !forbidden(id, card);
        let back = cx.card(card).back.filter(|_| cx.card(card).back_land).map(|back| cx.card_id(back)).filter(|&back| !forbidden(id, back));
        if !front && back.is_none() {
            return;
        }
        for way in granted.get_or_insert_with(|| granted_ways_of(cx.cards(), cx.s(), &cx.g.log)).iter() {
            if !way.what.lands || way.what.from != from {
                continue;
            }
            if front && usable_cost(way.what, cx, &way.asker(), id, player).is_some() {
                options.push(ActionOption { granted_by: Some(way.grant), ..ActionOption::on(ActionKind::PlayLand, id, 0) });
            }
            if let Some(face) = back
                && usable_cost(way.what, &QueryAsFace { q: cx, cards: cx.cards(), spell: id, face }, &way.asker(), id, player).is_some()
            {
                options.push(ActionOption { granted_by: Some(way.grant), ..ActionOption::on(ActionKind::PlayLand, id, WAY_BACK_FACE) });
            }
        }
    };
    for &id in cx.s().zone(Zone::graveyard(player)) {
        by_way(id, ZoneKind::Graveyard, options);
    }
    // The land cards outside the game that a way a permanent gives lets this player play (CR 400.11b, 604.1): The Holodeck's
    // "you may play a permanent card you own from outside the game". The sideboard holds nothing the rules let one play from
    // (CR 400.11a), so only such a way reaches it, and only what the player has outside the game (`Query::outside_the_game`).
    for id in outside_reached(cx, player) {
        by_way(id, ZoneKind::Sideboard, options);
    }
    // A land a card lets this player play from where it is (CR 305.1): "you may play that card". Each permission is its own.
    for p in &cx.s().permissions {
        if p.player != player || !p.grant.lands || !permission_stands(cx, p, player) {
            continue;
        }
        match p.what {
            Playable::Card(card) => {
                // Only while it is still that card: once it changes zones or leaves the game the permission says nothing of what
                // it has become (CR 400.7, 800.4a).
                if live(cx.s(), card) && !cx.s().obj(card).zone.is(ZoneKind::Hand) {
                    offer(card, Some(p.by), options);
                }
            }
            // The cards exiled with an object (CR 607.2a, 611.2c), whichever exile zone they are in.
            Playable::ExiledWith { .. } => {
                for zone in cx.s().seats().map(Zone::exile) {
                    for &id in cx.s().zone(zone) {
                        if cx.s().permission_covers(p, id) {
                            offer(id, Some(p.by), options);
                        }
                    }
                }
            }
        }
    }
}

/// Whether the resolving effect's controller could play `card` as a land now (CR 305.1, 608.2g): it is a land card not
/// on the battlefield or the stack, it is their own turn (CR 305.3) and they have a land play left (CR 305.2). The phase,
/// the stack and priority are not asked: the effect itself is the permission to play it now.
pub fn could_play_land_during_resolution(cx: &Cx, card: ObjectId) -> bool {
    let Some(player) = cx.resolving().map(|i| i.controller) else { return false };
    land_ways_during_resolution(cx, card, player).contains(&0)
}

/// The ways `player` could play `card` as a land now as an effect resolves (CR 305.1, 608.2g), as `ActionKind::PlayLand`'s
/// index names them: 0 for the card as itself, a land card, and `WAY_BACK_FACE` for the back face of a modal double-faced
/// card that is a land (CR 712.9). It is not on the battlefield or the stack, it is `player`'s own turn (CR 305.3) and they
/// have a land play left (CR 305.2); the phase, the stack and priority are not asked, the effect itself being the
/// permission. A face a static ability keeps from entering or forbids to be played is none (CR 305.1, 101.2).
pub fn land_ways_during_resolution(cx: &Cx, card: ObjectId, player: PlayerId) -> Vec<u8> {
    let obj = cx.s().obj(card);
    if !live(cx.s(), card) || matches!(obj.zone.kind(), ZoneKind::Battlefield | ZoneKind::Stack) || cx.s().turn.active != player || cx.s().player(player).lost {
        return Vec::new();
    }
    let LandRules { extra, unlimited, .. } = land_rules(cx, player);
    if !unlimited && cx.s().player(player).lands_played >= 1 + extra {
        return Vec::new();
    }
    // One a static ability keeps from entering can't be played (CR 305.1, 101.2), nor one a static ability forbids to be
    // played (`LandPlayRule`), nor one a resolved rule says can't be played (Firestorm Phoenix's): the effect is a permission
    // to play it, and a restriction takes precedence (CR 101.2).
    if crate::static_rules::play_forbidden(cx, cx.cards(), card, player) {
        return Vec::new();
    }
    let bans = crate::static_rules::land_play_bans(cx);
    if !bans.is_empty() && crate::static_rules::enter_banned(cx, &bans, card) {
        return Vec::new();
    }
    let forbidden = |face: CardId| !bans.is_empty() && crate::static_rules::land_play_forbidden(cx, &bans, player, card, face);
    let def = cx.card(obj.card);
    let mut ways = Vec::new();
    if def.is(CardType::Land) && !forbidden(obj.card) {
        ways.push(0);
    }
    if let Some(back) = def.back
        && def.back_land
        && !forbidden(cx.card_id(back))
    {
        ways.push(WAY_BACK_FACE);
    }
    ways
}

/// Plays `card` as a land as an effect resolves (CR 305.1, 608.2g), the resolving effect's controller playing it as itself:
/// `play_land_during_resolution_by`.
pub fn play_land_during_resolution(cx: &mut Cx, card: ObjectId) -> R<Option<ObjectId>> {
    let Some(player) = cx.resolving().map(|i| i.controller) else { return Ok(None) };
    play_land_during_resolution_by(cx, card, player, 0)
}

/// `player` plays `card` as a land as an effect resolves (CR 305.1, 608.2g), the way `way` names (`land_ways_during_resolution`):
/// put onto the battlefield as a land play under their control - a modal double-faced card's back face up (CR 712.11a) - and
/// counted against the turn's land plays as the special action is (CR 305.2a). The new object, or nothing if it could not be.
pub fn play_land_during_resolution_by(cx: &mut Cx, card: ObjectId, player: PlayerId, way: u8) -> R<Option<ObjectId>> {
    let held = crate::library_visibility::hold(cx);
    let result = play_land_during_resolution_inner(cx, card, player, way);
    if result.is_ok() && held {
        crate::library_visibility::release(cx);
    }
    result
}

fn play_land_during_resolution_inner(cx: &mut Cx, card: ObjectId, player: PlayerId, way: u8) -> R<Option<ObjectId>> {
    if !land_ways_during_resolution(cx, card, player).contains(&way) {
        return Ok(None);
    }
    cx.st().update_player(player, |p| p.lands_played = p.lands_played.saturating_add(1));
    ops::turn_up_to_play(cx, card);
    // Played by the effect, not by any permission on the card (CR 305.1, 608.2g): "each land played this way enters
    // tapped" (Lightstall Inquisitor's) has no say, and every permission for the card ends as it leaves (CR 400.7).
    if !cx.s().permissions.is_empty() {
        cx.st().permissions_retain(|p| p.what != Playable::Card(card));
    }
    let land = if way == WAY_BACK_FACE {
        // A modal double-faced card played as its back face enters as that face (CR 712.11a).
        Some(ops::put_onto_battlefield_as(cx, card, player, false, true, ZoneReason::PlayLand, &[])?)
    } else {
        ops::put_onto_battlefield(cx, &[(card, player, false)], ZoneReason::PlayLand)?.first().copied()
    };
    let land = land.filter(|&land| land != card);
    if let Some(land) = land {
        cx.emit(Event::LandPlayed { land, player, way, granted_by: Grant::NONE });
    }
    Ok(land)
}
