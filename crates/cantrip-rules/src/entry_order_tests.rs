//! A permanent's own "enters tapped" and the other replacement effects that modify how it enters are applied in the order
//! the affected object's controller chooses (CR 614.12, 616.1), each judged again on the entry as the ones before left it
//! (CR 616.1f). Spelunking's ruling: "If a land has an ability that says it enters the battlefield tapped, you choose the
//! order in which that ability's effect and Spelunking's effect apply. This means you can choose to have the land enter
//! tapped or untapped." Over test cards: a land that enters tapped, and an enchantment whose "lands enter untapped" any
//! land meets.

use crate::{Game, Setup};
use cantrip_api::*;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const THEM: PlayerId = PlayerId(1);

/// "This land enters tapped." (CR 614.1d)
fn enters_tapped(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.tapped = true;
    Ok(())
}

/// "Lands enter untapped." (CR 614.1d): every land entering, whether it would enter tapped or not as the event stands.
fn a_land_enters(q: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ZoneChange(z) if z.to.is(ZoneKind::Battlefield) && q.chars(z.object).is(CardType::Land))
}

fn untapped(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    if let Proposal::ZoneChange(z) = proposal {
        z.tapped = false;
    }
}

static FILLER: CardDef = CardDef { name: "Entry Order Filler", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
static TAPLAND: CardDef = CardDef {
    name: "Entry Order Tapland",
    has_cost: false,
    types: TypeSet::of(&[CardType::Land]),
    text: "This land enters tapped.",
    enters: Some(enters_tapped),
    ..CardDef::BLANK
};
static UNTAPPER: CardDef = CardDef {
    name: "Entry Order Untapper",
    types: TypeSet::of(&[CardType::Enchantment]),
    replacements: &[replacement(ReplacementKind::ZoneChange, a_land_enters, untapped, "lands enter untapped")],
    ..CardDef::BLANK
};

/// "This land enters tapped." and riot (CR 702.136a).
static RIOT_TAPLAND: CardDef = CardDef { name: "Entry Order Riot Tapland", riot: true, ..TAPLAND };

/// A creature with no cost to pay and nothing of its own about how it enters.
static BEAR: CardDef = CardDef {
    name: "Entry Order Bear",
    types: TypeSet::of(&[CardType::Creature]),
    power: Some(2),
    toughness: Some(2),
    ..CardDef::BLANK
};

/// "... has riot" (CR 702.136a, layer 6): one more instance.
fn has_riot(_: &dyn LayerQuery, _: ObjectId, c: &mut Chars) {
    c.riot += 1;
}

fn creature_spell(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.state().stack.iter().any(|i| i.kind == StackKind::Spell && i.object == id) && q.chars(id).is(CardType::Creature))
}

/// "Target creature spell gains riot": what a resolved effect gives a creature spell, as Domri, Chaos Bringer's "If that
/// mana is spent on a creature spell, it gains riot" does - "This creature has riot", granted from its `delayed` list.
fn gains_riot(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(spell) = g.state().target(item, 0).object()
        && g.target_legal(item, 0)
    {
        let ability = AbilityRef::delayed(g.state().obj(item.object).card, 0);
        g.add_effect(item.object, spell, EffectKind::AddAbility(ability), Duration::EndOfTurn);
    }
    Ok(())
}

static RIOT_GIVER: CardDef = CardDef {
    name: "Entry Order Riot Giver",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[target(creature_spell)], gains_riot),
    delayed: &[granted_static(Layer::Ability, has_riot, "This creature has riot.")],
    ..CardDef::BLANK
};

/// "Copy target creature spell" (CR 707.10, Spider-Verse's kind): the copy becomes a token as it resolves (CR 608.3f).
fn copy_it(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(spell) = g.state().target(item, 0).object()
        && g.target_legal(item, 0)
    {
        g.copy_spell(spell, item.controller, false)?;
    }
    Ok(())
}

static COPIER: CardDef = CardDef {
    name: "Entry Order Copier",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[target(creature_spell)], copy_it),
    ..CardDef::BLANK
};

/// "Target creature spell becomes an artifact in addition to its other types."
fn becomes_an_artifact(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(spell) = g.state().target(item, 0).object()
        && g.target_legal(item, 0)
    {
        g.add_effect(item.object, spell, EffectKind::AddTypes(TypeSet::of(&[CardType::Artifact])), Duration::Indefinite);
    }
    Ok(())
}

