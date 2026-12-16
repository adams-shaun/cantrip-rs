//! The executor and a payment a card makes of its own (`cantrip_api::pay`): everything it has to know of a part it reads from the
//! part's rule, so each test's rule is a one-off, no printed card's. Then the rules the mechanics crate shares.
use super::*;
use cantrip_api::pay::{Act, Does, PayRule, Take, Zones};
use cantrip_mechanics::collect_evidence::EVIDENCE;
use cantrip_mechanics::tap_for_power::{CREW, SADDLE, TEAMWORK};
use crate::special::special_action;
use crate::Game as RulesGame;
use cantrip_state::{Frame, FrameKind};

const YOU: PlayerId = PlayerId(0);

const fn creature(name: &'static str, power: i32, keywords: &[Keyword]) -> CardDef {
    CardDef {
        name, types: TypeSet::of(&[CardType::Creature]), has_cost: true, cost: ManaCost { generic: power.unsigned_abs(), ..ManaCost::ZERO },
        power: Some(power), toughness: Some(5), keywords: Keywords::of(keywords), ..CardDef::BLANK
    }
}
static ONE: CardDef = creature("Pay part one", 1, &[]);
static THREE: CardDef = creature("Pay part three", 3, &[]);
static MINUS: CardDef = creature("Pay part minus", -1, &[]);
static CREWS: CardDef = creature("Pay part crews", 1, &[Keyword::CrewsAsThoughPowerTwoGreater]);
static SADDLES: CardDef = creature("Pay part saddles", 1, &[Keyword::SaddlesAsThoughPowerTwoGreater]);
static BLANK: CardDef = CardDef { name: "Pay part source", types: TypeSet::of(&[CardType::Artifact]), ..CardDef::BLANK };
static LAND: CardDef = CardDef { name: "Pay part land", types: TypeSet::of(&[CardType::Land]), ..CardDef::BLANK };
static HASTY: CardDef = creature("Pay part hasty", 1, &[Keyword::Haste]);
/// "You may activate abilities of creatures you control as though those creatures had haste" (CR 302.6).
static HASTENS: CardDef = CardDef {
    name: "Pay part hastens",
    types: TypeSet::of(&[CardType::Enchantment]),
    activate_as_though_haste: &[|_, _, _| true],
    ..CardDef::BLANK
};
/// Yasharn, Implacable Earth's "Players can't pay life or sacrifice nonland permanents to cast spells or activate abilities"
/// (CR 101.2), and a rule that no spell or ability may cause a player to discard (CR 118.12a).
static FORBIDS: CardDef = CardDef {
    name: "Pay part bans",
    types: TypeSet::of(&[CardType::Enchantment]),
    cost_bans: &[|q, _, _, _, payment| match payment {
        CostPayment::Life => true,
        CostPayment::Sacrifice(permanent) => !q.chars(permanent).is(CardType::Land),
        CostPayment::BeamUp(_) => false,
    }],
    cause_rules: &[|_, _, _, _, kind| kind != CauseKind::Discard],
    ..CardDef::BLANK
};
/// "Sacrifice a creature, exile a creature card from your graveyard": a special action whose one part may feed the other.
static FLIPS: CardDef = CardDef {
    name: "Pay part special action",
    abilities: &[ability(
        Cost::sacrifice(1, any_creature).and(part(&EXILE_A_CREATURE_CARD, 1)),
        |_, _| Ok(()),
        "Sacrifice a creature, exile a creature card from your graveyard: Do nothing.",
    )
    .special_action()],
    ..BLANK
};
/// "{T}", and a part that can be paid only where it knows which ability it is a cost of.
static TAPS_ITSELF: CardDef = CardDef {
    name: "Pay part tapping action",
    abilities: &[ability(TAP.and(part(&KNOWS_ITS_ABILITY, 0)), |_, _| Ok(()), "{T}: Do nothing.").special_action()],
    ..BLANK
};
static KNOWS_ITS_ABILITY: PayRule = PayRule {
    able: |_, p| p.asker.instance().is_some_and(|i| i.ability.index == 0) && !p.asker.is_spell(),
    ..PayRule::NOTHING
};

fn any_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
    q.chars(id).is(CardType::Creature)
}
fn hand(q: &dyn Query, p: &Payment) -> Vec<ObjectId> {
    p.others(q.state().zone(Zone::hand(p.payer())).to_vec())
}
fn exactly(from: Vec<ObjectId>, n: u32) -> Take {
    Take { from, rule: Selection::new(Count::Exactly(n)), slots: Vec::new() }
}

