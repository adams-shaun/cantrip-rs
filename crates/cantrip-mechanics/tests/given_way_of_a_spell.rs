//! An ability that lets a card be cast, given to it where it is, is the spell's too, cast that way (CR 400.7g), over test cards:
//! Underworld Breach's escape, Tannuk's warp, Six's retrace, Molecule Man's miracle, Taigam's suspend, Amazing Spider-Man's
//! web-slinging. A spell has the one it was cast by and no other its card had; a permission to cast it (Lurrus, Yawgmoth's Will)
//! is no ability of it. The reader is Jasmine Boreal of the Seven's question, "creature spells with no abilities", in a cost
//! change and a ban: the offer, the payment and the ban give one answer.

use cantrip_api::*;
use cantrip_mechanics::{evoke, morph, retrace, targets};
use cantrip_rules::{Game as RulesGame, Setup};
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);
const TWO: ManaCost = ManaCost { generic: 2, ..ManaCost::ZERO };

static FILLER: CardDef = CardDef { name: "Given Way Test Land", has_cost: false, types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };

/// A creature card with no abilities.
static BEAR: CardDef =
    CardDef { name: "Given Way Test Bear", types: TypeSet::of(&[CardType::Creature]), cost: TWO, power: Some(2), toughness: Some(2), ..CardDef::BLANK };

fn plain_creature_spell(q: &dyn Query, spell: ObjectId) -> bool {
    q.chars(spell).is(CardType::Creature) && targets::has_no_abilities(q, spell)
}

/// "Creature spells with no abilities cost {2} less to cast."
static READER: CardDef = CardDef {
    name: "Given Way Test Reader",
    types: TypeSet::of(&[CardType::Artifact]),
    cost_changes: &[|q, _, _, costed, _| match costed {
        Costed::Spell(spell) if plain_creature_spell(q, spell) => CostDelta::less(2),
        _ => CostDelta::NONE,
    }],
    ..CardDef::BLANK
};
/// "Players can't cast creature spells with no abilities."
static BAN: CardDef = CardDef {
    name: "Given Way Test Ban",
    types: TypeSet::of(&[CardType::Artifact]),
    spell_rules: &[|q, _, _, spell| !plain_creature_spell(q, spell)],
    ..CardDef::BLANK
};

fn yours_for_two(q: &dyn Query, asker: &Asker, card: ObjectId, caster: PlayerId) -> Option<Cost> {
    (caster == asker.controller && q.chars(card).is(CardType::Creature)).then_some(Cost::mana(TWO))
}

