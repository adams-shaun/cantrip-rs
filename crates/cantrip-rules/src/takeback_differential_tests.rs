//! A cast taken back (CR 734.1), held to the game in which it was never begun: whatever mana abilities are activated while it is
//! paid for, and in whatever order, and whoever concedes meanwhile, the game after the take-back is the one in which only those
//! that may not be reversed were activated, before the cast: the same board, the same events in the same order, and the same
//! of what a player had as they left (CR 800.4i). Each thing the board has is kept so by something a reversed ability takes
//! away, or by two things of which one is taken by a reversed ability and the other by a kept one or by a player's leaving:
//! control, a lasting effect, a copy effect over or under another, what makes a thing a creature, and so in combat and in a pair,
//! a Ring-bearer, a permission for as long as a permanent is controlled, a state nothing triggers on yet, a card exiled until
//! something leaves, a prevention shield.

use super::*;
use crate::Cx;
use cantrip_state::{Attacker, Block, ContinuousEffect, Shield};

const THEM: PlayerId = PlayerId(1);

/// Nine {R}: what no pool here covers, so that the window stays open.
static BURST: CardDef = CardDef { name: "Takeback Test Burst", cost: mana("{R}{R}{R}{R}{R}{R}{R}{R}{R}"), types: TypeSet::of(&[CardType::Instant]), ..CardDef::BLANK };

fn red_and_hurt(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.damage(asker.source, Target::Player(asker.controller), 1);
    Ok(())
}

/// "{T}: Add {R}. This land deals 1 damage to you."
static LASH: CardDef = CardDef {
    name: "Takeback Test Lash",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_hurt), "{T}: Add {R}. This land deals 1 damage to you.")],
    ..CardDef::BLANK
};

fn red_and_roll_and_hurt(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.roll_die(asker.controller, 20);
    g.damage(asker.source, Target::Player(asker.controller), 2);
    Ok(())
}

/// "{T}: Add {R}. Roll a d20. This artifact deals 2 damage to you." It may not be reversed.
static SCALD: CardDef = CardDef {
    name: "Takeback Test Scald",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_roll_and_hurt), "{T}: Add {R}. Roll a d20. This artifact deals 2 damage to you.")],
    ..CardDef::BLANK
};

/// "If this would be put into a graveyard from anywhere, shuffle it into its owner's library instead." Sacrificing it may not
/// be reversed.
static COLOSSUS: CardDef = CardDef {
    name: "Takeback Test Colossus",
    statics: &[makes_a_creature(|_, _, _, chars| chars.name == "Takeback Test Dray", "Each Dray is a creature.")],
    replacements: &[replacement(ReplacementKind::ZoneChange, this_to_a_graveyard, shuffled_into_library, "shuffles it into its owner's library")
        .own_everywhere()],
    ..BODY
};

/// "The next damage that would be dealt to you this turn is prevented", as much as the effect says.
static SALVE: CardDef = CardDef {
    name: "Takeback Test Salve",
    types: TypeSet::of(&[CardType::Instant]),
    granted_preventions: &[cantrip_mechanics::prevention::ANY_DAMAGE],
    ..CardDef::BLANK
};

/// A noncreature artifact with a power and toughness, and what makes it a creature.
static CART: CardDef = CardDef { name: "Takeback Test Cart", types: TypeSet::of(&[CardType::Artifact]), power: Some(3), toughness: Some(3), ..CardDef::BLANK };
/// Two more: each is one by the Marcher and by something else, the Dray by the Colossus and the Wagon by the Herald.
static DRAY: CardDef = CardDef { name: "Takeback Test Dray", ..CART };
static WAGON: CardDef = CardDef { name: "Takeback Test Wagon", ..CART };

const fn makes_a_creature(which: StaticAffects, text: &'static str) -> StaticDef {
    static_ability(Layer::Type, which, |_, _, chars| chars.types = chars.types.with(CardType::Creature), text)
}

static MARCHER: CardDef = CardDef {
    name: "Takeback Test Marcher",
    statics: &[makes_a_creature(|_, _, _, chars| ["Takeback Test Cart", "Takeback Test Dray", "Takeback Test Wagon"].contains(&chars.name), "Each Cart, Dray and Wagon is a creature.")],
    ..BODY
};
static HERALD: CardDef = CardDef {
    name: "Takeback Test Herald",
    statics: &[makes_a_creature(|_, _, _, chars| chars.name == "Takeback Test Wagon", "Each Wagon is a creature.")],
    ..BODY
};

fn neither_seizer_nor_colossus(q: &dyn Query, _: &Asker) -> bool {
    !q.state().battlefield().iter().any(|&id| ["Takeback Test Seizer", "Takeback Test Colossus"].contains(&q.chars(id).name))
}

fn triggers(_: &mut dyn cantrip_api::Game, _: &cantrip_state::StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// "When there is neither a Seizer nor a Colossus on the battlefield, nothing happens."
static WATCHER: CardDef = CardDef {
    name: "Takeback Test Watcher",
    abilities: &[AbilityDef::Triggered(TriggeredDef { state: Some(neither_seizer_nor_colossus), effect: triggers, ..TriggeredDef::BLANK })],
    ..BODY
};
static SEIZER: CardDef = CardDef { name: "Takeback Test Seizer", ..BODY };
static THRALL: CardDef = CardDef { name: "Takeback Test Thrall", ..BODY };
static MIMIC: CardDef = CardDef { name: "Takeback Test Mimic", ..BODY };
static TWIN: CardDef = CardDef { name: "Takeback Test Twin", ..BODY };
static CAPTIVE: CardDef = CardDef { name: "Takeback Test Captive", ..BODY };

/// What there is to do, each once: the mana abilities to activate, and a concession.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Move {
    Lash,
    Scald,
    Sphere,
    Marcher,
    Usurper,
    Seizer,
    Colossus,
    /// The Twin the Colossus is paired with.
    Twin,
    Mimic,
    /// The Thrall of theirs the Colossus has.
    Thrall,
    /// No mana ability: the other player concedes, with two more at the table.
    Concede,
}

