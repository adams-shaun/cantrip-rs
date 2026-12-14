//! A permanent is the same permanent however it came to be there, and is judged beforehand as what it will be (CR 614.12): each
//! card enters as a card, as the permanent its spell becomes, as a token that is a copy of it and as the token a copy of its spell
//! becomes, each of them judged just before it arrives (`arrive`).
//!
//! Every field of the rows is compared, so a fact given to a permanent on one way and not on another is found without this file
//! knowing of it.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;
use crate::{Game as RulesGame, OneEvent, Setup};
use cantrip_state::{Frame, FrameKind, Request};

const YOU: PlayerId = PlayerId(0);
const OPPONENT: PlayerId = PlayerId(1);

thread_local! {
    /// What each permanent that arrived was judged to be just before it did, while it is asked for.
    static JUDGED: RefCell<Option<Vec<Seen>>> = const { RefCell::new(None) };
}

/// Judges the permanent `entering` describes just before it arrives (`arrive`).
pub(super) fn judge_beforehand(cx: &mut Cx, entering: &Entering, arrival: Arrival) {
    if arrival == Arrival::Judged || JUDGED.with_borrow(Option::is_none) {
        return;
    }
    let mark = cx.s().mark();
    let stamp = cx.st().timestamp();
    let id = arrive(cx, entering, Arrival::Judged, stamp, &mut Vec::new());
    let seen = Seen::of(cx, id);
    cx.st().revert(mark);
    JUDGED.with_borrow_mut(|judged| judged.as_mut().expect("asked for").push(seen));
}

/// A permanent as the game has it: its row, its characteristics and its mana value.
#[derive(Clone, PartialEq, Debug)]
struct Seen {
    row: Obj,
    chars: Chars,
    mana_value: u32,
}

impl Seen {
    /// But for what tells a card from a token and one object from another: which it is, and when it came to be.
    fn of(cx: &Cx, id: ObjectId) -> Seen {
        let chars = cx.chars(id);
        let mana_value = cantrip_api::mana_value_as_permanent(&|c| cx.card(c), cx.s(), id, &chars);
        let mut row = *cx.s().obj(id);
        (row.token, row.card_copy, row.timestamp, row.world_since) = (false, false, 0, 0);
        row.token_faces = cantrip_state::TokenFaces::Card;
        // A token that is a copy of a double-faced card has the copiable values of both its faces (CR 707.8a): the characteristics
        // say that they are the card's.
        row.copy = row.copy.filter(|c| !row.own_faces(c));
        Seen { row, chars, mana_value }
    }

    /// What `self` has that `other` has not.
    fn differs(&self, other: &Seen) -> Vec<String> {
        let lines = |seen: &Seen| format!("{seen:#?}").lines().map(str::to_owned).collect::<Vec<_>>();
        let (a, b) = (lines(self), lines(other));
        a.iter().filter(|l| !b.contains(l)).chain(b.iter().filter(|l| !a.contains(l))).map(|l| l.trim().to_owned()).collect()
    }
}

/// Why there is nothing to compare: the card did not enter.
const STAYED: &str = "it did not enter";

/// How one card entered.
struct Way {
    name: &'static str,
    token: bool,
    judged: Seen,
    there: Seen,
    /// What was told of it as it entered but the zone change itself, which says where it came from.
    told: Vec<String>,
}

/// How its spell was cast.
#[derive(Clone, Copy, PartialEq)]
enum Cast {
    /// With nothing chosen or paid for it.
    Plainly,
    /// With all a spell can hand on to its permanent (`HandedOn`).
    WithEverything,
    /// Face down (CR 708.4).
    FaceDown,
}

fn table() -> &'static CardTable {
    static TABLE: std::sync::OnceLock<CardTable> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| CardTable::new(cantrip_cards::all()))
}