static ARTIFICER: CardDef = CardDef {
    name: "Entry Order Artificer",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[target(creature_spell)], becomes_an_artifact),
    ..CardDef::BLANK
};

/// "Whenever an artifact enters, ..." (CR 603.6a): judged on the permanent as it arrives.
fn an_artifact_enters(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { new, to, .. } if to.is(ZoneKind::Battlefield) && q.chars(*new).is(CardType::Artifact) => Fired::PLAIN,
        _ => None,
    }
}

fn gain_one(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    g.gain_life(item.controller, 1);
    Ok(())
}

/// "Whenever an artifact enters, you gain 1 life."
static ARTIFACT_WATCHER: CardDef = CardDef {
    name: "Entry Order Artifact Watcher",
    types: TypeSet::of(&[CardType::Enchantment]),
    abilities: &[triggered(cantrip_api::when(EventMask::ZONE_CHANGE, an_artifact_enters), gain_one, "Whenever an artifact enters, you gain 1 life.")],
    ..CardDef::BLANK
};

/// "Put target creature spell onto the battlefield under your control" - what Desertion does with the spell it counters
/// (CR 400.7: a new object, not the permanent that spell becomes as it resolves).
fn take_it(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(spell) = g.state().target(item, 0).object()
        && g.target_legal(item, 0)
    {
        g.put_onto_battlefield(spell, item.controller, false)?;
    }
    Ok(())
}

static TAKER: CardDef = CardDef {
    name: "Entry Order Taker",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[target(creature_spell)], take_it),
    ..CardDef::BLANK
};

fn game() -> Game {
    let table: &'static CardTable =
        Box::leak(Box::new(CardTable::new([&FILLER, &TAPLAND, &UNTAPPER, &RIOT_TAPLAND, &BEAR, &RIOT_GIVER, &COPIER, &ARTIFICER, &ARTIFACT_WATCHER, &TAKER])));
    let deck = || vec![table.id_of(&FILLER); 20];
    let mut g = Game::new(table, &Setup { decks: vec![deck(), deck()], ..Default::default() });
    while !g.state.agenda.is_empty() {
        g.state.frame_remove(0);
    }
    g.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    g.state.frame_push(Frame::new(FrameKind::Priority));
    g.state.update_player(YOU, |p| p.turn_began = 1);
    g
}