static EXILE_A_CREATURE_CARD: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE),
    takes: |q, p| exactly(p.graveyard(q), p.n),
    pay: |g, p, chosen| Ok(Some(p.exile(g, chosen))),
    words: |_, p| format!("Exile {} from your graveyard", p.n),
    ..PayRule::NOTHING
};
static EXILE_FROM_HAND: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::EXILE),
    takes: |q, p| exactly(hand(q, p), p.n),
    ..EXILE_A_CREATURE_CARD
};
static SHOW_A_CARD: PayRule = PayRule {
    does: Does::new(Act::Nothing, Zones::HAND, Zones::NONE),
    takes: |q, p| exactly(hand(q, p), p.n),
    pay: |g, p, chosen| { g.reveal(p.payer(), chosen); Ok(Some(chosen.to_vec())) },
    ..PayRule::NOTHING
};
/// Exiles the top cards of the library, which nothing is chosen for.
static EXILE_THE_TOP: PayRule = PayRule {
    does: Does { last: true, ..Does::new(Act::Remove, Zones::LIBRARY, Zones::EXILE) },
    able: |q, p| q.state().zone(Zone::library(p.payer())).len() >= p.n as usize,
    pay: |g, p, _| {
        let top: Vec<ObjectId> = g.state().zone(Zone::library(p.payer())).iter().rev().take(p.n as usize).copied().collect();
        Ok(Some(p.exile(g, &top)))
    },
    ..PayRule::NOTHING
};
/// Puts cards of the hand into the graveyard.
static DISCARD: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::GRAVEYARD),
    pay: |g, _, chosen| Ok(Some(g.discard_together(chosen))),
    ..EXILE_FROM_HAND
};
static EXILE_FROM_HAND_LAST: PayRule = PayRule { does: Does { last: true, ..EXILE_FROM_HAND.does }, ..EXILE_FROM_HAND };
/// As a card exiled at random is: nothing hidden, and paid after the rest.
static EXILE_LAST: PayRule = PayRule { does: Does { last: true, ..EXILE_A_CREATURE_CARD.does }, words: |_, _| "The last".into(), ..EXILE_A_CREATURE_CARD };
static FAILS: PayRule = PayRule { pay: |_, _, _| Ok(None), ..PayRule::NOTHING };
/// "Sacrifice a creature or a land", written as a card would write its own part: it says what it takes and what that does, and
/// nothing of what may forbid it.
static SACRIFICE: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::BATTLEFIELD, Zones::GRAVEYARD),
    takes: |q, p| {
        let mut from = p.permanents(q);
        from.retain(|&id| q.chars(id).is(CardType::Creature) || q.chars(id).is(CardType::Land));
        exactly(from, p.n)
    },
    pay: |g, p, chosen| Ok((g.sacrifice(p.payer(), chosen).permanents().len() == chosen.len()).then(|| chosen.to_vec())),
    words: |_, p| format!("Sacrifice {}", p.n),
    ..PayRule::NOTHING
};

struct Board {
    g: RulesGame,
    source: ObjectId,
    creatures: Vec<ObjectId>,
    graveyard: Vec<ObjectId>,
    hand: Vec<ObjectId>,
}

/// The source on the battlefield with `creatures`, and the cards of each other zone.
fn board(source: &'static CardDef, creatures: &[&'static CardDef], graveyard: &[&'static CardDef], hand: &[&'static CardDef]) -> Board {
    let cards = Box::leak(Box::new(CardTable::new([&BLANK, &FLIPS, &TAPS_ITSELF, &ONE, &THREE, &MINUS, &CREWS, &SADDLES, &LAND, &FORBIDS, &HASTY, &HASTENS])));
    let mut g = RulesGame::new(cards, &crate::Setup { decks: vec![vec![], vec![]], ..Default::default() });
    while !g.state.agenda.is_empty() { g.state.frame_remove(0); }
    g.state.update_turn(|t| { t.active = YOU; t.priority = YOU; t.set_step(Step::PrecombatMain); });
    let mut put = |def: &'static CardDef, zone: Zone| {
        let id = g.state.push_obj(Obj::new(cards.id_of(def), YOU, zone));
        g.state.zone_push(zone, id);
        id
    };
    let source = put(source, Zone::BATTLEFIELD);
    let creatures = creatures.iter().map(|&def| put(def, Zone::BATTLEFIELD)).collect();
    let graveyard = graveyard.iter().map(|&def| put(def, Zone::graveyard(YOU))).collect();
    let hand = hand.iter().map(|&def| put(def, Zone::hand(YOU))).collect();
    for _ in 0..3 { put(&ONE, Zone::library(YOU)); }
    g.state.frame_push(Frame::new(FrameKind::Act { player: YOU }));
    Board { g, source, creatures, graveyard, hand }
}
fn cx(g: &mut RulesGame) -> Cx<'_> {
    Cx { g, frame: 0, cursor: 0, mana_source: None, entering: None, lineage: vec![], damage: None, asked_at: None, doer: Some(YOU), producing: None, reached: None }
}
impl Board {
    /// The answers to the questions to come.
    fn answers(&mut self, answers: Vec<Answer>) {
        self.g.state.update_frame(0, |f| f.answers = answers.into_iter().map(|a| (Some(YOU), a)).collect());
    }
    fn scope(&self) -> PaymentScope {
        PaymentScope::Resolution { payment: 0, asker: self.g.ability_asker(self.source, YOU, 0) }
    }
    /// Pays `cost` up to the commit, and what waits for it.
    fn pay(&mut self, cost: &Cost) -> R<Deferred> {
        let scope = self.scope();
        self.pay_as(cost, scope)
    }
    /// `pay`, the cost paid for what `scope` says.
    fn pay_as(&mut self, cost: &Cost, scope: PaymentScope) -> R<Deferred> {
        let mut later = Deferred::default();
        let source = self.source;
        let helpers = Helpers { abilities_closed: true, ..Helpers::NONE };
        pay_scheduled_costs(&mut cx(&mut self.g), &Bill::of(YOU, source, scope, cost, ManaCost::ZERO, &helpers), &mut later)?;
        Ok(later)
    }
    /// `pay`, with X announced as `x`.
    fn pay_x(&mut self, cost: &Cost, x: u32) -> R<Deferred> {
        let mut later = Deferred::default();
        let (source, scope) = (self.source, self.scope());
        let helpers = Helpers { abilities_closed: true, ..Helpers::NONE };
        pay_scheduled_costs(&mut cx(&mut self.g), &Bill { x, ..Bill::of(YOU, source, scope, cost, ManaCost::ZERO, &helpers) }, &mut later)?;
        Ok(later)
    }
    fn moved(&self, id: ObjectId) -> bool {
        self.g.state.obj(id).became.is_some()
    }
    fn asked(&self) -> &RequestKind {
        &self.g.pending().expect("a question").kind
    }
    fn at(&self, what: impl Fn(&Event) -> bool) -> usize {
        self.g.log.iter().position(|r| what(&r.event)).expect("it happened")
    }
    /// What `part` may take and whether it can be paid, and its words, with `taken` another part's.
    fn judged(&mut self, rule: &'static PayRule, n: u32, taken: &[ObjectId]) -> (Vec<ObjectId>, Vec<i32>, bool, String) {
        let source = self.source;
        let cx = cx(&mut self.g);
        let p = Payment::new(cx.ability_asker(source, YOU, 0), None, n, taken);
        let take = crate::pay::bans::takes(&cx, None, &p, rule);
        (take.from, take.rule.goal.map_or_else(Vec::new, |g| g.worth), crate::pay::bans::payable(&cx, None, &p, rule), (rule.words)(&cx, &p))
    }
}

