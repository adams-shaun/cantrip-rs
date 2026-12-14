//! The questions about the past that several printed cards ask in the same words, written once over the event
//! history (`cantrip_api::history`). A trigger matching an event and a replacement deciding about one both see the
//! history as it was just before it, so each of these reads the same from either.

use cantrip_api::*;

/// "This ability has been activated N times this turn" (CR 113.2c, 602.5c), for the exact selected instance.
/// Farrelite Priest and Withering Wisps count their own independently acquired copies this way; a plain "no more than twice each
/// turn" is `AbilityDef::times_each_turn`.
pub fn this_ability_activations_this_turn(q: &dyn Query, asker: &Asker) -> usize {
    // Asked without its instance, the ability is no activation of its own to count.
    let Some(instance) = asker.instance else { return 0 };
    let history = q.history();
    history.select(EventQuery::kind(EventMask::ABILITY_ACTIVATED).object(asker.source).this_turn())
        .filter(|r| matches!(r.event, Event::AbilityActivated { ability, .. } if ability == instance.ability)
            && history.instance_of(r) == instance.acquisition)
        .count()
}

/// "Do this only once each turn" (CR 603.2h), asked of a triggered ability's trigger event: "This ability triggers only if
/// its source's controller has not yet taken the indicated action that turn" - with this ability of this object, as the
/// effect recorded it (`Game::note_done`). The ability is the one asked, and that instance of it (`Asker::instance`, CR
/// 113.2c), never one named from the object's card, which a merged permanent's ability is not printed on (CR 702.140e). Ancient
/// Cornucopia, Spider-Verse, Terrasymbiosis, Baron Strucker, Chekov and McCoy and The Sensational She-Hulk ask it.
pub fn done_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    asker.instance.is_some_and(|asked| q.history().done(asker.source, asked, asker.controller))
}

/// "If you haven't cast a spell from your hand this turn" (CR 603.4, 601.2i, 400.1), the intervening "if" of a triggered ability: true
/// while its controller has cast no spell this turn from their own hand, the card being theirs. A spell cast from a graveyard,
/// exile or the library, from another player's hand, or by an opponent does not count. Canyon Crab and Emergent Haunting print it.
pub fn you_havent_cast_a_spell_from_your_hand(q: &dyn Query, asker: &Asker) -> bool {
    !q.history().casts_by(asker.controller).any(|cast| from_your_hand(q, cast, asker.controller))
}

/// "Cast from your hand", asked of a cast the history holds (CR 601.2a, 109.5, 400.3): its zone was a hand, and that hand was
/// `player`'s - a card in a hand is in its owner's, so only if `player` owns the card; one cast from another player's hand
/// (Sen Triplets, Silent-Blade Oni) was cast from a hand, but not from its caster's. `crate::cast_from_your_hand` asks the same of
/// a spell on the stack. Canyon Crab and Emergent Haunting (`you_havent_cast_a_spell_from_your_hand`) and Spider-Man 2099 ask it
/// of the casts of a turn, Myojin of Night's Reach and Patched Plaything (`you_cast_it_from_your_hand`) of a permanent's.
pub fn from_your_hand(q: &dyn Query, cast: &Cast, player: PlayerId) -> bool {
    cast.from == ZoneKind::Hand && q.state().obj(cast.spell).owner == player
}

/// "If you cast this spell during your main phase", "if you controlled a Faerie as you cast this spell" (CR 601.2i, 109.5):
/// whether the cast record's fact (`CardDef::cast_fact`) holds and `player`, the spell's controller as it resolves, is the
/// player who cast it. A spell taken over on the stack (Sudden Substitution) was not cast by its new controller, and a copy
/// was not cast at all (CR 707.10). Return to Dust, Tail Swipe and Unbreakable Formation (the main phase), Faerie Fencing (a
/// Faerie) and Steer Clear (a Mount) print it.
pub fn you_cast_it_and_the_fact_held(q: &dyn Query, spell: ObjectId, player: PlayerId) -> bool {
    q.history().cast_of(spell).is_some_and(|cast| cast.player == player && cast.fact != 0)
}

/// "If you cast it from your hand" (CR 601.2a, 109.5, 400.3), asked of a permanent as it enters or of the spell it is: `player`
/// cast it (`cast_of`; a permanent put onto the battlefield was never cast, and a copy of a spell was not, CR 707.10), and from
/// their own hand (`from_your_hand`). A spell cast by another player and then taken over (Sudden Substitution) was not cast by its new
/// controller, and one cast from another player's hand was not cast from its caster's. Myojin of Night's Reach and Patched
/// Plaything enter with counters if it holds, asked of the player they enter under the control of.
pub fn you_cast_it_from_your_hand(q: &dyn Query, id: ObjectId, player: PlayerId) -> bool {
    cast_of(q, id).is_some_and(|cast| cast.player == player && from_your_hand(q, &cast, player))
}

/// "If you've cast two or more spells this turn" (CR 601.2i): whether `player` has cast at least two spells this turn, whichever
/// zone they were cast from and however they ended up (a countered spell, or one still on the stack, was cast; a copy is not, CR
/// 707.10). A permanent spell that has since entered counts, so a creature that was itself the second spell cast sees that. Loan
/// Shark and Reverberating Summons ask it as an intervening "if" (CR 603.4), Brightspear Zealot as a static ability, Effortless
/// Master as it enters and Illvoi Infiltrator of a block.
pub fn cast_two_or_more_spells_this_turn(history: History<'_>, player: PlayerId) -> bool {
    history.casts_by(player).nth(1).is_some()
}

/// "[It] attacked during your last turn" (CR 508.1, 500.1): `object` was declared as an attacker during `player`'s last turn
/// (`last_turn_of`). The object is the one that attacked, so a permanent that left and came back has not (CR 400.7). Giant
/// Turtle, Goblin Rock Sled, Halls of Mist and Tangle Kelp print it.
pub fn attacked_during_last_turn_of(q: &dyn Query, player: PlayerId, object: ObjectId) -> bool {
    last_turn_of(q, player).iter().any(|r| matches!(r.event, Event::Attacks { attacker, .. } if attacker == object))
}

/// "`player`'s last turn": the records of the most recent turn before this one that `player` took, whether or not it was the
/// turn before this one (an extra turn is a turn taken, CR 500.7), from its beginning (`Event::TurnBegan`) to its end; none
/// for a player who has taken no turn yet. A skipped turn was never taken (CR 614.10) and has no beginning: what its skip
/// did is recorded under the number of the turn taken next, before that turn's `Event::TurnBegan`, so it is in no player's
/// last turn as read here. By CR 614.10b it is the first thing of that next turn; no caller asks about it (the only skip
/// that does something is Time Vault's untap, and these ask about attacks, spells and permanents put onto the battlefield).
pub fn last_turn_of<'a>(q: &'a dyn Query, player: PlayerId) -> &'a [Record] {
    let records = q.history().all();
    let now = q.state().turn.number;
    let Some(began) = records.iter().rposition(|r| r.turn < now && matches!(r.event, Event::TurnBegan { player: p, .. } if p == player)) else {
        return &[];
    };
    let turn = records[began].turn;
    let end = records[began..].iter().position(|r| r.turn != turn).map_or(records.len(), |n| began + n);
    &records[began..end]
}

/// "`player` attacked `you` during their last turn" (CR 508.1a-b): in the most recent turn before this one that `player` took
/// (`last_turn_of`), they declared a creature as an attacker attacking `you` - the player, so an attack on only your
/// planeswalkers or battles is none (CR 508.1b), and a creature put onto the battlefield attacking you, or made to attack you
/// some other way than being declared, never attacked (CR 508.4). Only the active player declares attackers (CR 508.1a), so
/// the declarations of their turn are theirs. A player who has had no turn has not. Weathered Sentinels, O-Kagachi, Vengeful
/// Kami and Avenge print it.
pub fn attacked_you_during_their_last_turn(q: &dyn Query, player: PlayerId, you: PlayerId) -> bool {
    last_turn_of(q, player).iter().any(|r| matches!(r.event, Event::Attacks { defender: Target::Player(p), .. } if p == you))
}

/// The `Cast` record of the spell `id`, or of the spell the permanent `id` became (CR 400.7, 608.3): the latest one. A copy of a
/// spell was not cast (CR 707.10) and has none, and a permanent put onto the battlefield was never a spell.
pub fn cast_of(q: &dyn Query, id: ObjectId) -> Option<Cast> {
    q.history().all().iter().rev().find_map(|r| match &r.event {
        Event::Cast(c) if c.spell == id || q.obj(c.spell).became == Some(id) => Some(*c),
        _ => None,
    })
}