fn put(g: &mut Game, def: &'static CardDef, controller: PlayerId, zone: Zone) -> ObjectId {
    let id = g.state.push_obj(Obj::new(g.cards.id_of(def), controller, zone));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

/// Plays `land` from your hand and answers each order of replacement effects asked with `first` among the sources offered:
/// whether the land entered tapped, and the sources of each order asked.
fn play(g: &mut Game, land: ObjectId, first: ObjectId) -> (bool, Vec<Vec<ObjectId>>) {
    g.run();
    let r = g.pending().cloned().expect("a question");
    let option = match &r.kind {
        RequestKind::Priority { options } => options.iter().find(|o| o.source == Some(land)).cloned(),
        _ => None,
    }
    .expect("the land play is offered");
    g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
    let mut asked = Vec::new();
    loop {
        g.run();
        let Some(r) = g.pending().cloned() else { break };
        let RequestKind::ChooseReplacement { subject, sources, hints, .. } = &r.kind else { break };
        assert_eq!(r.player, YOU, "the land's controller orders the effects (CR 616.1)");
        assert_eq!(*subject, Some(land));
        let own = sources.iter().position(|&s| s == land).expect("its own replacement is offered");
        assert_eq!(hints[own], "This land enters tapped.", "offered in its own words");
        let pick = sources.iter().position(|&s| s == first).expect("the effect to apply first");
        asked.push(sources.clone());
        g.answer(r.id, r.player, Answer::Index(pick as u8)).expect("a legal answer");
    }
    let new = g.state.obj(land).became.expect("the land entered");
    assert!(g.state.obj(new).zone.is(ZoneKind::Battlefield));
    (g.state.obj(new).tapped, asked)
}

/// Its own "enters tapped" applied first, "lands enter untapped" applies after it, and it enters untapped; the other way
/// round, its own applies last, and it enters tapped. One question, of both effects.
#[test]
fn its_own_enters_tapped_and_another_enter_untapped_apply_in_the_order_its_controller_chooses() {
    for (own_first, tapped) in [(true, false), (false, true)] {
        let mut g = game();
        let untapper = put(&mut g, &UNTAPPER, YOU, Zone::BATTLEFIELD);
        let land = put(&mut g, &TAPLAND, YOU, Zone::hand(YOU));
        let (entered_tapped, asked) = play(&mut g, land, if own_first { land } else { untapper });
        assert_eq!(entered_tapped, tapped, "its own first: {own_first}");
        assert_eq!(asked, vec![vec![land, untapper]], "asked once, of both");
    }
}

/// The effect of an opponent's permanent is ordered by the land's controller all the same (CR 616.1: the affected object's
/// controller).
#[test]
fn the_entering_permanents_controller_orders_an_opponents_effect_with_its_own() {
    let mut g = game();
    let untapper = put(&mut g, &UNTAPPER, THEM, Zone::BATTLEFIELD);
    let land = put(&mut g, &TAPLAND, YOU, Zone::hand(YOU));
    let (tapped, asked) = play(&mut g, land, untapper);
    assert!(tapped);
    assert_eq!(asked.len(), 1);
}

/// Nothing to order with: its own applies, nothing is asked. A land with none of its own meets only the other, unasked.
#[test]
fn nothing_is_asked_where_only_one_effect_applies() {
    let mut g = game();
    let land = put(&mut g, &TAPLAND, YOU, Zone::hand(YOU));
    assert_eq!(play(&mut g, land, land), (true, Vec::new()));
    let mut g = game();
    put(&mut g, &UNTAPPER, YOU, Zone::BATTLEFIELD);
    let land = put(&mut g, &FILLER, YOU, Zone::hand(YOU));
    assert_eq!(play(&mut g, land, land), (false, Vec::new()));
}

/// Riot is one of the replacements that modify how a permanent enters (CR 702.136a, 614.12), ordered with its own "enters
/// tapped" (CR 616.1): its controller is asked which applies first, and either may - riot first among them, as Rhythm of the
/// Wild's ruling on Rescuer Sphinx needs. Riot's choice is asked as riot applies: at once if it is chosen first, after the
/// other if not.
#[test]
fn riot_is_ordered_with_its_own_replacement_and_either_may_apply_first() {
    for riot_first in [true, false] {
        let mut g = game();
        let land = put(&mut g, &RIOT_TAPLAND, YOU, Zone::hand(YOU));
        g.run();
        let r = g.pending().cloned().expect("a question");
        let option = match &r.kind {
            RequestKind::Priority { options } => options.iter().find(|o| o.source == Some(land)).cloned(),
            _ => None,
        }
        .expect("the land play is offered");
        g.answer(r.id, r.player, Answer::Act(Action::of(&option))).expect("a legal answer");
        let mut asked = Vec::new();
        loop {
            g.run();
            let Some(r) = g.pending().cloned() else { break };
            match &r.kind {
                RequestKind::ChooseReplacement { sources, hints, .. } => {
                    assert_eq!(sources, &vec![land, land], "both are the land's own");
                    let riot = hints.iter().position(|h| h.starts_with("riot")).expect("riot is offered");
                    assert!(hints.iter().any(|hint| hint == "This land enters tapped."), "its own is offered");
                    asked.push("order");
                    let pick = if riot_first { riot } else { 1 - riot };
                    g.answer(r.id, r.player, Answer::Index(pick as u8)).expect("a legal answer");
                }
                RequestKind::ChooseModes { .. } => {
                    asked.push("riot");
                    g.answer(r.id, r.player, Answer::Modes(vec![intrinsic::RIOT_COUNTER])).expect("a legal answer");
                }
                _ => break,
            }
        }
        assert_eq!(asked, vec!["order", "riot"], "riot first: {riot_first}");
        let new = g.state.obj(land).became.expect("the land entered");
        assert!(g.state.obj(new).tapped, "its own applied too");
        assert_eq!(g.state.obj(new).counters(CounterKind::PlusOne), 1, "riot's counter");
    }
}

/// A card put onto the battlefield face down is turned face down before it enters (CR 708.3), and that permanent has no riot (CR
/// 708.2a): nothing is asked of it, and it enters with neither the counter nor haste.
#[test]
fn a_card_with_riot_put_onto_the_battlefield_face_down_enters_without_it() {
    let mut g = game();
    let land = put(&mut g, &RIOT_TAPLAND, YOU, Zone::hand(YOU));
    let mut c = crate::Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    let new = crate::ops::put_onto_battlefield_face_down(&mut c, land, YOU, FaceDown::Manifested, false).expect("nothing is asked").expect("it entered");
    assert!(!c.chars(new).has(Keyword::Haste));
    let obj = c.s().obj(new);
    assert_eq!((obj.face_down, obj.tapped, obj.counters(CounterKind::PlusOne)), (true, false, 0));
}

/// Casts `card` from your hand, on `target` or else on whatever it may target, and confirms paying its cost of nothing: the
/// spell.
fn cast_free(g: &mut Game, card: ObjectId, target: Option<ObjectId>) -> ObjectId {
    g.run();
    let r = g.pending().cloned().expect("a question");
    let option = match &r.kind {
        RequestKind::Priority { options } => options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).cloned(),
        _ => None,
    }
    .expect("its cast is offered");
    let targets = target.map_or_else(|| option.target_candidates.clone(), |t| vec![Target::Object(t)]);
    g.answer(r.id, r.player, Answer::Act(Action { targets, ..Action::of(&option) })).expect("a legal answer");
    loop {
        g.run();
        let r = g.pending().cloned().expect("a question");
        let RequestKind::PayCosts { options, .. } = &r.kind else { break };
        let pay = options.iter().find(|o| matches!(o.kind, ActionKind::ConfirmCasting | ActionKind::AssignMana)).expect("it costs nothing").clone();
        g.answer(r.id, r.player, Answer::Act(Action::of(&pay))).expect("a legal answer");
    }
    let spell = g.state.obj(card).became.expect("it was cast");
    assert!(g.state.stack.iter().any(|i| i.object == spell), "it is a spell on the stack");
    spell
}