const MOVES: [Move; 10] =
    [Move::Lash, Move::Scald, Move::Sphere, Move::Marcher, Move::Usurper, Move::Seizer, Move::Colossus, Move::Twin, Move::Mimic, Move::Thrall];

impl Move {
    /// It made known what no undo may hide again (CR 734.1): a roll, a card drawn, a library shuffled. Or it is a player's leaving
    /// (CR 104.3a).
    fn stays(self) -> bool {
        matches!(self, Move::Scald | Move::Sphere | Move::Colossus | Move::Concede)
    }
}

struct Board {
    g: Game,
    burst: ObjectId,
    altar: ObjectId,
    /// What each of `MOVES` taps or sacrifices.
    of: [ObjectId; 10],
    /// How many objects there were, and how long the history was.
    objects: usize,
    log: usize,
}

fn table() -> &'static CardTable {
    static TABLE: std::sync::OnceLock<CardTable> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        CardTable::new([&FILLER, &BURST, &LASH, &SCALD, &SPHERE, &ALTAR, &COLOSSUS, &SALVE, &CART, &MARCHER, &USURPER, &GIANT, &SEIZER, &THRALL, &MIMIC, &TWIN, &CAPTIVE, &OGRE, &TITAN, &DRAY, &WAGON, &HERALD, &WATCHER, &GRIEVER, &ROPE, &SEER, &ASCENDER, &CASTER, &ROLLING_CASTER, &BRAND, &ROLLING_BRAND, &WARREN, &TUTOR])
    })
}

/// In the declare attackers step, where:
/// - the Usurper has a Giant of theirs, by a static ability;
/// - the Seizer and the Colossus, each for as long as it remains on the battlefield, have a Thrall of theirs, and have made the
///   Mimic and a Twin copies of two cards: the Colossus over the Seizer the one, the Seizer over the Colossus the other;
/// - both of them have one more Thrall, your Ring-bearer, paired, with a card playable for as long as you control it; and the Seizer and
///   their Herald have one of the last player's;
/// - the Marcher makes the Cart a creature, and the Dray as the Colossus does, and the Wagon as their Herald does; these, the Seizer,
///   the Colossus and the Thralls two things have attack, the Seizer and the Colossus blocked;
/// - the Watcher waits for neither the Seizer nor the Colossus to be there;
/// - the Seizer and the Colossus are each paired with a Twin, and each has exiled a Captive of theirs until it leaves;
/// - the next 4 damage that would be dealt to you is prevented.
fn board(players: usize) -> Board {
    let mut g = game_of(table(), players);
    g.state.update_turn(|t| {
        t.set_step(Step::DeclareAttackers);
        t.number = 1;
    });
    let burst = put(&mut g, &BURST, Zone::hand(YOU));
    let [altar, lash, scald, sphere, marcher, usurper, seizer, colossus] =
        [&ALTAR, &LASH, &SCALD, &SPHERE, &MARCHER, &USURPER, &SEIZER, &COLOSSUS].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
    let [cart, mimic, twin, other_twin] = [&CART, &MIMIC, &TWIN, &TWIN].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
    let [dray, wagon, _, third_twin] = [&DRAY, &WAGON, &WATCHER, &TWIN].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
    let theirs = [&GIANT, &THRALL, &THRALL, &THRALL, &TWIN, &TWIN, &HERALD].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
    for id in theirs {
        g.state.update_obj(id, |o| (o.owner, o.controller) = (THEM, THEM));
    }
    let [giant, thrall, other_thrall, shared, wall, other_wall, herald] = theirs;
    let lent = put(&mut g, &THRALL, Zone::BATTLEFIELD);
    let last = PlayerId(players as u8 - 1);
    g.state.update_obj(lent, |o| (o.owner, o.controller) = (last, last));
    for id in [giant, thrall, other_thrall, shared, lent] {
        g.state.update_obj(id, |o| (o.controller, o.marks.control_base) = (YOU, Some(o.owner)));
    }
    g.state.update_obj(shared, |o| o.marks.ring_bearer = true);
    let playable = put(&mut g, &CAPTIVE, Zone::exile(YOU));
    g.state.permission_push(cantrip_state::PlayPermission {
        what: cantrip_state::Playable::Card(playable),
        player: YOU,
        grant: cantrip_state::PlayGrant { expiry: Expiry::WhileControls(shared), ..cantrip_state::PlayGrant::CAST },
        by: cantrip_state::Grant { object: shared, ability: AbilityRef::default() },
        turn: 1,
    });
    let lasting = |g: &mut Game, source: ObjectId, affected: ObjectId, kind: EffectKind| {
        let timestamp = g.state.timestamp();
        let duration = Duration::WhileSourceOnBattlefield;
        g.state.effect_push(ContinuousEffect { source, controller: YOU, timestamp, affected, kind, duration, words: Words::NONE });
    };
    lasting(&mut g, seizer, thrall, EffectKind::Control(YOU));
    lasting(&mut g, colossus, other_thrall, EffectKind::Control(YOU));
    for (source, id) in [(seizer, shared), (colossus, shared), (seizer, lent), (herald, lent)] {
        lasting(&mut g, source, id, EffectKind::Control(YOU));
    }
    for (id, source, card) in [(mimic, seizer, &OGRE), (mimic, colossus, &TITAN), (twin, colossus, &TITAN), (twin, seizer, &OGRE)] {
        let prior = g.state.obj(id).copy;
        let copy = Copiable::of(g.cards.id_of(card));
        g.state.update_obj(id, |o| o.copy = Some(copy));
        lasting(&mut g, source, id, EffectKind::RestoreCopy(prior));
    }
    let salve = put(&mut g, &SALVE, Zone::graveyard(YOU));
    let shield = EffectKind::Prevention { card: g.cards.id_of(&SALVE), index: 0, to: Target::Player(YOU), shield: Shield::Next(4) };
    let timestamp = g.state.timestamp();
    g.state.effect_push(ContinuousEffect { source: salve, controller: YOU, timestamp, affected: salve, kind: shield, duration: Duration::EndOfTurn, words: Words::NONE });
    for by in [seizer, colossus] {
        let card = put(&mut g, &CAPTIVE, Zone::exile(THEM));
        let text = g.state.obj(by).card;
        g.state.update_obj(card, |o| {
            (o.owner, o.controller) = (THEM, THEM);
            o.exiled = Some(cantrip_state::ExileLink::new(Linked { object: by, text, acquired: Acquired::OWN }, Zone::BATTLEFIELD, true));
        });
    }
    g.state.statics_seen = true;
    // Settled before combat and the pairs are made.
    g.state.frame_push(Frame::new(FrameKind::Settle));
    next(&mut g);
    g.state.frame_remove(0);
    let blocked = |id| Attacker { blocked: true, ..Attacker::new(id, Target::Player(THEM), THEM, TypeSet::NONE) };
    let unblocked = [cart, dray, wagon, shared, lent].map(|id| Attacker { blocked: false, ..blocked(id) });
    g.state.set_attackers([&unblocked[..], &[blocked(seizer), blocked(colossus)]].concat());
    g.state.set_blocks(vec![Block { blocker: wall, attacker: seizer, first_strike: false }, Block { blocker: other_wall, attacker: colossus, first_strike: false }]);
    g.state.set_pairs(vec![[seizer, twin], [other_twin, colossus], [shared, dray], [wagon, third_twin]]);
    g.state.frame_push(Frame::new(FrameKind::Priority));
    let (objects, log) = (g.state.objects.len(), g.log.len());
    Board { g, burst, altar, of: [lash, scald, sphere, marcher, usurper, seizer, colossus, other_twin, mimic, other_thrall], objects, log }
}

