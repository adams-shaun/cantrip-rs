//! Every name placed on `Seen`, `SeenObj` and `SeenPlayer` notes what it gives out. Each is asked of a position before and
//! after every write there is below (`writes`), and where the write changed its answer, what it noted must say so.
use crate::seen::{self, everything, noting, read, read_object, unnoted};
use crate::*;

const ME: PlayerId = PlayerId(0);
const YOU: PlayerId = PlayerId(1);
const BEAR: ObjectId = ObjectId(0);
const WOLF: ObjectId = ObjectId(1);
const LEFT: ObjectId = ObjectId(2);
const ABSENT: ObjectId = ObjectId(3);
const CARD: ObjectId = ObjectId(4);
const TOKEN: ObjectId = ObjectId(5);
const BELOW: ObjectId = ObjectId(6);
const SPELL: ObjectId = ObjectId(7);
const OLD_SPELL: ObjectId = ObjectId(8);
const TEXT: CardId = CardId(3);
const BY: Linked = Linked { object: BEAR, text: TEXT, acquired: Acquired::OWN };
const SERIAL: u32 = 40;

fn item(kind: StackKind, object: ObjectId, serial: u32) -> StackItem {
    StackItem {
        chosen: None,
        event_amount: None,
        kind,
        object,
        ability: AbilityRef { card: CardId(0), index: 0 },
        controller: ME,
        inline_targets: [Target::None; INLINE_TARGETS],
        target_count: 0,
        inline_spec_of: [0; INLINE_TARGETS],
        x: 0,
        kicked: 0,
        counted: 0,
        paid: 0,
        way: 0,
        modes: 0,
        choice: 0,
        subject: Target::None,
        data: [0; 2],
        members: Span::default(),
        serial,
        gift: None,
        shares: StackItem::NO_SHARES,
        opponent_choosing: None,
        spill: 0,
        exile_instead: ExileInsteads::NONE,
        flashback: false,
        attacking: false,
        since: 0,
        tapped_since: 0,
        copied: false,
        cast_known: u32::MAX,
        acquired: Acquired::OWN,
        instance: AbilityAcquisition::OWN,
        words: Words::NONE,
    }
}

fn known(id: ObjectId, controller: PlayerId) -> LastKnown {
    LastKnown {
        id,
        commander_ids: [ObjectId::NONE; 8],
        card: CardId(0),
        controller,
        name: "",
        name_set: false,
        supertypes: Supertypes::default(),
        no_cost: false,
        types: TypeSet::NONE,
        subtypes: SubtypeSet::NONE,
        colors: ColorSet::NONE,
        power: None,
        toughness: None,
        base_power: None,
        keywords: Keywords::NONE,
        toxic: 0,
        protection: ColorSet::NONE,
        protection_colorless: false,
        protection_players: 0,
        protection_types: TypeSet::NONE,
        protection_subtypes: SubtypeSet::NONE,
        protection_mana_value: None,
        spell: false,
        protection_colored_spells: false,
        protection_everything: false,
        hexproof_from: HexproofFrom::NONE,
        must_attack: 0,
        attacking: false,
        attacked: Target::None,
        enchanted: false,
        suspected: false,
        blocked_creatures: Span::default(),
        blocking_creatures: Span::default(),
        banded_creatures: Span::default(),
        mana_value: 0,
        abilities: [None; MAX_ABILITIES],
        words: Words::NONE,
    }
}

fn effect(kind: EffectKind, controller: PlayerId) -> ContinuousEffect {
    ContinuousEffect { source: BEAR, controller, timestamp: 5, affected: BEAR, kind, duration: Duration::EndOfTurn, words: Words::NONE }
}

/// `ABSENT` was phased out under `under`'s control.
fn phased_out(s: &mut GameState, under: PlayerId) {
    let last_known = s.last_known_push(known(ABSENT, under));
    s.update_obj(ABSENT, |o| o.marks.phased = Some(Phased { last_known, under, indirect: false, until_leaves: None, tapped_as_it_returns: false }));
}