/// "Creature cards in your graveyard have [a way to be cast for {2}]."
static BREACH: CardDef = CardDef {
    name: "Given Way Test Breach",
    types: TypeSet::of(&[CardType::Enchantment]),
    granted_ways: &[GrantedWay { text: "Given escape", cost: yours_for_two, kind: WayKind::Escape, ..GrantedWay::CAST }],
    ..CardDef::BLANK
};
/// "You may cast creature spells from your graveyard."
static PERMISSION: CardDef = CardDef {
    name: "Given Way Test Permission",
    types: TypeSet::of(&[CardType::Enchantment]),
    granted_ways: &[GrantedWay { text: "A permission", cost: yours_for_two, permission: true, ..GrantedWay::CAST }],
    ..CardDef::BLANK
};
/// "Creature cards in your hand have warp {2}."
static WARPER: CardDef = CardDef {
    name: "Given Way Test Warper",
    types: TypeSet::of(&[CardType::Enchantment]),
    granted_ways: &[GrantedWay { text: "Given warp", cost: yours_for_two, from: ZoneKind::Hand, kind: WayKind::Warp, ..GrantedWay::CAST }],
    ..CardDef::BLANK
};
fn creature_in_your_graveyard(q: &dyn LayerQuery, source: ObjectId, card: ObjectId, c: &Chars) -> bool {
    q.state().obj(card).zone == Zone::graveyard(q.state().obj(source).controller) && c.is(CardType::Creature)
}
/// "Creature cards in your graveyard have retrace."
static RETRACER: CardDef = CardDef {
    name: "Given Way Test Retracer",
    types: TypeSet::of(&[CardType::Enchantment]),
    statics: &[static_ability(Layer::Ability, creature_in_your_graveyard, retrace::give, "").everywhere()],
    ..CardDef::BLANK
};
fn your_creature_spells(q: &dyn Query, asker: &Asker, spell: ObjectId, player: PlayerId) -> bool {
    player == asker.controller && q.chars(spell).is(CardType::Creature)
}
/// "Each creature spell you cast has web-slinging {2}", without the creature to return.
static SLINGER: CardDef = CardDef {
    name: "Given Way Test Slinger",
    types: TypeSet::of(&[CardType::Enchantment]),
    spell_alternatives: &[SpellAlternative {
        text: "Given web-slinging",
        applies: your_creature_spells,
        cost: InsteadOfManaCost::Cost(Cost::mana(TWO)),
        flash: false,
        kind: WayKind::WebSlinging,
    }],
    ..CardDef::BLANK
};
/// "You may pay {2} rather than pay the mana cost for creature spells you cast."
static REPLACER: CardDef = CardDef {
    name: "Given Way Test Replacer",
    spell_alternatives: &[SpellAlternative { text: "Instead", kind: WayKind::Other, ..SLINGER.spell_alternatives[0] }],
    ..SLINGER
};
/// "Nonland cards in your hand have miracle {2}."
static MARVEL: CardDef = CardDef {
    name: "Given Way Test Marvel",
    types: TypeSet::of(&[CardType::Enchantment]),
    granted_miracles: &[GrantedMiracle {
        text: "Given miracle",
        has: |q, asker, card| q.obj(card).zone == Zone::hand(asker.controller) && !q.chars(card).is(CardType::Land),
        cost: |_, _| Some(TWO),
        less: 0,
    }],
    ..CardDef::BLANK
};

/// "You may cast creature spells from the top of your library."
static FORGE: CardDef = CardDef {
    name: "Given Way Test Forge",
    types: TypeSet::of(&[CardType::Artifact]),
    play_rules: &[PlayRule::LibraryTopSpells(|q, _, card| q.chars(card).is(CardType::Creature), None)],
    ..CardDef::BLANK
};
/// Creature cards that print what others are given.
static RETRACING: CardDef = CardDef { name: "Given Way Test Retracing", keywords: Keywords::of(&[Keyword::Retrace]), text: "Retrace", ..BEAR };
static SUSPENDED: CardDef =
    CardDef { name: "Given Way Test Suspended", suspend: Some(SuspendDef { count: 1, cost: TWO }), text: "Suspend 1\u{2014}{2}", ..BEAR };
static MIRACULOUS: CardDef = CardDef { name: "Given Way Test Miraculous", miracle: Some(TWO), text: "Miracle {2}", ..BEAR };