impl Board {
    fn activate(&mut self, m: Move) {
        if m == Move::Concede {
            return self.g.concede(THEM);
        }
        let of = self.of[MOVES.iter().position(|&x| x == m).expect("one of them")];
        match m {
            Move::Lash | Move::Scald | Move::Sphere => tap(&mut self.g, of),
            _ => sacrifice(&mut self.g, self.altar, of),
        }
    }

    /// The game as it stands, a line for each thing it holds: the objects made since the moves began named by the order they come
    /// in, and the places in the arenas left out - what is reversed made objects and rows of its own. The events are told in
    /// order, each with its cause, and with what a player who left had. Where one `conceded`, a player's action is told as the
    /// rules are: they left in the middle of one, which the game without the cast has not. No card, and no question of the history, reads the cause
    /// of a loss: what is asked of one is who lost, why (`LossReason`) and what they had.
    fn says(&self, conceded: bool) -> Vec<String> {
        let s = &self.g.state;
        let mut lines: Vec<String> = s.zones.iter().enumerate().map(|(slot, zone)| format!("zone {slot}: {zone:?}")).collect();
        for &id in s.zones.iter().flatten() {
            let mut o = *s.obj(id);
            // A new object's timestamp is later where more came before it.
            if id.index() >= self.objects {
                o.timestamp = 0;
            }
            lines.push(format!("object {id:?}: {o:?}"));
            lines.push(format!("{id:?} is {} {:?}", self.g.cards.get(o.card).name, o.copy.map(|c| self.g.cards.get(c.card).name)));
        }
        lines.extend(s.players.iter().map(|p| format!("player {p:?}")));
        lines.push(format!("mana {:?} {:?}", s.mana_from, s.restricted_mana));
        lines.push(format!("turn {:?}", s.turn));
        lines.push(format!("stack {:?} triggers {:?} delayed {:?}", s.stack, s.triggers, s.delayed));
        lines.extend(s.effects.iter().map(|e| format!("effect {e:?}")));
        lines.push(format!("permissions {:?}", s.permissions));
        lines.push(format!("attackers {:?} blocks {:?} blockers {:?} pairs {:?}", s.attackers, s.blocks, s.blockers, s.pairs));
        lines.push(format!("rng {:?}", s.rng));
        let mut named: Vec<usize> = Vec::new();
        let mut said: Vec<String> = lines.iter().map(|line| self.plain(line, &mut named)).collect();
        for r in &self.g.log[self.log..] {
            let cause = if conceded && matches!(r.cause, Cause::Player(_)) { Cause::Rules } else { r.cause };
            said.push(self.plain(&format!("event {} {cause:?} {:?}", r.serial, r.event), &mut named));
            if let Event::GameLost { had: Some(had), .. } = r.event {
                for (what, span) in [("permanents", had.permanents()), ("hand", had.hand()), ("graveyard", had.graveyard())] {
                    let mut had: Vec<Obj> = s.members(span).iter().map(|&id| *s.obj(id)).collect();
                    had.iter_mut().for_each(|o| o.timestamp = 0);
                    said.push(self.plain(&format!("had {what}: {had:?}"), &mut named));
                }
            }
        }
        said
    }