/// The cast whose choices and costs the spell `id`, or the permanent `id` became, has (CR 707.10), with the record it is in: its own
/// `Cast`, and for a copy of a spell (no `Cast` of its own) the cast of the spell it copied, back through each `Copied` to the
/// one that was cast - a copy copies the alternative and additional costs paid for the original, and "if an effect of the copy
/// refers to objects used to pay its costs, it uses the objects used to pay the costs of the original spell". `None` for a
/// permanent put onto the battlefield, which was never a spell. Unlike `cast_of`, which asks whether `id` itself was cast.
/// Scarlet Spider, Ben Reilly asks it for the creature returned to pay for the original, and `sneak::cast_through_turn` for the
/// alternative cost a cast used (sneak, web-slinging and warp: Leonardo, Leader in Blue; Scarlet Spider; Full Bore), and
/// `mayhem::paid` (Sandman's Quicksand).
pub fn cast_paid_for<'a>(q: &'a dyn Query, id: ObjectId) -> Option<(Cast, &'a Record)> {
    let mut spell = id;
    loop {
        let is_it = |s: ObjectId| s == spell || q.obj(s).became == Some(spell);
        let found = q.history().all().iter().rev().find_map(|r| match &r.event {
            Event::Cast(c) if is_it(c.spell) => Some(Ok((*c, r))),
            Event::Copied { copy, original, .. } if is_it(*copy) => Some(Err(*original)),
            _ => None,
        });
        match found? {
            Ok(cast) => return Some(cast),
            Err(original) => spell = original,
        }
    }
}

/// What kind of way a cast used (`WayKind`): the way a permanent gave it (`GrantedWay::kind`), or else the card's own way it was
/// cast by; `None` for the card's mana cost (no way) or a way no keyword's. Escape (CR 702.138b), mayhem (CR 702.187) and sneak
/// (CR 702.190) ask it. A way a permanent gave casts the face for its cost; the card's own ways are not open under another
/// permission.
pub fn way_kind_of(q: &dyn Query, cast: Cast) -> Option<WayKind> {
    match cast.granted_by() {
        Some(grant) => q.card(grant.ability.card).permanent_way(grant.ability).map(|w| w.kind),
        None => (cast.way > 0).then(|| q.card(q.obj(cast.spell).card).ways.get(cast.way as usize - 1)).flatten().map(|w| w.kind),
    }
}

/// The kind of way the spell `id` (or the spell the permanent `id` became) was cast by: `way_kind_of` its `cast_of`, so nothing
/// for a copy, which was not cast (CR 707.10). Escape's "escaped" (CR 702.138b: "was cast from a graveyard with an escape
/// ability") is `Some(WayKind::Escape)` of it. "If this spell's [cost] was paid", which a copy has as the original did, is asked
/// of `cast_paid_for` instead (`mayhem::paid`).
pub fn cast_way_kind(q: &dyn Query, id: ObjectId) -> Option<WayKind> {
    way_kind_of(q, cast_of(q, id)?)
}

/// "Its [keyword] cost was paid" of a way of the card's own (CR 118.9): the spell `obj`, or the permanent it became, was cast by the
/// way of `kind` its own card has; a copy of the spell was too (CR 707.10). Asked of the card it is and never of a copy effect over it:
/// Chameleon, Master of Disguise cast for his mayhem cost was not evoked, however his copy of Mulldrifter numbers its ways. What was
/// paid stays paid whatever the permanent becomes (CR 400.7d): a dashed Ragavan that becomes a copy of Mardu Scout has haste, for no rule
/// ties the question to the card that printed the cost, as CR 607.2i does that of an additional cost. Needs no history, so a static
/// ability may ask it. Evoke, dash, impending and surge ask it.
pub fn cast_by_own_way(cards: &CardTable, obj: &Obj, kind: WayKind) -> bool {
    obj.cast_way > 0 && cards.get(obj.card).ways.get(obj.cast_way as usize - 1).is_some_and(|w| w.kind == kind)
}

/// "A creature that dealt damage this turn" (CR 120.2): `source` dealt damage this turn, to anything, combat or not. Damage that
/// was prevented, or whose amount was zero, was not dealt (CR 615.6). The object is the one that dealt it, so a permanent that left
/// and came back is another (CR 400.7). Red Guardian, Super-Soldier, Avenging Arrow and Executioner's Swing print it.
pub fn dealt_damage_this_turn(history: History<'_>, source: ObjectId) -> bool {
    history.damage_dealt().any(|d| d.source == source && d.amount > 0)
}

/// "[It] was dealt damage this turn" (CR 120.2): `object` was the recipient of damage this turn, combat or not. Damage that was
/// prevented, or whose amount was zero, was not dealt (CR 615.6). The object is the one that was dealt it, so a permanent that
/// left and came back has been dealt none (CR 400.7). Faller's Faithful and Sold Out print it.
pub fn was_dealt_damage_this_turn(history: History<'_>, object: ObjectId) -> bool {
    history.damage_dealt().any(|d| d.target == Target::Object(object) && d.amount > 0)
}

/// "[It] was dealt damage by `source` this turn" (CR 120.2): `source` dealt `object` damage this turn, combat or not. Damage that
/// was prevented, or whose amount was zero, was not dealt (CR 615.6). Both are the objects that dealt and received it, so one that
/// left and came back is another (CR 400.7). Sengir Vampire, Axelrod Gunnarson, Predator Ooze and Krovikan Vampire print it.
pub fn was_dealt_damage_by_this_turn(history: History<'_>, object: ObjectId, source: ObjectId) -> bool {
    history.damage_dealt().any(|d| d.source == source && d.target == Target::Object(object) && d.amount > 0)
}

/// "You've put one or more +1/+1 counters on [it] this turn" (CR 122.6, 611.3a): `player` put at least one +1/+1 counter on
/// `object` this turn, whether it was on the battlefield or entering with them (the counters' putter is the event's). The object
/// is the one that received them, so a permanent that left and came back has had none put on it (CR 400.7). Kid Loki and Beast,
/// Erudite Aerialist ask it from their static abilities' layers.
pub fn put_plus_one_counter_on_this_turn(history: History<'_>, player: PlayerId, object: ObjectId) -> bool {
    history
        .select(EventQuery::kind(EventMask::COUNTERS).this_turn().object(object))
        .any(|record| matches!(record.event, Event::CountersPut { kind: CounterKind::PlusOne, amount, by, .. } if amount > 0 && by == player))
}

/// "You've put a counter on [it] this turn" (CR 122.6): `player` put at least one counter of any kind on `object` this turn,
/// whether it was on the battlefield or entering with them (the counters' putter is the event's), however many and of however
/// many kinds. The object is the one that received them, so a permanent that left and came back has had none put on it (CR
/// 400.7). Fractal Tender's intervening "if you put a counter on this creature this turn" and La Forge, Thoughtful as Ever's
/// "for each permanent you control that you've put a counter on this turn" ask it.
pub fn put_a_counter_on_this_turn(history: History<'_>, player: PlayerId, object: ObjectId) -> bool {
    history
        .select(EventQuery::kind(EventMask::COUNTERS).this_turn().object(object))
        .any(|record| matches!(record.event, Event::CountersPut { amount, by, .. } if amount > 0 && by == player))
}

/// "If it's the first time [+1/+1] counters have been put on that permanent this turn" (CR 603.4, 122.6), asked as a "whenever one
/// or more counters are put on" ability matches its event: no counters of `kind` (of any kind for `None`) have been put on `object`
/// this turn before the ones being matched, by anyone. A trigger is asked with the history as it was just before the batch of events
/// (`Game::history_end`), so counters of several kinds put on one object at once are all the first time, one triggering (CR 603.2c).
/// It is asked of the turn's history, never of the counters the object has now: counters put on it, removed, and put on it again are
/// not the first time the second time. The object is the one they were put on, so a permanent that left and came back is a new one
/// with none put on it yet (CR 400.7); one that entered with counters had them put on it (CR 122.6), and those put on it while it was
/// not a creature, or under another player's control, were put on it. Whether the triggering counters were the first is a fact about
/// the trigger event that nothing later changes (the owner's ruling on #3605): an ability that triggered on them resolves however many
/// more are put on that object meanwhile, and asks nothing again as it resolves - the history then holds the triggering counters
/// themselves. Botanical Brawler (+1/+1 counters, "that permanent") and Stalwart Successor (any counters, "that creature") print it.
pub fn first_time_counters_put_on_this_turn(history: History<'_>, object: ObjectId, kind: Option<CounterKind>) -> bool {
    !history
        .select(EventQuery::kind(EventMask::COUNTERS).this_turn().object(object))
        .any(|record| matches!(record.event, Event::CountersPut { kind: put, .. } if kind.is_none_or(|kind| kind == put)))
}

