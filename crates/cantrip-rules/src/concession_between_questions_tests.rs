//! A player conceding at a question that a run of the game's own procedures asks after another (CR 104.3a): what the questions
//! asked so far were worked out from has changed with what left the game (CR 800.4a), so what the procedure does next is worked
//! out again - a check of state-based actions and any other event that asks before it happens (`Cx::one_event`), a trigger's targets
//! and modes, a step's untaps, skips and mana, and how combat damage is divided. Over test cards, in games of three and four.

use crate::{Cx, Game, Setup};
use cantrip_api::*;
use cantrip_state::{Attacker, Block, Frame, FrameKind, PendingTrigger, Span};

const P1: PlayerId = PlayerId(0);
const P2: PlayerId = PlayerId(1);
const P3: PlayerId = PlayerId(2);
const P4: PlayerId = PlayerId(3);

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}
fn never(_: &dyn Query, _: ObjectId, _: &Event) -> Option<Fired> {
    None
}

static BEAR: CardDef =
    CardDef { name: "Between Test Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(9), ..CardDef::BLANK };
static LINKED: CardDef = CardDef { name: "Between Test Lifelinker", keywords: Keywords::of(&[Keyword::Lifelink]), ..BEAR };
static LEGEND: CardDef =
    CardDef { name: "Between Test Legend", supertypes: Supertypes { basic: false, legendary: true, snow: false, world: false }, ..BEAR };
static SIEGE: CardDef = CardDef {
    name: "Between Test Siege",
    types: TypeSet::of(&[CardType::Battle]),
    subtypes: SubtypeSet::of(&[Subtype::Siege]),
    defense: Some(5),
    ..CardDef::BLANK
};
static STONE: CardDef = CardDef { name: "Between Test Stone", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
/// "All creatures get -9/-9."
static WITHER: CardDef = CardDef {
    name: "Between Test Wither",
    statics: &[static_ability(Layer::PtModify, |_, _, _, c| c.is(CardType::Creature), |_, _, c| c.toughness = c.toughness.map(|t| t - 9), "")],
    ..STONE
};
/// "You can't lose the game."
static ANGEL: CardDef = CardDef { name: "Between Test Angel", loss_rules: &[cantrip_mechanics::statics::you_cant_lose_the_game], ..STONE };

static CHOOSE_ONE: ModalDef = modes(&[
    mode(nothing, "Target creature.").targets(&[cantrip_mechanics::targets::CREATURE]),
    mode(nothing, "Nothing."),
    mode(nothing, "Nothing else."),
]);
/// A modal trigger, one whose subject chooses its target, and one that divides what it does.
static ECHO: CardDef = CardDef {
    name: "Between Test Echo",
    abilities: &[
        modal_triggered(when(EventMask::LIFE_CHANGE, never), &CHOOSE_ONE, "Whenever ..., choose one."),
        triggered(when(EventMask::LIFE_CHANGE, never), nothing, "Whenever ..., that player chooses target creature and target creature.")
            .targets(&[cantrip_mechanics::targets::CREATURE, cantrip_mechanics::targets::CREATURE])
            .subject_chooses_targets(),
        triggered(when(EventMask::LIFE_CHANGE, never), nothing, "Whenever ..., divide 2 among one or two target creatures.")
            .targets(&[cantrip_mechanics::targets::CREATURE.between(1, 2)])
            .divide(Divide { total: 2, reads: None }),
    ],
    ..STONE
};

fn becomes_red(_: &dyn Query, me: &Asker, player: PlayerId) -> Option<Mana> {
    (player == me.controller).then_some(Mana::R)
}
fn becomes_green(_: &dyn Query, me: &Asker, player: PlayerId) -> Option<Mana> {
    (player == me.controller).then_some(Mana::G)
}
static RED: CardDef = CardDef { name: "Between Test Red", mana_lost_becomes: &[becomes_red], ..STONE };
static GREEN: CardDef = CardDef { name: "Between Test Green", mana_lost_becomes: &[becomes_green], ..STONE };

const SKIP: Question = Question::new("BetweenSkip", "skip it?", "", "Skip it", "Don't").no_default();
/// "If you would begin your draw step, you may skip that step instead."
static FAST: CardDef = CardDef { name: "Between Test Fast", step_begin: &[StepBeginRule { on_skip: |_, _| Ok(()), question: &SKIP }], ..STONE };
/// "If you would begin your turn, skip that turn instead. If you do, you gain 1 life", and one that gives 2.
static VAULT: CardDef = CardDef {
    name: "Between Test Vault",
    turn_begin: &[TurnBeginRule {
        applies: |_, me, turn| turn.player == me.controller,
        on_skip: Some(|g, me| {
            g.gain_life(me.controller, 1);
            Ok(())
        }),
        question: None,
        hint: "skip it",
    }],
    ..STONE
};
/// "You may choose not to untap this during your untap step."
static SHACKLE: CardDef = CardDef { name: "Between Test Shackle", may_not_untap: true, ..STONE };
/// "Creatures don't untap during their controllers' untap steps."
static FROST: CardDef = CardDef { name: "Between Test Frost", untap_bans: &[|q, _, id| q.chars(id).is(CardType::Creature)], ..STONE };
fn becomes_tapped(_: &dyn Query, _: &Asker, creature: ObjectId, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::Tap(t) if t.permanent == creature)
}
fn assigns_damage(_: &dyn Query, _: &Asker, creature: ObjectId, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::CombatDamageAssignment(a) if a.creature == creature)
}
/// Lasting effects that watch for a creature becoming tapped, two of them, and for it assigning combat damage, two more.
static TWICE: CardDef = CardDef {
    name: "Between Test Twice",
    granted_replacements: &[
        granted_replacement(ReplacementKind::Tap, becomes_tapped, |_, _, _, _| {}, "first"),
        granted_replacement(ReplacementKind::Tap, becomes_tapped, |_, _, _, _| {}, "second"),
        granted_replacement(ReplacementKind::CombatDamageAssignment, assigns_damage, |_, _, _, _| {}, "first"),
        granted_replacement(ReplacementKind::CombatDamageAssignment, assigns_damage, |_, _, _, _| {}, "second"),
    ],
    ..STONE
};
/// "Between Test Bears have indestructible."
static SHIELD: CardDef = CardDef {
    name: "Between Test Shield",
    statics: &[static_ability(Layer::Ability, |_, _, _, c| c.name == BEAR.name, |_, _, c| c.keywords = c.keywords.with(Keyword::Indestructible), "")],
    ..STONE
};
static SHOCK: CardDef = CardDef {
    name: "Between Test Shock",
    types: TypeSet::of(&[CardType::Land]),
    has_cost: false,
    enters: Some(cantrip_mechanics::mana::enters_tapped_unless_pay_two_life),
    ..CardDef::BLANK
};
fn loses_life(_: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::LifeChange(l) if l.amount < 0)
}
/// Two effects that would replace a loss of life, and leave it as it is.
static LOSSES: CardDef = CardDef {
    name: "Between Test Losses",
    replacements: &[
        replacement(ReplacementKind::LifeChange, loses_life, |_, _, _| {}, "first"),
        replacement(ReplacementKind::LifeChange, loses_life, |_, _, _| {}, "second"),
    ],
    ..STONE
};
fn lands_enter(g: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    let lands: Vec<(ObjectId, PlayerId)> =
        [P1, P2].into_iter().flat_map(|p| g.state().zone(Zone::graveyard(p)).iter().map(move |&land| (land, p)).collect::<Vec<_>>()).collect();
    g.put_all_onto_battlefield(&lands)?;
    Ok(())
}
fn gains_unless_paid(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if !g.may_pay(g.item_asker(item, P1), item.object, cantrip_api::life(2), &BLOCK)? {
        g.gain_life(item.controller, 1);
    }
    Ok(())
}
/// The state of "When your opponent controls a creature with power 2, ...".
fn their_power_of_two(q: &dyn Query, _: &Asker) -> bool {
    q.state().battlefield().iter().any(|&id| q.controller(id) == P2 && q.chars(id).power == Some(2))
}
static WATCH: CardDef = CardDef { name: "Between Test Watch", abilities: &[state_triggered(their_power_of_two, nothing, "When ..., ...")], ..STONE };
fn asks_then_pumps(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.ask(P2, RequestKind::May { source: item.object, purpose: Purpose::Ask(&BLOCK) })?;
    if let Some(&creature) = g.state().battlefield().iter().find(|&&id| g.chars(id).is(CardType::Creature)) {
        g.add_effect(item.object, creature, EffectKind::Pump(1, 0), Duration::EndOfTurn);
    }
    Ok(())
}
static EFFECTS: CardDef = CardDef {
    name: "Between Test Effects",
    abilities: &[
        triggered(when(EventMask::LIFE_CHANGE, never), lands_enter, "Whenever ..., return all lands to the battlefield."),
        triggered(when(EventMask::LIFE_CHANGE, never), gains_unless_paid, "Whenever ..., you gain 1 life unless that player pays 2 life."),
        triggered(when(EventMask::LIFE_CHANGE, never), asks_then_pumps, "Whenever ..., an opponent may .... A creature gets +1/+0 until end of turn."),
    ],
    ..STONE
};
/// "No more than one creature can block each combat."
static CAVERNS: CardDef = CardDef {
    name: "Between Test Caverns",
    combat_groups: &[CombatGroupRule { role: CombatRole::Blocker, about: None, at_least: 0, at_most: 1 }],
    ..STONE
};
const BLOCK: Question = Question::new("BetweenBlock", "block?", "", "Block", "Don't").no_default();
/// "This turn, instead of declaring blockers, each defending player chooses yes or no, twice. Each creature they control blocks
/// the first creature attacking them if able": blocks named once the questions are answered, as Camouflage names its piles'.
static PROCEDURE: CardDef = CardDef {
    name: "Between Test Procedure",
    blockers_instead: &[BlockersInstead {
        text: "",
        blocks: |g, me, over| {
            for _ in 0..2 {
                g.ask(over.defender, RequestKind::May { source: me.source, purpose: Purpose::Ask(&BLOCK) })?;
            }
            Ok(over.creatures.iter().map(|&(c, _)| (c, over.attackers[0])).collect())
        },
    }],
    ..STONE
};