/// "Draw a card."
static DRAW: CardDef = CardDef {
    name: "Given Way Test Draw",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |g, item| {
        g.draw(item.controller, 1);
        Ok(())
    }),
    ..CardDef::BLANK
};
/// "You may cast the first creature card in your hand, paying its costs."
static USHER: CardDef = CardDef {
    name: "Given Way Test Usher",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |g, item| {
        let hand = g.state().zone(Zone::hand(item.controller)).to_vec();
        if let Some(&card) = hand.iter().find(|&&c| g.chars(c).is(CardType::Creature)) {
            g.cast_during_resolution_as(card, CastTerms { if_able: true, ..CastTerms::default() })?;
        }
        Ok(())
    }),
    ..CardDef::BLANK
};
/// "Each card you own in exile gains suspend. Put a time counter on each, then remove it."
static TICKER: CardDef = CardDef {
    name: "Given Way Test Ticker",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |g, item| {
        for card in g.state().zone(Zone::exile(item.controller)).to_vec() {
            g.add_effect(item.object, card, EffectKind::AddKeywords(Keywords::of(&[Keyword::Suspend])), Duration::Indefinite);
            g.add_counters(card, CounterKind::Time, 1);
            g.remove_counters(card, CounterKind::Time, 1);
        }
        Ok(())
    }),
    ..CardDef::BLANK
};
/// "Copy each creature spell."
static COPIER: CardDef = CardDef {
    name: "Given Way Test Copier",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |g, item| {
        let spells: Vec<ObjectId> = g.state().stack.iter().map(|i| i.object).filter(|&s| g.chars(s).is(CardType::Creature)).collect();
        for spell in spells {
            g.copy_spell(spell, item.controller, false)?;
        }
        Ok(())
    }),
    ..CardDef::BLANK
};

/// A legendary creature card with morph: cast face down, the spell is no legend and has no text.
static MASKED: CardDef = CardDef {
    name: "Given Way Test Masked",
    supertypes: Supertypes { legendary: true, ..CardDef::BLANK.supertypes },
    ways: &[morph::way(Cost::mana(TWO), "Morph {2}")],
    text: "Morph {2}",
    ..BEAR
};
fn your_legendary_spells(q: &dyn Query, asker: &Asker, spell: ObjectId, player: PlayerId) -> bool {
    player == asker.controller && q.chars(spell).supertypes.legendary
}
/// "Each legendary spell you cast has web-slinging {2}", as Amazing Spider-Man gives it.
static LEGEND_SLINGER: CardDef = CardDef {
    name: "Given Way Test Legend Slinger",
    spell_alternatives: &[SpellAlternative { applies: your_legendary_spells, ..SLINGER.spell_alternatives[0] }],
    ..SLINGER
};

/// "Creature spells you cast gain evoke {2} as you cast them", as Ashling, the Limitless gives it.
static EVOKER: CardDef = CardDef {
    name: "Given Way Test Evoker",
    types: TypeSet::of(&[CardType::Enchantment]),
    granted_ways: &[evoke::granted(yours_for_two, "Evoke {2}")],
    spell_gains: &[SpellGain { gains: your_creature_spells, ability: 0 }],
    delayed: &[evoke::GIVEN_SACRIFICE],
    ..CardDef::BLANK
};
/// "You may cast the first creature card in your graveyard, paying its costs. If it is there with no abilities, you gain 1 life."
static RAISER: CardDef = CardDef {
    name: "Given Way Test Raiser",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |g, item| {
        let yard = Zone::graveyard(item.controller);
        let first = g.state().zone(yard).iter().copied().find(|&c| g.chars(c).is(CardType::Creature));
        if let Some(card) = first {
            g.cast_during_resolution_as(card, CastTerms { if_able: true, ..CastTerms::default() })?;
            if g.state().obj(card).zone == yard && targets::has_no_abilities(&*g, card) {
                g.gain_life(item.controller, 1);
            }
        }
        Ok(())
    }),
    ..CardDef::BLANK
};
fn plain_creature_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.obj(id).zone == Zone::graveyard(asker.controller) && plain_creature_spell(q, id))
}
/// "Return target creature card with no abilities from your graveyard", without the return (Rise from the Wreck).
static RISE: CardDef = CardDef {
    name: "Given Way Test Rise",
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[target(plain_creature_card_in_your_graveyard)], |_, _| Ok(())),
    ..CardDef::BLANK
};

struct Table {
    g: RulesGame,
    cards: &'static CardTable,
}