/// How the spell on the stack as `spell` was cast, if it was cast from a graveyard (CR 601.2i, 400.7): the cast the history
/// holds, kept only when its `from` is a graveyard (the graveyard of the spell's owner, CR 404.1). A copy was not cast, and a
/// permanent put onto the battlefield was never a spell, so neither has one. A trigger matching the entry of a permanent
/// asks it of the spell that resolved (`ZoneChange::old`), the history as it was just before the entry. Twilight Diviner and
/// Prized Amalgam print "cast from a graveyard".
pub fn cast_from_graveyard<'a>(history: History<'a>, spell: ObjectId) -> Option<&'a Cast> {
    history.cast_of(spell).filter(|cast| cast.from == ZoneKind::Graveyard)
}

/// The cast from a graveyard of the spell `permanent` entered the battlefield as (CR 608.3, 400.7), once the entry is in the
/// history: the spell is the object of the resolution that put `permanent` onto the battlefield (`cast_from_graveyard`).
/// Nothing for a permanent that was not a spell as it entered. Prized Amalgam asks it as its delayed trigger's condition
/// is checked as it resolves (CR 603.4).
pub fn cast_from_graveyard_as_it_entered<'a>(history: History<'a>, permanent: ObjectId) -> Option<&'a Cast> {
    history
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).reason(ZoneReason::Resolve))
        .rev()
        .find_map(|r| match r.event {
            Event::ZoneChange { old, new, .. } if new == permanent => Some(old),
            _ => None,
        })
        .and_then(|spell| cast_from_graveyard(history, spell))
}

/// The zone a land was played from (CR 305.1, 400.7), `land` the object `Event::LandPlayed` names: what the play moved it out of,
/// whatever zone it reached (a replacement may have sent it elsewhere than the battlefield, CR 614.1) and wherever it has gone
/// since. None for a land that wasn't played. Whose hand or graveyard it was is the zone's player (CR 400.3). Ghost-Spider ("from
/// exile"), Shadow of the Goblin and Spider-Man 2099 ("from anywhere other than your hand") ask it.
pub fn land_played_from(q: &dyn Query, land: ObjectId) -> Option<Zone> {
    q.history().select(EventQuery::kind(EventMask::ZONE_CHANGE).reason(ZoneReason::PlayLand).object(land)).rev().find_map(|r| match r.event {
        Event::ZoneChange { new, from, .. } if new == land => Some(from),
        _ => None,
    })
}

/// "If one or more cards were put into exile this turn" (CR 603.4): asked of the history, by anyone, from any zone. A token is not a
/// card (CR 108.2, 111.1). Ennis, Debate Moderator and Ashiok, Wicked Manipulator's Nightmare tokens print it, each checked as the
/// ability would trigger and again as it resolves.
pub fn a_card_was_put_into_exile_this_turn(q: &dyn Query, _: &Asker) -> bool {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).to(ZoneKind::Exile).this_turn())
        .any(|r| matches!(r.event, Event::ZoneChange { new, .. } if !q.obj(new).token))
}

/// An opponent was dealt noncombat damage this turn (CR 120.2), one who has left the game since included (CR 800.4i). Grim Repriser and Whiplash Wordsmith ask this
/// same question, from an activated ability's condition and a static ability's layers respectively.
pub fn opponent_dealt_noncombat_damage_this_turn(history: History<'_>, state: &GameState, player: PlayerId) -> bool {
    history.this_turn().iter().any(|r| {
        matches!(r.event, Event::Damage { target: Target::Player(p), amount, kind, .. }
            if !kind.is_combat() && amount > 0 && state.opponents_ever(player).any(|opponent| opponent == p))
    })
}

/// Whether a draw `player` is about to make (or is making, from a trigger on it) is the first card they draw in their
/// own draw step this turn: the draw that "except the first one they draw in each of their draw steps" exempts. Orcish
/// Bowmasters (a trigger) and Hullbreacher (a replacement) print it.
pub fn first_draw_in_own_draw_step(q: &dyn Query, player: PlayerId) -> bool {
    let turn = q.state().turn;
    turn.active == player
        && turn.step() == Step::Draw
        && !q.history().any(EventQuery::kind(EventMask::DREW).player(player).this_turn().step(Step::Draw))
}

/// Cards `player` has discarded this turn (CR 701.9), as the game is now: "for each card you've discarded this turn", a discard
/// made as a cost or earlier in the same resolution included. Jiang Yanggu, Alone and Misty Knight, Hero for Hire print it.
pub fn cards_discarded_this_turn(q: &dyn Query, player: PlayerId) -> u32 {
    q.history().count(EventQuery::kind(EventMask::DISCARDED).player(player).this_turn()) as u32
}

/// Cards `player` has drawn this turn, before the draw being asked about (Faerie Mastermind's "second card", Leovold's
/// and Narset's "more than one card each turn").
pub fn drawn_this_turn(q: &dyn Query, player: PlayerId) -> usize {
    q.history().drawn(player)
}

/// "Draws their second card each turn" (CR 120.3, 603.2): the player making this draw, if it is their second card this
/// turn, whichever step it falls in (the history holds the draws before the one being matched). Faerie Mastermind ("an
/// opponent") and King T'Challa ("a player") print it.
pub fn second_card_drawn_this_turn(q: &dyn Query, event: &Event) -> Option<PlayerId> {
    match event {
        Event::Drew { player, .. } if drawn_this_turn(q, *player) == 1 => Some(*player),
        _ => None,
    }
}

/// Spells cast this turn by every player (storm, CR 702.40a, counts those cast before the storm spell: subtract it).
pub fn spells_cast_this_turn(q: &dyn Query) -> usize {
    q.history().casts().count()
}

/// The spells cast during the previous turn (CR 500.1), by every player, in order, whether or not the asking permanent was on the
/// battlefield for any of it: the Werewolves' "if no spells were cast last turn" and "if a player cast two or more spells last
/// turn" (Kessig Forgemaster, Hanweir Watchkeep). A copy of a spell was not cast (CR 707.10), so it is none of them.
pub fn casts_last_turn(q: &dyn Query) -> impl Iterator<Item = &Cast> + '_ {
    let last_turn = q.state().turn.number.saturating_sub(1);
    q.history().all().iter().filter(move |r| r.turn == last_turn).filter_map(|r| match &r.event {
        Event::Cast(c) => Some(c),
        _ => None,
    })
}

/// "You've cast N or more instant and sorcery spells this turn" (CR 601.2i): how many instant and sorcery spells `player` has cast this
/// turn, counted as they were cast, countered ones too. Arclight Phoenix and Case of the Ransacked Lab print it.
pub fn instants_and_sorceries_cast_this_turn(q: &dyn Query, player: PlayerId) -> usize {
    q.history().casts_by(player).filter(|c| c.is(CardType::Instant) || c.is(CardType::Sorcery)).count()
}

/// Revolt (CR 207.2c): whether a permanent `player` controlled left the battlefield this turn. The leaving object's
/// row is as it was when it left, so its controller then is read from it.
pub fn permanent_left_battlefield_this_turn(q: &dyn Query, player: PlayerId) -> bool {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).from(ZoneKind::Battlefield).this_turn())
        .any(|r| matches!(r.event, Event::ZoneChange { old, .. } if q.obj(old).controller == player))
}

/// Disappear (CR 207.2c): "if a permanent left the battlefield under your control this turn", the same question revolt asks,
/// so the same answer, for the ability's controller. It is the `condition` of the triggered ability (CR 603.4: asked as it
/// would trigger and again as it resolves). Foot Mystic, Insectoid Exterminator, Lord Dregg, Insect Invader and Rat King print it.
pub fn disappear(q: &dyn Query, asker: &Asker) -> bool {
    permanent_left_battlefield_this_turn(q, asker.controller)
}

/// "Another creature entered the battlefield under your control this turn" (CR 603.6a): a creature other than `except` entered
/// under `player`'s control this turn, judged as it entered (the controller and card types `Event::Entered` holds), so one that has
/// since died, been stolen or stopped being a creature still counts and one that entered under an opponent's control and was
/// stolen does not. `except` is the object itself; a permanent that left and came back is another (CR 400.7). Bristlebane Outrider
/// asks it from its static ability's layers and Wary Farmer from a triggered ability's condition.
pub fn another_creature_entered_under_control_this_turn(history: History<'_>, player: PlayerId, except: ObjectId) -> bool {
    history.entered().any(|e| e.permanent != except && e.controller == player && e.is(CardType::Creature))
}