/// A game of `players` on P1's turn 5, nothing under way.
fn game(players: usize) -> Game {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([
        &BEAR, &LINKED, &LEGEND, &SIEGE, &STONE, &ANGEL, &ECHO, &RED, &GREEN, &FAST, &VAULT, &WITHER, &SHACKLE, &FROST, &CAVERNS, &PROCEDURE, &TWICE, &SHIELD,
        &SHOCK, &LOSSES, &EFFECTS, &WATCH,
    ])));
    let mut g = Game::new(table, &Setup { decks: vec![vec![table.id_of(&STONE); 20]; players], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.number = 5;
        t.active = P1;
        t.priority = P1;
        t.set_step(Step::PrecombatMain);
        t.began = true;
    });
    g
}

fn cx(g: &mut Game) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// A run in which P1 has conceded at its first question, or as the first event it works out whole was (`Frame::leave_at`).
fn leaving(g: &mut Game) -> Cx<'_> {
    settle(g);
    let frame = g.state.agenda.len() - 1;
    g.state.update_frame(frame, |f| f.conceded.push((0, 0, P1)));
    Cx { frame, ..cx(g) }
}

fn put(g: &mut Game, def: &'static CardDef, owner: PlayerId, controller: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), owner, Zone::BATTLEFIELD));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(Zone::BATTLEFIELD, id);
    if owner != controller {
        g.state.effect_push(ContinuousEffect { source: id, controller, timestamp, affected: id, kind: EffectKind::Control(controller), duration: Duration::Indefinite, words: Words::NONE });
        g.state.update_obj(id, |o| o.controller = controller);
    }
    g.state.see_statics();
    id
}

