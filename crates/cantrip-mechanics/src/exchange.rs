//! Exchange (CR 701.12): the keyword action, for life totals (CR 701.12c) and for control of two targets (CR 701.12b).

use cantrip_api::*;

/// `a` and `b` exchange life totals (CR 701.12c): each gains or loses the amount of life needed to equal the other's previous
/// total, and replacement effects may modify those gains and losses. If the entire exchange can't be completed, no part of it
/// occurs (CR 701.12a): a player who can't gain life can't be given a higher total, and one who can't lose life can't be given
/// a lower one (CR 119.7, 119.8). The life `a` lost this way, by the totals before and after (none if `a` gained life, nothing
/// was exchanged, or a replacement effect stopped the loss).
pub fn life_totals(g: &mut dyn Game, a: PlayerId, b: PlayerId) -> u32 {
    let (before_a, before_b) = (g.state().player(a).life, g.state().player(b).life);
    let (gainer, loser) = if before_a < before_b { (a, b) } else { (b, a) };
    if !g.can_gain_life(gainer) || !g.can_lose_life(loser) {
        return 0;
    }
    let difference = (before_a - before_b).abs();
    // One simultaneous change of both life totals (CR 701.12c, 101.4): replaced in APNAP order before either changes, and
    // announced together.
    g.together(&[Together::Life { player: loser, amount: -difference }, Together::Life { player: gainer, amount: difference }]);
    (before_a - g.state().player(a).life).max(0).unsigned_abs()
}

/// The characteristic of a creature an exchange with a life total reads and sets (CR 701.12g).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stat {
    Power,
    Toughness,
}

/// `player`'s life total and `object`'s power or toughness `stat` are exchanged (CR 701.12g): the player gains or loses the
/// amount of life necessary to equal the value, replacement effects may modify that gain or loss, and the object's value
/// becomes the life total the player had, a continuous effect that sets it (CR 613.4b) with no end. The value is read as
/// the exchange happens: if `object` is not on the battlefield, or is phased out (treated as though it does not exist,
/// CR 702.26b), or has no such characteristic (a noncreature permanent has no power or toughness, CR 208.3 - not 0), there is
/// no value, the exchange can't be completed and no part of it occurs (CR 701.12a). Likewise if the player can't gain life to
/// reach a higher value or can't lose life to reach a lower one (CR 119.7, 119.8). Returns whether the exchange happened.
/// Evra, Halcyon Witness (power), Tree of Redemption (toughness) and Tree of Perdition (an opponent's life, toughness) print it.
pub fn life_total_with_value(g: &mut dyn Game, player: PlayerId, object: ObjectId, stat: Stat) -> bool {
    if !is_live(g, object) || !g.obj(object).zone.is(ZoneKind::Battlefield) {
        return false;
    }
    let chars = g.chars(object);
    let Some(value) = (match stat {
        Stat::Power => chars.power,
        Stat::Toughness => chars.toughness,
    }) else {
        return false;
    };
    let before = g.state().player(player).life;
    if (value > before && !g.can_gain_life(player)) || (value < before && !g.can_lose_life(player)) {
        return false;
    }
    g.set_life_total(player, value);
    let kind = match stat {
        Stat::Power => EffectKind::SetPower(before),
        Stat::Toughness => EffectKind::SetToughness(before),
    };
    g.add_effect(object, object, kind, Duration::Indefinite);
    true
}

/// "Exchange control of [target A] and [target B]" (CR 701.12a-b) for a spell or ability whose targets 0 and 1 are the two
/// permanents: both must still be legal targets as it resolves, or the exchange can't be completed and none of it happens; two
/// permanents one player controls exchange nothing. Auras and Equipment attached to them stay with their controllers.
/// Switcheroo, Oko, Thief of Crowns, Bilbo's Burglar's Plot and Trade the Helm print it.
pub fn control_of_two_targets(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let (Some(first), Some(second)) = (crate::targets::object(g, item, 0), crate::targets::object(g, item, 1)) {
        g.exchange_control(item.object, first, second);
    }
    Ok(())
}