/// "If another creature entered the battlefield under your control this turn" (CR 603.4, 603.6a) as the intervening "if" of a
/// triggered ability: `another_creature_entered_under_control_this_turn` for the ability's controller and source, asked as the
/// ability would trigger and again as it resolves. Wary Farmer and Waterspout Warden print it.
pub fn another_creature_entered_under_your_control_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    another_creature_entered_under_control_this_turn(q.history(), asker.controller, asker.source)
}

/// The number of creatures that entered the battlefield under `player`'s control this turn (CR 603.6a), judged as each entered (the
/// controller and card types `Event::Entered` holds), tokens included, whatever has happened to it since. Kinbinding sums them into a
/// bonus; Spider-UK asks whether there were two or more.
pub fn creatures_entered_under_control_this_turn(history: History<'_>, player: PlayerId) -> usize {
    history.entered().filter(|e| e.controller == player && e.is(CardType::Creature)).count()
}

/// "An artifact entered the battlefield under your control this turn" (CR 603.6a): a permanent that entered this turn under
/// `player`'s control and was an artifact as it entered (the controller and card types `Event::Entered` holds), whatever it is
/// or who controls it now - one that has since died, been stolen or stopped being an artifact still counts. Iron Man, Fugitive
/// Droid and Mechan Shieldmate ask it.
pub fn artifact_entered_under_control_this_turn(history: History<'_>, player: PlayerId) -> bool {
    history.entered().any(|e| e.controller == player && e.is(CardType::Artifact))
}

/// "A land entered the battlefield under your control this turn" (CR 603.6a): a permanent that entered this turn under `player`'s
/// control and was a land as it entered (the controller and card types `Event::Entered` holds), whatever has happened to it since.
/// A land that came in under an opponent's control does not count, nor does one that came in on an earlier turn. Zimone,
/// All-Questioning and Earth Rumble Wrestlers print it.
pub fn land_entered_under_control_this_turn(history: History<'_>, player: PlayerId) -> bool {
    history.entered().any(|e| e.controller == player && e.is(CardType::Land))
}

/// "Celebration" (CR 207.2c, ability word with no rules meaning of its own): two or more nonland permanents entered the battlefield
/// under `player`'s control this turn (CR 603.6a), each judged as it entered (the controller and card types `Event::Entered`
/// holds), tokens included, whatever has happened to it since: one that has since died or been stolen
/// still counts, a land does not, and one that entered under an opponent's control and was stolen does not. A permanent that
/// left and came back is another (CR 400.7). Armory Mice asks it from its static ability's layers, a triggered ability from its
/// condition.
pub fn celebration(history: History<'_>, player: PlayerId) -> bool {
    history.entered().filter(|e| e.controller == player && !e.is(CardType::Land)).count() >= 2
}

/// `celebration` as a condition of the ability's controller: a triggered ability's intervening "if two or more nonland permanents
/// entered the battlefield under your control this turn" (CR 207.2c, 603.4), checked as the trigger event happens and again as the
/// ability resolves. Lady of Laughter and Pests of Honor print it.
pub fn you_celebrate(q: &dyn Query, asker: &Asker) -> bool {
    celebration(q.history(), asker.controller)
}

/// `celebration` as a static ability's `StaticDef::affects`: only the source itself, and only while its controller celebrates
/// (CR 207.2c, 611.3a). The layers ask again whenever characteristics are computed, so it turns on with the second permanent,
/// off as the turn ends, and follows the source to a new controller. Gallant Pie-Wielder, Tuinvale Guide and Armory Mice
/// print it.
pub fn this_while_you_celebrate(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    source == affected && celebration(q.history(), q.state().obj(source).controller)
}

/// "If you created a token this turn" (CR 111.2, 701.7a): `player` created a token this turn - its creator is its owner - whatever
/// has happened to it since: one that has since left the battlefield, or was created before the permanent that asks entered, still
/// counts. A copy of a permanent spell that becomes a token as it resolves was not created (CR 608.3f, 111.13). Idol of Oblivion
/// and Bennie Bracks, Zoologist ask it; Mirrormind Crown and Moonlit Meditation ("the first time you would create one or more
/// tokens each turn") ask whether there was none.
pub fn created_a_token_this_turn(q: &dyn Query, player: PlayerId) -> bool {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).to(ZoneKind::Battlefield).reason(ZoneReason::Created).this_turn())
        .any(|r| crate::triggers::created_by(q, player, &r.event).is_some())
}

/// The number of permanents `player` has sacrificed this turn (CR 701.21a): every permanent that went from the battlefield to a
/// graveyard as a sacrifice this turn, token or not, under that player's control as it left. Asked of the history (CR 603.10a).
/// Obsessive Pursuit counts them; Phoenix Fleet Airship asks whether there was one ("if you sacrificed a permanent this turn").
pub fn permanents_sacrificed_this_turn(q: &dyn Query, player: PlayerId) -> usize {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).from(ZoneKind::Battlefield).this_turn())
        .filter(|r| crate::triggers::sacrificed_by(q, player, &r.event).is_some())
        .count()
}

/// "You've sacrificed a [quality] this turn" (CR 701.21a): a permanent, token or card, left the battlefield as a sacrifice under
/// `player`'s control this turn with the quality `matching` names, both judged as it last was on the battlefield (CR 603.10a,
/// 608.2h), so one that has since stopped existing or changed still counts. It takes the state and the history rather than a
/// `Query` so that a static ability's condition asks it too (`LayerQuery`; CR 611.3a). Bonecache Overseer (a Food) and Furtive
/// Courier (an artifact) print it.
pub fn sacrificed_this_turn(state: &GameState, history: History<'_>, player: PlayerId, matching: impl Fn(&LastKnown) -> bool) -> bool {
    history
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).from(ZoneKind::Battlefield).this_turn())
        .filter_map(|r| crate::triggers::sacrificed(&r.event))
        .any(|old| state.last_known(old).is_some_and(|l| l.controller == player && matching(l)))
}

/// "You've sacrificed a Food this turn" (CR 701.21a, 111.10b): `sacrificed_this_turn` of a Food. Bonecache Overseer and Elanor
/// Gardner ("if you sacrificed a Food this turn") print it.
pub fn sacrificed_a_food_this_turn(q: &dyn Query, player: PlayerId) -> bool {
    sacrificed_this_turn(q.state(), q.history(), player, |l| l.subtypes.has(Subtype::Food))
}

/// "If you sacrificed one or more permanents this turn" (CR 603.4, 701.21a): the ability's controller sacrificed a permanent this turn,
/// the `condition` of a triggered ability (asked as it would trigger and again as it resolves). Phoenix Fleet Airship and Sawblade
/// Skinripper print it.
pub fn you_sacrificed_a_permanent_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    permanents_sacrificed_this_turn(q, asker.controller) > 0
}

/// The void condition: "a nonland permanent left the battlefield this turn or a spell was warped this turn". Void is an
/// ability word (CR 207.2c) with no rules of its own; only its second clause has a rule, CR 702.185c: a spell was warped when
/// it was cast for its warp cost. Any player's permanent counts, a token too, judged as it was as it left the battlefield (CR 608.2h). Elegy Acolyte, Plasma Bolt and
/// every other card with a void ability print it.
pub fn void(q: &dyn Query) -> bool {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).from(ZoneKind::Battlefield).this_turn())
        .any(|r| matches!(r.event, Event::ZoneChange { old, .. } if q.state().last_known(old).is_some_and(|l| !l.types.has(CardType::Land))))
        || crate::warp::spell_was_warped_this_turn(q)
}

/// "The number of times you descended this turn" (CR 700.11): the permanent cards put into the player's graveyard from anywhere
/// this turn, one descent for each, whether or not it is still there. A token is not a card (CR 111.7): the object that arrived,
/// which for a merged permanent with a token on top is each of its card components still (CR 731.3). The Mycotyrant makes that
/// many Fungi.
pub fn times_descended_this_turn(q: &dyn Query, player: PlayerId) -> usize {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).to(ZoneKind::Graveyard).this_turn())
        .filter(|r| {
            matches!(r.event, Event::ZoneChange { new, to, .. }
                if to == Zone::graveyard(player) && !q.obj(new).token && crate::targets::is_permanent_card(&q.chars(new)))
        })
        .count()
}