/// Runs the game to the question `player` is asked.
fn asks(g: &mut Game, player: PlayerId) -> RequestKind {
    g.run();
    let r = g.pending().cloned().expect("a question");
    assert_eq!(r.player, player, "{:?}", r.kind);
    r.kind
}

fn answer(g: &mut Game, answer: Answer) {
    let r = g.pending().cloned().expect("a question");
    g.answer(r.id, r.player, answer).unwrap();
}

/// What is asked once `player` has conceded.
fn after_concession(g: &mut Game, player: PlayerId) -> (PlayerId, RequestKind) {
    g.concede(player);
    g.run();
    let r = g.pending().cloned().expect("a question");
    (r.player, r.kind)
}

fn settle(g: &mut Game) {
    g.state.frame_push(Frame::new(FrameKind::Settle));
}

fn begin(g: &mut Game, step: Step) {
    g.state.update_turn(|t| {
        t.set_step(step);
        t.began = false;
    });
    g.state.frame_push(Frame::new(FrameKind::BeginStep));
}

fn why_lost(g: &Game, player: PlayerId) -> Option<LossReason> {
    g.log.iter().find_map(|r| match r.event {
        Event::GameLost { player: p, reason, .. } if p == player => Some(reason),
        _ => None,
    })
}

/// CR 704.3, 800.4a: P1 and P2 are asked who protects a Siege of theirs (CR 704.5x) in a check that would put every creature into a
/// graveyard, by a permanent of P4's. P4 concedes as P2 is asked: the check, judged again without it and asked again from its start,
/// puts none there.
#[test]
fn a_check_is_judged_again_without_what_left_as_a_protector_was_chosen() {
    let mut g = game(4);
    let bear = put(&mut g, &BEAR, P3, P3);
    put(&mut g, &WITHER, P4, P4);
    for p in [P1, P2] {
        let siege = put(&mut g, &SIEGE, p, p);
        g.state.update_obj(siege, |o| o.marks.protector = Some(p));
        crate::counters::put(&mut cx(&mut g), siege, CounterKind::Defense, 5, p, crate::counters::How::Effect);
    }
    settle(&mut g);
    asks(&mut g, P1);
    answer(&mut g, Answer::Player(P3));
    asks(&mut g, P2);
    let (asked, _) = after_concession(&mut g, P4);
    assert_eq!(asked, P1);
    answer(&mut g, Answer::Player(P3));
    asks(&mut g, P2);
    answer(&mut g, Answer::Player(P3));
    g.run();
    assert!(g.state.battlefield().contains(&bear), "a creature died of what had left");
}

/// CR 704.5b: a player who drew from an empty library and can't lose has done so only since the last check: P2's Angel leaves
/// with P2, who concedes at a question of that very check, so P3, who controls it, loses.
#[test]
fn what_a_check_was_to_see_is_still_there_when_it_begins_again() {
    let mut g = game(4);
    g.state.commander = true;
    put(&mut g, &ANGEL, P2, P3);
    for p in [P1, P4] {
        let id = g.state.push_obj(Obj::new(g.cards.id_of(&BEAR), p, Zone::graveyard(p)));
        g.state.zone_push(Zone::graveyard(p), id);
        g.state.update_obj(id, |o| {
            o.commander = true;
            o.commander_return_pending = true;
        });
    }
    g.state.update_player(P3, |p| p.drew_from_empty = true);
    settle(&mut g);
    asks(&mut g, P1);
    answer(&mut g, Answer::No);
    asks(&mut g, P4);
    // P1 is asked again, the check being judged anew.
    assert_eq!(after_concession(&mut g, P2).0, P1);
    answer(&mut g, Answer::No);
    asks(&mut g, P4);
    answer(&mut g, Answer::No);
    g.run();
    assert_eq!(why_lost(&g, P3), Some(LossReason::EmptyLibrary));
}