/// CR 400.2, and the owner's ruling of 2026-11-21: a card of the hand is taken as the action is committed, so that a payment given up
/// shows nothing.
#[test]
fn a_hidden_card_a_part_takes_is_moved_at_the_commit() {
    let mut b = board(&BLANK, &[], &[], &[&ONE, &THREE]);
    let chosen = b.hand[1];
    b.answers(vec![Answer::Cards(vec![chosen])]);
    let mut later = b.pay(&part(&EXILE_FROM_HAND, 1)).expect("paid");
    assert!(!b.moved(chosen), "chosen, and still in the hand");
    commit(&mut cx(&mut b.g), &mut later).expect("committed");
    assert!(b.moved(chosen) && !b.moved(b.hand[0]));
}

/// A card of the graveyard is no hidden one, and is exiled as it is paid.
#[test]
fn a_card_everyone_sees_is_taken_as_the_part_is_paid() {
    let mut b = board(&BLANK, &[], &[&ONE], &[]);
    let card = b.graveyard[0];
    b.answers(vec![Answer::Cards(vec![card])]);
    b.pay(&part(&EXILE_A_CREATURE_CARD, 1)).expect("paid");
    assert!(b.moved(card));
    let receipts = b.g.log.iter().filter(|r| matches!(r.event, Event::ResolutionCostObjectPaid { object, .. } if object == card)).count();
    assert_eq!(receipts, 1, "what paid is in the history");
}

/// A card shown to pay stays where it is, and is shown at the commit.
#[test]
fn a_part_that_only_shows_a_card_shows_it_at_the_commit() {
    let mut b = board(&BLANK, &[], &[], &[&ONE]);
    let card = b.hand[0];
    b.answers(vec![Answer::Cards(vec![card])]);
    let mut later = b.pay(&part(&SHOW_A_CARD, 1)).expect("paid");
    let shown = |b: &Board| b.g.log.iter().any(|r| matches!(r.event, Event::Revealed { card: shown, .. } if shown == card));
    assert!(!shown(&b));
    commit(&mut cx(&mut b.g), &mut later).expect("committed");
    assert!(shown(&b) && !b.moved(card));
}

/// CR 601.2h: a cost with a random element, or that moves cards from the library to a public zone, is paid after every other,
/// though it is printed first.
#[test]
fn a_part_that_is_paid_last_waits_for_the_others() {
    let mut b = board(&BLANK, &[], &[&ONE, &THREE], &[]);
    assert!(matches!(b.pay(&part(&EXILE_LAST, 1).and(part(&EXILE_A_CREATURE_CARD, 1))), Err(Stop::Suspend)));
    let RequestKind::ChooseCards { rule, .. } = b.asked() else { panic!("a part's cards") };
    assert_eq!(rule.pays.as_deref(), Some("Exile 1 from your graveyard"));
}

