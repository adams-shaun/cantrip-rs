//! What one part of a game changed of an object, a player or the turn, made to them as they are in another position
//! (`GameState::carry`). Each row is built field by field with no `..`, so a field added to one doesn't compile until it says
//! here which of these it is:
//!
//! - what is done once, and stands whatever is true now: `set`, a thing that has its new value where the part changed it; `mark`,
//!   the same of a number that is no amount - a turn, a moment, a number chosen or set; `bits`, one for each of some things,
//!   the bits the part changed; `count` and `signed`, an amount - life, damage, counters, mana - which has the difference the
//!   part made;
//! - what the rules say of the board as it is: `board`. No part changes it but by settling the game, which is done again on the
//!   board it comes to (`cantrip_rules::takeback::Rule`), and is no part of what is carried.

use super::*;

/// A value that isn't an amount, which `set` may carry: a bare number is none, and has to say which it is (`mark`, `count`).
trait Thing: PartialEq + Copy {}
impl<T: Thing> Thing for Option<T> {}
macro_rules! things { ($($T:ty),+ $(,)?) => { $(impl Thing for $T {})+ } }
things!(bool, PlayerId, ObjectId, CardId, Zone, ZoneKind, Copiable, ExileLink, TokenFaces, Choices, Phased, DayNight, Step);

/// The value after the part if the part changed it, else the value here.
fn set<T: Thing>(from: T, to: T, here: T) -> T {
    mark(from, to, here)
}

/// `set`, of a number that is no amount.
fn mark<T: PartialEq + Copy>(from: T, to: T, here: T) -> T {
    if from == to { here } else { to }
}

/// The bits the part changed as it left them, the others as they are here.
fn bits(from: u8, to: u8, here: u8) -> u8 {
    (here & !(from ^ to)) | (to & (from ^ to))
}

/// What the rules say of the board: the part, with what settling the game did left out of it, never changed it.
fn board<T: PartialEq + Copy>(from: T, to: T, here: T) -> T {
    debug_assert!(from == to, "what the rules say of the board was changed but by settling the game (`cantrip_rules::takeback::Rule`)");
    mark(from, to, here)
}

/// The count here with the difference the part made. What the part took off was there before it, whatever is taken back
/// (`takeback::kept` keeps what made it), so none is less than nothing.
pub(crate) fn count(from: u32, to: u32, here: u32) -> u32 {
    (i64::from(here) + i64::from(to) - i64::from(from)).max(0) as u32
}

fn signed(from: i32, to: i32, here: i32) -> i32 {
    here + (to - from)
}

impl ManaPool {
    pub(crate) fn carried(from: ManaPool, to: ManaPool, here: ManaPool) -> ManaPool {
        ManaPool(std::array::from_fn(|i| count(from.0[i], to.0[i], here.0[i])))
    }
}

/// `$T { field: how, ... }` with every field of `$T`, each carried as `how` says.
macro_rules! carried {
    ($T:ident, $from:expr, $to:expr, $here:expr, { $($how:path: $($f:ident),+;)* } $(, $special:ident: $value:expr)* $(,)?) => {
        $T { $($($f: $how($from.$f, $to.$f, $here.$f),)+)* $($special: $value,)* }
    };
}