/// Two triggers of `index` of an Echo of P1's about `subject`, going on the stack in the order P1 says: the run's first question.
fn two_triggers(g: &mut Game, index: u8, subject: Target) {
    let echo = put(g, &ECHO, P1, P1);
    for _ in 0..2 {
        g.state.trigger_push(PendingTrigger {
            chosen: None,
            cause: None,
            event_amount: None,
            source: echo,
            ability: AbilityRef { card: g.cards.id_of(&ECHO), index },
            controller: P1,
            subject,
            data: [0; 2],
            members: Span::default(),
            count: None,
            since: None,
            acquired: Acquired::OWN,
            instance: Acquired::OWN,
            words: None,
        });
    }
    settle(g);
    asks(g, P1);
    answer(g, Answer::Order(vec![0, 1]));
}

/// CR 603.3c, 700.2a: P2 concedes as P1 chooses a trigger's mode, and the only creature goes with them: the mode that targets a
/// creature can't be chosen.
#[test]
fn a_triggers_modes_are_those_with_a_target_left() {
    let mut g = game(3);
    put(&mut g, &BEAR, P2, P2);
    two_triggers(&mut g, 0, Target::None);
    let RequestKind::ChooseModes { eligible, .. } = asks(&mut g, P1) else { panic!("no modes asked") };
    assert_eq!(eligible, [0, 1, 2]);
    let (asked, kind) = after_concession(&mut g, P2);
    let RequestKind::ChooseModes { eligible, .. } = kind else { panic!("{kind:?}") };
    assert_eq!((asked, eligible), (P1, vec![1, 2]));
}

/// CR 603.3d, 800.4a: P2 concedes as P1 divides what a trigger does, and the only creature goes with them: the trigger, with no
/// target, is removed from the stack.
#[test]
fn a_divided_trigger_with_no_target_left_is_not_put_on_the_stack() {
    let mut g = game(3);
    put(&mut g, &BEAR, P2, P2);
    put(&mut g, &BEAR, P2, P2);
    two_triggers(&mut g, 2, Target::None);
    assert!(matches!(asks(&mut g, P1), RequestKind::ChooseDividedTargets { .. }));
    let (_, kind) = after_concession(&mut g, P2);
    assert!(matches!(kind, RequestKind::Priority { .. }), "{kind:?}");
    assert!(g.state.stack.is_empty(), "a trigger with no target is on the stack");
}

/// CR 800.4d: P1 concedes as P2 chooses the second target of a trigger of P1's: it is not put on the stack, and nobody is asked of
/// it.
#[test]
fn a_trigger_whose_controller_left_is_asked_about_no_more() {
    let mut g = game(3);
    let bears = [put(&mut g, &BEAR, P3, P3), put(&mut g, &BEAR, P3, P3)];
    two_triggers(&mut g, 1, Target::Player(P2));
    assert!(matches!(asks(&mut g, P2), RequestKind::ChooseTarget { .. }));
    answer(&mut g, Answer::Targets(vec![Target::Object(bears[0])]));
    assert!(matches!(asks(&mut g, P2), RequestKind::ChooseTarget { .. }));
    let (_, kind) = after_concession(&mut g, P1);
    assert!(!matches!(kind, RequestKind::ChooseTarget { .. } | RequestKind::ChoosePlayer { .. }), "{kind:?}");
    assert!(g.state.stack.is_empty());
}

/// CR 800.4g: P2 concedes as they choose a trigger's target: P1, who controls it, picks who chooses instead. P3 concedes as P1
/// does: who may be picked, and what may be targeted, is without them.
#[test]
fn who_chooses_a_triggers_target_is_picked_by_its_controller() {
    let mut g = game(4);
    let theirs = put(&mut g, &BEAR, P3, P3);
    let (first, second) = (put(&mut g, &BEAR, P4, P4), put(&mut g, &BEAR, P1, P1));
    two_triggers(&mut g, 1, Target::Player(P2));
    let RequestKind::ChooseTarget { candidates, .. } = asks(&mut g, P2) else { panic!("no target asked") };
    assert_eq!(candidates, [theirs, first, second].map(Target::Object));
    let (asked, kind) = after_concession(&mut g, P2);
    let RequestKind::ChoosePlayer { candidates, .. } = kind else { panic!("{kind:?}") };
    assert_eq!((asked, candidates), (P1, vec![P3, P4]));
    let (asked, kind) = after_concession(&mut g, P3);
    let RequestKind::ChooseTarget { candidates, .. } = kind else { panic!("{kind:?}") };
    assert_eq!((asked, candidates), (P4, vec![Target::Object(first), Target::Object(second)]));
}

/// CR 800.4g: P3 concedes as P1 picks who chooses a trigger's second target for P2, who has left: P4 is the one player left to
/// choose it, and P1 is asked no more.
#[test]
fn the_one_player_left_chooses_a_triggers_target() {
    let mut g = game(4);
    let bear = put(&mut g, &BEAR, P4, P4);
    put(&mut g, &BEAR, P1, P1);
    two_triggers(&mut g, 1, Target::Player(P2));
    asks(&mut g, P2);
    g.concede(P2);
    assert!(matches!(asks(&mut g, P1), RequestKind::ChoosePlayer { .. }));
    answer(&mut g, Answer::Player(P4));
    assert!(matches!(asks(&mut g, P4), RequestKind::ChooseTarget { .. }));
    answer(&mut g, Answer::Targets(vec![Target::Object(bear)]));
    assert!(matches!(asks(&mut g, P1), RequestKind::ChoosePlayer { .. }));
    let (asked, kind) = after_concession(&mut g, P3);
    assert!(asked == P4 && matches!(kind, RequestKind::ChooseTarget { .. }), "{kind:?}");
}

