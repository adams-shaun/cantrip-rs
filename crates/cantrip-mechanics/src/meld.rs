//! Meld (CR 701.42, 713.1a): the ability one card of each meld pair has, "if you both own and control [this] and a creature
//! named [its counterpart], exile them, then meld them into [the pair's combined back face]" - Vanille, Cheerful l'Cie and
//! Gisela, the Broken Blade print it (Graf Rats, Hanweir Battlements, Phyrexian Dragon Engine, Mishra, Urza and Titania
//! too). The melding itself is the core's (`Game::meld`).

use cantrip_api::*;

use crate::{choose, select, triggers};

/// The creatures named `name` that `player` both owns and controls (CR 201.2a, 108.3, 110.2): what "a creature named [name]"
/// can be.
pub fn counterparts(q: &dyn Query, player: PlayerId, name: &str) -> Vec<ObjectId> {
    q.permanents_of(player).into_iter().filter(|&id| q.obj(id).owner == player && q.chars(id).is(CardType::Creature) && q.chars(id).name == name).collect()
}

/// "If you both own and control [this] and a creature named [name]" (CR 603.4): the source on the battlefield, owned and
/// controlled by the ability's controller, and a creature named `name` that player owns and controls. Asked as the ability
/// triggers and again as it resolves.
pub fn own_and_control_both(q: &dyn Query, asker: &Asker, name: &str) -> bool {
    let you = asker.controller;
    triggers::this_is_on_the_battlefield(q, asker)
        && q.obj(asker.source).owner == you
        && q.controller(asker.source) == you
        && !counterparts(q, you, name).is_empty()
}

/// "Exile them, then meld them into [the combined back face]" (CR 701.42a, 713.1a, 608.2c), for the ability `item` of the
/// meld card that names its counterpart `name`: with more than one creature named `name` that its controller owns and
/// controls the one exiled is chosen, with one it is that one (Vanille's rulings). The two are exiled together, by one
/// instruction, and "them" are what they became in exile, every card of a merged permanent included (CR 731.3c). Of those only the
/// two cards of the meld pair are melded (CR 701.42b): a card mutated onto one of them, a token or a copy named `name`, or a card
/// exiled with nothing to meld with, stays where it is (CR 701.42c). With no counterpart left by then (one sacrificed to pay a
/// cost on the way), the source is still exiled alone: "exile them" exiles what it can (CR 609.3).
pub fn exile_then_meld(g: &mut dyn Game, item: &StackItem, name: &str) -> Result<(), Suspend> {
    let you = item.controller;
    let named = counterparts(g, you, name);
    let chosen = if named.len() == 1 { named } else { choose::select(g, you, item.object, Purpose::Exile, named, select::CARD)? };
    let them: Vec<ObjectId> = std::iter::once(item.object).chain(chosen.first().copied()).collect();
    let exiled: Vec<ObjectId> = g.exile_all(&them).into_iter().filter(|&c| g.obj(c).zone.is(ZoneKind::Exile)).collect();
    g.end_sentence();
    // The two halves by the card each is, not by a name it had: a token or a copy of a card is neither (CR 701.42b).
    let half = |g: &dyn Game, is: &dyn Fn(&CardDef) -> bool| -> Vec<ObjectId> {
        exiled.iter().copied().filter(|&c| !g.obj(c).token && !g.obj(c).card_copy && is(g.card(g.obj(c).card))).collect()
    };
    let firsts = half(g, &|card| card.meld.is_some_and(|m| m.with == name));
    let seconds = half(g, &|card| card.name == name);
    let (Some(first), Some(second)) = (one_half(g, item, firsts)?, one_half(g, item, seconds)?) else { return Ok(()) };
    g.meld(first, second, you)?;
    Ok(())
}

/// The one of `cards`, each the same half of a meld pair, that is melded: more than one is exiled only where a permanent exiled
/// was both cards of the pair (a melded permanent that had become a copy of one of them), and two cards alone can be melded
/// (CR 701.42b), so the ability's controller says which (CR 608.2d).
fn one_half(g: &mut dyn Game, item: &StackItem, cards: Vec<ObjectId>) -> Result<Option<ObjectId>, Suspend> {
    if cards.len() < 2 {
        return Ok(cards.first().copied());
    }
    Ok(choose::select(g, item.controller, item.object, Purpose::PutOntoBattlefield, cards, select::CARD)?.first().copied())
}