/// Passes priority until `spell` has become a permanent, answering each other question with `answer` (and failing on one it
/// does not answer): how many it answered.
fn resolve_until(g: &mut Game, spell: ObjectId, answer: impl Fn(&Request) -> Option<Answer>) -> usize {
    let mut asked = 0;
    for _ in 0..40 {
        g.run();
        // A copy of a permanent spell becomes its token before the token's entry is worked out (`ops::token_entries`),
        // which may still ask: resolved once the token is there.
        if g.state.obj(spell).became.is_some_and(|new| !g.state.obj(new).zone.is(ZoneKind::Gone)) {
            return asked;
        }
        let r = g.pending().cloned().expect("a question");
        let reply = match &r.kind {
            RequestKind::Priority { .. } => Answer::Pass,
            other => {
                asked += 1;
                answer(&r).unwrap_or_else(|| panic!("unexpected question {other:?}"))
            }
        };
        g.answer(r.id, r.player, reply).expect("a legal answer");
    }
    panic!("it never resolved");
}

/// A creature spell that gained riot on the stack, from a resolved effect (Domri, Chaos Bringer's "it gains riot"), is a
/// permanent with riot (CR 400.7a), judged so as it enters (CR 614.12: "continuous effects that already exist and would
/// apply to the permanent"): riot applies, and its controller chooses its counter or haste (CR 702.136a) - with nothing
/// else about that has or grants riot. Chosen haste, it has haste there; the effect carried, it has riot. The Bear is cast,
/// and the Riot Giver on it, holding priority; the Giver resolves, then the Bear.
#[test]
fn a_creature_spell_that_gained_riot_on_the_stack_enters_with_riots_choice() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, YOU, Zone::hand(YOU));
    let giver = put(&mut g, &RIOT_GIVER, YOU, Zone::hand(YOU));
    let spell = cast_free(&mut g, bear, None);
    cast_free(&mut g, giver, None);
    let asked = resolve_until(&mut g, spell, |r| match &r.kind {
        RequestKind::ChooseModes { source, .. } => {
            assert_eq!((*source, r.player), (spell, YOU), "riot's choice, the Bear's controller's");
            Some(Answer::Modes(vec![intrinsic::RIOT_HASTE]))
        }
        _ => None,
    });
    assert_eq!(asked, 1, "riot's choice is asked once");
    let new = g.state.obj(spell).became.expect("the Bear entered");
    assert!(g.state.obj(new).zone.is(ZoneKind::Battlefield));
    assert_eq!(g.state.obj(new).counters(CounterKind::PlusOne), 0, "haste was chosen");
    let c = crate::Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    let chars = c.chars(new);
    assert!(chars.has(Keyword::Haste), "it gained haste by riot");
    assert_eq!(chars.riot, 1, "the effect carried: it has riot");
}