/// RX-9, CR 734.1: "Discard a card with mana value X" (Kozilek, the Great Distortion's, `mana_value_x::DISCARD`) discards the card
/// chosen as the action is committed, as any discard of a hand does: a payment given up has shown nothing.
#[test]
fn a_discard_of_mana_value_x_waits_for_the_commit() {
    let mut b = board(&BLANK, &[], &[], &[&ONE, &THREE]);
    let three = b.hand[1];
    b.answers(vec![Answer::Cards(vec![three])]);
    let mut later = b.pay_x(&measured(&cantrip_mechanics::mana_value_x::DISCARD, any_creature), 3).expect("paid");
    assert!(!b.moved(three), "still in the hand");
    commit(&mut cx(&mut b.g), &mut later).expect("committed");
    assert!(b.moved(three) && !b.moved(b.hand[0]), "the card of mana value 3 is discarded at the commit");
}

/// RX-9, CR 734.1: "Discard one or more [cards]" (Loamcrafter Faun's, `pay::chosen::DISCARD_ONE_OR_MORE`) discards the cards
/// chosen as the action is committed, as any discard of a hand does: a payment given up has shown nothing.
#[test]
fn a_discard_of_one_or_more_waits_for_the_commit() {
    let mut b = board(&BLANK, &[], &[], &[&ONE, &THREE, &LAND]);
    let (one, three) = (b.hand[0], b.hand[1]);
    b.answers(vec![Answer::Cards(vec![one, three])]);
    let mut later = b.pay(&discard_one_or_more(any_creature)).expect("paid");
    assert!(!b.moved(one) && !b.moved(three), "still in the hand");
    commit(&mut cx(&mut b.g), &mut later).expect("committed");
    assert!(b.moved(one) && b.moved(three) && !b.moved(b.hand[2]), "both creature cards are discarded at the commit");
}

/// A card of the library is hidden too, though nothing is chosen: it is moved at the commit.
#[test]
fn a_part_that_takes_from_the_library_waits_for_the_commit() {
    let mut b = board(&BLANK, &[], &[], &[]);
    let mut later = b.pay(&part(&EXILE_THE_TOP, 1)).expect("paid");
    assert_eq!(b.g.state.zone(Zone::library(YOU)).len(), 3);
    commit(&mut cx(&mut b.g), &mut later).expect("committed");
    assert_eq!(b.g.state.zone(Zone::library(YOU)).len(), 2);
}

/// RX-9, CR 734.1: the source put into its owner's library as a cost ("Put this card on the bottom of its owner's library",
/// Daniels, Temporal Agent) is put there as the action is committed, not as the part is paid: a payment given up has moved
/// nothing into a hidden zone.
#[test]
fn the_source_put_into_a_library_waits_for_the_commit() {
    let mut b = board(&BLANK, &[], &[], &[]);
    let source = b.source;
    let mut later = b.pay(&put_self_into_library(LibraryPlace::Bottom)).expect("paid");
    assert!(!b.moved(source), "still where it was");
    assert_eq!(b.g.state.zone(Zone::library(YOU)).len(), 3);
    commit(&mut cx(&mut b.g), &mut later).expect("committed");
    assert!(b.moved(source));
    assert_eq!(b.g.state.zone(Zone::library(YOU)).len(), 4);
}

/// CR 601.2h: where a part still to pay reads the zone a hidden card goes to, the card goes there as it is paid: one part feeds the
/// other.
#[test]
fn a_hidden_card_another_part_could_take_is_moved_at_once() {
    let mut b = board(&BLANK, &[], &[], &[&ONE]);
    let card = b.hand[0];
    b.answers(vec![Answer::Cards(vec![card])]);
    assert!(matches!(b.pay(&part(&DISCARD, 1).and(part(&EXILE_A_CREATURE_CARD, 1))), Err(Stop::Suspend)));
    let RequestKind::ChooseCards { cards, .. } = b.asked() else { panic!("the card to exile") };
    assert_eq!(*cards, vec![b.g.state.obj(card).became.unwrap()]);
}

/// `PayRule::able`: what else must be so, with nothing to choose.
#[test]
fn a_part_that_is_not_able_cant_be_paid() {
    let mut b = board(&BLANK, &[], &[], &[]);
    assert!(b.judged(&EXILE_THE_TOP, 3, &[]).2);
    assert!(!b.judged(&EXILE_THE_TOP, 4, &[]).2);
    assert!(matches!(b.pay(&part(&EXILE_THE_TOP, 4)), Err(Stop::Cancel)));
    let source = b.source;
    assert!(!crate::pay::offer::can_pay_other(&cx(&mut b.g), source, YOU, &part(&EXILE_THE_TOP, 4)), "and is not offered");
}

/// CR 734.1: a part that can't be done in full takes the action back.
#[test]
fn a_part_that_answers_none_takes_the_payment_back() {
    let mut b = board(&BLANK, &[], &[], &[]);
    assert!(matches!(b.pay(&part(&FAILS, 0)), Err(Stop::Cancel)));
}