    /// `line` without what differs though the games are the same: the objects' ids, the places of rows, and the numbers of what
    /// is on the stack.
    fn plain(&self, line: &str, named: &mut Vec<usize>) -> String {
        let number = |rest: &str| rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let mut out = String::new();
        let mut rest = line;
        'line: while !rest.is_empty() {
            for (key, object) in [("ObjectId(", true), ("known: Some(", false), ("known: ", false), ("receipt: ", false), ("start: ", false), ("serial: ", false)] {
                let Some(after) = rest.strip_prefix(key) else { continue };
                let digits = number(after);
                let Ok(n) = after[..digits].parse::<usize>() else { continue };
                out.push_str(key);
                if !object {
                    out.push('_');
                } else if n < self.objects || n == ObjectId::NONE.index() {
                    out.push_str(&after[..digits]);
                } else {
                    let at = named.iter().position(|&x| x == n).unwrap_or_else(|| {
                        named.push(n);
                        named.len() - 1
                    });
                    out.push_str(&format!("new {at}"));
                }
                rest = &after[digits..];
                continue 'line;
            }
            let c = rest.chars().next().expect("not empty");
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
        out
    }
}

/// The game in which `moves` are made with priority.
fn without_the_cast(players: usize, moves: &[Move]) -> Board {
    let mut b = board(players);
    for &m in moves {
        b.activate(m);
    }
    next(&mut b.g);
    b
}

/// The game in which a spell is cast, `moves` are made as it is paid for, and the cast is taken back.
fn taken_back(players: usize, moves: &[Move]) -> Board {
    let mut b = board(players);
    cast(&mut b.g, b.burst);
    for &m in moves {
        b.activate(m);
    }
    let before = b.g.at;
    cancel(&mut b.g);
    // The game-log tree moves through the take-back and back to the very game it made, its history too.
    let (at, state, log) = (b.g.at, b.g.state.clone(), b.g.log.clone());
    b.g.goto(before);
    b.g.goto(at);
    assert!(b.g.state == state && b.g.log == log, "undone and redone after {moves:?}");
    b
}

/// Each of `all` taken back is the game with only what stays of it, which is asked once of each.
fn the_same(players: usize, all: &[Vec<Move>]) {
    let mut without = std::collections::HashMap::new();
    for moves in all {
        let kept: Vec<Move> = moves.iter().copied().filter(|m| m.stays()).collect();
        let conceded = moves.contains(&Move::Concede);
        let is = taken_back(players, moves).says(conceded);
        let ought = without.entry(kept.clone()).or_insert_with(|| without_the_cast(players, &kept).says(conceded));
        line_by_line(&is, ought, &format!("after {moves:?}, of which {kept:?} stay"));
    }
}

fn line_by_line(is: &[String], ought: &[String], when: &str) {
    for (is, ought) in is.iter().zip(ought) {
        assert_eq!(is, ought, "{when}");
    }
    assert_eq!(is.len(), ought.len(), "{when}");
}

/// Each order of `n` of `of` there can be: the Thrall is theirs again once the Colossus is gone, and leaves with them.
fn orders(of: &[Move], n: usize) -> Vec<Vec<Move>> {
    let can = |o: &[Move], m: Move| !o.contains(&m) && (m != Move::Thrall || !o.iter().any(|b| matches!(b, Move::Colossus | Move::Concede)));
    (0..n).fold(vec![Vec::new()], |orders, _| {
        orders.iter().flat_map(|o: &Vec<Move>| of.iter().filter(|&&m| can(o, m)).map(move |&m| [&o[..], &[m]].concat())).collect()
    })
}

/// The mana abilities asked in orders of three: those that stay, and those that take away one of two things that keep another so.
const THREE: [Move; 6] = [Move::Scald, Move::Sphere, Move::Colossus, Move::Marcher, Move::Seizer, Move::Thrall];

/// Each order of up to two of the ten mana abilities, and of three of `THREE` where one that stays comes after one that doesn't:
/// boards of some sixty objects, one at a time.
#[test]
fn a_cast_taken_back_is_the_game_with_only_what_stays() {
    let mut all: Vec<Vec<Move>> = (0..3).flat_map(|n| orders(&MOVES, n)).collect();
    all.extend(orders(&THREE, 3).into_iter().filter(|o| o[2].stays() || (!o[0].stays() && o[1].stays())));
    assert_eq!(all.len(), 174);
    the_same(2, &all);
}

/// And with the other player conceding before them, after them or between them, with a third at the table. They leave the game
/// once, and what of theirs had been moved, exiled or taken control of leaves with them.
#[test]
fn a_cast_taken_back_in_which_a_player_conceded_is_the_game_they_left_with_only_what_stays() {
    let with = |of: &[Move], n: usize| orders(&[of, &[Move::Concede]].concat(), n).into_iter().filter(|o| o.contains(&Move::Concede));
    let all: Vec<Vec<Move>> = with(&MOVES, 1).chain(with(&MOVES, 2)).chain(with(&THREE, 3)).collect();
    assert_eq!(all.len(), 94);
    the_same(3, &all);
}

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// An action that may be taken back begins: what it is taken back to.
fn here(cx: &mut Cx) -> (cantrip_state::Mark, usize, crate::takeback::Since) {
    (cx.s().mark(), cx.g.log.len(), crate::takeback::action_begins(cx.g))
}

fn sacrificed(cx: &mut Cx, altar: ObjectId, creature: ObjectId) {
    assert!(crate::pay::window::activate_mana(cx, YOU, altar, 0, None, false, &[Target::Object(creature)]).is_ok(), "{creature:?} sacrificed");
}