/// A copy of a permanent spell becomes a token as it resolves (CR 608.3f, 707.10f), "the permanent that spell becomes": what
/// resolved effects did to the copy on the stack goes on applying to the token (CR 400.7a) and it is judged with that as it
/// enters (CR 614.12), as a card's spell is. The Bear is cast and copied, and the copy - not the Bear - gains riot (a copy
/// of a spell copies no effect on the original, CR 707.2): the token asks riot's choice once, and has riot and the haste
/// chosen, the riot effect carried to it once; the Bear, after, asks nothing.
#[test]
fn the_token_a_copy_of_a_creature_spell_becomes_enters_with_the_riot_the_copy_gained() {
    let mut g = game();
    let bear = put(&mut g, &BEAR, YOU, Zone::hand(YOU));
    let copier = put(&mut g, &COPIER, YOU, Zone::hand(YOU));
    let giver = put(&mut g, &RIOT_GIVER, YOU, Zone::hand(YOU));
    let spell = cast_free(&mut g, bear, None);
    cast_free(&mut g, copier, Some(spell));
    // Passed until the Copier has resolved and you have priority with the copy on the stack.
    let copy = (0..20)
        .find_map(|_| {
            g.run();
            let r = g.pending().cloned().expect("a question");
            let copy = g.state.stack.iter().map(|i| i.object).find(|&o| g.state.obj(o).card_copy);
            if let (Some(copy), RequestKind::Priority { .. }, YOU) = (copy, &r.kind, r.player) {
                return Some(copy);
            }
            g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
            None
        })
        .expect("the Bear is copied");
    cast_free(&mut g, giver, Some(copy));
    let asked_for = std::cell::Cell::new(None);
    let asked = resolve_until(&mut g, copy, |r| match &r.kind {
        RequestKind::ChooseModes { source, .. } => {
            assert_eq!(r.player, YOU, "riot's choice, the copy's controller's");
            asked_for.set(Some(*source));
            Some(Answer::Modes(vec![intrinsic::RIOT_HASTE]))
        }
        _ => None,
    });
    assert_eq!(asked, 1, "riot's choice is asked once, as the copy resolves");
    let token = g.state.obj(copy).became.expect("the copy became a token");
    assert_eq!(asked_for.get(), Some(token), "asked for the token it becomes");
    assert!(g.state.obj(token).token && g.state.obj(token).zone.is(ZoneKind::Battlefield));
    assert_eq!(g.state.obj(token).counters(CounterKind::PlusOne), 0, "haste was chosen");
    let gains_riot = |e: &cantrip_state::ContinuousEffect| matches!(e.kind, EffectKind::AddAbility(a) if a.card == g.cards.id_of(&RIOT_GIVER));
    assert_eq!(g.state.effects.iter().filter(|e| e.affected == token && gains_riot(e)).count(), 1, "the riot effect is carried once");
    assert!(!g.state.effects.iter().any(|e| e.affected == copy && gains_riot(e)), "and is the copy's no more");
    {
        let c = crate::Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let chars = c.chars(token);
        assert!(chars.has(Keyword::Haste), "it gained haste by riot");
        assert_eq!(chars.riot, 1, "it has the riot the copy gained");
    }
    assert_eq!(resolve_until(&mut g, spell, |_| None), 0, "the Bear gained nothing, and asks nothing");
}