/// CR 118.3: one object pays one part that takes it. Two parts of one rule are judged together in the offer, and the second is asked
/// with the first's card gone; which of the two is paid first changes nothing, so it isn't asked.
#[test]
fn an_object_is_taken_for_one_part() {
    let cost = part(&EXILE_A_CREATURE_CARD, 1).and(part(&EXILE_A_CREATURE_CARD, 1));
    let mut b = board(&BLANK, &[], &[&ONE], &[]);
    let source = b.source;
    assert!(!crate::pay::offer::can_pay_other(&cx(&mut b.g), source, YOU, &cost));
    let mut b = board(&BLANK, &[], &[&ONE, &THREE], &[]);
    let source = b.source;
    assert!(crate::pay::offer::can_pay_other(&cx(&mut b.g), source, YOU, &cost));
    let first = b.graveyard[0];
    b.answers(vec![Answer::Cards(vec![first])]);
    assert!(matches!(b.pay(&cost), Err(Stop::Suspend)));
    let RequestKind::ChooseCards { cards, rule, purpose: Purpose::ExileToPay, .. } = b.asked() else { panic!("the second part's cards") };
    assert_eq!(*cards, vec![b.graveyard[1]]);
    assert_eq!(rule.pays.as_deref(), Some("Exile 1 from your graveyard"), "the question says what it pays");

    // Nor is a card of the hand that waits there for the commit.
    let mut b = board(&BLANK, &[], &[], &[&ONE, &THREE]);
    let first = b.hand[0];
    b.answers(vec![Answer::Cards(vec![first])]);
    assert!(matches!(b.pay(&part(&EXILE_FROM_HAND, 1).and(part(&EXILE_FROM_HAND, 1))), Err(Stop::Suspend)));
    let RequestKind::ChooseCards { cards, .. } = b.asked() else { panic!("the second part's cards") };
    assert_eq!(*cards, vec![b.hand[1]]);
}

/// Turning a face-down permanent face up, say, is "pay that cost" (CR 702.37e): its parts are paid in the order the player chooses,
/// as any cost's are (CR 601.2h), so the creature sacrificed may be the card exiled.
#[test]
fn a_special_actions_parts_are_paid_in_the_order_chosen() {
    let instance = |b: &Board| AbilityInstance::new(AbilityRef { card: b.g.cards.id_of(&FLIPS), index: 0 }, Acquired::OWN);
    let mut b = board(&FLIPS, &[&ONE], &[&THREE], &[]);
    let (source, at) = (b.source, instance(&b));
    assert!(matches!(special_action(&mut cx(&mut b.g), YOU, source, at, None, &[]), Err(Stop::Suspend)));
    let RequestKind::ChooseCostPayment { choices, .. } = b.asked() else { panic!("which to pay first") };
    assert_eq!(choices.len(), 2);
    assert!(choices[1].label.starts_with("Exile 1 from your graveyard"), "{}", choices[1].label);

    for first in [0, 1] {
        let mut b = board(&FLIPS, &[&ONE], &[&THREE], &[]);
        let (source, creature, card) = (b.source, b.creatures[0], b.graveyard[0]);
        let mut answers = vec![Answer::CostPayment(first)];
        if first == 0 {
            answers.push(Answer::Cards(vec![creature]));
            b.answers(answers);
            assert!(matches!(special_action(&mut cx(&mut b.g), YOU, source, at, None, &[]), Err(Stop::Suspend)));
            let RequestKind::ChooseCards { cards, .. } = b.asked() else { panic!("the card to exile") };
            assert_eq!(*cards, vec![card, b.g.state.obj(creature).became.unwrap()], "the creature sacrificed is there to exile");
        } else {
            answers.extend([Answer::Cards(vec![card]), Answer::Cards(vec![creature])]);
            b.answers(answers);
            special_action(&mut cx(&mut b.g), YOU, source, at, None, &[]).expect("taken");
            assert!(b.moved(creature) && b.moved(card));
            assert!(b.g.state.stack.is_empty());
        }
    }

    // With no card in the graveyard there is one order, and nothing to ask: the sacrifice feeds the exile.
    let mut b = board(&FLIPS, &[&ONE], &[], &[]);
    let creature = b.creatures[0];
    let source = b.source;
    b.answers(vec![Answer::Cards(vec![creature])]);
    assert!(matches!(special_action(&mut cx(&mut b.g), YOU, source, at, None, &[]), Err(Stop::Suspend)));
    let RequestKind::ChooseCards { cards, .. } = b.asked() else { panic!("the card to exile") };
    assert_eq!(*cards, vec![b.g.state.obj(creature).became.unwrap()]);
}

/// A card chosen to be exiled from the hand, though it is there until the commit, can't be revealed for a part paid after it.
#[test]
fn a_card_that_waits_to_be_moved_is_gone_for_the_parts_after() {
    let cost = cantrip_mechanics::behold::cost(any_creature, "creature").and(part(&EXILE_FROM_HAND, 1));
    let paid = |first: usize, answers: usize| {
        let mut b = board(&BLANK, &[], &[], &[&ONE]);
        let card = b.hand[0];
        b.answers([Answer::CostPayment(first)].into_iter().chain(vec![Answer::Cards(vec![card]); answers]).collect());
        b.pay(&cost).map(|_| ())
    };
    // The exile from the hand is listed before the behold, as its step always was (`Steps`).
    assert_eq!(paid(0, 1), Err(Stop::Cancel));
    assert_eq!(paid(1, 2), Ok(()), "revealed first, then exiled");
}