impl Obj {
    pub(crate) fn carried(from: &Obj, to: &Obj, here: &Obj) -> Obj {
        if from == to {
            return *here;
        }
        // Made in a place that had been made for it (`GameState::make_room`).
        if from.zone.is(ZoneKind::Gone) {
            return *to;
        }
        // None is below nothing, as `remove_counters` leaves none.
        let counters = std::array::from_fn(|i| signed(from.counters[i], to.counters[i], here.counters[i]).max(0));
        // The abilities activated this turn are added up, a bit each; a later turn's begin anew.
        let turn = mark(from.activated_turn, to.activated_turn, here.activated_turn);
        let mask = if (from.activated_turn, from.activated_mask) == (to.activated_turn, to.activated_mask) {
            here.activated_mask
        } else {
            let new = if from.activated_turn == to.activated_turn { to.activated_mask & !from.activated_mask } else { to.activated_mask };
            if here.activated_turn == to.activated_turn { here.activated_mask | new } else { new }
        };
        let activated_turn = if mask == here.activated_mask { turn } else { to.activated_turn };
        carried!(Obj, from, to, here, {
            set: card, owner, zone, token, commander, commander_id, commander_return_pending, tapped, deathtouched, copy, bestowed, became,
                exile_on_leave, gift, prepared, card_copy, token_faces, prepared_from, on_adventure, cast_from, attached_to,
                attached_player, entered_with, transformed, exiled, face_down;
            // What was spent to cast it is the mana of one payment, set once.
            mark: spent, timestamp, granting_since, loyalty_turn, last_known, kicked, paid, cast_way, class_level, x;
            bits: seen_by;
            count: damage;
            board: controller, controlled_since, world_since;
            Marks::carried: marks;
        }, counters: counters, any_counters: counters.iter().any(|&n| n != 0), activated_turn: activated_turn, activated_mask: mask)
    }
}

impl Marks {
    fn carried(from: Marks, to: Marks, here: Marks) -> Marks {
        carried!(Marks, from, to, here, {
            set: monstrous, solved, protector, untimely_by_own_flash, cant_be_countered, choices, phased, face_down_as;
            mark: saddled_turn;
            bits: doors, exerted_by;
            board: ring_bearer, control_base, control_applied;
        })
    }
}

impl Player {
    pub(crate) fn carried(from: &Player, to: &Player, here: &Player) -> Player {
        carried!(Player, from, to, here, {
            signed: life;
            ManaPool::carried: pool, lasting;
            count: lands_played, poison, energy, experience, rad;
            // The card on top of a library is revealed as the board says (CR 401.5); what a part does is shuffle it, which conceals it.
            set: drew_from_empty, revealed_library_top, lost, kept, monarch, initiative, companion, companion_to_reveal, manual_mana;
            mark: starting_life, starting_hand_size, maximum_hand_size, mulligans, turn_began, room, speed;
            board: citys_blessing, enduring_story;
        })
    }
}

impl Turn {
    pub(crate) fn carried(from: &Turn, to: &Turn, here: &Turn) -> Turn {
        carried!(Turn, from, to, here, {
            set: active, priority, began, starting, attacked, day_night, previous, scheduled, phase_additional, phase_only_step,
                rotation, ending, combat_ending, combat_began, cleanup_again;
            mark: number, step_raw, passes, damage_round, no_prevention_turn, phase_id, extra;
            count: extra_end_steps;
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two amounts are added up where a part changed one that stands at another number here: never the number it had there. The
    /// check that does a part again to the very game it was done in can't tell the two apart, as there they are one.
    #[test]
    fn an_amount_is_carried_as_the_difference() {
        let numbers = |n: u32| {
            let mut o = Obj::new(CardId(0), PlayerId(0), Zone::BATTLEFIELD);
            o.damage = n;
            o.counters.fill(n as i32);
            let mut p = Player::starting(n as i32);
            (p.lands_played, p.poison, p.energy, p.experience, p.rad) = (n, n, n, n, n);
            (p.pool, p.lasting) = (ManaPool([n; 6]), ManaPool([n; 6]));
            (o, p)
        };
        let ((from, player_from), (to, player_to), (here, player_here), (sum, player_sum)) = (numbers(1), numbers(3), numbers(5), numbers(7));
        let o = Obj::carried(&from, &to, &here);
        assert_eq!((o.damage, o.counters), (sum.damage, sum.counters));
        let p = Player::carried(&player_from, &player_to, &player_here);
        assert_eq!((p.life, p.lands_played, p.poison, p.energy, p.experience, p.rad), (7, 7, 7, 7, 7, 7));
        assert_eq!((p.pool, p.lasting), (player_sum.pool, player_sum.lasting));
    }
}