/// And where an action within the action is taken back first, and then the whole: the mana abilities `from..to` of `moves` are
/// the inner one's. What stayed through the first, and what the rules settled then, stays through the second, once.
fn taken_back_twice(moves: &[Move], inner: std::ops::Range<usize>) -> Board {
    let mut b = board(2);
    let of = b.of;
    let altar = b.altar;
    let mut cx = cx(&mut b.g);
    let outer = here(&mut cx);
    let mut within = None;
    for (i, m) in moves.iter().enumerate() {
        if i == inner.start {
            within = Some(here(&mut cx));
        }
        let id = of[MOVES.iter().position(|x| x == m).expect("one of them")];
        match m {
            Move::Lash | Move::Scald | Move::Sphere => assert!(crate::pay::window::activate_mana(&mut cx, YOU, id, 0, None, false, &[]).is_ok()),
            _ => sacrificed(&mut cx, altar, id),
        }
        if i + 1 == inner.end {
            let (mark, log, since) = within.take().expect("it began");
            crate::takeback::take_back(&mut cx, mark, log, since);
        }
    }
    crate::takeback::take_back(&mut cx, outer.0, outer.1, outer.2);
    next(&mut b.g);
    b
}

#[test]
fn an_action_taken_back_within_one_taken_back_leaves_only_what_stays() {
    let all: Vec<Vec<Move>> = orders(&THREE, 3).into_iter().filter(|o| o[1].stays()).collect();
    assert_eq!(all.len(), 54);
    for moves in &all {
        let kept: Vec<Move> = moves.iter().copied().filter(|m| m.stays()).collect();
        // No spell is being cast, so they are no part of anyone's action.
        let ought = without_the_cast(2, &kept).says(true);
        for inner in [0..2, 1..2] {
            assert_eq!(taken_back_twice(moves, inner.clone()).says(true), ought, "after {moves:?}, {inner:?} of them taken back first");
        }
    }
}

/// What the rules settled as the inner one was taken back is there for what is done next: a Thrall of theirs, yours, had exiled
/// the Colossus until it left. Sacrificed in the inner action, which a Scald that stays outlives, as they conceded, it is
/// back, and leaves with them; the Colossus returns. Then that Colossus is sacrificed, and stays shuffled into the library as
/// the outer one is taken back.
#[test]
fn what_came_back_as_an_inner_action_was_taken_back_is_there_for_the_outer_one() {
    let mut b = board(3);
    let [_, scald, .., thrall] = b.of;
    let colossus = put(&mut b.g, &COLOSSUS, Zone::exile(YOU));
    let text = b.g.state.obj(thrall).card;
    let link = cantrip_state::ExileLink::new(Linked { object: thrall, text, acquired: Acquired::OWN }, Zone::BATTLEFIELD, true);
    b.g.state.update_obj(colossus, |o| o.exiled = Some(link));
    let (altar, there) = (b.altar, in_zone(&b.g, &COLOSSUS, Zone::BATTLEFIELD));
    let mut cx = cx(&mut b.g);
    let outer = here(&mut cx);
    let inner = here(&mut cx);
    sacrificed(&mut cx, altar, thrall);
    crate::takeback::leave(&mut cx, THEM);
    assert!(crate::pay::window::activate_mana(&mut cx, YOU, scald, 0, None, false, &[]).is_ok());
    crate::takeback::take_back(&mut cx, inner.0, inner.1, inner.2);
    let back = *cx.s().battlefield().last().expect("the Colossus");
    assert_eq!(cx.s().obj(back).card, cx.s().obj(colossus).card, "back as the Thrall leaves with its owner");
    sacrificed(&mut cx, altar, back);
    crate::takeback::take_back(&mut cx, outer.0, outer.1, outer.2);
    next(&mut b.g);
    let here = |zone| in_zone(&b.g, &COLOSSUS, zone);
    assert_eq!((here(Zone::BATTLEFIELD), here(Zone::exile(YOU)), here(Zone::library(YOU))), (there, 0, 1), "shuffled in, once");
    assert_eq!((pool(&b.g, Mana::R), pool(&b.g, Mana::C)), (1, 1), "the Scald's {{R}} and the Colossus's {{C}}");
}

/// What each thing on the board is, so that the comparison is of a game where something was at stake: after every one of
/// the mana abilities that may be reversed, and then one that stays, all the reversed ones had ended is in force again.
#[test]
fn what_the_reversed_mana_abilities_had_ended_is_in_force_again() {
    let order = [Move::Lash, Move::Usurper, Move::Marcher, Move::Seizer, Move::Scald];
    let before = board(2);
    let mut b = board(2);
    cast(&mut b.g, b.burst);
    for m in order {
        b.activate(m);
    }
    let s = &b.g.state;
    assert_eq!((s.attackers.len(), s.blocks.len(), s.pairs.len(), s.effects.len()), (5, 1, 3, 6), "ended: the Cart and the Seizer attack no more");
    cancel(&mut b.g);
    let (s, was) = (&b.g.state, &before.g.state);
    assert_eq!((&s.attackers, &s.blocks, &s.blockers, &s.pairs), (&was.attackers, &was.blocks, &was.blockers, &was.pairs));
    assert_eq!((s.battlefield(), s.zone(Zone::exile(THEM))), (was.battlefield(), was.zone(Zone::exile(THEM))));
    assert!(s.battlefield().iter().all(|&id| s.obj(id).controller == was.obj(id).controller && s.obj(id).copy == was.obj(id).copy));
    let shields = |s: &cantrip_state::GameState| s.effects.iter().filter_map(|e| match e.kind { EffectKind::Prevention { shield, .. } => Some(shield), _ => None }).collect::<Vec<_>>();
    assert_eq!((shields(s), s.player(YOU).life), (vec![Shield::Next(2)], was.player(YOU).life), "what the Scald had it prevent, and not the Lash");
    assert_eq!(pool(&b.g, Mana::R), 1);
}