/// Where the order can't matter, what taps is paid before what is listed before it, as for every other cost.
#[test]
fn a_part_that_taps_is_paid_first() {
    let mut b = board(&BLANK, &[&ONE], &[], &[]);
    b.answers(vec![Answer::Cards(vec![b.creatures[0]])]);
    b.pay(&Cost::pay_life(2).and(part(&CREW, 1))).expect("paid");
    assert!(b.at(|e| matches!(e, Event::Tapped { .. })) < b.at(|e| matches!(e, Event::LifeChange { .. })));
}

/// What a special action's cost does to its own source is paid too, and a part is asked as the ability it is a cost of (CR 113.2c).
#[test]
fn a_special_action_pays_with_its_source_and_names_its_ability() {
    let mut b = board(&TAPS_ITSELF, &[], &[], &[]);
    let (source, card) = (b.source, b.g.cards.id_of(&TAPS_ITSELF));
    let at = |index| AbilityInstance::new(AbilityRef { card, index }, Acquired::OWN);
    special_action(&mut cx(&mut b.g), YOU, source, at(0), None, &[]).expect("taken");
    assert!(b.g.state.obj(source).tapped);
    assert!(matches!(special_action(&mut cx(&mut b.g), YOU, source, at(0), None, &[]), Err(Stop::Cancel)), "tapped already");
}

/// CR 607.2a: what an ability's cost exiles is exiled with the object whose ability it is, where its linked abilities find it.
#[test]
fn what_an_abilitys_part_exiles_is_exiled_with_its_source() {
    let mut b = board(&BLANK, &[], &[&ONE], &[]);
    let (source, card) = (b.source, b.graveyard[0]);
    let linked = Query::text_linked(&cx(&mut b.g), source);
    let instance = AbilityInstance::new(AbilityRef { card: b.g.cards.id_of(&FLIPS), index: 0 }, Acquired::OWN);
    let scope = PaymentScope::Ability { serial: 0, linked, paid: Some(CostFor::Ability), asker: Asker::ability(source, YOU, instance, Some(linked)), granter: None };
    b.answers(vec![Answer::Cards(vec![card])]);
    let helpers = Helpers { abilities_closed: true, ..Helpers::NONE };
    pay_scheduled_costs(&mut cx(&mut b.g), &Bill::of(YOU, source, scope, &part(&EXILE_A_CREATURE_CARD, 1), ManaCost::ZERO, &helpers), &mut Deferred::default()).expect("paid");
    let exiled = b.g.state.obj(card).became.unwrap();
    assert_eq!(Query::exiled_with(&cx(&mut b.g), linked), vec![exiled]);
}

/// The Marches' "you may exile any number of [white] cards from your hand. This spell costs {2} less to cast for each card exiled
/// this way" (March of Otherworldly Light's part, `PayRule::less` by how many alone), the part's filter saying which cards.
static EXILE_FOR_LESS: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::HAND, Zones::EXILE),
    takes: |q, p| {
        let from = p.hand(q);
        let eligible: Vec<ObjectId> = from.iter().copied().filter(|&c| p.passes(q, c)).collect();
        Take { rule: Selection::listed(Count::UpTo(eligible.len() as u32), &from, eligible).or_fewer(), from, slots: Vec::new() }
    },
    less: Some(pay::Less { by: |_, _, exiled| 2 * exiled.len() as u32, fixed: false }),
    pay: |g, p, chosen| {
        if !chosen.is_empty() {
            p.exile(g, chosen);
        }
        Ok(Some(chosen.to_vec()))
    },
    words: |_, _| "Exile any number of cards from your hand".into(),
    ..PayRule::NOTHING
};

/// The cards of the hand announced to pay less (the Marches, `PayRule::less`) are a step like any other: no other part takes them
/// (CR 118.3), and they leave the hand at the commit.
#[test]
fn the_cards_exiled_from_the_hand_to_pay_less_are_a_step_of_the_payment() {
    let mut b = board(&BLANK, &[], &[], &[&ONE, &THREE]);
    let (source, hand) = (b.source, b.hand.clone());
    let cost = Cost { parts: pay::PayParts::one_filtered(&EXILE_FOR_LESS, 0, any_creature), ..Cost::NONE }.and(part(&EXILE_FROM_HAND_LAST, 1));
    let helpers = Helpers { abilities_closed: true, ..Helpers::NONE };
    let scope = b.scope();
    let extra = [(CostOrigin::PrintedAdditional, cost, None)];
    let less = cost.parts.iter().next().unwrap();
    let lessened = [Lessened { origin: CostOrigin::PrintedAdditional, place: 0, part: less, objects: vec![hand[0]], could: hand.clone() }];
    let bill = Bill { extra: &extra, lessened: &lessened, ..Bill::of(YOU, source, scope, &Cost::NONE, ManaCost::ZERO, &helpers) };
    assert!(matches!(pay_scheduled_costs(&mut cx(&mut b.g), &bill, &mut Deferred::default()), Err(Stop::Suspend)));
    let RequestKind::ChooseCards { cards, .. } = b.asked() else { panic!("the other part's card") };
    assert_eq!(*cards, vec![hand[1]]);

    let mut b = board(&BLANK, &[], &[], &[&ONE, &THREE]);
    b.answers(vec![Answer::Cards(vec![hand[1]])]);
    let mut later = Deferred::default();
    pay_scheduled_costs(&mut cx(&mut b.g), &bill, &mut later).expect("paid");
    assert!(!b.moved(hand[0]) && !b.moved(hand[1]));
    commit(&mut cx(&mut b.g), &mut later).expect("committed");
    assert!(b.moved(hand[0]) && b.moved(hand[1]));
}