/// "If you descended this turn" (CR 700.11): a permanent card was put into the asker's graveyard from anywhere this turn, that
/// is `times_descended_this_turn` is not zero (Corpses of the Lost, Molten Collapse).
pub fn descended_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    times_descended_this_turn(q, asker.controller) > 0
}

/// Cards (not tokens) that left `player`'s graveyard this turn (Gau, Feral Youth; Wilt in the Heat).
pub fn cards_left_graveyard_this_turn(q: &dyn Query, player: PlayerId) -> usize {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).from(ZoneKind::Graveyard).this_turn())
        .filter(|r| matches!(r.event, Event::ZoneChange { old, from, .. } if from == Zone::graveyard(player) && !q.obj(old).token))
        .count()
}

/// The cards put into `owner`'s graveyard from the battlefield this turn that are still there (Faith's Reward, Second
/// Sunrise, No Rest for the Wicked): the graveyard objects those moves made, in the order they arrived.
pub fn put_into_graveyard_from_battlefield_this_turn(q: &dyn Query, owner: PlayerId) -> Vec<ObjectId> {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).to(ZoneKind::Graveyard).this_turn())
        .filter_map(|r| match r.event {
            // A token that left the battlefield is not a card in the graveyard (CR 111.7, 704.5d) - the token itself, as it
            // arrived: a merged permanent's card components are cards though its topmost is a token, and each came from the
            // battlefield with it (CR 731.3, `Event::moved_from`).
            Event::ZoneChange { new, to, .. }
                if r.event.moved_from() == Some(Zone::BATTLEFIELD) && to == Zone::graveyard(owner) && q.obj(new).became.is_none() && !q.obj(new).token =>
            {
                Some(new)
            }
            _ => None,
        })
        .collect()
}

/// "Creatures that were blocked by [`blocker`] this turn" (CR 509.1, 509.1h): each attacker this turn's blocks made it block,
/// once however often, that is still the object it was (CR 400.7) and still a creature on the battlefield. Asked of the
/// history, so a creature that has since been removed from combat, or a blocker that has since left, still counts. Glyph of
/// Doom and Glyph of Reincarnation print it.
pub fn creatures_blocked_by_this_turn(q: &dyn Query, blocker: ObjectId) -> Vec<ObjectId> {
    let mut blocked: Vec<ObjectId> = Vec::new();
    for record in q.history().select(EventQuery::kind(EventMask::BLOCKS).object(blocker).this_turn()) {
        if let Event::Blocks { blocker: b, attacker, .. } = record.event {
            if b == blocker && !blocked.contains(&attacker) {
                blocked.push(attacker);
            }
        }
    }
    blocked.retain(|&id| q.state().battlefield().contains(&id) && q.chars(id).is(CardType::Creature));
    blocked
}

/// Whether `permanent` entered the battlefield this turn (CR 400.7: it is the object that move made). Asked of a history
/// so that a static ability's condition reads it too (`LayerQuery::history`): Shardmage's Rescue's "as long as this Aura
/// entered this turn", The Wandering Emperor's, power-up's cost.
pub fn entered_this_turn(history: History<'_>, permanent: ObjectId) -> bool {
    history.entered_this_turn(permanent)
}

/// How many of `player`'s opponents have lost life this turn (spectacle's "an opponent lost life this turn", Drill
/// Bit; Kaito, Bane of Nightmares counts them), one who has left the game since included (CR 800.4i; Kaito's ruling).
pub fn opponents_who_lost_life_this_turn(q: &dyn Query, player: PlayerId) -> usize {
    let h = q.history();
    q.state().opponents_ever(player).filter(|&p| h.life_lost(p) > 0).count()
}

/// Whether an opponent of `player` has lost life this turn (CR 119.3: "lost life", not a lower life total - one who gained 2
/// and lost 1 still did). Spectacle, Fireglass Mentor and Flamecache Gecko ask it.
pub fn an_opponent_lost_life_this_turn(q: &dyn Query, player: PlayerId) -> bool {
    opponents_who_lost_life_this_turn(q, player) > 0
}

/// `an_opponent_lost_life_this_turn` as a condition of the ability's controller: a triggered ability's intervening "if an
/// opponent lost life this turn" (CR 603.4) - Fireglass Mentor, Flamecache Gecko - and spectacle's.
pub fn an_opponent_lost_life(q: &dyn Query, asker: &Asker) -> bool {
    an_opponent_lost_life_this_turn(q, asker.controller)
}

/// Whether `object` arrived where it is this turn (CR 400.7: it is the object a move this turn made), in whatever zone:
/// Night Nurse's "put there from anywhere this turn", and, on the battlefield, `entered_this_turn`.
pub fn arrived_this_turn(q: &dyn Query, object: ObjectId) -> bool {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).this_turn())
        .any(|r| matches!(r.event, Event::ZoneChange { new, .. } if new == object))
}

/// The creatures that died this turn (CR 700.4): every move from the battlefield to a graveyard this turn of an object
/// that was a creature as it left, by last known information, so a token that has since ceased to exist still counts.
/// With `under`, only those that player controlled as they died (Callous Sell-Sword's "under your control"; the leaving
/// object's row is as it was when it left). Spymaster's Vault counts them all.
pub fn creatures_died_this_turn(q: &dyn Query, under: Option<PlayerId>) -> usize {
    creatures_died_this_turn_that(q, under, |_| true)
}

/// The creatures that died this turn (CR 700.4) as `creatures_died_this_turn` counts them, only those whose last known information
/// `matching` accepts: a creature judged as it last existed on the battlefield (CR 608.2h), so a "non-Zombie creature died" is one
/// that was not a Zombie as it left. Undead Sprinter asks whether there was one.
pub fn creatures_died_this_turn_that(q: &dyn Query, under: Option<PlayerId>, matching: impl Fn(&LastKnown) -> bool) -> usize {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).from(ZoneKind::Battlefield).to(ZoneKind::Graveyard).this_turn())
        .filter(|r| {
            matches!(r.event, Event::ZoneChange { old, .. }
                if q.state().last_known(old).is_some_and(|l| l.types.has(CardType::Creature) && matching(l))
                    && under.is_none_or(|p| q.obj(old).controller == p))
        })
        .count()
}

/// "If a creature died this turn" as a condition (CR 603.4, 700.4): any creature's, a token's included, asked of the history as the
/// trigger event happens and again as the ability resolves. Osai Vultures, Scorpion, Seething Striker and Slumbering Cerberus print it.
pub fn a_creature_died_this_turn(q: &dyn Query, _: &Asker) -> bool {
    creatures_died_this_turn(q, None) > 0
}

/// "If N or more creatures died this turn" (CR 603.4, 700.4) as a condition: any creature's, a token's included, asked of the history as the
/// trigger event happens and again as the ability resolves. Bloodline Recollector (three), Darklight Phoenix and Emeritus of Woe (two) print it.
pub fn n_or_more_creatures_died_this_turn<const N: usize>(q: &dyn Query, _: &Asker) -> bool {
    creatures_died_this_turn(q, None) >= N
}

/// "This creature enters with a +1/+1 counter on it if a creature died this turn" (CR 614.1c, 700.4): judged as it enters, from the
/// event history; any creature's death this turn counts, the opponents' and tokens' too, and the entering permanent is not yet on the
/// battlefield, so it is not one of them. Cackling Slasher and Blacksnag Buzzard print it.
pub fn enters_with_a_plus_one_counter_if_a_creature_died(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    if creatures_died_this_turn(g, None) > 0 {
        entering.counters[CounterKind::PlusOne as usize] += 1;
    }
    Ok(())
}

/// "If you gained life this turn" (CR 603.4, 119.3): whether `player` has gained any life this turn. Ocelot Pride's and
/// Enlightened Confidant's intervening ifs print it.
pub fn gained_life_this_turn(q: &dyn Query, player: PlayerId) -> bool {
    q.history().life_gained(player) > 0
}

/// `gained_life_this_turn` as a condition of the ability's controller: a triggered ability's intervening "if you gained life this
/// turn" (CR 603.4). Lunar Convocation and Moseo, Vein's New Dean print it.
pub fn you_gained_life_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    gained_life_this_turn(q, asker.controller)
}

/// "If you've gained 5 or more life this turn" (CR 603.4, 119.3): whether the ability's controller has gained at least five life
/// this turn, as an intervening "if" or a "to solve" condition. Resplendent Angel and Case of the Uneaten Feast print it.
pub fn you_gained_five_or_more_life_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    q.history().life_gained(asker.controller) >= 5
}