/// Three players. The first has two creatures, one that left, one phased out, a library of a token over two cards, and a spell
/// with two targets on the stack.
fn position() -> GameState {
    let mut s = GameState::new(3, 1);
    for (id, zone, token) in [
        (BEAR, Zone::BATTLEFIELD, false),
        (WOLF, Zone::BATTLEFIELD, false),
        (LEFT, Zone::BATTLEFIELD, false),
        (ABSENT, Zone::PHASED_OUT, false),
        (CARD, Zone::library(ME), false),
        (TOKEN, Zone::library(ME), true),
        (BELOW, Zone::library(ME), false),
        (SPELL, Zone::STACK, false),
        (OLD_SPELL, Zone::graveyard(ME), false),
    ] {
        let mut obj = Obj::new(CardId(id.0 as u16), ME, zone);
        obj.token = token;
        assert_eq!(s.push_obj(obj), id);
    }
    for (zone, id) in [
        (Zone::BATTLEFIELD, BEAR),
        (Zone::BATTLEFIELD, WOLF),
        (Zone::PHASED_OUT, ABSENT),
        (Zone::library(ME), TOKEN),
        (Zone::library(ME), CARD),
        (Zone::library(ME), BELOW),
        (Zone::STACK, SPELL),
        (Zone::graveyard(ME), OLD_SPELL),
    ] {
        s.zone_push(zone, id);
    }
    phased_out(&mut s, ME);
    let mut spell = item(StackKind::Spell, SPELL, 1);
    s.set_item_targets(&mut spell, &[Target::Object(BEAR), Target::Player(YOU)], &[0, 1], &[2, 3]);
    s.stack_push(spell);
    s.members_push(&[BEAR, WOLF]);
    s
}