fn put(g: &mut RulesGame, name: &str, zone: Zone, player: PlayerId) -> ObjectId {
    let card = g.cards.find(name).unwrap_or_else(|| panic!("no {name}"));
    put_card(g, card, zone, player)
}

fn put_card(g: &mut RulesGame, card: CardId, zone: Zone, player: PlayerId) -> ObjectId {
    let id = g.state.push_obj(Obj::new(card, player, zone));
    let timestamp = g.state.timestamp();
    g.state.update_obj(id, |o| o.timestamp = timestamp);
    g.state.zone_push(zone, id);
    g.state.see_statics();
    id
}

/// Outside any run, for what asks nothing.
fn looking(g: &mut RulesGame) -> Cx<'_> {
    Cx { g, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// A game with something for an entering permanent to copy, count, reveal and choose.
fn board() -> RulesGame {
    let mut g = RulesGame::new(table(), &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    for player in [YOU, OPPONENT] {
        for name in ["Memnite", "Grizzly Bears", "Forest", "Island", "Sylvan Library", "Wall of Omens"] {
            put(&mut g, name, Zone::BATTLEFIELD, player);
        }
        for name in ["Grizzly Bears", "Forest", "Lightning Bolt", "Memnite", "Swamp"] {
            put(&mut g, name, Zone::graveyard(player), player);
            put(&mut g, name, Zone::library(player), player);
            put(&mut g, name, Zone::hand(player), player);
        }
    }
    g
}

/// The answer to whatever an entry asks: the first of these the question takes, so that the same is chosen on every way. Where it
/// `declines`, it does nothing it may do.
fn answer(g: &RulesGame, asked: &Request, declines: bool) -> Option<Answer> {
    let mut answers = if declines { vec![Answer::No] } else { vec![Answer::Yes] };
    if declines && let RequestKind::UnlessPays { options, .. } = &asked.kind {
        answers.extend(options.iter().rev().map(|o| Answer::Act(Action::of(o))));
    }
    match &asked.kind {
        RequestKind::ChooseTarget { candidates, .. } => answers.extend(candidates.iter().map(|&t| Answer::Targets(vec![t]))),
        RequestKind::ChoosePlayer { candidates, .. } => answers.extend(candidates.iter().rev().map(|&p| Answer::Player(p))),
        RequestKind::ChooseSubtype { choices, .. } => answers.extend(choices.iter().map(|&s| Answer::Subtype(s))),
        RequestKind::ChooseColors { count, .. } => answers.push(Answer::Colors(Color::ALL[..*count as usize].to_vec())),
        RequestKind::UnlessPays { options, .. } => answers.extend(options.iter().map(|o| Answer::Act(Action::of(o)))),
        RequestKind::ChooseNumber { most, .. } => answers.extend((0..=*most).rev().map(Answer::Announce)),
        // Riot's counter, and its haste (CR 702.136a).
        RequestKind::ChooseModes { eligible, count, .. } => {
            let last = eligible.iter().rev().take(usize::from(*count)).rev();
            answers.extend([declines.then(|| last.copied().collect()), Some(eligible[..usize::from(*count).min(eligible.len())].to_vec())].into_iter().flatten().map(Answer::Modes));
        }
        RequestKind::ChooseName { .. } => {
            answers.extend(["Memnite", "Forest", "Lightning Bolt", "Grizzly Bears"].map(|name| Answer::Name(g.cards.find(name))));
        }
        _ => {}
    }
    let cards = crate::validate::first_choices(g, asked);
    answers.extend((1..=cards.len()).map(|n| Answer::Cards(cards[..n].to_vec())));
    answers.extend([Answer::Index(0), Answer::Cards(Vec::new()), Answer::Targets(Vec::new()), Answer::No, Answer::Pass]);
    answers.into_iter().find(|a| crate::validate::check(g, asked, a).is_ok())
}

/// Runs `f` in a frame of its own, from its start again with each answer (`Game::run`).
fn through_its_questions<T>(g: &mut RulesGame, frame: Frame, declines: bool, f: impl Fn(&mut Cx) -> R<T>) -> Result<T, String> {
    g.state.frame_push(frame);
    let at = g.state.agenda.len() - 1;
    let (mark, told) = (g.state.mark(), g.log.len());
    let mut answers = Vec::new();
    loop {
        g.one_event = OneEvent::NONE;
        JUDGED.set(Some(Vec::new()));
        let given = answers.clone();
        g.state.update_frame(at, |f| f.answers = given);
        let mut cx = Cx { g, frame: at, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        let result = f(&mut cx);
        let asked_at = cx.asked_at;
        let Some(asked) = g.state.agenda[at].pending.clone() else { return result.map_err(|_| "it stopped, and nothing was asked".into()) };
        // Judged of the position it was asked in.
        if let Some((back_to, _)) = asked_at {
            g.state.revert(back_to);
        }
        let Some(answer) = answer(g, &asked, declines) else { return Err(format!("no answer to {:?}", asked.kind)) };
        answers.push((Some(asked.player), answer));
        if answers.len() > 24 {
            return Err(format!("it goes on asking {:?}", asked.kind));
        }
        g.state.revert(mark);
        g.log.truncate(told);
    }
}

/// A frame in which an ability of nothing in particular resolves, for what an effect does.
fn an_effects_frame(g: &mut RulesGame) -> Frame {
    let source = g.state.battlefield()[0];
    let ability = AbilityRef { card: g.cards.intrinsic, index: 0 };
    g.state.stack_push(crate::actions::stack_item(StackKind::Triggered, source, ability, YOU, &[]));
    Frame::new(FrameKind::Resolve { serial: g.state.stack.last().expect("just put there").serial })
}

/// The spell `card`, cast as `cast`, on the stack.
fn spell_of(g: &mut RulesGame, card: CardId, cast: Cast) -> ObjectId {
    let spell = put_card(g, card, Zone::STACK, YOU);
    let def = g.cards.get(card);
    // An Aura spell's target is what an Aura put onto the battlefield is answered to enchant (`answer`).
    let target = if def.enchant.is_some() && cast != Cast::FaceDown {
        let cx = looking(g);
        let hosts = crate::attach::aura_hosts(&cx, spell, &cx.chars(spell), YOU, 0, &[]);
        hosts.first().copied()
    } else {
        None
    };
    let mut item = crate::actions::stack_item(StackKind::Spell, spell, AbilityRef::spell(card), YOU, target.as_slice());
    if def.is_room() {
        item.way = WAY_SPLIT_LEFT;
        let half = g.cards.id_of(def.split.expect("a Room has two halves").0);
        g.state.update_obj(spell, |o| (o.cast_way, o.copy) = (WAY_SPLIT_LEFT, Some(Copiable::of(half))));
    }
    if cast == Cast::FaceDown {
        let values = g.cards.face_down_values(FaceDown::Bare);
        g.state.update_obj(spell, |o| {
            (o.copy, o.face_down, o.marks.face_down_as) = (None, true, Some(values));
            o.cast_way = 0;
        });
        item.way = 0;
    }
    if cast == Cast::WithEverything {
        (item.kicked, item.paid, item.gift, item.x) = (3, 1, Some(OPPONENT), 2);
        g.state.update_obj(spell, |o| {
            (o.kicked, o.paid, o.gift, o.x) = (3, 1, Some(OPPONENT), 2);
            o.spent = ManaPool([1, 2, 0, 1, 0, 1]);
        });
    }
    g.state.stack_push(item);
    spell
}

/// What `object` entered as when `f` ran, if one permanent did.
fn way(g: &mut RulesGame, name: &'static str, object: ObjectId, frame: Frame, declines: bool, f: impl Fn(&mut Cx) -> R<Option<ObjectId>>) -> Result<Way, String> {
    let (before, objects) = (g.log.len(), g.state.objects.len());
    let entered = through_its_questions(g, frame, declines, f);
    let judged = JUDGED.take().unwrap_or_default();
    let id = entered?.filter(|&id| g.state.obj(id).zone.is(ZoneKind::Battlefield)).ok_or(STAYED)?;
    let cx = looking(g);
    let there = Seen::of(&cx, id);
    let [judged] = &judged[..] else { return Err(format!("{} permanents entered", judged.len())) };
    let told = cx.g.log[before..]
        .iter()
        .filter(|r| {
            // Nor the bookkeeping of a payment, whose own events say what was paid.
            !matches!(
                r.event,
                Event::ZoneChange { .. }
                    | Event::TokenCreatedByAbility { .. }
                    | Event::Resolved { .. }
                    | Event::ResolutionPaymentBegan { .. }
                    | Event::ResolutionCostObjectPaid { .. }
            )
        })
        .map(|r| match r.event {
            // Which row of last-known information it left is no part of what happened.
            Event::Entered { permanent, controller, types, .. } => format!("{permanent:?} entered under {controller:?} as {types:?}"),
            event => format!("{event:?}"),
        })
        .map(|told| {
            let told = told.replace(&format!("{id:?}"), "it").replace(&format!("{object:?}"), "it");
            // What else became a new object, a card discarded for it.
            (objects..cx.s().objects.len()).fold(told, |told, new| told.replace(&format!("ObjectId({new})"), "another"))
        })
        .collect();
    Ok(Way { name, token: cx.s().obj(id).token, judged: judged.clone(), there, told })
}

fn ways(card: CardId, cast: Cast, declines: bool) -> Vec<Result<Way, String>> {
    let room = table().get(card).is_room();
    let mut ways = Vec::new();
    let mut add = |made: &mut dyn FnMut(&mut RulesGame) -> Result<Way, String>| {
        let mut g = board();
        let made = catch_unwind(AssertUnwindSafe(|| made(&mut g)));
        ways.push(made.unwrap_or_else(|_| Err("the engine panicked".into())));
    };
    // Nothing was chosen or paid for what is put there, and no half of a Room cast (CR 400.7d, 709.5d).
    if cast == Cast::Plainly {
        add(&mut |g| {
            let frame = an_effects_frame(g);
            let held = put_card(g, card, Zone::COMMAND, YOU);
            way(g, "a card", held, frame, declines, |cx| put_onto_battlefield(cx, &[(held, YOU, false)], ZoneReason::Other).map(|new| new.first().copied()))
        });
        add(&mut |g| {
            let frame = an_effects_frame(g);
            let held = put_card(g, card, Zone::COMMAND, YOU);
            way(g, "a token copy", held, frame, declines, |cx| {
                let values = cantrip_api::Query::copiable_values(&*cx, held);
                create_token_copies(cx, values, YOU, 1).map(|new| new.first().copied())
            })
        });
    }
    if cast == Cast::FaceDown {
        add(&mut |g| {
            let frame = an_effects_frame(g);
            let held = put_card(g, card, Zone::COMMAND, YOU);
            way(g, "a card face down", held, frame, declines, |cx| put_onto_battlefield_face_down(cx, held, YOU, FaceDown::Bare, false))
        });
    }
    if cast != Cast::Plainly || !room {
        add(&mut |g| {
            let spell = spell_of(g, card, cast);
            let frame = Frame::new(FrameKind::Resolve { serial: g.state.stack.last().expect("the spell").serial });
            way(g, "its spell", spell, frame, declines, |cx| crate::resolve::resolve(cx).map(|_| cx.s().obj(spell).became))
        });
        add(&mut |g| {
            let original = spell_of(g, card, cast);
            let spent = g.state.obj(original).spent;
            let mut cx = looking(g);
            let copy = copy_spell(&mut cx, original, YOU, false).ok().flatten().ok_or("it was not copied")?;
            // As one that was cast has (CR 707.12), of a card cast face down too: nobody spent any on another, and a copy of a
            // face-down spell is face up (CR 707.2).
            g.state.update_obj(copy, |o| o.spent = spent);
            if cast == Cast::FaceDown {
                let was = *g.state.obj(original);
                g.state.update_obj(copy, |o| (o.card, o.copy, o.face_down, o.marks.face_down_as) = (card, None, true, was.marks.face_down_as));
            }
            let frame = Frame::new(FrameKind::Resolve { serial: g.state.stack.last().expect("the copy").serial });
            way(g, "a copy of its spell", copy, frame, declines, |cx| crate::resolve::resolve(cx).map(|_| cx.s().obj(copy).became))
        });
    }
    ways
}

/// Whether the card's own text or a rule about what it is says how it enters: what it enters with, as or as a copy of, prepared,
/// with a protector, with the counters its kind has.
fn has_an_enters_rule(def: &CardDef) -> bool {
    def.enters.is_some()
        || def.enters_as_copy.is_some()
        || def.riot
        || def.is_room()
        || crate::counters::intrinsic_possible(def)
        || def.types.has(CardType::Battle)
        || def.replacements.iter().any(|r| r.kind == ReplacementKind::ZoneChange)
}

#[test]
fn every_card_enters_as_one_permanent_however_it_comes_and_is_judged_as_it() {
    let table = table();
    // A card that panics is told of with the others below; a test failing beside this one still says why.
    let (here, loud) = (std::thread::current().id(), std::sync::Arc::new(std::panic::take_hook()));
    let others = loud.clone();
    std::panic::set_hook(Box::new(move |panic| {
        if std::thread::current().id() != here {
            others(panic);
        }
    }));
    let (mut cards, mut with_a_rule, mut compared, mut wrong) = (0, 0, 0, Vec::new());
    let mut left_out: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (i, def) in table.cards.iter().enumerate() {
        if !def.oracle || !table.card_named[i] || instant_or_sorcery(def) {
            continue;
        }
        cards += 1;
        with_a_rule += usize::from(has_an_enters_rule(def));
        for (cast, declines) in
            [(Cast::Plainly, false), (Cast::Plainly, true), (Cast::WithEverything, false), (Cast::WithEverything, true), (Cast::FaceDown, false)]
        {
            let mut entered = Vec::new();
            for way in ways(CardId(i as u16), cast, declines) {
                match way {
                    Ok(way) => entered.push(way),
                    // Mox Diamond, its discard declined; an Aura with nothing to enchant.
                    Err(why) if why == STAYED => left_out.entry(why).or_default().push(def.name),
                    Err(why) => wrong.push(format!("{}: {why}", def.name)),
                }
            }
            for way in &entered {
                compared += 1;
                if way.judged != way.there {
                    wrong.push(format!("{}: {} was judged otherwise: {:?}", def.name, way.name, way.judged.differs(&way.there)));
                }
            }
            for (i, b) in entered.iter().enumerate() {
                for a in &entered[..i] {
                    let mut differ = Vec::new();
                    // Its own text may tell a token from a card: in its characteristics ("nontoken creatures you control have
                    // ...") or in whether it triggers ("whenever one or more tokens you control enter"). Whatever else the
                    // permanent is, or was told of it, is the same for such a card as for any other.
                    let told_apart = a.token != b.token && def.text.to_lowercase().contains("token");
                    if told_apart && (a.there != b.there || a.told != b.told) {
                        left_out.entry("what its text tells a token from a card in".into()).or_default().push(def.name);
                    }
                    let (chars, row) = (a.there.chars != b.there.chars, a.there.row != b.there.row || a.there.mana_value != b.there.mana_value);
                    if row || (chars && !told_apart) {
                        differ.push(format!("{}: {} and {} differ: {:?}", def.name, a.name, b.name, a.there.differs(&b.there)));
                    }
                    let told = |way: &Way| way.told.iter().filter(|t| !(told_apart && t.starts_with("Triggered"))).cloned().collect::<Vec<_>>();
                    if told(a) != told(b) {
                        differ.push(format!("{}: of {} and {} were told {:?} and {:?}", def.name, a.name, b.name, a.told, b.told));
                    }
                    wrong.append(&mut differ);
                }
            }
        }
    }
    std::panic::set_hook(Box::new(move |panic| loud(panic)));
    for (why, names) in &mut left_out {
        names.dedup();
        println!("left out, {why}: {names:?}");
    }
    println!("{cards} cards, {with_a_rule} with a rule of how they enter: {compared} permanents");
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
}

/// A token receives its timestamp as it enters (CR 613.7d), after what was done for its entry: the land discarded for a token copy
/// of Mox Diamond was in the graveyard before the token was on the battlefield.
#[test]
fn a_token_has_the_timestamp_of_its_entry() {
    let mut g = board();
    let mox = table().find("Mox Diamond").expect("Mox Diamond");
    let held = put_card(&mut g, mox, Zone::COMMAND, YOU);
    let before = g.state.objects.len();
    let frame = an_effects_frame(&mut g);
    let token = through_its_questions(&mut g, frame, false, |cx| {
        let values = cantrip_api::Query::copiable_values(&*cx, held);
        create_token_copies(cx, values, YOU, 1)
    })
    .expect("it entered")[0];
    let discarded: Vec<ObjectId> = g.state.zone(Zone::graveyard(YOU)).iter().copied().filter(|id| id.index() >= before).collect();
    assert_eq!(discarded.len(), 1, "a land was discarded for it");
    assert!(g.state.obj(token).timestamp > g.state.obj(discarded[0]).timestamp);
}

/// A card put onto the battlefield from face-down exile is judged with nothing of what it was there (CR 400.7): face up, and with no
/// special action to turn it face up, which the Guide would have with morph as a face-down permanent (CR 702.37e).
#[test]
fn a_card_face_down_in_exile_is_judged_face_up() {
    for name in ["Forest", "Abzan Guide"] {
        let mut g = board();
        let card = table().find(name).unwrap_or_else(|| panic!("no {name}"));
        let held = put_card(&mut g, card, Zone::exile(YOU), YOU);
        g.state.update_obj(held, |o| (o.face_down, o.seen_by) = (true, u8::MAX));
        let frame = an_effects_frame(&mut g);
        let way = way(&mut g, "a card", held, frame, false, |cx| {
            put_onto_battlefield(cx, &[(held, YOU, false)], ZoneReason::Other).map(|new| new.first().copied())
        })
        .unwrap_or_else(|why| panic!("{name}: {why}"));
        assert!(!way.there.row.face_down, "{name}");
        assert_eq!(way.judged, way.there, "{name}");
    }
}

/// The two cards of every meld pair meld into the permanent they were judged to become, its mana value theirs together (CR 713.5c,
/// 202.3c).
#[test]
fn a_melded_permanent_is_judged_as_it() {
    let table = table();
    let mut pairs = 0;
    for (i, def) in table.cards.iter().enumerate().filter(|(i, _)| table.card_named[*i]) {
        let Some(with) = def.meld.and_then(|m| table.find(m.with)) else { continue };
        let mut g = board();
        let held = [CardId(i as u16), with].map(|card| put_card(&mut g, card, Zone::exile(YOU), YOU));
        let frame = an_effects_frame(&mut g);
        let way = way(&mut g, "melded", held[0], frame, false, |cx| meld(cx, held[0], held[1], YOU)).unwrap_or_else(|why| panic!("{}: {why}", def.name));
        assert_eq!(way.judged, way.there, "{}", def.name);
        assert_eq!(way.there.mana_value, def.cost.mana_value() + table.get(with).cost.mana_value(), "{}", def.name);
        pairs += 1;
    }
    assert!(pairs > 0);
}