/// CR 500.5, 616.1: P1 has had their mana become red, by P2's permanent they control, when P2 concedes as P3 is asked the same:
/// the red has gone with it, and P1's mana becomes green by what is left.
#[test]
fn mana_becomes_nothing_a_departed_permanent_would_make_it() {
    let mut g = game(4);
    for p in [P1, P3] {
        put(&mut g, &RED, P2, p);
        put(&mut g, &GREEN, p, p);
        let source = put(&mut g, &STONE, p, p);
        g.state.add_mana(p, Mana::U, 3, source, None, ManaLasts::Step, false);
    }
    g.state.frame_push(Frame::new(FrameKind::EmptyMana));
    let RequestKind::ChooseReplacement { sources, .. } = asks(&mut g, P1) else { panic!("nothing asked") };
    let red = sources.iter().position(|&s| g.state.obj(s).card == g.cards.id_of(&RED)).unwrap();
    answer(&mut g, Answer::Index(red as u8));
    assert!(matches!(asks(&mut g, P3), RequestKind::ChooseReplacement { .. }));
    let (_, kind) = after_concession(&mut g, P2);
    assert!(!matches!(kind, RequestKind::ChooseReplacement { .. }), "{kind:?}");
    for p in [P1, P3] {
        let pool = g.state.player(p).pool;
        assert_eq!((pool.get(Mana::R), pool.get(Mana::G)), (0, 3), "{p:?}");
    }
}

/// CR 614.10: P2 concedes as P1 is asked whether P2's permanent, which P1 controls, skips P1's draw step: it is gone, and skips
/// nothing.
#[test]
fn a_departed_permanent_skips_no_draw_step() {
    let mut g = game(3);
    let mine = put(&mut g, &FAST, P1, P1);
    let theirs = put(&mut g, &FAST, P2, P1);
    begin(&mut g, Step::Draw);
    assert!(matches!(asks(&mut g, P1), RequestKind::May { source, .. } if source == mine));
    answer(&mut g, Answer::No);
    assert!(matches!(asks(&mut g, P1), RequestKind::May { source, .. } if source == theirs));
    let (_, kind) = after_concession(&mut g, P2);
    assert!(matches!(kind, RequestKind::Priority { .. }), "{kind:?}");
    assert_eq!(g.state.turn.step(), Step::Draw);
}

/// CR 614.10, 616.1: P2 concedes as P1 chooses which of two effects skips their turn, and P2's goes with them: the one left does,
/// nothing asked.
#[test]
fn a_turn_is_skipped_by_the_one_effect_left() {
    let mut g = game(3);
    put(&mut g, &VAULT, P2, P1);
    put(&mut g, &VAULT, P1, P1);
    begin(&mut g, Step::Untap);
    assert!(matches!(asks(&mut g, P1), RequestKind::ChooseReplacement { turn: true, .. }));
    let (asked, kind) = after_concession(&mut g, P2);
    assert!(!matches!(kind, RequestKind::ChooseReplacement { .. }), "{kind:?}");
    assert_eq!((asked, g.state.player(P1).life), (P3, 21));
}

/// CR 502.3: P2 concedes as P1 is asked the second of what they may leave tapped, and what kept P1's creature from untapping
/// goes with them: it untaps. Nothing has untapped yet, so P1 is asked of each again (CR 502.3).
#[test]
fn what_untaps_is_worked_out_without_what_left() {
    let mut g = game(3);
    let frost = put(&mut g, &FROST, P2, P2);
    let bear = put(&mut g, &BEAR, P1, P1);
    let shackles = [put(&mut g, &SHACKLE, P1, P1), put(&mut g, &SHACKLE, P1, P1)];
    for id in [bear, shackles[0], shackles[1]] {
        g.state.update_obj(id, |o| o.tapped = true);
    }
    begin(&mut g, Step::Untap);
    assert!(matches!(asks(&mut g, P1), RequestKind::May { source, .. } if source == shackles[0]));
    answer(&mut g, Answer::No);
    assert!(matches!(asks(&mut g, P1), RequestKind::May { source, .. } if source == shackles[1]));
    let (asked, kind) = after_concession(&mut g, P2);
    assert!(matches!(kind, RequestKind::May { source, .. } if source == shackles[0]), "{kind:?}");
    assert!(asked == P1 && !g.state.battlefield().contains(&frost));
    answer(&mut g, Answer::No);
    assert!(matches!(asks(&mut g, P1), RequestKind::May { source, .. } if source == shackles[1]));
    answer(&mut g, Answer::Yes);
    g.run();
    assert_eq!([bear, shackles[0], shackles[1]].map(|id| g.state.obj(id).tapped), [false, true, false]);
}