/// The board of two with `put` there beside it, after `first` and then `kept` as a spell is paid for, and the cast taken back; and
/// after only `kept`, with no cast. `first` is reversed, and `kept` stays.
fn both(put: impl Fn(&mut Board) -> ObjectId, first: impl Fn(&mut Board, ObjectId), kept: &[Move]) -> [Board; 2] {
    [true, false].map(|taken_back| {
        let mut b = board(2);
        let id = put(&mut b);
        (b.objects, b.log) = (b.g.state.objects.len(), b.g.log.len());
        if taken_back {
            cast(&mut b.g, b.burst);
            first(&mut b, id);
        }
        kept.iter().for_each(|&m| b.activate(m));
        if taken_back {
            cancel(&mut b.g);
        }
        next(&mut b.g);
        b
    })
}

fn taken_from_you(_: &dyn Query, _: ObjectId, e: &Event) -> Option<Fired> {
    match *e {
        Event::ControlChanged { permanent, from: YOU, .. } => Fired::about(Target::Object(permanent)),
        _ => None,
    }
}

/// "Whenever another player gains control of a permanent from you, you gain 1 life." (Zidane, Tantalus Thief's condition.)
static GRIEVER: CardDef = CardDef {
    name: "Takeback Test Griever",
    abilities: &[triggered(
        when(EventMask::CONTROL_CHANGED, taken_from_you),
        gain_one,
        "Whenever another player gains control of a permanent from you, you gain 1 life.",
    )],
    ..BODY
};

/// Of the Thralls yours as long as something stays, one was yours by the Seizer and the Colossus both: with the Seizer's sacrifice
/// reversed, no one else ever gained control of it, and the Colossus's Thrall is the one thing that triggers.
#[test]
fn a_change_of_control_that_never_was_triggers_nothing() {
    let lost = |b: &Board| b.g.log[b.log..].iter().filter(|r| matches!(r.event, Event::ControlChanged { .. })).count();
    let [is, ought] = both(|b| put(&mut b.g, &GRIEVER, Zone::BATTLEFIELD), |b, _| b.activate(Move::Seizer), &[Move::Colossus]);
    assert_eq!((is.g.state.stack.len(), lost(&is)), (1, 1));
    line_by_line(&is.says(false), &ought.says(false), "the Seizer reversed");
}

fn unattached(_: &dyn Query, source: ObjectId, e: &Event) -> Option<Fired> {
    matches!(*e, Event::Unattached { attachment, .. } if attachment == source).then(Fired::default)
}

/// "{T}, Sacrifice this Equipment: Add {R}." and "Whenever this Equipment becomes unattached from a permanent, you gain 1 life."
static ROPE: CardDef = CardDef {
    name: "Takeback Test Rope",
    types: TypeSet::of(&[CardType::Artifact]),
    subtypes: SubtypeSet::of(&[Subtype::Equipment]),
    abilities: &[
        mana_ability(TAP.and(SACRIFICE_THIS), add(Mana::R), "{T}, Sacrifice this Equipment: Add {R}."),
        triggered(when(EventMask::UNATTACHED, unattached), gain_one, "Whenever this Equipment becomes unattached from a permanent, you gain 1 life."),
    ],
    ..CardDef::BLANK
};

/// CR 701.3d: what is attached to a permanent becomes unattached as that leaves the battlefield. The Rope had gone before the
/// Colossus did; with that reversed, it was there, attached to it, and is unattached by it.
#[test]
fn what_is_back_attached_to_something_gone_became_unattached() {
    let rope = |b: &mut Board| {
        let rope = put(&mut b.g, &ROPE, Zone::BATTLEFIELD);
        let colossus = b.of[6];
        b.g.state.update_obj(rope, |o| o.attached_to = Some(colossus));
        rope
    };
    let [is, ought] = both(rope, |b, rope| tap(&mut b.g, rope), &[Move::Colossus]);
    let unattached = |b: &Board| b.g.log[b.log..].iter().filter(|r| matches!(r.event, Event::Unattached { .. })).count();
    for b in [&is, &ought] {
        assert_eq!((unattached(b), b.g.state.stack.len()), (1, 1), "once, which the Rope triggered on");
    }
    // It is told after the move, not with it.
    let says = |b: &Board| b.says(false).into_iter().filter(|line| !line.starts_with("event")).collect::<Vec<_>>();
    line_by_line(&says(&is), &says(&ought), "the Rope reversed");
}

/// "Play with the top card of your library revealed."
static SEER: CardDef = CardDef { name: "Takeback Test Seer", play_rules: &[PlayRule::RevealLibraryTop], ..BODY };

/// CR 401.6: a card on top of a library that is no longer revealed is a new object, though it changed no zones. Drawn by a mana
/// ability that stays, it is the card that was there all along: the Seer, whose sacrifice had ended that, is back, as
/// nothing of what that did was drawn, and the card that is on top now is revealed.
#[test]
fn a_card_drawn_that_was_a_new_object_for_what_is_reversed_is_the_card_that_was_there() {
    let seer = |b: &mut Board| {
        let seer = put(&mut b.g, &SEER, Zone::BATTLEFIELD);
        // Revealed from here on.
        b.g.state.frame_push(Frame::new(FrameKind::Settle));
        b.g.state.agenda.swap(0, 1);
        next(&mut b.g);
        b.g.state.agenda.swap(0, 1);
        b.g.state.frame_remove(0);
        seer
    };
    for moves in [&[Move::Sphere][..], &[Move::Colossus], &[Move::Sphere, Move::Colossus], &[Move::Colossus, Move::Sphere]] {
        let sacrificed = |b: &mut Board, seer: ObjectId| sacrifice(&mut b.g, b.altar, seer);
        let [is, ought] = both(seer, sacrificed, moves);
        for b in [&is, &ought] {
            let s = &b.g.state;
            assert_eq!(s.player(YOU).revealed_library_top, s.library_top(YOU), "after {moves:?}");
            assert_eq!(in_zone(&b.g, &SEER, Zone::BATTLEFIELD), 1, "after {moves:?}");
        }
        let cards = |b: &Board| {
            let all = [Zone::library(YOU), Zone::hand(YOU), Zone::graveyard(YOU), Zone::BATTLEFIELD].map(|zone| b.g.state.zone(zone).iter().map(|&id| b.g.state.obj(id).card).collect::<Vec<_>>());
            (all, b.g.state.rng)
        };
        assert!(cards(&is) == cards(&ought), "after {moves:?}");
    }
}