type Write = (&'static str, Note, fn(&mut GameState));

fn of(facets: Facets) -> Note {
    let mut note = Note::default();
    note.add(facets);
    note
}

fn part(id: ObjectId, aspects: Aspects) -> Note {
    let mut note = Note::default();
    note.add_object(id, aspects);
    note
}

fn both(mut one: Note, other: Note) -> Note {
    one.add_all(&other);
    one
}

trait And {
    fn and(self, id: ObjectId, aspects: Aspects) -> Note;
}

impl And for Note {
    fn and(mut self, id: ObjectId, aspects: Aspects) -> Note {
        self.add_object(id, aspects);
        self
    }
}

fn chose(made: object::Entered) -> impl Fn(&mut Obj) {
    move |o| o.marks.choices = Choices::entered(TEXT, made)
}

/// Writes of every part of the position, each with the part it is: what an act that did it would state.
fn writes() -> Vec<Write> {
    use object::Entered;
    vec![
        ("a permanent enters", both(of(Facets::zone(Zone::BATTLEFIELD)), part(LEFT, Aspects::PLACE)), |s| s.zone_push(Zone::BATTLEFIELD, LEFT)),
        ("a permanent is in the battlefield's list for a moment", both(of(Facets::zone(Zone::BATTLEFIELD)), part(BEAR, Aspects::PLACE)), |s| {
            s.zone_remove(Zone::BATTLEFIELD, BEAR);
        }),
        ("the battlefield empties", both(of(Facets::zone(Zone::BATTLEFIELD)), part(BEAR, Aspects::PLACE).and(WOLF, Aspects::PLACE)), |s| {
            s.zone_remove(Zone::BATTLEFIELD, BEAR);
            s.zone_remove(Zone::BATTLEFIELD, WOLF);
        }),
        ("a library loses its top card", both(of(Facets::zone(Zone::library(ME))), part(CARD, Aspects::PLACE)), |s| {
            s.zone_remove(Zone::library(ME), CARD);
        }),
        ("a card goes to a hand", of(Facets::zone(Zone::hand(ME))), |s| s.zone_push(Zone::hand(ME), BELOW)),
        ("a card goes to a graveyard", of(Facets::zone(Zone::graveyard(YOU))), |s| s.zone_push(Zone::graveyard(YOU), BELOW)),
        ("a card is exiled", of(Facets::zone(Zone::exile(ME))), |s| s.zone_push(Zone::exile(ME), BELOW)),
        ("a card goes to the sideboard", of(Facets::zone(Zone::sideboard(ME))), |s| s.zone_push(Zone::sideboard(ME), BELOW)),
        ("a card goes to the command zone", of(Facets::zone(Zone::COMMAND)), |s| s.zone_push(Zone::COMMAND, BELOW)),
        ("a permanent phases in", both(of(Facets::zone(Zone::PHASED_OUT)), part(ABSENT, Aspects::PLACE)), |s| {
            s.zone_remove(Zone::PHASED_OUT, ABSENT);
        }),
        ("an object moves", part(BEAR, Aspects::PLACE), |s| s.update_obj(BEAR, |o| (o.zone, o.became) = (Zone::hand(ME), Some(WOLF)))),
        ("an object left", part(LEFT, Aspects::PLACE), |s| {
            let row = s.last_known_push(known(LEFT, YOU));
            s.update_obj(LEFT, |o| (o.became, o.last_known) = (Some(CARD), Some(row)));
        }),
        ("an object phased out again", part(ABSENT, Aspects::REST), |s| phased_out(s, YOU)),
        ("a phased-out object moves", part(ABSENT, Aspects::PLACE), |s| s.update_obj(ABSENT, |o| o.zone = Zone::BATTLEFIELD)),
        ("control changes", part(BEAR, Aspects::HELD), |s| s.update_obj(BEAR, |o| o.controller = YOU)),
        ("an object is another card", part(BEAR, Aspects::HELD), |s| s.update_obj(BEAR, |o| (o.card, o.token, o.owner) = (CardId(90), true, YOU))),
        ("a card of the library is a token", part(CARD, Aspects::HELD), |s| s.update_obj(CARD, |o| o.token = true)),
        ("an object is tapped", part(BEAR, Aspects::TAPPED), |s| s.update_obj(BEAR, |o| o.tapped = true)),
        ("an object gets a counter", part(BEAR, Aspects::COUNTERS), |s| s.update_obj(BEAR, |o| o.test_counter(CounterKind::Charge))),
        ("an object is attached", part(BEAR, Aspects::REST), |s| s.update_obj(BEAR, |o| o.attached_to = Some(WOLF))),
        ("a color is chosen", part(BEAR, Aspects::REST), |s| s.update_obj(BEAR, chose(Entered { color: Some(Color::Red), ..Entered::default() }))),
        ("a type is chosen", part(BEAR, Aspects::REST), |s| s.update_obj(BEAR, chose(Entered { subtype: Some(Subtype::Elf), ..Entered::default() }))),
        ("two types are chosen", part(BEAR, Aspects::REST), |s| {
            s.update_obj(BEAR, chose(Entered { subtype_pair: Some([Subtype::Elf, Subtype::Goblin]), ..Entered::default() }))
        }),
        ("a player is chosen", part(BEAR, Aspects::REST), |s| s.update_obj(BEAR, chose(Entered { player: Some(YOU), ..Entered::default() }))),
        ("a name is chosen", part(BEAR, Aspects::REST), |s| s.update_obj(BEAR, chose(Entered { card: Some(TEXT), ..Entered::default() }))),
        ("a word is chosen", part(BEAR, Aspects::REST), |s| {
            s.update_obj(BEAR, chose(Entered { option: Some(ChosenOption { card: TEXT, index: 1 }), ..Entered::default() }))
        }),
        ("a number is chosen", part(BEAR, Aspects::REST), |s| s.update_obj(BEAR, chose(Entered { number: Some(4), ..Entered::default() }))),
        ("an object is chosen", part(BEAR, Aspects::REST), |s| s.update_obj(BEAR, chose(Entered { object: Some(WOLF), ..Entered::default() }))),
        ("a type is chosen in secret", part(BEAR, Aspects::REST), |s| {
            s.update_obj(BEAR, |o| assert!(o.marks.choices.keep(BY, Kept::SecretSubtype(Subtype::Elf, ME))))
        }),
        ("an emblem is made", part(BEAR, Aspects::REST), |s| s.update_obj(BEAR, |o| assert!(o.marks.choices.keep(BY, Kept::Maker(WOLF))))),
        ("life is lost", of(Facets::life(ME)), |s| s.update_player(ME, |p| p.life -= 2)),
        ("a player has mana", of(Facets::player(ME)), |s| s.update_player(ME, |p| p.lands_played += 1)),
        ("an effect begins", of(Facets::RULES), |s| s.effect_push(effect(EffectKind::ControlsPlayer(ME), YOU))),
        ("two creatures are paired", of(Facets::PAIRS), |s| s.set_pairs(vec![[BEAR, WOLF]])),
        ("a creature attacks", of(Facets::COMBAT), |s| s.set_attackers(vec![Attacker::new(BEAR, Target::Player(YOU), YOU, TypeSet::NONE)])),
        ("a creature blocks", of(Facets::COMBAT), |s| {
            s.set_blockers(vec![WOLF]);
            s.set_blocks(vec![Block { blocker: WOLF, attacker: BEAR, first_strike: false }]);
        }),
        ("an ability is put on the stack", of(Facets::STACK), |s| s.stack_push(item(StackKind::Activated, BEAR, 2))),
        ("a spell gets other targets", of(Facets::STACK), |s| {
            let mut spell = s.stack[0];
            s.set_item_targets(&mut spell, &[Target::None, Target::Object(WOLF)], &[1, 2], &[7, 8]);
            s.stack_set(0, spell);
        }),
        ("a spell left the stack", of(Facets::STACK), |s| s.left_stack.push(item(StackKind::Spell, OLD_SPELL, 3))),
        ("an ability left the stack", of(Facets::STACK), |s| s.left_stack.push(item(StackKind::Activated, BEAR, SERIAL))),
        ("the batches are others", of(Facets::STACK), |s| s.members[0] = CARD),
        ("the turn passes", of(Facets::TURN), |s| s.update_turn(|t| (t.number, t.active) = (t.number + 1, YOU))),
        ("a player leaves", of(Facets::TURN), |s| s.update_player(YOU, |p| p.lost = true)),
    ]
}

/// Holds what `name` notes to every write; a write must change its answer, or nothing is shown.
fn holds(name: &str, ask: impl Fn(&Seen) -> String) {
    let before = position();
    let (was, note) = noting(|| ask(Seen::of(&before)));
    assert!(!note.is_everything(), "{name} is placed, and notes everything");
    assert_eq!(noting(|| ask(Seen::of(&before))).1, note, "{name} notes the same each time");
    let mut changed = 0;
    for (what, written, write) in writes() {
        let mut after = before.clone();
        write(&mut after);
        if ask(Seen::of(&after)) != was {
            changed += 1;
            assert!(note.changed_by(&written), "{name} answers otherwise once {what}, and noted only {note:?}");
        }
    }
    assert!(changed > 0, "nothing here changes what {name} answers");
}

/// One test for each name - the seats as dealt, which nothing changes, of the active player's - so that a name placed too narrowly fails by its own.
macro_rules! placed {
    ($($name:ident: |$s:ident| $ask:expr;)*) => {
        $(#[test]
        fn $name() {
            holds(stringify!($name), |$s| format!("{:?}", $ask));
        })*
    };
}

placed! {
    obj_place: |s| { let o = s.obj(BEAR); (o.zone, o.became) };
    obj_held: |s| { let o = s.obj(BEAR); (o.card, o.token, o.owner, o.controller) };
    obj_counters: |s| s.obj(BEAR).counters(CounterKind::Charge);
    obj_has_counters: |s| s.obj(BEAR).has_counters();
    obj_whole: |s| *s.obj(BEAR).whole();
    obj_any_other_field: |s| { let o = s.obj(BEAR); (o.tapped, o.attached_to) };
    player_life: |s| s.player(ME).life;
    player_any_other_field: |s| *s.player(ME);
    zone_battlefield: |s| s.zone(Zone::BATTLEFIELD);
    zone_hand: |s| s.zone(Zone::hand(ME));
    zone_library: |s| s.zone(Zone::library(ME));
    zone_graveyard: |s| s.zone(Zone::graveyard(YOU));
    zone_exile: |s| s.zone(Zone::exile(ME));
    zone_sideboard: |s| s.zone(Zone::sideboard(ME));
    zone_command: |s| s.zone(Zone::COMMAND);
    zone_phased_out: |s| s.zone(Zone::PHASED_OUT);
    battlefield: |s| s.battlefield();
    library_cards: |s| s.library_cards(ME).collect::<Vec<_>>();
    library_top: |s| s.library_top(ME);
    last_known: |s| s.last_known(LEFT).map(|k| k.controller);
    phased_last_known: |s| s.phased_last_known(ABSENT).map(|k| k.controller);
    paired_with: |s| s.paired_with(BEAR);
    effects: |s| s.effects();
    player_controller: |s| s.player_controller(ME);
    stack: |s| s.stack();
    attackers: |s| s.attackers();
    blockers: |s| s.blockers();
    blocks: |s| s.blocks();
    made_by: |s| s.made_by(BEAR);
    chosen_color: |s| s.chosen_color(BY);
    chosen_subtype: |s| s.chosen_subtype(BY);
    chosen_subtype_pair: |s| s.chosen_subtype_pair(BY);
    secret_subtype: |s| s.secret_subtype(BY);
    chosen_player: |s| s.chosen_player(BY);
    chosen_card: |s| s.chosen_card(BY);
    chosen_option: |s| s.chosen_option(BY);
    chosen_number: |s| s.chosen_number(BY);
    chosen_object: |s| s.chosen_object(BY);
    chosen_object_since: |s| s.chosen_object_since(BY);
    targets: |s| s.targets(&s.stack()[0]);
    target: |s| s.target(&s.stack()[0], 0);
    spec: |s| s.spec(&s.stack()[0], 0);
    share: |s| s.share(&s.stack()[0], 0);
    spec_targets: |s| s.spec_targets(&s.stack()[0], 1);
    left_stack: |s| s.left_stack(OLD_SPELL).map(|i| i.serial);
    left_ability: |s| s.left_ability(SERIAL).map(|i| i.object);
    members: |s| s.members(Span { start: 0, len: 2 });
    turn: |s| s.turn;
    seats: |s| (s.seats().collect::<Vec<_>>(), s.turn.active);
    in_game: |s| s.in_game(YOU);
    apnap: |s| s.apnap().collect::<Vec<_>>();
    turn_order_from: |s| s.turn_order_from(ME).collect::<Vec<_>>();
    next_player: |s| s.next_player(s.turn.active);
    opponents: |s| s.opponents(ME).collect::<Vec<_>>();
    opponents_ever: |s| (s.opponents_ever(ME).collect::<Vec<_>>(), s.turn.active);
}

/// What the names that take a stack item note of the stack by themselves: an item kept from before is asked about without
/// the stack being read for it, and where it keeps its targets may be the state's.
#[test]
fn what_is_asked_of_a_stack_item_notes_the_stack() {
    let state = position();
    let (s, item) = (Seen::of(&state), &state.stack[0]);
    let stack = of(Facets::STACK);
    assert_eq!(noting(|| s.targets(item).len()).1, stack);
    assert_eq!(noting(|| s.target(item, 0)).1, stack);
    assert_eq!(noting(|| s.spec(item, 0)).1, stack);
    assert_eq!(noting(|| s.share(item, 0)).1, stack);
    assert_eq!(noting(|| s.spec_targets(item, 0)).1, stack);
}

/// Anything not placed - a field, a method, the state handed on - is read through `Deref`.
#[test]
fn a_name_not_placed_notes_everything() {
    let state = position();
    let s = Seen::of(&state);
    assert!(noting(|| s.attackers.len()).1.is_everything(), "a field");
    assert!(noting(|| s.merge_of(BEAR).is_some()).1.is_everything(), "a method");
    fn handed(s: &GameState) -> usize {
        s.objects.len()
    }
    assert!(noting(|| handed(s)).1.is_everything(), "the whole");
}

/// Every method of `GameState` a name was placed for gives the same answer through it, and `has_object`'s can't change.
#[test]
fn a_seen_is_the_state_it_was_made_of() {
    let state = position();
    let s = Seen::of(&state);
    assert_eq!(s.turn, state.turn);
    assert!(std::ptr::eq(&raw const s.turn, &raw const state.turn), "the same place");
    assert!(std::ptr::eq::<GameState>(&**s, &state));
    assert!(s.has_object(OLD_SPELL) && !s.has_object(ObjectId(OLD_SPELL.0 + 1)));
    assert_eq!(s.obj(BEAR).whole(), state.obj(BEAR));
}

#[test]
fn a_question_within_another_is_part_of_what_that_one_read() {
    let ((inner, after), outer) = noting(|| {
        read(Facets::life(ME));
        let inner = noting(|| read_object(BEAR, Aspects::PLACE)).1;
        read(Facets::STACK);
        (inner, seen::on())
    });
    assert!(after);
    assert_eq!(inner, part(BEAR, Aspects::PLACE), "only its own");
    let mut all = of(Facets::life(ME).and(Facets::STACK));
    all.add_object(BEAR, Aspects::PLACE);
    assert_eq!(outer, all);
    assert!(!seen::on());
}

#[test]
fn what_is_not_to_be_noted_is_not_and_noting_goes_on_after_it() {
    let ((), note) = noting(|| {
        unnoted(|| {
            everything();
            assert_eq!(noting(|| read(Facets::STACK)).1, of(Facets::STACK), "a question of its own still notes");
        });
        read(Facets::HISTORY);
    });
    assert_eq!(note, of(Facets::HISTORY));
}

/// A scenario that panics is reported and the next one run on the same thread.
#[test]
fn a_panic_ends_the_noting() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let caught = std::panic::catch_unwind(|| {
        noting(|| {
            read(Facets::STACK);
            panic!("within a question");
        })
    });
    std::panic::set_hook(hook);
    assert!(caught.is_err() && !seen::on());
    assert_eq!(noting(|| ()).1, Note::NOTHING);
}