/// CR 616.1, 800.4a: two effects would replace P3's creature becoming tapped, and P1, who controls it, concedes as they are to choose
/// which applies: it is P3's by then, and P3 chooses. For a creature assigning combat damage the same.
#[test]
fn the_player_who_controls_a_creature_now_picks_what_replaces_its_tapping() {
    for kind in [ReplacementKind::Tap, ReplacementKind::CombatDamageAssignment] {
        let mut g = game(3);
        let bear = put(&mut g, &BEAR, P3, P3);
        let source = put(&mut g, &TWICE, P2, P2);
        cantrip_api::Game::add_effect(&mut cx(&mut g), source, bear, EffectKind::Control(P1), Duration::Indefinite);
        for index in (0..4).filter(|&i| TWICE.granted_replacements[i as usize].kind == kind) {
            let timestamp = g.state.timestamp();
            let kind = EffectKind::Replacement { card: g.cards.id_of(&TWICE), index, to: Target::None, into: Target::None, value: 0 };
            g.state.effect_push(ContinuousEffect { source, controller: P2, timestamp, affected: bear, kind, duration: Duration::Indefinite, words: Words::NONE });
        }
        let mut cx = leaving(&mut g);
        if kind == ReplacementKind::Tap {
            crate::replace::tap(&mut cx, bear);
        } else {
            crate::replace::combat_damage_assignment(&mut cx, bear);
        }
        let asked = g.pending().expect("a question");
        assert!(matches!(asked.kind, RequestKind::ChooseReplacement { .. }), "{:?}", asked.kind);
        assert_eq!(asked.player, P3, "{kind:?}");
    }
}

/// CR 800.4a: P1 concedes as they are to choose which effect replaces a loss of life of theirs: they lose none, and nobody chooses.
#[test]
fn nobody_picks_what_replaces_the_life_a_departed_player_would_lose() {
    let mut g = game(3);
    put(&mut g, &LOSSES, P2, P2);
    cantrip_api::Game::lose_life(&mut leaving(&mut g), P1, 2);
    assert!(g.state.player(P1).lost && g.pending().is_none(), "{:?}", g.pending());
    assert!(!g.log.iter().any(|r| matches!(r.event, Event::LifeChange { .. })));
}

/// Paying a cost, or declining it.
fn pays(kind: ActionKind) -> Answer {
    Answer::Act(Action::of(&ActionOption::simple(kind)))
}

/// Ability `index` of an Effects of P3's, resolving.
fn resolve(g: &mut Game, index: u8) {
    let source = put(g, &EFFECTS, P3, P3);
    let item = crate::actions::stack_item(StackKind::Triggered, source, AbilityRef { card: g.cards.id_of(&EFFECTS), index }, P3, &[]);
    g.state.stack_push(item);
    let serial = g.state.stack.last().unwrap().serial;
    g.state.frame_push(Frame::new(FrameKind::Resolve { serial }));
}

/// CR 614.12, 800.4a: P1 has paid 2 life for a land when P3's, entering with it, is asked about and P2 concedes: nothing has entered
/// or been paid, and P1 is asked again. The history told by then says nothing of the life: what it says stands.
#[test]
fn what_was_paid_for_a_permanent_to_enter_is_not_told_before_it_does() {
    let mut g = game(4);
    for p in [P1, P2] {
        let id = g.state.push_obj(Obj::new(g.cards.id_of(&SHOCK), p, Zone::graveyard(p)));
        g.state.zone_push(Zone::graveyard(p), id);
    }
    resolve(&mut g, 0);
    asks(&mut g, P1);
    answer(&mut g, pays(ActionKind::PayCost));
    asks(&mut g, P2);
    assert_eq!(g.state.player(P1).life, 18);
    let kept = g.state.agenda.last().unwrap().log_kept as usize;
    let told = |g: &Game| g.log[..kept].iter().map(|r| format!("{:?}", r.event)).collect::<Vec<_>>();
    let before = told(&g);
    assert_eq!(after_concession(&mut g, P4).0, P1);
    answer(&mut g, pays(ActionKind::DeclineCost));
    asks(&mut g, P2);
    answer(&mut g, pays(ActionKind::DeclineCost));
    g.run();
    assert_eq!((g.state.player(P1).life, told(&g)), (20, before));
}

/// CR 118.12, 800.4f: P1 concedes as they choose which effect replaces the 2 life they pay: they have paid nothing, and what P3's
/// ability does unless they pay happens.
#[test]
fn a_player_who_concedes_as_the_life_they_pay_is_replaced_has_not_paid() {
    let mut g = game(3);
    put(&mut g, &LOSSES, P2, P2);
    resolve(&mut g, 1);
    asks(&mut g, P1);
    answer(&mut g, pays(ActionKind::PayCost));
    assert!(matches!(asks(&mut g, P1), RequestKind::ChooseReplacement { .. }));
    g.concede(P1);
    g.run();
    assert_eq!(g.state.player(P3).life, 21);
}

/// CR 603.8, 800.4a: P1 concedes as an ability resolves, and P2's creature, which P1 controlled, is P2's again before the ability gives
/// it +1/+0: P3's state trigger has seen P2 control a creature with power 2, and the verified game takes the two changes for two.
#[test]
fn a_state_trigger_sees_the_game_a_player_left_before_the_next_instruction() {
    let mut g = game(3);
    g.verify = true;
    let bear = put(&mut g, &BEAR, P2, P2);
    let watch = put(&mut g, &WATCH, P3, P3);
    cantrip_api::Game::add_effect(&mut cx(&mut g), watch, bear, EffectKind::Control(P1), Duration::Indefinite);
    resolve(&mut g, 2);
    asks(&mut g, P2);
    g.concede(P1);
    asks(&mut g, P2);
    answer(&mut g, Answer::No);
    g.run();
    assert_eq!(cx(&mut g).chars(bear).power, Some(3));
    assert!(g.state.stack.iter().any(|i| i.object == watch), "the state was not seen");
}