/// "If you've committed a crime this turn" (CR 700.13): whether `player` has committed a crime this turn, as the history records it
/// (`Event::CrimeCommitted`, made as a spell is cast or an ability goes on the stack with an opponent, something of theirs or a
/// card in their graveyard targeted). Nimble Brigand and Slickshot Vault-Buster ask it as a static ability
/// (`statics::itself_while_you_committed_a_crime`), Seize the Secrets as its cost change.
pub fn committed_a_crime_this_turn(history: History<'_>, player: PlayerId) -> bool {
    history.this_turn().iter().any(|r| matches!(r.event, Event::CrimeCommitted { player: p, .. } if p == player))
}

/// "If you lost life this turn" (CR 603.4, 119.3): whether `player` has lost any life this turn, however much they also gained
/// (damage and paying life count). Lunar Convocation and Thought-Stalker Warlock print it.
pub fn lost_life_this_turn(q: &dyn Query, player: PlayerId) -> bool {
    q.history().life_lost(player) > 0
}

/// "If you gained or lost life this turn" (CR 603.4, 119.3), a condition of the ability's controller: a triggered ability's
/// intervening "if"; each counts whatever else happened (gaining 2 and losing 2 is still both). Star Charter, Starlit Soothsayer
/// and Starseer Mentor print it.
pub fn you_gained_or_lost_life_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    you_gained_life_this_turn(q, asker) || lost_life_this_turn(q, asker.controller)
}

/// Whether `player` has activated an equip ability this turn (CR 702.6a, 602.2): what "the first equip ability you activate
/// [during each of your turns / each turn]" asks of an equip ability being announced, which is not yet in the history.
/// Forge Anew and Kíli the Resourceful print it.
pub fn activated_an_equip_ability_this_turn(q: &dyn Query, player: PlayerId) -> bool {
    q.history().this_turn().iter().any(|r| {
        matches!(r.event, Event::AbilityActivated { ability, player: p, .. }
            if p == player && q.activated_ability(ability).is_some_and(|d| d.equip))
    })
}

/// Whether mode `mode` was chosen for the modal ability asked (`asker`) as `r` of `history` happened. The choices are that
/// ability's alone (Breeches, Eager Pillager's ruling: "track which modes have been chosen each turn for each one's ability
/// separately"), and that instance of it (CR 113.2c): a permanent that became a copy of another has an ability nothing has been
/// chosen for.
fn chose_mode(history: &History, r: &Record, asker: &Asker, mode: u8) -> bool {
    matches!(r.event, Event::ModesChosen { source, ability, modes, .. }
        if source == asker.source && modes & (1 << mode) != 0 && asker.instance == Some(AbilityInstance { ability, acquisition: history.instance_of(r) }))
}

/// "Choose one that hasn't been chosen" (CR 700.2): whether mode `mode` of a modal ability has not been chosen before for
/// that ability of its object (`chose_mode`), as it went on the stack. A mode chosen for an ability that was then countered
/// or fizzled stays chosen, whoever controlled the object when it was chosen, and an object that left and came back is a new one
/// (CR 400.7) with every mode to choose again. Gollum, Riddle Master and Demonic Pact print it (`ModalDef::allowed`).
pub fn mode_not_chosen_before(q: &dyn Query, asker: &Asker, mode: u8) -> bool {
    let history = q.history();
    !history.all().iter().any(|r| chose_mode(&history, r, asker, mode))
}

/// "Choose one that hasn't been chosen this turn" (CR 700.2): whether mode `mode` has not been chosen this turn for that
/// ability of its object (`chose_mode`), as it went on the stack. A mode chosen for an ability that was then
/// countered stays chosen, and an object that left and came back is a new one (CR 400.7) with its own. With every mode chosen
/// the ability still triggers and is removed as it would be put on the stack (CR 603.3c). Monument to Endurance and The Vision
/// print it (`ModalDef::allowed`).
pub fn mode_not_chosen_this_turn(q: &dyn Query, asker: &Asker, mode: u8) -> bool {
    let history = q.history();
    !history.this_turn().iter().any(|r| chose_mode(&history, r, asker, mode))
}

/// "A player faces a dilemma whenever they choose one or more modes for a spell or ability" (CR 700.17): the player who faced
/// one in `event`, if it is one - modes chosen as a spell is cast (CR 601.2b), an ability activated (CR 602.2b) or a
/// triggered ability put on the stack (CR 603.3c). However many modes are chosen, the same one more than once too (CR
/// 700.2d), it is one dilemma; a "choose up to" spell or ability that chose none faced none, and a copy, which copies its
/// modes, chooses none (CR 700.2g). What "whenever you face a dilemma" (`triggers::YOU_FACE_A_DILEMMA`) triggers on and
/// what Captain Benjamin Sisko counts this turn.
pub fn faced_a_dilemma(event: &Event) -> Option<PlayerId> {
    match *event {
        Event::ModesChosen { player, modes, .. } if modes != 0 => Some(player),
        _ => None,
    }
}

/// "The sacrificed creature's power" (CR 601.2h, 608.2h, 707.10): the creature paid for the spell's own first
/// printed additional cost, as it last existed. A copy uses the original spell's cost object. Fling and Kazuul's Fury print it.
pub fn sacrificed_creatures_power(q: &dyn Query, spell: ObjectId) -> i32 {
    q.history().spell_cost_objects(spell, CostOrigin::PrintedAdditional, 0, CostPart::Permanents)
        .next().map_or(0, |creature| q.chars(creature).power.unwrap_or(0) as i32)
}

/// "The sacrificed creature's mana value" (CR 601.2h, 608.2h, 202.3): the mana value of the creature paid for the spell's own first
/// printed additional cost, as it last existed. A copy uses the original spell's cost object. Sacrifice and Burnt Offering print it.
pub fn sacrificed_creatures_mana_value(q: &dyn Query, spell: ObjectId) -> u32 {
    q.history().spell_cost_objects(spell, CostOrigin::PrintedAdditional, 0, CostPart::Permanents)
        .next().map_or(0, |creature| q.mana_value(creature))
}

/// "That creature's power" of a creature a resolving ability sacrificed (CR 701.21, 608.2h): the power of the permanent that
/// `sacrificed` (the new object in the graveyard, as `effects::may_sacrifice` returns it) was before the sacrifice, as it last
/// existed on the battlefield, pumps, counters and copy effects included. It is the old object of the zone change that made
/// `sacrificed` (CR 400.7); zero for an object no zone change made. Bolg of the North and Rhovanion Rampager print it.
pub fn power_of_sacrificed_permanent(q: &dyn Query, sacrificed: ObjectId) -> i32 {
    sacrificed_permanent(q, sacrificed).map_or(0, |old| crate::targets::power_or_last_known(q, old))
}

/// What a sacrificed permanent was on the battlefield (CR 701.21, 400.7): the old object of the zone change that made `sacrificed`
/// (the new object in the graveyard, as `effects::may_sacrifice` returns it), whose characteristics are last-known information
/// (CR 608.2h); `None` for an object no zone change made.
fn sacrificed_permanent(q: &dyn Query, sacrificed: ObjectId) -> Option<ObjectId> {
    q.history().all().iter().rev().find_map(|r| if let Event::ZoneChange { old, new, .. } = r.event && new == sacrificed { Some(old) } else { None })
}

/// "The sacrificed permanent's mana value" of a permanent a resolving ability sacrificed (CR 701.21, 608.2h, 202.3): the mana
/// value of the permanent that `sacrificed` (the new object in the graveyard, as `effects::may_sacrifice` returns it) was before
/// the sacrifice, as it last existed on the battlefield, copy effects included. It is the old object of the zone change that
/// made `sacrificed` (CR 400.7); zero for an object no zone change made. Enigmatic Incarnation and Eddie Brock print it.
pub fn mana_value_of_sacrificed_permanent(q: &dyn Query, sacrificed: ObjectId) -> u32 {
    sacrificed_permanent(q, sacrificed).map_or(0, |old| q.mana_value(old))
}

/// "Each creature that convoked it" (CR 702.51c, 109.2): the creatures that convoked `object` (a spell, or the permanent it
/// became) that are creatures on the battlefield now. A convoker that has since left the battlefield is a new object
/// wherever it went (CR 400.7), and one that is no longer a creature is not a creature that convoked it (CR 109.2: March of
/// the Machines ended), so nothing happens to either. Venerated Loxodon and Zephyr Singer print it.
pub fn convoking_creatures_on_the_battlefield(q: &dyn Query, object: ObjectId) -> Vec<ObjectId> {
    q.history()
        .convoked(object)
        .filter(|&creature| is_live(q, creature) && q.obj(creature).zone.is(ZoneKind::Battlefield) && q.chars(creature).is(CardType::Creature))
        .collect()
}