#[test]
fn nothing_is_noted_unless_asked() {
    everything();
    read(Facets::STACK);
    assert_eq!(noting(|| ()).1, Note::NOTHING);
}

#[test]
fn everything_holds_nothing_beside_it() {
    let ((), note) = noting(|| {
        read_object(BEAR, Aspects::ROW);
        read(Facets::STACK);
        everything();
        read_object(WOLF, Aspects::ROW);
        read(Facets::RULES);
    });
    assert_eq!(note, Note::everything());
}

#[test]
fn what_an_act_writes_changes_what_was_read_of_it() {
    let everything = Note::everything();
    let bear = part(BEAR, Aspects::COUNTERS);
    assert!(bear.changed_by(&part(BEAR, Aspects::ROW)));
    assert!(!bear.changed_by(&part(BEAR, Aspects::PLACE)), "another part of it");
    assert!(!bear.changed_by(&part(WOLF, Aspects::ROW)), "another object");
    assert!(!bear.changed_by(&of(Facets::STACK)));
    assert!(everything.changed_by(&bear));
    assert!(bear.changed_by(&everything));
    assert!(!everything.changed_by(&Note::NOTHING), "nothing was written");
    // The turn is read without a word, so even who noted nothing may have read it.
    assert!(Note::NOTHING.changed_by(&of(Facets::TURN)));
    assert!(Note::NOTHING.changed_by(&everything));
    assert!(!Note::NOTHING.changed_by(&bear));
}