/// Crew, saddle and teamwork tap untapped creatures but the source, each worth its power, 2 more for the one that says so (CR
/// 702.122a-b, 702.171a, 702.194a).
#[test]
fn crew_saddle_and_teamwork_take_untapped_creatures_by_their_power() {
    let mut b = board(&BLANK, &[&ONE, &MINUS, &CREWS, &SADDLES, &THREE], &[], &[]);
    let tapped = b.creatures[4];
    b.g.state.update_obj(tapped, |o| o.tapped = true);
    let untapped = b.creatures[..4].to_vec();
    for (rule, worth) in [(&CREW, [1, -1, 3, 1]), (&SADDLE, [1, -1, 1, 3]), (&TEAMWORK, [1, -1, 1, 1])] {
        let most: i32 = worth.iter().filter(|&&w| w > 0).sum();
        let (from, values, payable, words) = b.judged(rule, most as u32, &[]);
        assert_eq!((from, values, payable), (untapped.clone(), worth.to_vec(), true));
        assert_eq!(words, format!("Tap creatures with total power {most} or greater"));
        assert!(!b.judged(rule, most as u32 + 1, &[]).2, "no choice comes to more: the negative one is left out");
    }
    let one = b.creatures[0];
    let source = b.source;
    let p = Payment::new(b.g.ability_asker(source, YOU, 0), None, 1, &[]);
    assert_eq!((CREW.reports)(&p, &[one]), vec![Event::Crewed { creature: one, vehicle: source }]);
    assert_eq!((SADDLE.reports)(&p, &[one]), vec![Event::Saddled { creature: one, mount: source }]);
    assert_eq!((TEAMWORK.reports)(&p, &[one]), vec![Event::TappedForTeamwork { creature: one, spell: source }]);
    assert_eq!((CREW.pay)(&mut cx(&mut b.g), &p, &[one]), Ok(Some(vec![one])));
    assert!(b.g.state.obj(one).tapped);
    assert_eq!((CREW.pay)(&mut cx(&mut b.g), &p, &[tapped]), Ok(None), "one tapped already can't be tapped to pay");
}

/// Collect evidence N takes cards of the payer's graveyard, but the source and what another part took, by their mana values (CR
/// 701.59a-b).
#[test]
fn evidence_takes_the_graveyards_cards_by_their_mana_values() {
    let mut b = board(&BLANK, &[], &[&ONE, &THREE], &[]);
    let cards = b.graveyard.clone();
    assert_eq!(b.judged(&EVIDENCE, 4, &[]), (cards.clone(), vec![1, 3], true, "Collect evidence 4".to_string()));
    assert!(!b.judged(&EVIDENCE, 5, &[]).2);
    assert_eq!(b.judged(&EVIDENCE, 3, &cards[1..]), (vec![cards[0]], vec![1], false, "Collect evidence 3".to_string()));
    assert!(b.judged(&EVIDENCE, 0, &cards).2, "evidence 0 can be collected with no cards");
    let source = b.source;
    let p = Payment::new(b.g.ability_asker(source, YOU, 0), None, 0, &[]);
    assert_eq!((EVIDENCE.reports)(&p, &[]), vec![Event::CollectedEvidence { player: YOU, by: source }]);
}

/// CR 101.2, 118.3: a ban on sacrifices to cast spells takes what it forbids from what a card's own sacrifice part may take, for
/// the question, the payment and the offer alike; a land is still there to take. The part says nothing of bans (Village Rites,
/// "As an additional cost to cast this spell, sacrifice a creature", under Yasharn, Implacable Earth).
#[test]
fn a_ban_takes_what_it_forbids_from_every_part() {
    let mut b = board(&BLANK, &[&FORBIDS, &ONE, &LAND], &[], &[]);
    let (source, creature, land) = (b.source, b.creatures[1], b.creatures[2]);
    let p = Payment::new(Asker::spell(source, YOU), None, 1, &[]);
    let taken = |b: &mut Board, paid| crate::pay::bans::takes(&cx(&mut b.g), paid, &p, &SACRIFICE).from;
    assert_eq!(taken(&mut b, Some(CostFor::Spell)), vec![land], "a nonland permanent can't be sacrificed to cast a spell");
    assert_eq!(taken(&mut b, Some(CostFor::Ability)), vec![land], "nor to activate an ability");
    assert_eq!(taken(&mut b, None), vec![creature, land], "what a resolving spell has a player pay is untouched (the rulings)");
    assert!(matches!(b.pay_as(&part(&SACRIFICE, 1), PaymentScope::Spell), Err(Stop::Suspend)));
    let RequestKind::ChooseCards { cards, .. } = b.asked() else { panic!("what to sacrifice") };
    assert_eq!(*cards, vec![land], "the question offers the land alone");

    // With only a creature, the cost can't be paid: it is not offered, and a payment begun is taken back with nothing asked.
    let mut b = board(&BLANK, &[&FORBIDS, &ONE], &[], &[]);
    let (source, creature) = (b.source, b.creatures[1]);
    assert!(!crate::pay::offer::can_pay_other(&cx(&mut b.g), source, YOU, &part(&SACRIFICE, 1)));
    assert!(matches!(b.pay_as(&part(&SACRIFICE, 1), PaymentScope::Spell), Err(Stop::Cancel)));
    assert!(!b.moved(creature));
    // Paid as something resolves, the sacrifice is the player's to make.
    b.answers(vec![Answer::Cards(vec![creature])]);
    b.pay(&part(&SACRIFICE, 1)).expect("paid");
    assert!(b.moved(creature));
}