/// "Your first, second, or third turn of the game" (CR 500, 102.1): it is `player`'s own turn and they have begun at most `n`
/// turns, an extra turn counting as one. Starting Town's enters-tapped clause and Jace Reawakened's casting restriction print it
/// (with `n` = 3).
pub fn in_your_first_turns(q: &dyn Query, player: PlayerId, n: u32) -> bool {
    q.state().turn.active == player
        && q.history().select(EventQuery::kind(EventMask::TURN_BEGAN).player(player)).nth(n as usize).is_none()
}

/// "From the Future - You can't cast this spell during your first, second, or third turns of the game" (CR 601.3, 500): a card's
/// `cast_only_if`, true while it is not one of the caster's own first three turns. Jace Reawakened and Spider-Man 2099 print it.
pub fn from_the_future(q: &dyn Query, asker: &Asker) -> bool {
    !in_your_first_turns(q, asker.controller, 3)
}

/// "If you've completed a dungeon" (CR 309.7): whether `player` has completed one this game. Caves of Chaos Adventurer,
/// Undermountain Adventurer and White Plume Adventurer print it.
pub fn completed_a_dungeon(q: &dyn Query, player: PlayerId) -> bool {
    q.history().any(EventQuery::kind(EventMask::DUNGEON_COMPLETED).player(player))
}

/// The first noncreature spell a player casts this turn (CR 603.2), including spells cast before
/// a permanent entered. Plan for All Outcomes and The Queen of Dale ask this same history question.
pub fn first_noncreature_spell_this_turn(q: &dyn Query, spell: ObjectId, player: PlayerId) -> bool {
    !q.history().casts_by(player).any(|c| c.spell != spell && !c.is(CardType::Creature))
}

/// "If you've scried or surveilled this turn" (CR 701.22, 701.25): `player` completed a scry or a surveil this turn, of any
/// number of cards. Desperate Futurescribe and Proctor of Potential ask it.
pub fn scried_or_surveilled_this_turn(q: &dyn Query, player: PlayerId) -> bool {
    q.history()
        .this_turn()
        .iter()
        .any(|r| matches!(r.event, Event::Scried { player: p, .. } | Event::Surveilled { player: p, .. } if p == player))
}

/// Whether the permission or the alternative cost being asked (`asker`) has been used this turn: a spell cast or a land played
/// by it, or a spell cast for it, as the history records what each was made by and paid with (`Cast::granted_by`,
/// `Event::LandPlayed`, `Event::PaidAlternative`). "Once during each of your turns, you may cast ... from your graveyard"
/// (CR 601.3): Lurrus of the Dream-Den, and Serra Paragon, whose land plays share the once; "once during each of your
/// turns, you may cast ... from your hand without paying its mana cost" (CR 118.9): Zaffai and the Tempests, Vision,
/// Spectral Synthezoid. It is that object's own: another permanent with the same ability is another permission, and one
/// that left and came back is a new object (CR 400.7). And it is that ability's own ("each one has a different casting
/// permission that may be used once each turn", Assemble the Players's ruling; CR 113.2c): which of the object's abilities, every
/// entry of one printed ability together (`CardDef::one_ability`: The Holodeck's two zones), and which instance of it. A
/// permanent that used its own and became a copy of another has a permission nobody has used, a new one with each copy
/// effect (Lazav, the Multifarious's ruling); its own, once it is itself again, is the one it used. Who controls it does not
/// matter (CR 602.5b, of an activated ability).
pub fn permission_used_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    let Some(asked) = asker.instance else {
        debug_assert!(false, "a permission or an alternative cost is asked as the ability it is");
        return false;
    };
    let history = q.history();
    history.this_turn().iter().any(|r| {
        let by = match r.event {
            Event::Cast(c) => c.by,
            Event::LandPlayed { granted_by, .. } => granted_by,
            Event::PaidAlternative { by, .. } => by,
            _ => return false,
        };
        by.object == asker.source
            && by.ability.card == asked.ability.card
            && q.card(asked.ability.card).one_ability(by.ability, asked.ability)
            && history.instance_of(r) == asked.acquisition
    })
}

/// The permanents `source` dealt damage to (CR 120.3) in the records from index `since` on (`history().head()` noted before
/// the damage), each once, in the order dealt: read from the damage events, so damage that was prevented names none and a
/// redirection (CR 614.9, Ancient Adamantoise) names the permanent the damage was dealt to, not the one aimed at. Anger of
/// the Gods, Redcap Melee, The Black Arrow and Torch the Tower print "dealt damage this way" about them.
pub fn permanents_dealt_damage_by(history: History, source: ObjectId, since: usize) -> Vec<ObjectId> {
    let mut dealt: Vec<ObjectId> = Vec::new();
    for r in &history.all()[since..] {
        if let Event::Damage { source: s, target: Target::Object(id), amount, .. } = r.event {
            if s == source && amount > 0 && !dealt.contains(&id) {
                dealt.push(id);
            }
        }
    }
    dealt
}

/// The players `source` dealt damage to (CR 120.3) in the records from index `since` on (`history().head()` noted before the
/// damage), each once, in the order dealt: read from the damage events, so damage that was prevented names none and a
/// redirection (CR 614.9) names the player the damage was dealt to, not the one aimed at. Screaming Nemesis and Sonic Shrieker
/// print "if a player is dealt damage this way" about them.
pub fn players_dealt_damage_by(history: History, source: ObjectId, since: usize) -> Vec<PlayerId> {
    let mut dealt: Vec<PlayerId> = Vec::new();
    for r in &history.all()[since..] {
        if let Event::Damage { source: s, target: Target::Player(p), amount, .. } = r.event {
            if s == source && amount > 0 && !dealt.contains(&p) {
                dealt.push(p);
            }
        }
    }
    dealt
}

/// "If you cast this spell during your main phase" (CR 505.1, 601.2i): a `CardDef::cast_fact`, 1 if the spell's caster was
/// the active player in a precombat or postcombat main phase as it became cast, else 0. Read with
/// `you_cast_it_and_the_fact_held`, which also asks that "you" cast it. Tail Swipe, Return to Dust and Unbreakable Formation
/// print it.
pub fn cast_during_your_main_phase(q: &dyn Query, me: &Asker) -> u32 {
    let turn = q.state().turn;
    (turn.active == me.controller && turn.step().is_main()) as u32
}

/// "If you controlled a [subtype] as you cast this spell" (CR 601.2i) as a `CardDef::cast_fact`, `SUBTYPE` a `Subtype` as `u16`
/// (`lands::sub`): 1 if its caster controlled a permanent with that subtype as it became cast, else 0, asked once and kept in
/// the cast record, read with `you_cast_it_and_the_fact_held`: one lost since still counts and one gained since does not, and
/// a copy, which was not cast (CR 707.10), never has it. The subtype is read through the words of the spell's text (CR
/// 612.2) and as the layers have it (a changeling is every creature type, CR 702.73a); an opponent's does not count.
/// Faerie Fencing (Faerie) and Steer Clear (Mount) print it.
pub fn controlled_a_as_cast<const SUBTYPE: u16>(q: &dyn Query, me: &Asker) -> u32 {
    let word = crate::lands::word(q, me.source, SUBTYPE);
    q.permanents_of(me.controller).into_iter().any(|id| q.chars(id).has_subtype(word)) as u32
}

/// "Attacked with N creatures this turn" (CR 508.1): how many different creatures were declared as attackers this turn by
/// `player`, who declares them only on their own turn (CR 506.2, 508.1a), so any other player has attacked with none - an
/// ability's controller need not be the active player when a copy of it is controlled by another (CR 707.10). A creature
/// that attacked in two combats counts once, one put onto the battlefield attacking was never declared, and the creature
/// need not still be on the battlefield or under anyone's control. Windbrisk Heights, Wedding Announcement and Chart a
/// Course (whether it is any) ask it.
pub fn creatures_attacked_with(q: &dyn Query, player: PlayerId) -> usize {
    let mut seen: Vec<ObjectId> = Vec::new();
    for a in q.history().attacked_with(player) {
        if !seen.contains(&a.attacker) {
            seen.push(a.attacker);
        }
    }
    seen.len()
}