/// What an event of several things names is judged without P1, who concedes as it is worked out (CR 800.4a): a creature P1's permanent
/// kept from being destroyed is (CR 701.8b), one P1 controlled is not sacrificed by them (CR 701.21a), and a permanent they paid life
/// for is not paid for (CR 118.12).
#[test]
fn what_an_event_does_is_judged_without_the_player_who_concedes() {
    let there = |g: &Game, id: ObjectId| g.state.battlefield().contains(&id);

    let mut g = game(3);
    put(&mut g, &SHIELD, P1, P1);
    let bear = put(&mut g, &BEAR, P2, P2);
    crate::ops::destroy_together(&mut leaving(&mut g), &[bear], ZoneReason::Destroy);
    assert!(!there(&g, bear), "not destroyed, by what had left");

    for verb in 0..2 {
        let mut g = game(3);
        let bear = put(&mut g, &BEAR, P3, P3);
        let source = put(&mut g, &STONE, P2, P2);
        cantrip_api::Game::add_effect(&mut cx(&mut g), source, bear, EffectKind::Control(P1), Duration::Indefinite);
        let mut cx = leaving(&mut g);
        if verb == 0 {
            crate::ops::sacrifice(&mut cx, P1, &[bear]);
        } else {
            crate::ops::together(&mut cx, &[(None, Together::Sacrifice { player: P1, permanent: bear })]);
        }
        assert!(there(&g, bear), "sacrificed by a player who had left");
    }

    let mut g = game(3);
    let (land, source) = (put(&mut g, &SHOCK, P2, P2), put(&mut g, &STONE, P2, P2));
    crate::ops::pay_life_with_permanents(&mut leaving(&mut g), source, &[land], &[(P1, 1, land)]);
    assert!(!there(&g, land), "kept by a payment nobody made");
}

/// P1's `attackers` attack the players named, with the `blocks` made, as the combat damage step begins.
fn combat(g: &mut Game, attackers: &[(ObjectId, PlayerId)], blocks: &[(ObjectId, ObjectId)], step: Step) {
    let attack = |&(id, at): &(ObjectId, PlayerId)| Attacker {
        blocked: blocks.iter().any(|&(_, a)| a == id),
        ..Attacker::new(id, Target::Player(at), at, TypeSet::NONE)
    };
    g.state.set_attackers(attackers.iter().map(attack).collect());
    g.state.set_blocks(blocks.iter().map(|&(blocker, attacker)| Block { blocker, attacker, first_strike: false }).collect());
    g.state.update_turn(|t| {
        t.attacked = true;
        t.combat_began = true;
    });
    begin(g, step);
}

fn combat_damage(g: &Game) -> Vec<(ObjectId, Target, u32)> {
    g.log
        .iter()
        .filter_map(|r| match r.event {
            Event::Damage { source, target, amount, .. } => Some((source, target, amount)),
            _ => None,
        })
        .collect()
}

/// CR 510.1, 800.4a: P1 has divided the damage of their first attacker between P3's blocker and P2's, which P3 controls, when P2
/// concedes as P3 divides what their blocker deals between P1's two attackers, the second P2's too. With one attacker left to
/// damage, P3 is asked no more. P1 had announced all of their attackers' damage, so what the two of P2's were assigned to deal - the
/// second's to P3's blocker, a third, unblocked one's to P3 - is dealt as assigned (CR 510.2), with their lifelink (CR 608.2h, 120.7); P3
/// had announced none, so the blocker that left deals none; and what left is dealt none.
#[test]
fn combat_damage_is_divided_and_dealt_without_what_left() {
    let mut g = game(3);
    let (first, second) = (put(&mut g, &LINKED, P1, P1), put(&mut g, &LINKED, P2, P1));
    let (blocker, lent) = (put(&mut g, &LINKED, P3, P3), put(&mut g, &LINKED, P2, P3));
    let unblocked = put(&mut g, &LINKED, P2, P1);
    let attackers = [(first, P3), (second, P3), (unblocked, P3)];
    combat(&mut g, &attackers, &[(blocker, first), (blocker, second), (lent, first)], Step::CombatDamage);
    assert!(matches!(asks(&mut g, P1), RequestKind::AssignCombatDamage { .. }));
    answer(&mut g, Answer::Shares(vec![(first, Some(blocker), 1), (first, Some(lent), 1)]));
    assert!(matches!(asks(&mut g, P3), RequestKind::AssignCombatDamage { .. }));
    let (_, kind) = after_concession(&mut g, P2);
    assert!(!matches!(kind, RequestKind::AssignCombatDamage { .. }), "{kind:?}");
    let of = |source, to, amount| (source, Target::Object(to), amount);
    assert_eq!(combat_damage(&g), [of(first, blocker, 1), of(second, blocker, 2), (unblocked, Target::Player(P3), 2), of(blocker, first, 2)]);
    assert_eq!((g.state.player(P1).life, g.state.player(P3).life), (25, 20));
}

/// A combat of four players: P1's four attackers, the second P2's, two attacking P3 and two P4. P3's blocker and one of P2's that
/// P3 controls each block both of P3's; P4's blocks both of P4's. P1, then P3, then P4 divide damage.
fn many_divisions() -> (Game, [ObjectId; 4], [ObjectId; 3]) {
    let mut g = game(4);
    let a = [P1, P2, P1, P1].map(|owner| put(&mut g, &BEAR, owner, P1));
    let b = [put(&mut g, &BEAR, P3, P3), put(&mut g, &BEAR, P2, P3), put(&mut g, &BEAR, P4, P4)];
    let blocks = [(b[0], a[0]), (b[0], a[1]), (b[1], a[0]), (b[1], a[1]), (b[2], a[2]), (b[2], a[3])];
    combat(&mut g, &[(a[0], P3), (a[1], P3), (a[2], P4), (a[3], P4)], &blocks, Step::CombatDamage);
    (g, a, b)
}