impl Table {
    /// Your main phase, with `board` on the battlefield and {C} times `mana` in your pool.
    fn new(board: &[&'static CardDef], mana: u32) -> Table {
        let cards: &'static CardTable = Box::leak(Box::new(CardTable::new([
            &FILLER, &BEAR, &READER, &BAN, &BREACH, &PERMISSION, &WARPER, &RETRACER, &SLINGER, &REPLACER, &MARVEL, &DRAW, &USHER, &TICKER, &COPIER, &FORGE, &MASKED, &LEGEND_SLINGER, &EVOKER, &RAISER, &RISE, &RETRACING, &SUSPENDED, &MIRACULOUS,
        ])));
        let deck = || vec![cards.id_of(&FILLER); 20];
        let mut g = RulesGame::new(cards, &Setup { decks: vec![deck(), deck()], ..Default::default() });
        g.verify = true;
        while !g.state.agenda.is_empty() {
            g.state.frame_remove(0);
        }
        g.state.update_turn(|t| {
            t.active = YOU;
            t.priority = YOU;
            t.set_step(Step::PrecombatMain);
            t.number = 1;
        });
        g.state.frame_push(Frame::new(FrameKind::Priority));
        if mana > 0 {
            g.state.add_mana(YOU, Mana::C, mana, ObjectId::NONE, None, ManaLasts::Step, false);
        }
        let mut table = Table { g, cards };
        for def in board {
            table.put(def, Zone::BATTLEFIELD);
        }
        table
    }

    fn put(&mut self, def: &'static CardDef, zone: Zone) -> ObjectId {
        let mut obj = Obj::new(self.cards.id_of(def), YOU, zone);
        obj.timestamp = self.g.state.timestamp();
        let id = self.g.state.push_obj(obj);
        if zone.is(ZoneKind::Library) {
            self.g.state.zone_insert(zone, 0, id);
        } else {
            self.g.state.zone_push(zone, id);
        }
        self.g.state.see_statics();
        id
    }

    /// The casts of `card` offered now.
    fn casts(&mut self, card: ObjectId) -> Vec<ActionOption> {
        self.g.run();
        let r = self.g.pending().expect("a question");
        let RequestKind::Priority { options } = &r.kind else { panic!("not priority: {:?}", r.kind) };
        options.iter().filter(|o| o.kind == ActionKind::CastSpell && o.source == Some(card)).cloned().collect()
    }

    fn answer(&mut self, answer: Answer) {
        let r = self.g.pending().cloned().expect("a question");
        self.g.answer(r.id, r.player, answer).expect("a legal answer");
    }

    fn mana(&self) -> u32 {
        self.g.state.player(YOU).pool.total()
    }

    /// Answers what a cast or a resolution asks - a cost given rather than the mana cost (`given`), yes, the first land card
    /// discarded, the mana in the pool - until a player has priority.
    fn settle(&mut self, given: bool) {
        for _ in 0..40 {
            self.g.run();
            let r = self.g.pending().cloned().expect("a question");
            let answer = match &r.kind {
                RequestKind::Priority { .. } => return,
                RequestKind::PayCosts { options, .. } => {
                    Answer::Act(Action::of(options.iter().find(|o| o.kind == ActionKind::ConfirmCasting).expect("the pool pays it")))
                }
                RequestKind::May { .. } => Answer::Yes,
                RequestKind::ChooseModes { modes, .. } => {
                    let wanted = |label: &Label| matches!(label, Label::ManaCost) != given;
                    Answer::Modes(vec![modes.iter().position(wanted).expect("the cost is a choice") as u8])
                }
                RequestKind::ChooseCards { cards, .. } => Answer::Cards(vec![cards[0]]),
                other => panic!("unexpected question {other:?}"),
            };
            self.answer(answer);
        }
        panic!("never settled");
    }

    fn cast(&mut self, card: ObjectId, pick: impl Fn(&ActionOption) -> bool) {
        let option = self.casts(card).into_iter().find(pick).expect("the cast is offered");
        self.answer(Answer::Act(Action::of(&option)));
        self.settle(false);
    }

    /// Casts `def` from your hand and lets it resolve, with what triggered: what is left is the creature spell it had cast.
    fn resolve(&mut self, def: &'static CardDef, given: bool) {
        let card = self.put(def, Zone::hand(YOU));
        self.g.state.update_frame(self.g.state.agenda.len() - 1, |f| f.pending = None);
        self.cast(card, |_| true);
        while self.g.state.stack.iter().any(|i| !self.g.chars(i.object).is(CardType::Creature) || i.kind != StackKind::Spell) {
            self.answer(Answer::Pass);
            self.settle(given);
        }
    }

    /// The creature spell on the stack, the topmost.
    fn bear_spell(&self) -> ObjectId {
        self.g.state.stack.iter().rev().map(|i| i.object).find(|&o| self.g.chars(o).is(CardType::Creature)).expect("the Bear is cast")
    }

    fn plain(&self, id: ObjectId) -> bool {
        targets::has_no_abilities(&self.g, id)
    }

    /// Passes until the stack is empty: the Bears on the battlefield.
    fn bears(&mut self) -> Vec<ObjectId> {
        while !self.g.state.stack.is_empty() {
            self.answer(Answer::Pass);
            self.settle(false);
        }
        let bear = self.cards.id_of(&BEAR);
        self.g.state.battlefield().iter().copied().filter(|&id| self.g.state.obj(id).card == bear).collect()
    }
}