/// "If you didn't attack with a creature this turn" (CR 508.1, 603.4) as an intervening "if" (`AbilityDef::condition`): no
/// creature was declared as an attacker this turn by the ability's controller (`creatures_attacked_with`). Curious
/// Obsession and See Red print it.
pub fn you_didnt_attack_with_a_creature(q: &dyn Query, me: &Asker) -> bool {
    creatures_attacked_with(q, me.controller) == 0
}

/// This combat's records (CR 506.1): those of this turn since its latest beginning of combat step began, so a second combat
/// phase in a turn (CR 500.8) has its own; empty before the turn's first combat. Melee's "each opponent you attacked this
/// combat" and Kytheon, Hero of Akros's "if Kytheon and at least two other creatures attacked this combat" ask it.
pub fn this_combat(q: &dyn Query) -> &[Record] {
    let turn = q.history().this_turn();
    match turn.iter().rposition(|r| matches!(r.event, Event::StepBegan { step: Step::BeginCombat })) {
        Some(began) => &turn[began..],
        None => &[],
    }
}

/// Whether `object` was declared as an attacker in this combat phase (CR 508.1, 506.1): an `Event::Attacks` of it among
/// `this_combat`'s records, whether or not it is still attacking or on the battlefield; a creature put onto the battlefield
/// attacking was never declared (CR 508.4). Total War's "creatures that player controls that didn't attack" and Tolsimir,
/// Midnight's Light's "if Tolsimir attacked this combat" ask it.
pub fn attacked_this_combat(q: &dyn Query, object: ObjectId) -> bool {
    this_combat(q).iter().any(|r| matches!(r.event, Event::Attacks { attacker, .. } if attacker == object))
}

/// "If it's the first combat phase of the turn" (CR 603.4, 500.8) as an intervening "if" (`AbilityDef::condition`): the turn's
/// beginning of combat steps are in its history, and the first combat phase is the only one of them so far. It is asked as the
/// ability triggers and again as it resolves. Raph & Leo, Sibling Rivals and Genji Glove print it.
pub fn first_combat_phase_of_the_turn(q: &dyn Query, _: &Asker) -> bool {
    q.history().this_turn().iter().filter(|r| matches!(r.event, Event::StepBegan { step: Step::BeginCombat })).count() == 1
}

/// `cards_left_graveyard_this_turn` as a condition of the ability's controller: a triggered ability's intervening "if a card
/// left your graveyard this turn" (CR 603.4). Gau, Feral Youth and Primary Research print it.
pub fn a_card_left_your_graveyard_this_turn(q: &dyn Query, asker: &Asker) -> bool {
    cards_left_graveyard_this_turn(q, asker.controller) > 0
}

/// Where the activation of the stack item `serial` ended, its `AbilityActivated` record, and whether `serial` is a copy of
/// it (CR 707.10: a copy is not activated, and is followed to the activation it copies). Its `{T}` names it: paying that
/// cost is recorded with the item's serial (`Event::AbilityCostObjectPaid`), among the costs paid after every mana
/// ability activated to pay them (CR 601.2g-h by way of 602.2b), and the first activation recorded after it is its own.
fn activation_of(records: &[Record], before: usize, mut serial: u32) -> Option<(usize, bool)> {
    let mut copy = false;
    loop {
        let paid = records[..before].iter().rposition(|r| matches!(r.event, Event::AbilityCostObjectPaid { serial: s, .. } if s == serial));
        if let Some(at) = paid {
            let end = (at..before).find(|&i| matches!(records[i].event, Event::AbilityActivated { .. }))?;
            return Some((end, copy));
        }
        serial = records[..before].iter().rev().find_map(|r| match r.event {
            Event::AbilityCopied { copy, original } if copy == serial => Some(original),
            _ => None,
        })?;
        copy = true;
    }
}

/// "The type and amount of mana spent to pay this activation cost" (CR 106.1b, 601.2h by way of 602.2b), for the activation
/// whose `AbilityActivated` record is at `end`: every mana spent on an ability of `source` as that activation was paid -
/// after the last mana ability activated for it, each recorded as activated once paid for, and after anything that resolved
/// before it (a payment as an ability of the same source resolved). What X was does not matter, only the mana spent (the
/// ruling on Ice Cauldron: {C}{C}{R}{R} for an X of 6 reduced to 4).
fn mana_spent_on(records: &[Record], end: usize, source: ObjectId) -> ManaPool {
    let mut spent = ManaPool::default();
    for (m, n, _) in mana_units_spent_on(records, end, source) {
        spent.0[m as usize] += n;
    }
    spent
}

/// `mana_spent_on`, each part by type and by whether it came from a snow source (CR 107.4h; each `Event::ManaSpent` is all
/// snow mana or none): how much of each, a type that none was spent of included at 0.
fn mana_units_spent_on(records: &[Record], end: usize, source: ObjectId) -> Vec<(Mana, u32, bool)> {
    let mut spent = Vec::new();
    for r in records[..end].iter().rev() {
        match r.event {
            Event::ManaSpent { on, cast: false, mana, kinds, .. } if on == source => {
                spent.extend(Mana::ALL.map(|m| (m, mana.get(m), kinds.has(SourceKind::Snow))));
            }
            Event::AbilityActivated { .. } | Event::Resolved { .. } => break,
            _ => {}
        }
    }
    spent
}

/// "The mana you spent on {X}" of an activated ability of `source` whose activation is the `AbilityActivated` record at `end`
/// of `q.history().all()` (CR 601.2h by way of 602.2b): the mana spent to pay that activation, as `mana_spent_on` finds it
/// (Ice Cauldron's note), each part by type and from a snow source or not, for `Query::mana_could_pay`. Which activation it
/// is, and how much of it was X's, the asking card says. Illusionary Mask asks it; Ice Cauldron reads the same walk.
pub fn mana_spent_activating(q: &dyn Query, end: usize, source: ObjectId) -> Vec<(Mana, u32, bool)> {
    mana_units_spent_on(q.history().all(), end, source)
}

/// "This artifact's last noted type [and amount] of mana" (CR 607.2e), asked by the ability linked to `by`: the mana spent
/// to pay the activation of the noting ability, the `notes`th of the card, as it last resolved - the latest of its
/// resolutions (`Event::Resolved`) that was an instance linked to the asking ability (of the same text, acquired the same
/// way, CR 607.5), whichever of several activations on the stack it was, one countered leaving no record (the note is made
/// as the ability resolves). A copy of it noted nothing spent (CR 707.10: a copy's cost was not paid). None noted, nothing.
/// The noting ability's cost has {T}, which names its activation (`activation_of`). Ice Cauldron and Jeweled Amulet print it.
pub fn last_noted_mana(q: &dyn Query, by: Linked, notes: u8) -> ManaPool {
    let history = q.history();
    let records = history.all();
    // An instance the object acquired another way is another linked pair (Experiment Kraj with two animated Cauldrons'): its
    // activation says how it was had (`History::instance_of`).
    let linked = |&(end, _): &(usize, bool)| history.instance_of(&records[end]).acquired == by.acquired;
    let last = records.iter().enumerate().rev().find_map(|(at, r)| match r.event {
        Event::Resolved { source, ability, serial } if source == by.object && ability.index == notes && q.linked_card(ability.card) == by.text => {
            activation_of(records, at, serial).filter(linked)
        }
        _ => None,
    });
    match last {
        Some((end, false)) => mana_spent_on(records, end, by.object),
        Some((_, true)) | None => ManaPool::default(),
    }
}

/// "A creature card was put into [a/your] graveyard from anywhere this turn" (CR 400.7): the creature cards, counted once each,
/// that a move into a graveyard this turn made, whether or not they are still there, destroyed, sacrificed, discarded, milled,
/// countered or put there by any other way, from any zone. With `owner`, only that player's graveyard. A token is not a card
/// (CR 111.7): the object that arrived, which for a merged permanent with a token on top is each of its card components still
/// (CR 731.3). Case of the Gorgon's Kiss ("three or more ... into graveyards", any player's) and Macabre Reconstruction ("into your
/// graveyard") print it.
pub fn creature_cards_put_into_graveyards_this_turn(q: &dyn Query, owner: Option<PlayerId>) -> usize {
    q.history()
        .select(EventQuery::kind(EventMask::ZONE_CHANGE).to(ZoneKind::Graveyard).this_turn())
        .filter(|r| {
            matches!(r.event, Event::ZoneChange { new, to, .. }
                if owner.is_none_or(|p| to == Zone::graveyard(p)) && !q.obj(new).token && q.chars(new).is(CardType::Creature))
        })
        .count()
}