/// What a resolved effect made of a permanent spell on the stack is the permanent's from the instant it is one (CR 400.7a):
/// the event of its entering is seen with it (CR 603.6a). A Bear spell made an artifact on the stack enters an artifact
/// creature, and another permanent's "Whenever an artifact enters, you gain 1 life" triggers for it.
#[test]
fn another_permanents_enters_trigger_sees_what_the_spell_became_on_the_stack() {
    let mut g = game();
    put(&mut g, &ARTIFACT_WATCHER, YOU, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, YOU, Zone::hand(YOU));
    let artificer = put(&mut g, &ARTIFICER, YOU, Zone::hand(YOU));
    let spell = cast_free(&mut g, bear, None);
    cast_free(&mut g, artificer, Some(spell));
    let life = g.state.player(YOU).life;
    assert_eq!(resolve_until(&mut g, spell, |_| None), 0);
    // Passed until the trigger, if any, has resolved.
    for _ in 0..20 {
        g.run();
        let r = g.pending().cloned().expect("a question");
        if g.state.stack.is_empty() && g.state.triggers.is_empty() && r.player == YOU {
            break;
        }
        g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
    }
    let new = g.state.obj(spell).became.expect("the Bear entered");
    let c = crate::Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    assert!(c.chars(new).is(CardType::Artifact), "an artifact creature");
    assert_eq!(c.s().player(YOU).life, life + 1, "the watcher saw an artifact enter");
}

/// Only the permanent a spell becomes as it resolves keeps what resolved effects did to the spell (CR 400.7a, 608.3): a spell
/// another effect puts onto the battlefield from the stack is a new object with none of it (CR 400.7; Desertion's ruling,
/// "it was put onto the battlefield by the effect of Desertion instead"). Your Bear spell gains riot and becomes an artifact
/// on the stack; their Taker puts it onto the battlefield under their control: it enters a plain Bear, asking no riot
/// choice, with no riot and no artifact type, and your "Whenever an artifact enters" does not trigger.
#[test]
fn a_spell_an_effect_puts_onto_the_battlefield_keeps_nothing_resolved_effects_did_to_it() {
    let mut g = game();
    put(&mut g, &ARTIFACT_WATCHER, YOU, Zone::BATTLEFIELD);
    let bear = put(&mut g, &BEAR, YOU, Zone::hand(YOU));
    let giver = put(&mut g, &RIOT_GIVER, YOU, Zone::hand(YOU));
    let artificer = put(&mut g, &ARTIFICER, YOU, Zone::hand(YOU));
    let taker = put(&mut g, &TAKER, THEM, Zone::hand(THEM));
    let spell = cast_free(&mut g, bear, None);
    cast_free(&mut g, giver, Some(spell));
    cast_free(&mut g, artificer, Some(spell));
    // Passed until the Giver and the Artificer have resolved and they have priority over the Bear.
    for _ in 0..20 {
        g.run();
        let r = g.pending().cloned().expect("a question");
        if g.state.stack.len() == 1 && r.player == THEM && matches!(r.kind, RequestKind::Priority { .. }) {
            break;
        }
        g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
    }
    assert_eq!(g.state.stack.len(), 1, "the Bear alone is left on the stack");
    cast_free(&mut g, taker, Some(spell));
    let life = g.state.player(YOU).life;
    for _ in 0..20 {
        g.run();
        let r = g.pending().cloned().expect("a question");
        if g.state.stack.is_empty() && g.state.triggers.is_empty() && r.player == YOU {
            break;
        }
        let RequestKind::Priority { .. } = r.kind else { panic!("unexpected question {:?}", r.kind) };
        g.answer(r.id, r.player, Answer::Pass).expect("a legal answer");
    }
    let new = g.state.obj(spell).became.expect("the Bear was put onto the battlefield");
    assert!(g.state.obj(new).zone.is(ZoneKind::Battlefield));
    assert_eq!(g.state.obj(new).controller, THEM);
    assert_eq!(g.state.obj(new).counters(CounterKind::PlusOne), 0);
    assert!(!g.state.effects.iter().any(|e| e.affected == new), "no effect of the spell's is on it");
    let c = crate::Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    let chars = c.chars(new);
    assert!(!chars.is(CardType::Artifact) && chars.riot == 0 && !chars.has(Keyword::Haste), "judged and arrived as its card");
    assert_eq!(c.s().player(YOU).life, life, "no artifact entered");
}

/// "As this creature enters, an opponent of your choice gains control of it" written as `CardDef::enters`: a replacement that
/// changes under whose control it enters, which is chosen before the others (CR 616.1b), not ordered as one any of which may
/// be chosen.
fn given_away(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.controller = THEM;
    Ok(())
}

/// "... enters transformed" written as `CardDef::enters` (CR 616.1d).
fn turned_over(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.transformed = true;
    Ok(())
}