/// The Bear cast from `zone` with `board` on the battlefield, by the cast `pick` names, has an ability given (`has`) or none:
/// the offer, which finds it payable with no mana only where the Reader makes it free; the payment, which takes {2} or nothing;
/// the ban, which lets only a creature spell with an ability be cast. The permanent it becomes has none.
fn check(board: &[&'static CardDef], zone: Zone, pick: impl Fn(&CardTable, &ActionOption) -> bool, has: bool) {
    let with = |extra: &'static CardDef, mana: u32| {
        let mut t = Table::new(board, mana);
        t.put(extra, Zone::BATTLEFIELD);
        // A land card to discard, for retrace.
        t.put(&FILLER, Zone::hand(YOU));
        let bear = t.put(&BEAR, zone);
        (t, bear)
    };
    let (mut t, bear) = with(&READER, 0);
    assert_eq!(t.casts(bear).iter().any(|o| pick(t.cards, o)), !has, "offered with no mana");
    let (mut t, bear) = with(&BAN, 2);
    assert_eq!(t.casts(bear).iter().any(|o| pick(t.cards, o)), has, "offered under the ban");
    let (mut t, bear) = with(&READER, 2);
    let cards = t.cards;
    t.cast(bear, |o| pick(cards, o));
    assert_eq!(t.mana(), if has { 0 } else { 2 }, "the mana left");
    let spell = t.bear_spell();
    assert_eq!(t.plain(spell), !has, "the spell");
    let bears = t.bears();
    assert_eq!(bears.len(), 1);
    assert!(t.plain(bears[0]), "the permanent has no ability that functions as a card is cast (CR 400.7b)");
    assert!(!t.g.state.effects.iter().any(|e| e.affected == bears[0]), "nor the effect that says the spell had it");
}

fn by_way(_: &CardTable, o: &ActionOption) -> bool {
    o.granted_by.is_some_and(|g| g.ability.as_granted_way().is_some())
}
fn by_retrace(_: &CardTable, o: &ActionOption) -> bool {
    o.granted_by.is_some_and(|g| g.ability.is_retrace())
}
fn for_its_mana_cost(_: &CardTable, o: &ActionOption) -> bool {
    o.granted_by.is_none() && o.paid_by.is_none()
}
fn for_another_cost(_: &CardTable, o: &ActionOption) -> bool {
    o.paid_by.is_some()
}

#[test]
fn a_spell_cast_by_an_escape_given_its_card_has_it() {
    check(&[&BREACH], Zone::graveyard(YOU), by_way, true);
}