/// CR 510.1-2, 800.4a: P2 concedes as P4, the last, divides their damage: what P1 and P3 have already divided is dealt, by the attacker
/// and the blocker that left too, and nothing is dealt to those two.
#[test]
fn damage_already_divided_is_dealt_by_what_left_and_not_to_it() {
    let (mut g, a, b) = many_divisions();
    asks(&mut g, P1);
    answer(&mut g, Answer::Shares(vec![(a[0], Some(b[0]), 1), (a[0], Some(b[1]), 1), (a[1], Some(b[0]), 1), (a[1], Some(b[1]), 1)]));
    asks(&mut g, P3);
    answer(&mut g, Answer::Shares(vec![(b[0], Some(a[0]), 1), (b[0], Some(a[1]), 1), (b[1], Some(a[0]), 2), (b[1], Some(a[1]), 0)]));
    assert!(matches!(asks(&mut g, P4), RequestKind::AssignCombatDamage { .. }));
    let (asked, kind) = after_concession(&mut g, P2);
    assert!(asked == P4 && matches!(kind, RequestKind::AssignCombatDamage { .. }), "{kind:?}");
    answer(&mut g, Answer::Shares(vec![(b[2], Some(a[2]), 2), (b[2], Some(a[3]), 0)]));
    g.run();
    let mut dealt = combat_damage(&g);
    dealt.sort_by_key(|d| d.0);
    let of = |source, to, amount| (source, Target::Object(to), amount);
    assert_eq!(
        dealt,
        [of(a[0], b[0], 1), of(a[1], b[0], 1), of(a[2], b[2], 2), of(a[3], b[2], 2), of(b[0], a[0], 1), of(b[1], a[0], 2), of(b[2], a[2], 2)]
    );
}

/// P2 concedes as P1, the first, divides theirs: with one attacker and one blocker left, P1 and P3 have nothing to divide, and P4
/// is asked.
#[test]
fn nobody_divides_the_damage_of_what_left() {
    let (mut g, a, b) = many_divisions();
    asks(&mut g, P1);
    let (asked, kind) = after_concession(&mut g, P2);
    let RequestKind::AssignCombatDamage { divisions } = kind else { panic!("{kind:?}") };
    assert_eq!((asked, divisions.len(), divisions[0].creatures.clone()), (P4, 1, vec![a[2], a[3]]));
    assert!(g.state.blocks.iter().all(|k| k.attacker != a[1] && k.blocker != b[1]));
}

/// CR 509.1h, 800.4a: P2 concedes as P3 carries out what replaces their declaration of blockers, and the one creature it names,
/// P2's, goes with them: the attacker is not blocked.
#[test]
fn a_creature_that_left_makes_no_block_named_instead_of_a_declaration() {
    let mut g = game(3);
    let attacker = put(&mut g, &BEAR, P1, P1);
    put(&mut g, &BEAR, P2, P3);
    instead(&mut g, attacker);
    assert!(matches!(asks(&mut g, P3), RequestKind::May { .. }));
    answer(&mut g, Answer::Yes);
    assert!(matches!(asks(&mut g, P3), RequestKind::May { .. }));
    let (asked, kind) = after_concession(&mut g, P2);
    assert!(asked == P3 && matches!(kind, RequestKind::May { .. }), "{kind:?}");
    answer(&mut g, Answer::Yes);
    g.run();
    assert!(!g.state.attackers[0].blocked && g.state.blocks.is_empty());
}

/// CR 509.1b: P2 concedes as P3 chooses which one of two creatures blocks, and P2's permanent that allowed no more than one goes
/// with them: both do.
#[test]
fn the_blocks_made_are_worked_out_without_a_restriction_that_left() {
    let mut g = game(3);
    let attacker = put(&mut g, &BEAR, P1, P1);
    put(&mut g, &BEAR, P3, P3);
    put(&mut g, &BEAR, P3, P3);
    put(&mut g, &CAVERNS, P2, P2);
    instead(&mut g, attacker);
    for _ in 0..2 {
        assert!(matches!(asks(&mut g, P3), RequestKind::May { .. }));
        answer(&mut g, Answer::Yes);
    }
    assert!(matches!(asks(&mut g, P3), RequestKind::DeclareBlockers { .. }));
    let (_, kind) = after_concession(&mut g, P2);
    assert!(!matches!(kind, RequestKind::DeclareBlockers { .. }), "{kind:?}");
    assert_eq!(g.state.blocks.len(), 2);
}

/// P1's `attacker` attacks P3, who blocks as the Procedure says, as blockers would be declared.
fn instead(g: &mut Game, attacker: ObjectId) {
    let source = put(g, &PROCEDURE, P1, P1);
    let timestamp = g.state.timestamp();
    let kind = EffectKind::BlockersInstead { card: g.cards.id_of(&PROCEDURE), index: 0 };
    g.state.effect_push(ContinuousEffect { source, controller: P1, timestamp, affected: source, kind, duration: Duration::EndOfTurn, words: Words::NONE });
    combat(g, &[(attacker, P3)], &[], Step::DeclareBlockers);
}