/// CR 118.12a, 101.2: a card discarded for a cost a resolving spell or ability asks is a discard that spell or ability causes,
/// which a rule may forbid; to cast a spell it is no such thing.
#[test]
fn a_discard_a_resolving_spell_cant_cause_cant_be_paid() {
    let mut b = board(&BLANK, &[&FORBIDS], &[], &[&ONE]);
    let card = b.hand[0];
    assert!(matches!(b.pay(&part(&DISCARD, 1)), Err(Stop::Cancel)));
    assert!(!b.moved(card));
    let p = Payment::new(Asker::spell(b.source, YOU), None, 1, &[]);
    let payable = |b: &mut Board, paid| crate::pay::bans::payable(&cx(&mut b.g), paid, &p, &DISCARD);
    assert!(payable(&mut b, Some(CostFor::Spell)) && !payable(&mut b, None));
}

/// CR 302.6: the {T} of a creature that hasn't been under its controller's control continuously since their most recent turn
/// began can't be paid, unless it has haste or a static ability lets its abilities be activated as though it had - judged by the
/// core from what the part does (`Does::taps_source`), whatever else judges it first. Tapping the permanent that gave the
/// ability is not the {T} symbol, and has no such limit.
#[test]
fn the_tap_symbol_of_a_summoning_sick_creature_cant_be_paid() {
    use cantrip_api::pay::{given::TAP_GIVER, source::TAP};
    let judged = |b: &mut Board, rule: &'static PayRule, source: ObjectId, giver: Option<ObjectId>| {
        let p = Payment::new(b.g.ability_asker(source, YOU, 0), None, 1, &[]).given_by(giver);
        crate::pay::bans::payable(&cx(&mut b.g), Some(CostFor::Ability), &p, rule)
    };
    let sick = |b: &mut Board, ids: &[ObjectId]| {
        b.g.state.update_player(YOU, |p| p.turn_began = 1);
        for &id in ids {
            b.g.state.update_obj(id, |o| o.controlled_since = 1);
        }
    };
    let mut b = board(&ONE, &[&HASTY], &[], &[]);
    let (creature, hasty) = (b.source, b.creatures[0]);
    sick(&mut b, &[creature, hasty]);
    assert!(!judged(&mut b, &TAP, creature, None), "a creature that came under its controller's control this turn can't pay {{T}}");
    assert!(judged(&mut b, &TAP, hasty, None), "one with haste can");
    assert!(judged(&mut b, &TAP_GIVER, hasty, Some(creature)), "tapping the permanent that gave the ability is no {{T}}");
    b.g.state.update_obj(creature, |o| o.controlled_since = 0);
    assert!(judged(&mut b, &TAP, creature, None), "under its controller's control since before their turn began, it can");

    let mut b = board(&ONE, &[&HASTENS], &[], &[]);
    let creature = b.source;
    sick(&mut b, &[creature]);
    assert!(judged(&mut b, &TAP, creature, None), "its abilities may be activated as though it had haste");
}

/// What reveals a choice made in secret (`PayRule::reveals`) is listed after the rest, what is done to the source among them,
/// as the old step was, however the card prints it: "Reveal the creature type you chose" printed before "Sacrifice this" is
/// still listed after it (`Steps::Reveals`), though the reveal names the source as such a part does.
#[test]
fn a_reveal_of_a_secret_choice_is_listed_after_the_rest() {
    for cost in [REVEAL_SECRET_TYPE.and(SACRIFICE_THIS), SACRIFICE_THIS.and(REVEAL_SECRET_TYPE)] {
        let mut steps = Vec::new();
        append_fixed_payments(&mut steps, CostOrigin::CastingWay, 0, &cost, &[], &[], SourceText::Own, 0, false);
        let reveals: Vec<bool> = steps.iter().map(|step| matches!(step, SpellPayment::Part { part, .. } if part.rule.reveals.is_some())).collect();
        assert_eq!(reveals, [false, true]);
    }
}