#[test]
fn a_permission_to_cast_it_is_no_ability_of_the_spell() {
    check(&[&PERMISSION], Zone::graveyard(YOU), by_way, false);
}

/// Where the card has an escape given to it and is cast by a permission, the spell does not have the escape: it was not cast
/// this way (CR 400.7g).
#[test]
fn a_spell_cast_by_a_permission_has_no_escape_its_card_was_given() {
    let permission = |cards: &CardTable, o: &ActionOption| o.granted_by.is_some_and(|g| g.ability == AbilityRef::granted_way(cards.id_of(&PERMISSION), 0));
    check(&[&PERMISSION, &BREACH], Zone::graveyard(YOU), permission, false);
    check(&[&PERMISSION, &BREACH], Zone::graveyard(YOU), |cards, o| by_way(cards, o) && !permission(cards, o), true);
}

#[test]
fn a_spell_cast_for_a_warp_given_its_card_has_it_and_for_its_mana_cost_does_not() {
    check(&[&WARPER], Zone::hand(YOU), by_way, true);
    check(&[&WARPER], Zone::hand(YOU), for_its_mana_cost, false);
}

#[test]
fn a_spell_cast_by_a_retrace_given_its_card_has_it() {
    check(&[&RETRACER], Zone::graveyard(YOU), by_retrace, true);
    check(&[&RETRACER, &PERMISSION], Zone::graveyard(YOU), by_way, false);
}

/// "Each creature spell you cast has web-slinging {2}": whatever it is cast for (CR 702.188a, 113.6d). "You may pay {2} rather
/// than ..." is an ability of the permanent's.
#[test]
fn a_spell_given_web_slinging_has_it_whatever_it_is_cast_for() {
    check(&[&SLINGER], Zone::hand(YOU), for_another_cost, true);
    check(&[&SLINGER], Zone::hand(YOU), for_its_mana_cost, true);
    check(&[&REPLACER], Zone::hand(YOU), for_another_cost, false);
    // From the top of a library too, where nothing gives the card itself anything.
    check(&[&SLINGER, &FORGE], Zone::library(YOU), |_, o| o.paid_by.is_none(), true);
    check(&[&FORGE], Zone::library(YOU), |_, _| true, false);
}

/// It is the spell "you cast": another player's control of it changes nothing, and a copy, which nobody cast, has none.
#[test]
fn a_spell_given_web_slinging_is_the_one_its_caster_cast() {
    let mut t = Table::new(&[&SLINGER], 2);
    let bear = t.put(&BEAR, Zone::hand(YOU));
    let copier = t.put(&COPIER, Zone::hand(YOU));
    t.cast(bear, |o| o.paid_by.is_none());
    let spell = t.bear_spell();
    t.cast(copier, |_| true);
    while t.g.state.stack.iter().any(|i| t.g.state.obj(i.object).card == t.cards.id_of(&COPIER)) {
        t.answer(Answer::Pass);
        t.settle(false);
    }
    assert!(t.plain(t.bear_spell()), "the copy");
    t.g.state.update_obj(spell, |o| o.controller = PlayerId(1));
    assert!(!t.plain(spell));
}

/// An ability the card prints is in the spell's text, and is none it was given.
#[test]
fn a_spell_cast_by_an_ability_its_card_prints_was_given_none() {
    let mut t = Table::new(&[], 2);
    t.put(&FILLER, Zone::hand(YOU));
    let card = t.put(&RETRACING, Zone::graveyard(YOU));
    t.cast(card, |o| o.granted_by.is_some_and(|g| g.ability.is_retrace()));
    assert!(!t.g.has_granted_way(t.bear_spell()) && !t.plain(t.bear_spell()), "retrace");
    let mut t = Table::new(&[], 0);
    t.put(&SUSPENDED, Zone::exile(YOU));
    t.resolve(&TICKER, false);
    assert!(!t.g.has_granted_way(t.bear_spell()), "suspend");
    let mut t = Table::new(&[], 2);
    t.put(&MIRACULOUS, Zone::library(YOU));
    t.resolve(&DRAW, true);
    assert!(!t.g.has_granted_way(t.bear_spell()), "miracle");
}