/// Ascend: with ten permanents, its controller gets the city's blessing for the rest of the game (CR 702.131).
static ASCENDER: CardDef = CardDef { name: "Takeback Test Ascender", ascend: true, ..BODY };

fn red_and_a_copy(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.create_token_copies(asker.source, asker.controller, 1).map(|_| ())
}

fn red_and_a_copy_and_roll(g: &mut dyn cantrip_api::Game, asker: &Asker, color: Option<Color>) -> Result<(), Suspend> {
    red_and_a_copy(g, asker, color)?;
    g.roll_die(asker.controller, 20);
    Ok(())
}

/// "{T}: Add {R}. Create a token that's a copy of this artifact.", and one that rolls a d20 as well.
static CASTER: CardDef = CardDef {
    name: "Takeback Test Caster",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_a_copy), "{T}: Add {R}. Create a token that's a copy of this artifact.")],
    ..CardDef::BLANK
};
static ROLLING_CASTER: CardDef = CardDef {
    name: "Takeback Test Rolling Caster",
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_a_copy_and_roll), "{T}: Add {R}. Create a token that's a copy of this artifact. Roll a d20.")],
    ..CASTER
};

/// CR 702.131c: the tenth permanent gave the city's blessing, and the ninth was made by what is reversed: there were never ten. With
/// one more there were, and the blessing is had.
#[test]
fn the_citys_blessing_is_had_only_where_there_were_ten_permanents_without_what_is_reversed() {
    for (others, blessed) in [(5, false), (6, true)] {
        let mut g = game_of(table(), 2);
        let titan = put(&mut g, &TITAN, Zone::hand(YOU));
        let [_, reversed, stays] = [&ASCENDER, &CASTER, &ROLLING_CASTER].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
        for _ in 0..others {
            put(&mut g, &LASH, Zone::BATTLEFIELD);
        }
        cast(&mut g, titan);
        tap(&mut g, reversed);
        assert!(!g.state.player(YOU).citys_blessing || blessed);
        tap(&mut g, stays);
        assert!(g.state.player(YOU).citys_blessing, "ten with both");
        cancel(&mut g);
        assert_eq!(g.state.zone(Zone::BATTLEFIELD).len(), 4 + others);
        assert_eq!(g.state.player(YOU).citys_blessing, blessed, "with {others} others");
    }
}

fn the_giant(g: &dyn cantrip_api::Game) -> ObjectId {
    *g.state().battlefield().iter().find(|&&id| g.card(g.obj(id).card).name == "Takeback Test Giant").expect("the Giant")
}

fn red_and_burn(g: &mut dyn cantrip_api::Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    g.add_mana(asker.controller, Mana::R, 1);
    g.damage(asker.source, Target::Object(the_giant(g)), 1);
    Ok(())
}

fn red_and_burn_and_roll(g: &mut dyn cantrip_api::Game, asker: &Asker, color: Option<Color>) -> Result<(), Suspend> {
    red_and_burn(g, asker, color)?;
    g.roll_die(asker.controller, 20);
    Ok(())
}

/// "{T}: Add {R}. This artifact deals 1 damage to the Giant.", and one that rolls a d20 as well.
static BRAND: CardDef = CardDef {
    name: "Takeback Test Brand",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_burn), "{T}: Add {R}. This artifact deals 1 damage to the Giant.")],
    ..CardDef::BLANK
};
static ROLLING_BRAND: CardDef = CardDef {
    name: "Takeback Test Rolling Brand",
    abilities: &[mana_ability(TAP, add(Mana::R).by(red_and_burn_and_roll), "{T}: Add {R}. This artifact deals 1 damage to the Giant. Roll a d20.")],
    ..BRAND
};

/// The damage marked on a creature is added up: what the one that stays dealt it, and not what the reversed one had.
#[test]
fn the_damage_a_kept_mana_ability_dealt_a_creature_is_its_own() {
    let mut g = game_of(table(), 2);
    let titan = put(&mut g, &TITAN, Zone::hand(YOU));
    let [giant, reversed, stays, ..] = [&GIANT, &BRAND, &ROLLING_BRAND, &LASH, &LASH, &LASH].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
    cast(&mut g, titan);
    tap(&mut g, reversed);
    tap(&mut g, stays);
    assert_eq!(g.state.obj(giant).damage, 2);
    cancel(&mut g);
    assert_eq!(g.state.obj(giant).damage, 1);
}

/// A Colossus nothing waits for: sacrificing it may not be reversed either.
static WARREN: CardDef = CardDef { name: "Takeback Test Warren", replacements: COLOSSUS.replacements, ..BODY };

/// "Creatures you control have '{0}: Add {R}. Roll a d20. Activate only once each turn.'"
static TUTOR: CardDef = CardDef {
    name: "Takeback Test Tutor",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, cantrip_mechanics::statics::your_creatures, cantrip_mechanics::statics::has_delayed_ability::<0>, "Creatures you control have a mana ability.")],
    delayed: &[mana_ability(Cost::NONE, add(Mana::R).by(red_and_roll_and_hurt), "{0}: Add {R}. Roll a d20. This deals 2 damage to you. Activate only once each turn.").once_each_turn()],
    ..CardDef::BLANK
};