/// `Note::print`, which the engine's check of the notes compares (`cantrip_rules::noted`), is another number once any part the
/// note has is another, and the same while none is.
#[test]
fn a_print_follows_the_parts_its_note_has() {
    let before = position();
    let print = |note: &Note, s: &GameState| note.print(s, |h| std::hash::Hash::hash(&s.effects, h)).expect("not the history or everything");
    for (what, written, write) in writes() {
        let mut after = before.clone();
        write(&mut after);
        assert_ne!(print(&written, &before), print(&written, &after), "{what}");
        let other = part(WOLF, Aspects::ROW);
        if !other.changed_by(&written) {
            assert_eq!(print(&other, &before), print(&other, &after), "{what}");
        }
    }
    // Whether an object is in the list of the zone its row names is its place, apart from the rest of that list.
    let mut out_of_its_list = before.clone();
    out_of_its_list.zone_remove(Zone::BATTLEFIELD, BEAR);
    assert_ne!(print(&part(BEAR, Aspects::PLACE), &before), print(&part(BEAR, Aspects::PLACE), &out_of_its_list));
    assert_eq!(Note::everything().print(&before, |_| ()), None);
    assert_eq!(of(Facets::HISTORY).print(&before, |_| ()), None);
}

/// Each zone of each player, each player and each life total is a part of its own.
#[test]
fn the_parts_are_apart() {
    let mut parts = vec![Facets::EVERYTHING, Facets::TURN, Facets::HISTORY, Facets::RULES, Facets::STACK, Facets::COMBAT, Facets::PAIRS];
    parts.extend([Zone::BATTLEFIELD, Zone::COMMAND, Zone::PHASED_OUT].map(Facets::zone));
    for p in (0..MAX_SEATS as u8).map(PlayerId) {
        parts.extend([Zone::library(p), Zone::hand(p), Zone::graveyard(p), Zone::exile(p), Zone::sideboard(p)].map(Facets::zone));
        parts.extend([Facets::life(p), Facets::player(p)]);
    }
    for (i, a) in parts.iter().enumerate() {
        assert!(parts.iter().skip(i + 1).all(|b| !a.meets(*b)), "{a:?}");
    }
    assert!(Facets::zone(Zone::GONE).meets(Facets::EVERYTHING));
}