/// Cast as an effect resolves, for the warp its card was given or for its mana cost (CR 608.2g): where the cast must be made if
/// able, with no mana only the free one can be.
#[test]
fn a_spell_cast_as_an_effect_resolves_has_the_warp_it_is_cast_for() {
    for (given, left) in [(true, 0), (false, 2)] {
        let mut t = Table::new(&[&WARPER, &READER], 2);
        t.put(&BEAR, Zone::hand(YOU));
        t.resolve(&USHER, given);
        assert_eq!((t.mana(), t.plain(t.bear_spell())), (left, !given), "given {given}");
    }
    // With no mana its mana cost, free, is all it can be cast for, and nothing is asked.
    let mut t = Table::new(&[&WARPER, &READER], 0);
    t.put(&BEAR, Zone::hand(YOU));
    t.resolve(&USHER, true);
    assert!(t.plain(t.bear_spell()));
}

#[test]
fn a_spell_cast_for_a_miracle_given_its_card_has_it() {
    let mut t = Table::new(&[&MARVEL, &READER], 2);
    t.put(&BEAR, Zone::library(YOU));
    t.resolve(&DRAW, true);
    assert_eq!((t.mana(), t.plain(t.bear_spell())), (0, false));
}

#[test]
fn a_spell_cast_by_a_suspend_given_its_card_has_it() {
    let mut t = Table::new(&[], 0);
    t.put(&BEAR, Zone::exile(YOU));
    t.resolve(&TICKER, false);
    let spell = t.bear_spell();
    assert!(t.g.has_granted_way(spell), "beside the haste suspend gives it");
}

/// A copy of the spell was cast by no ability and copies none (CR 707.2, 707.10), nor does the token it becomes have one.
#[test]
fn a_copy_of_the_spell_does_not_have_the_escape() {
    let mut t = Table::new(&[&BREACH], 2);
    let bear = t.put(&BEAR, Zone::graveyard(YOU));
    let copier = t.put(&COPIER, Zone::hand(YOU));
    t.cast(bear, |o| o.granted_by.is_some());
    let spell = t.bear_spell();
    t.cast(copier, |_| true);
    while t.g.state.stack.iter().any(|i| t.g.state.obj(i.object).card == t.cards.id_of(&COPIER)) {
        t.answer(Answer::Pass);
        t.settle(false);
    }
    let copy = t.bear_spell();
    assert_ne!(copy, spell);
    assert!(t.plain(copy) && !t.plain(spell));
    let bears = t.bears();
    assert_eq!(bears.len(), 2);
    assert!(bears.iter().all(|&b| t.plain(b)));
}

/// The spell keeps the ability though what gave it to its card is gone (CR 400.7g).
#[test]
fn the_spell_has_the_escape_though_its_giver_is_gone() {
    let mut t = Table::new(&[], 2);
    let breach = t.put(&BREACH, Zone::BATTLEFIELD);
    let bear = t.put(&BEAR, Zone::graveyard(YOU));
    t.cast(bear, |o| o.granted_by.is_some());
    t.g.state.zone_remove(Zone::BATTLEFIELD, breach);
    t.g.state.update_obj(breach, |o| o.zone = Zone::GONE);
    assert!(!t.plain(t.bear_spell()));
}