static GIVEN_AWAY: CardDef = CardDef { name: "Entry Order Given Away", enters: Some(given_away), ..TAPLAND };
static TURNED_OVER: CardDef = CardDef { name: "Entry Order Turned Over", enters: Some(turned_over), ..TAPLAND };

/// An own `enters` that changes control (CR 616.1b), the face up (616.1d) or makes it a copy (616.1c) is out of its tier:
/// `enters_tier_fault` says so, and a verifying run (CANTRIP_VERIFY) stops on it as it applies; one that taps it does not.
#[test]
fn an_own_enters_out_of_its_tier_stops_a_verifying_run() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &TAPLAND, &GIVEN_AWAY, &TURNED_OVER])));
    let mut g = Game::new(table, &Setup { decks: vec![vec![table.id_of(&FILLER); 5]; 2], ..Default::default() });
    for (def, out_of_tier) in [(&TAPLAND, false), (&GIVEN_AWAY, true), (&TURNED_OVER, true)] {
        let id = put(&mut g, def, YOU, Zone::hand(YOU));
        let before = Entering { own: Some(table.id_of(def)), ..Entering::new(id, YOU) };
        let mut after = before;
        let mut c = crate::Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| crate::ops::apply_own_entering(&mut c, &mut after, YOU, false))).is_err();
        assert_eq!(stopped, out_of_tier && crate::layers::verifying(), "{}", def.name);
        let mut copied = before;
        copied.copy = Some(Copiable::of(table.id_of(&FILLER)));
        assert!(crate::ops::enters_tier_fault(&before, &copied).is_some(), "a copy is out of its tier");
        let mut swapped = copied;
        swapped.copy = Some(Copiable::of(table.id_of(&TAPLAND)));
        assert!(crate::ops::enters_tier_fault(&copied, &swapped).is_some(), "one copy swapped for another is out of its tier");
        assert!(crate::ops::enters_tier_fault(&copied, &copied).is_none(), "a copy kept is no fault");
        if !stopped {
            assert_eq!(crate::ops::enters_tier_fault(&before, &after).is_some(), out_of_tier, "{}", def.name);
        }
    }
}

/// A copy replacement that makes it a copy of the first permanent there and doesn't say so (`Entering::enter_as_copy_of`).
fn an_untold_copy(g: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
    let first = g.state().battlefield()[0];
    entering.copy = Some(g.copiable_values(first));
    Ok(())
}

static UNTOLD: CardDef = CardDef { name: "Entry Order Untold Copy", enters_as_copy: Some(an_untold_copy), ..TAPLAND };

/// The engine drops an earlier copy effect's additional effects for a later one's (CR 707.9e, 707.9g), so it has to be told of
/// each: a `CardDef::enters_as_copy` that makes a copy without `Entering::enter_as_copy_of` stops a verifying run.
#[test]
fn a_copy_replacement_that_does_not_say_it_made_a_copy_stops_a_verifying_run() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&FILLER, &TAPLAND, &UNTOLD])));
    let mut g = Game::new(table, &Setup { decks: vec![vec![table.id_of(&FILLER); 5]; 2], ..Default::default() });
    put(&mut g, &TAPLAND, YOU, Zone::BATTLEFIELD);
    let id = put(&mut g, &UNTOLD, YOU, Zone::hand(YOU));
    let mut c = crate::Cx { g: &mut g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
    let entered = std::panic::AssertUnwindSafe(|| crate::ops::put_onto_battlefield_with(&mut c, &[(id, YOU, false)], ZoneReason::Other, &[]).is_ok());
    assert_eq!(std::panic::catch_unwind(entered).is_err(), crate::layers::verifying());
}

/// The line offered for a permanent's own entering replacement: its static ability's, not reminder text's nor a triggered
/// ability's after an ability word.
#[test]
fn its_own_replacement_is_offered_in_the_line_that_says_how_it_enters() {
    let says = crate::replace::says_how_it_enters;
    assert!(says("This land enters tapped."));
    assert!(says("As this creature enters, choose a color."));
    assert!(says("If this artifact would enter, you may discard a land card instead."));
    assert!(!says("(As this Saga enters and after your draw step, add a lore counter.)"));
    assert!(!says("Landfall — Whenever a land you control enters, you gain 1 life."));
    assert!(!says("When this creature enters, draw a card."));
    assert!(!says("Flying (This creature can't be blocked except by creatures with flying or reach.)"));
}