/// Which instance of the ability the Tutor gives it `id` has, or had last.
fn instance(g: &Game, id: ObjectId) -> Acquired {
    let chars = g.chars(id);
    let slot = chars.abilities.iter().rposition(Option::is_some).expect("the Tutor's");
    crate::layers::acquired_instance(g.cards, &g.state, &g.log, id, &chars, slot).1
}

/// An ability lost only as a reversed ability and a kept one both took what gave it was never lost (CR 607.5, 734.1): two Thralls of
/// theirs are yours by the Seizer and the Colossus, and the Tutor gives each an ability. And one a mana ability that stays was is
/// remembered as used: lost and had again, it is another.
#[test]
fn an_ability_lost_only_with_what_is_reversed_was_never_lost() {
    let mut b = board(2);
    let tutor = put(&mut b.g, &TUTOR, Zone::BATTLEFIELD);
    let thrall = b.g.state.effects.iter().filter(|e| matches!(e.kind, EffectKind::Control(_))).map(|e| e.affected).find(|&id| {
        b.g.state.effects.iter().filter(|e| e.affected == id && matches!(e.kind, EffectKind::Control(_))).count() == 2 && b.g.state.obj(id).owner == THEM
    });
    let thrall = thrall.expect("the one they both have");
    cast(&mut b.g, b.burst);
    tap(&mut b.g, thrall);
    let first = instance(&b.g, thrall);
    assert!(b.g.state.given.iter().any(|g| g.holder == thrall && g.had));
    b.activate(Move::Seizer);
    b.activate(Move::Colossus);
    assert!(b.g.state.obj(thrall).controller == THEM && b.g.state.given.iter().all(|g| !g.had));
    cancel(&mut b.g);
    next(&mut b.g);
    assert_eq!(b.g.state.obj(thrall).controller, YOU, "the Seizer is there");
    assert!(b.g.state.given.iter().any(|g| g.holder == thrall && g.had), "its use stays");
    assert_eq!(instance(&b.g, thrall), first);
    for player in [THEM, YOU] {
        b.g.state.update_obj(tutor, |o| o.controller = player);
        cx(&mut b.g).state_changed();
    }
    assert_ne!(instance(&b.g, thrall), first);
}

/// CR 603.8: the Watcher triggers as there is neither a Seizer nor a Colossus, and stays triggered though a Seizer comes next. A Twin,
/// whose sacrifice is reversed, had let a Seizer back, so there was one as the Colossus was sacrificed; without it there was none, and
/// the Watcher triggered before the Warren, sacrificed next, let another Seizer back.
#[test]
fn a_state_trigger_that_triggers_only_without_what_is_reversed_waits_though_its_state_is_over() {
    for taken_back in [true, false] {
        let mut g = game_of(table(), 2);
        let titan = put(&mut g, &TITAN, Zone::hand(YOU));
        let [altar, _, twin, colossus, warren] = [&ALTAR, &WATCHER, &TWIN, &COLOSSUS, &WARREN].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
        for by in [twin, warren] {
            let seizer = put(&mut g, &SEIZER, Zone::exile(YOU));
            let text = g.state.obj(by).card;
            let link = cantrip_state::ExileLink::new(Linked { object: by, text, acquired: Acquired::OWN }, Zone::BATTLEFIELD, true);
            g.state.update_obj(seizer, |o| o.exiled = Some(link));
        }
        if taken_back {
            cast(&mut g, titan);
            sacrifice(&mut g, altar, twin);
        }
        sacrifice(&mut g, altar, colossus);
        sacrifice(&mut g, altar, warren);
        if taken_back {
            assert!(g.state.triggers.is_empty(), "there was a Seizer all along");
            cancel(&mut g);
        }
        next(&mut g);
        assert_eq!(in_zone(&g, &SEIZER, Zone::BATTLEFIELD), 1, "the Warren's, {taken_back}");
        assert_eq!(g.state.stack.len(), 1, "the Watcher triggered once, {taken_back}");
    }
}

/// And one that had triggered as a kept mana ability was activated, and triggers here before that, triggers once: a second Colossus
/// was no Colossus, as a Twin made it a copy of the Ogre, until the Twin was sacrificed.
#[test]
fn a_state_trigger_that_triggers_earlier_without_what_is_reversed_triggers_once() {
    let mut g = game_of(table(), 2);
    let titan = put(&mut g, &TITAN, Zone::hand(YOU));
    let [altar, _, twin, colossus, other] = [&ALTAR, &WATCHER, &TWIN, &COLOSSUS, &COLOSSUS].map(|card| put(&mut g, card, Zone::BATTLEFIELD));
    let copy = Copiable::of(g.cards.id_of(&OGRE));
    g.state.update_obj(other, |o| o.copy = Some(copy));
    let (timestamp, duration) = (g.state.timestamp(), Duration::WhileSourceOnBattlefield);
    g.state.effect_push(ContinuousEffect { source: twin, controller: YOU, timestamp, affected: other, kind: EffectKind::RestoreCopy(None), duration, words: Words::NONE });
    cast(&mut g, titan);
    sacrifice(&mut g, altar, twin);
    sacrifice(&mut g, altar, colossus);
    assert!(g.state.triggers.is_empty(), "the other is a Colossus");
    sacrifice(&mut g, altar, other);
    assert_eq!(g.state.triggers.len(), 1);
    cancel(&mut g);
    assert_eq!(g.state.stack.len() + g.state.triggers.len(), 1, "the Watcher triggered once");
}