/// A card cast face down is a 2/2 creature spell with no text and no supertype (CR 702.37c, 708.2): a spell with no abilities -
/// what turns it face up is a special action (CR 116.2b) - which "each legendary spell you cast has web-slinging" does not reach,
/// though its card is legendary (CR 601.3e). Offered, paid for and banned as that spell.
#[test]
fn a_card_cast_face_down_is_judged_as_the_spell_with_no_abilities_it_is() {
    let with = |extra: &'static CardDef, mana: u32| {
        let mut t = Table::new(&[&LEGEND_SLINGER, extra], mana);
        let card = t.put(&MASKED, Zone::hand(YOU));
        (t, card)
    };
    let face_down = |o: &ActionOption| o.index != 0;
    let (mut t, card) = with(&BAN, 3);
    let offered = t.casts(card);
    assert!(!offered.iter().any(face_down) && !offered.is_empty(), "the ban forbids only the face-down cast");
    let (mut t, card) = with(&READER, 1);
    assert_eq!(t.casts(card).iter().map(face_down).collect::<Vec<_>>(), [true], "{{3}} less {{2}}, and {{2}} for the card itself");
    t.cast(card, face_down);
    assert_eq!(t.mana(), 0);
    let spell = t.g.state.stack[0].object;
    assert!(t.plain(spell));
    while !t.g.state.stack.is_empty() {
        t.answer(Answer::Pass);
        t.settle(false);
    }
    let permanent = *t.g.state.battlefield().last().expect("it resolved");
    assert!(t.g.state.obj(permanent).face_down && t.plain(permanent));
}

/// "Creature spells you cast gain evoke {2} as you cast them" (CR 610.5): the spell has it, once, whatever it is cast for, the
/// evoke cost or its mana cost; judged so before it is cast.
#[test]
fn a_spell_that_gains_evoke_as_it_is_cast_has_it_whatever_it_is_cast_for() {
    for evoked in [true, false] {
        let pick = |o: &ActionOption| o.granted_by.is_some() == evoked;
        let with = |extra: &'static CardDef, mana: u32| {
            let mut t = Table::new(&[&EVOKER, extra], mana);
            let bear = t.put(&BEAR, Zone::hand(YOU));
            (t, bear)
        };
        let (mut t, bear) = with(&READER, 0);
        assert!(!t.casts(bear).iter().any(pick), "evoked {evoked}: not free");
        let (mut t, bear) = with(&BAN, 2);
        assert!(t.casts(bear).iter().any(pick), "evoked {evoked}: under the ban");
        let (mut t, bear) = with(&READER, 2);
        t.cast(bear, pick);
        let spell = t.bear_spell();
        assert_eq!((t.mana(), t.plain(spell), t.g.chars(spell).ability_count()), (0, false, 1), "evoked {evoked}");
    }
}

/// Only the card whose cast is judged is asked about as the spell it would be: another card, which that spell would target, has
/// the escape it is given where it is (CR 604.1).
#[test]
fn another_card_asked_about_while_a_cast_is_judged_is_the_card_it_is() {
    for (board, offered) in [(&[][..], true), (&[&BREACH][..], false)] {
        let mut t = Table::new(board, 0);
        t.put(&BEAR, Zone::graveyard(YOU));
        let rise = t.put(&RISE, Zone::hand(YOU));
        assert_eq!(!t.casts(rise).is_empty(), offered);
    }
}

/// And only while it is judged: a card whose cast, judged as an effect resolves, could not be paid for is afterwards the card with
/// an escape given to it that it is.
#[test]
fn a_card_whose_cast_was_judged_is_the_card_it_is_afterwards() {
    for (board, gained) in [(&[][..], 1), (&[&BREACH][..], 0)] {
        let mut t = Table::new(board, 0);
        let bear = t.put(&BEAR, Zone::graveyard(YOU));
        let before = t.g.state.player(YOU).life;
        let raiser = t.put(&RAISER, Zone::hand(YOU));
        t.cast(raiser, |_| true);
        while !t.g.state.stack.is_empty() {
            t.answer(Answer::Pass);
            t.settle(false);
        }
        assert_eq!((t.g.state.obj(bear).zone, t.g.state.player(YOU).life - before), (Zone::graveyard(YOU), gained));
    }
}
