//! What card code may do: read anything ([`Query`]), and change the game only through the operations of [`Game`],
//! each of which is a rules procedure the core owns (zone changes go through replacement, damage through
//! prevention, everything through the journal).

use cantrip_state::*;

use crate::card::{CounterTo, CountersIf, Entering, EntersAs, FaceDown, LibraryPlace, NewTimestamp, TurnUp, WayDef};
use crate::card::{AbilityDef, ActivatedDef, Asker, CardDef, CardTable, CauseKind, PlayerCounter, TriggeredDef};
use crate::chars::{settled_subtypes, Chars};
use crate::history::{History, Record};
use crate::{DamageResult, LeftBattlefield, MillResult, Together};
use crate::{Bending, Event, ExploreReveal};

/// A die roll (CR 706.2): the face the die showed, and the result once the roll was modified (CR 706.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Roll {
    pub natural: u32,
    pub result: i32,
}

/// One token an effect asks for that enters attacking (CR 508.4): what it attacks, and what any further token made for it
/// by a replacement may attack (CR 614.1a: Doubling Season's "twice that many of those tokens"). `others` is what the
/// effect lets this entry's token attack: empty when the effect names exactly one ("attacking that opponent"), so every
/// token made for the entry attacks `defender`; otherwise each further token's controller chooses among them ("that
/// player or a planeswalker they control"; any player, planeswalker or battle where the effect names none,
/// `Query::enter_attacking_targets`). A token a replacement adds of its own ("those tokens plus a Frog") is no token made
/// for any entry: its controller chooses among everything it could attack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntersAttacking {
    pub defender: Target,
    pub others: Vec<Target>,
}

impl EntersAttacking {
    /// An entry whose effect names exactly what it attacks.
    pub fn exactly(defender: Target) -> Self {
        EntersAttacking { defender, others: Vec::new() }
    }
}

/// An activated ability being activated (`Query::activation_under_way`): `source`'s `ability`, by `player`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActivationUnderWay {
    pub player: PlayerId,
    pub source: ObjectId,
    pub ability: AbilityRef,
}

/// The effect has asked a question that has no answer yet. Returned with `?` all the way out of the card's code; the
/// engine records the question and runs the effect again once it is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Suspend;

/// One way a speculative resolution came out (`Query::speculate_resolution`): the hidden copy of the game as the end of the
/// resolution left it, read as any game is (`game.history()` holds the whole past, these records included), and the records
/// the resolution made, in the order it made them. `ended` is false for a way cut short as settled, where the resolution was
/// still to ask a question.
pub struct Speculated<'a> {
    pub game: &'a dyn Query,
    pub records: &'a [Record],
    pub ended: bool,
}

/// What a speculative resolution came to (`speculate`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speculation<R> {
    /// A visit broke off with this value: the outcomes after it were not visited.
    Decided(R),
    /// Every outcome was visited, and every visit went on.
    Undecided,
    /// The resolution has more ways to come out than the engine follows (docs/known-issues.md, KI-179): not every outcome
    /// was visited, and none broke off.
    Unjudged,
    /// `item` names no spell or ability on the stack: there is nothing to resolve, and nothing was visited.
    NotOnStack,
}

/// Where a cast tried on a hidden copy of the game came to (`CastTrial::try_answers`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tried {
    /// The cast was made: the spell is on the stack, its costs paid (CR 601.2i).
    Cast,
    /// The cast was reversed or given up (CR 734.1): these answers don't make it.
    Failed,
    /// The cast asks `request` next. `answers` are the answers to it the game accepts, in order - a set of cards or targets
    /// once, in no order - the first that fit in the budget the trial was given, every one where `all`. `position` is the
    /// game as it waits for the answer, told apart by everything but the answers given to reach it and the order of the
    /// mana in pools (CR 106.4): two tries that come to the same position after the same answers to what the cast asked before
    /// its payment began go on alike, whatever mana abilities each activated in what order.
    Asks { request: Request, answers: Vec<Answer>, all: bool, position: u64 },
    /// The cast met chance, or a question whose answers aren't listed: what it comes to can't be told by trying answers.
    Unjudged,
}

/// A cast an effect makes as it resolves (CR 608.2g), tried on a hidden copy of the game as it is now
/// (`Game::cast_trial`), as many times as asked: each try begins at the same position and is given its answers in order,
/// the questions the cast asks answered by them (CR 601.2). Nothing of it reaches the game.
pub trait CastTrial {
    /// Makes the cast once more with `answers` (`Tried`), listing no more than `budget` answers to a question it asks next.
    fn try_answers(&mut self, answers: &[Answer], budget: usize) -> Tried;
}

/// Visits each way the spell or ability `item` would come out if it resolved now (`Query::speculate_resolution`, CR 608.2):
/// `visit` sees each outcome and breaks off with a value once that value is decided. What a card says it "would" do is
/// every outcome doing it (break with `false` on the first that does not; `Undecided` then means it would); what it
/// "could" do is any outcome doing it (break with `true` on the first that does). Equinox asks it.
pub fn speculate<R>(q: &dyn Query, item: Target, visit: impl FnMut(&Speculated<'_>) -> std::ops::ControlFlow<R>) -> Speculation<R> {
    speculate_settled(q, item, |_| false, visit)
}

/// `speculate`, with `settled` saying of a way the resolution has come part of that every outcome going on from it would be
/// visited alike (`Query::speculate_resolution`): it is visited in their place, `ended` false. What has happened stays
/// happened, so "the resolution has destroyed one of your lands so far" settles "would destroy a land you control".
pub fn speculate_settled<R>(q: &dyn Query, item: Target, settled: impl Fn(&Speculated<'_>) -> bool,
    mut visit: impl FnMut(&Speculated<'_>) -> std::ops::ControlFlow<R>) -> Speculation<R> {
    let mut decided = None;
    let came = q.speculate_resolution(item, &settled, &mut |outcome| match visit(outcome) {
        std::ops::ControlFlow::Break(value) => {
            decided = Some(value);
            std::ops::ControlFlow::Break(())
        }
        std::ops::ControlFlow::Continue(()) => std::ops::ControlFlow::Continue(()),
    });
    match (came, decided) {
        (_, Some(value)) => Speculation::Decided(value),
        (Speculation::Unjudged, None) => Speculation::Unjudged,
        (Speculation::NotOnStack, None) => Speculation::NotOnStack,
        _ => Speculation::Undecided,
    }
}

/// Whether an object is still the object it was: it has not changed zones (CR 400.7) or ceased to exist.
pub fn is_live(q: &dyn Query, id: ObjectId) -> bool {
    let obj = q.obj(id);
    obj.became.is_none() && !obj.zone.is(ZoneKind::Gone)
}

/// The defending player of an attack at `attack` being made now (CR 508.5, 310.9d): the player attacked, the controller
/// of the planeswalker attacked, or the protector of the battle attacked. None for anything else. Only the core asks it,
/// as a creature begins attacking (`Attacker::defending`); afterwards a creature's defending player is the one it had
/// then (`Query::defending_player`), whoever controls that planeswalker now.
pub fn defending_player_of(state: &GameState, attack: Target) -> Option<PlayerId> {
    match attack {
        Target::Player(p) => Some(p),
        Target::Object(id) => {
            let obj = state.obj(id);
            obj.marks.protector.or(Some(obj.controller))
        }
        _ => None,
    }
}

/// What a cast made as an effect resolves (CR 608.2g) is cast for, beyond its being cast.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CastTerms {
    /// The cost paid instead of the mana cost (CR 118.9). An {X} of it that the text defines is `ManaCost::defined_x`'s
    /// (`ManaCost::x_defined`): no one announces it, and it is a cost that contains {X} (CR 107.3c, 601.2f; Rosheen
    /// Meanderer's ruling) - Hama, the Bloodbender's "waterbending {X} rather than paying its mana cost, where X is its mana
    /// value", read of the face cast (`PlayGrant::instead_for`).
    pub instead: Option<ManaCost>,
    /// Mana of any type may pay for it (CR 609.4b, 118.14).
    pub any_type: bool,
    /// Mana may be spent as though it were mana of any color for it (CR 609.4b): a {C} symbol still takes colorless mana.
    pub any_color: bool,
    /// Generic mana added to its cost (CR 601.2f).
    pub more: u32,
    /// Generic mana taken off what an {X} in `instead` adds, as X is announced and before anything increases the cost, never
    /// below nothing (CR 107.3a, 118.7a): what a reduction of a cost paid instead leaves for X once the cost's own generic
    /// mana is gone (Aminatou, Veil Piercer's "its mana cost reduced by {4}" on The Meathook Massacre).
    pub less: u32,
    /// Life paid with its cost (CR 118.9, 119.4): Bolas's Citadel's mana value.
    pub life: u8,
    /// Cards discarded as the cost paid rather than the mana cost (CR 118.9, 701.9): "you may cast that card by discarding a
    /// card rather than paying its mana cost" (The Infamous Cruelclaw). It is the one alternative cost of the cast (CR 118.9a),
    /// its X is 0 (CR 107.3b) and additional costs are paid as usual (CR 118.8); a cast it cannot pay for is not made.
    pub discard: u8,
    /// The generic mana of `instead` is a waterbend cost (CR 701.67a-b, 118.9): an untapped artifact or creature may be tapped
    /// for each of it, and paying it is a waterbend (CR 701.67c). Hama, the Bloodbender's "by waterbending {X} rather than
    /// paying its mana cost".
    pub waterbend: bool,
    /// "If that spell would be put into your graveyard, exile it instead" (CR 614.1a), as the effect's text words it: of any
    /// spell (`ExileInstead::Spell`), or only of an instant or sorcery spell (`ExileInstead::InstantOrSorcery`). A move to a
    /// hand or a library is not replaced. Or "put it on the bottom of its owner's library instead" of a graveyard
    /// (`ExileInstead::BottomOfLibrary`), of the same move.
    pub exile_instead: ExileInstead,
    /// Cast with flashback (CR 702.34a): exiled instead of put anywhere else any time it would leave the stack.
    pub flashback: bool,
    /// Cast with harmonize (CR 702.180a): a creature may be tapped for its power off the generic mana of the cost, and the
    /// spell is exiled instead of put anywhere else any time it would leave the stack.
    pub harmonize: bool,
    /// Cast a copy of the card, which stays where it is (CR 707.12, 702.170a): the copy is a card_copy in the same zone, and
    /// ceases to exist when it leaves the stack or the cast is given up.
    pub copy: bool,
    /// The way it is cast (CR 709.3, 716.3, 712.6a): one of `CastWay::way` from `cast_ways_during_resolution`, for a card that
    /// can be cast as a half, its Adventure or Omen, or its back face. Left out, a card with one way is cast that way and one with
    /// several asks its caster which, as they choose it as they cast it.
    pub way: Option<u8>,
    /// The player who casts it (CR 608.2g, 601.2), where the effect names one other than its controller: "the exiled card's
    /// owner may cast that card" (Spell Queller), "that player may cast" (Knowledge Pool, Eye of the Storm), "that opponent
    /// may cast" (Allure of the Unknown). They announce it, choose its modes, targets and costs, pay them and control the
    /// spell; its face is asked of them, and what keeps them from casting it is judged for them. Left out, the resolving
    /// effect's controller casts it. Whether they may is judged by `could_cast_during_resolution_by` and
    /// `cast_ways_during_resolution_by` with the same player.
    pub caster: Option<PlayerId>,
    /// "[The player] casts it if able" (CR 608.2g): the cast is required, not offered. Its caster can't give it up; one that
    /// can't be completed for a choice they made is reversed (CR 734.1) and made again, as the effect still says (CR 734.2),
    /// never by a path of choices that failed before, until it is made. Whether it can be made at all is the effect's to judge
    /// before it casts: Word of Command's own search (docs/rules-exceptions.md, RX-13). Word of Command's "the player plays
    /// that card if able".
    pub if_able: bool,
    /// "While doing so, the player can activate mana abilities only if they're from lands that player controls and only if
    /// mana they produce is spent to activate other mana abilities of lands the player controls and/or to play that card"
    /// (Word of Command, CR 724.7; owner ruling 2026-11-27): while the cast is being made its caster may activate the mana
    /// abilities of lands they control and no others (`EffectKind::LandManaOnly`), each only if some of its mana is spent on
    /// what is paid for; what is left over is ordinary mana. Whether they are able is judged by their pool and those lands.
    pub land_mana_only: bool,
}

/// One way a card could be cast as an effect resolves (CR 608.2g): the card as itself, one half of a split card (CR 709.3),
/// its Adventure (CR 716.3) or Omen (CR 721.3), the back face of a modal double-faced card (CR 712.6a), or the card face down by
/// its morph or disguise (CR 702.37c, 702.168b), the index of that way of its own, or bestowed (CR 702.103b). Only that face is evaluated to see if
/// it can be cast (CR 709.3a, 716.3a, 712.6a) and only it is on the stack (CR 709.3b), so its mana value is the spell's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CastWay {
    /// What `CastTerms::way` names.
    pub way: u8,
    /// The face that would be cast.
    pub face: CardId,
    /// Its mana value as the spell on the stack: the printed cost's, an X in it being 0 (CR 107.3b).
    pub mana_value: u32,
}

impl CastWay {
    /// What names this way in a choice among the ways of a card, `card`, whose definition is `def`: the face it casts (CR
    /// 709.3, 716.3, 712.6a), both halves for a fused cast (CR 702.102a), and for a way of the card's own that casts it face
    /// down the words of that way (CR 702.37c, 702.168b), since the face-down spell has no name (CR 708.2a); bestowed (CR 702.103a), its bestow cost.
    pub fn label(&self, card: CardId, def: &CardDef) -> Label {
        match self.way.checked_sub(1) {
            Some(n) if usize::from(n) < def.ways.len() => Label::Way(card, n),
            _ if self.way == WAY_FUSED => Label::Fused(self.face),
            _ if self.way == WAY_BESTOW => Label::Bestow(card),
            _ => Label::Face(self.face),
        }
    }
}

/// What a payment during a resolution says (`Game::may_pay_worded`, CR 118.12): its own `question`, or words chosen afresh
/// at every ask from the game as it then stands. A mana ability activated while it is paid may change what declining does -
/// sacrificing Frenzied Baloth to Ashnod's Altar makes the creature spell it kept from being countered counterable (CR 101.2,
/// 605.3a) - and each ask says what is true then. `question` stays the payment's own at every ask, which tells this payment
/// from another of the same source and subject (`RequestKind::UnlessPays::payment`).
#[derive(Clone, Copy)]
pub struct Wording {
    /// The payment's own question: its words, unless `reword` chooses others.
    pub question: &'static Question,
    /// What the words are about and the function that chooses them at each ask, given the game, that and `question`.
    pub reword: Option<(Target, fn(&dyn Game, Target, &'static Question) -> &'static Question)>,
}

impl Wording {
    /// The same words at every ask.
    pub const fn fixed(question: &'static Question) -> Self {
        Wording { question, reword: None }
    }

    /// Words `reword` chooses at every ask from the game as it then stands, about `about`, with `question` the payment's own.
    pub const fn chosen(question: &'static Question, about: Target, reword: fn(&dyn Game, Target, &'static Question) -> &'static Question) -> Self {
        Wording { question, reword: Some((about, reword)) }
    }

    /// The words as the payment asks now.
    pub fn words(&self, g: &dyn Game) -> &'static Question {
        match self.reword {
            Some((about, reword)) => reword(g, about, self.question),
            None => self.question,
        }
    }
}

impl From<&'static Question> for Wording {
    fn from(question: &'static Question) -> Self {
        Wording::fixed(question)
    }
}

/// Whether a spell or ability controlled by `causer` may cause `player` to discard, sacrifice or search, as `kind` says
/// (CR 101.2): nothing on the battlefield forbids it. Judged when the effect would ask or move, so an impossible discard,
/// sacrifice or search is not offered as a choice either.
pub fn may_cause(q: &dyn Query, causer: PlayerId, player: PlayerId, kind: CauseKind) -> bool {
    for &id in q.state().battlefield() {
        let o = q.obj(id);
        let card = q.card_table().current(o);
        let def = q.card(card);
        // A permanent that has lost all its abilities has no such rule (CR 613.1f).
        if def.cause_rules.is_empty() || q.lost_all_abilities(id) {
            continue;
        }
        let asker = |k| Asker::rule(q.card_table(), q.state(), id, o.controller, None, card, crate::RuleList::CauseRules, k);
        if def.cause_rules.iter().enumerate().any(|(k, rule)| !rule(q, &asker(k), causer, player, kind)) {
            return false;
        }
    }
    true
}

/// An object's mana cost (CR 202.1) as its characteristics `c` give it (`Query::mana_cost`): the card's or the one it
/// copies, none for a copy that has none (CR 707.9b) or a face-down permanent (CR 708.2a), and a Room's unlocked doors on
/// the battlefield (CR 709.5).
pub fn mana_cost_of(card: &dyn Fn(CardId) -> &'static CardDef, obj: &Obj, c: &Chars) -> ManaCost {
    if c.no_cost {
        return ManaCost::ZERO;
    }
    let def = card(c.card);
    // A Room on the battlefield has the mana cost of its unlocked doors alone (CR 709.5); anywhere else the card's.
    if def.is_room() && obj.zone.is(ZoneKind::Battlefield) { def.room_cost(obj.marks.doors) } else { def.cost }
}

/// An object's mana value (CR 202.3) as its characteristics `c` give it (`Query::mana_value`, `LayerQuery::mana_value`).
pub fn mana_value_of(card: &dyn Fn(CardId) -> &'static CardDef, state: &GameState, id: ObjectId, c: &Chars) -> u32 {
    let obj = state.obj(id);
    let x = if obj.zone.is(ZoneKind::Stack) { obj.x } else { state.left_stack(id).map_or(0, |item| item.x) };
    mana_value_with_x(card, state, id, c, x as u32)
}

/// A prospective permanent's mana value, with its hypothetical battlefield
/// object and characteristics (CR 202.3, 614.12). X is zero off the stack;
/// the departing spell's saved stack item is not this new permanent.
pub fn mana_value_as_permanent(card: &dyn Fn(CardId) -> &'static CardDef, state: &GameState, id: ObjectId, c: &Chars) -> u32 {
    debug_assert!(state.obj(id).zone.is(ZoneKind::Battlefield));
    mana_value_with_x(card, state, id, c, 0)
}

fn mana_value_with_x(card: &dyn Fn(CardId) -> &'static CardDef, state: &GameState, id: ObjectId, c: &Chars, x: u32) -> u32 {
    let obj = state.obj(id);
    // CR 713.5c, 202.3c: a melded permanent with its combined back face's characteristics has the sum of its cards' front
    // faces' mana values; a copy of it has its values' alone, 0 - another permanent, or the melded permanent itself once a
    // copy effect applied after it melded (`EffectKind::RestoreCopy`, later in timestamp order) makes its copiable values,
    // even a copy of a melded permanent (CR 707.2, 613.2a).
    if let Some(merge) = state.merge_of(id).filter(|m| m.own_face == c.card)
        && let Some(part) = merge.parts.iter().find(|p| p.melded)
        && !state.effects.iter().any(|e| e.affected == id && e.timestamp > part.timestamp && matches!(e.kind, EffectKind::RestoreCopy(_)))
    {
        return card(obj.card).cost.mana_value() + card(part.card).cost.mana_value();
    }
    let front = card(obj.card);
    // CR 202.3b, 712.6b, 712.6d: a nonmodal double-faced permanent or spell with its back face up, a double-faced token or copy of
    // one among them (CR 707.8a, 707.10g), has its front face's mana cost for its mana value; one that a copy effect makes a copy of
    // a back face has 0, whichever double-faced card it is.
    let cost = match front.back {
        Some(back) if obj.transformed && obj.copied_card().is_none() && !back.has_cost && !front.back_land && !c.no_cost => {
            front.cost
        }
        _ => mana_cost_of(card, obj, c),
    };
    cost.mana_value() + cost.x as u32 * x
}

/// Reads the text objects have of their own while it lives (`Query::others_text`), and puts back what was read before - one
/// ability's - as it drops. For a view that reads no ability's text there is nothing to put back (`NONE`).
pub struct OthersText<'a> {
    own: Option<&'a std::cell::Cell<bool>>,
}

impl<'a> OthersText<'a> {
    pub const NONE: OthersText<'static> = OthersText { own: None };

    /// Turns `own`, which says that one ability's text is being read, off while it lives.
    #[inline]
    pub fn of(own: &'a std::cell::Cell<bool>) -> OthersText<'a> {
        OthersText { own: own.replace(false).then_some(own) }
    }
}

impl Drop for OthersText<'_> {
    #[inline]
    fn drop(&mut self) {
        if let Some(own) = self.own {
            own.set(true);
        }
    }
}

/// Reading the game.
pub trait Query {
    fn state(&self) -> &GameState;
    /// The combined pregame color identities of `player`'s designated commanders (CR 903.4a, 903.4f; two commanders,
    /// CR 702.124c). None is no commander; Some(NONE) is a colorless identity. Neither contains colorless mana.
    /// Arcane Signet, Command Tower, Commander's Sphere and Path of Ancestry use this same quality.
    fn commander_color_identity(&self, player: PlayerId) -> Option<ColorSet> {
        let mut roots: Vec<ObjectId> = Vec::new();
        let mut identity = ColorSet::NONE;
        for (index, o) in self.state().objects.iter().enumerate() {
            if !o.commander || o.owner != player { continue; }
            let root = o.commander_id.unwrap_or(ObjectId(index as u32));
            if roots.contains(&root) { continue; }
            roots.push(root);
            identity = ColorSet(identity.0 | self.card(o.card).color_identity.0);
        }
        (!roots.is_empty()).then_some(identity)
    }

    /// The mana types this permanent could produce now (CR 106.7), including replacement effects in every possible
    /// order and ignoring activation costs, tapped state and spending restrictions. The first result contains only
    /// colors; the second says whether it could produce colorless mana. An undefined recursive dependency produces
    /// no mana (CR 106.5). Exotic Orchard and Squandered Resources ask this rules question.
    /// Implemented by the rules host; a detached query used only for other questions cannot judge mana production.
    fn producible_types(&self, _permanent: ObjectId) -> (ColorSet, bool) {
        panic!("mana production requires a rules-host query")
    }

    /// Whether some or all of `mana`, `at_most` of it in all, could pay `cost` (CR 601.2h, 107.4): `mana` as units of a type,
    /// `n` of each, from a snow source or not (CR 107.4h). Each colored symbol is paid with its color, a hybrid one with either half, a Phyrexian one
    /// with its color only (this is mana, not life), a monocolored hybrid one with its color or two of any, {C} with
    /// colorless mana, {S} with mana from a snow source, an {X} as 0 (CR 107.3g), and the generic mana with any. Illusionary
    /// Mask's "a creature card in your hand whose mana cost could be paid by some amount of, or all of, the mana you spent on
    /// {X}" (its ruling: {U}{U} pays {U}{U}, {1}{U}, {2} or {W/U}{W/U}, not {2}{U} or {G}), at most X of the mana spent where
    /// an increase made it more (owner ruling 2026-11-27). Implemented by the rules host, which pays costs.
    fn mana_could_pay(&self, _mana: &[(Mana, u32, bool)], _at_most: u32, _cost: &ManaCost) -> bool {
        panic!("judging a payment requires a rules-host query")
    }

    /// Speculative resolution (CR 608.2): what the spell or ability `item` on the stack (`Target::Object` for a spell,
    /// `Target::Ability` for an ability) would do if it resolved now, as it is and wherever it is on the stack. The engine
    /// resolves it on a hidden copy of the game, once for each way it could come out - each legal answer to each question
    /// its resolution asks (its targets stay as chosen) and each outcome of each random event - and hands `visit` each
    /// outcome as the end of that resolution leaves it: before state-based actions and before any triggered ability is put
    /// on the stack (CR 704.3, 603.3). `ControlFlow::Break` ends the search at once; `Continue` asks for the next outcome.
    /// `settled` may cut a way short where the resolution has yet to ask something: true for a part-way outcome
    /// (`Speculated::ended` false) says every outcome that goes on from it would be visited alike, and it is visited
    /// instead of them. A shuffle's order, and the order an owner arranges cards put into a graveyard together (CR 404.3),
    /// are tried only as far as the resolution goes on to tell them apart; an outcome shows them in one such order.
    /// Outcomes are visited depth first: a question's answers are tried in the order it offers them, each followed to every
    /// outcome below it before the next answer is tried, and an answer not yet reached costs nothing, so a visit that
    /// breaks off early is cheap however many answers a question has. A choice of cards offers no card first, then each
    /// set of the cards by their places in the question - the first, the first two, and so on, before the first with the
    /// third - each set in every order, its cards in the question's order first: the first outcome visited is the one in
    /// which every "up to" choice chose nothing. A "you may" offers yes first, a number its least first.
    /// Nothing of it reaches the game: no player is asked or shown anything, nothing is recorded and no random value is
    /// drawn from the game's generator. Prefer [`speculate`], which carries a value out of the visit.
    /// Implemented by the rules host; a detached query cannot resolve anything.
    fn speculate_resolution(&self, _item: Target, _settled: &dyn Fn(&Speculated<'_>) -> bool, _visit: &mut dyn FnMut(&Speculated<'_>) -> std::ops::ControlFlow<()>) -> Speculation<()> {
        panic!("speculative resolution requires a rules-host query")
    }

    /// Whether every player can see `id` now (CR 400.2, 406.3, 701.20a). An object in a public zone face up can be, and one
    /// exiled face down that every player in the game may look at. A card in a hand or a library can be only while a
    /// reveal of it is in effect (CR 701.20a): a rule to play with a hand or a library's top card revealed (CR 401.5, the
    /// top that changed during an announcement not yet), an effect's reveal held while its instruction is about the card
    /// (`Game::begin_effect_reveal`), the cost or announcement of a spell or ability still on the stack, an ability its
    /// revealing triggered not yet off the stack. A card revealed once is not: `Game::reveal` shows it for a moment, and what
    /// a seat was shown before (the history's `Event::Revealed`, the client's revealed marker) is not what is public now.
    /// A card outside the game is not (CR 400.11). The core's one judgement of it, the one a move into a hand or a library
    /// is judged by (CR 603.10a: "an object that all players can see"); implemented by the rules host. A question asked
    /// only when a card qualifies may be skipped about a card every player sees (`choose::hidden_from_others`, CR 400.2).
    /// That is its only use outside the core: whether a question is asked, never what an effect does - an instruction about
    /// a reveal asks what was revealed (the history, the card's own reveal), and a card branching on this instead would be a
    /// rules hazard. Asked as an effect resolves or of the game; a detached query (a static ability's or a trigger's
    /// matcher) cannot answer it.
    fn seen_by_all(&self, _id: ObjectId) -> bool {
        panic!("what every player sees requires a rules-host query")
    }

    /// The "defending player" of `attacker`, an attacking creature or one that attacked (CR 508.5, 310.9d): the player it
    /// attacks, or the controller of the planeswalker or the protector of the battle it attacks, as it began attacking
    /// (`Attacker::defending`) - so still once that planeswalker or battle has changed controller or protector, or been
    /// removed from combat (CR 506.4c) - and, once it is no longer attacking, the one it had when it attacked last
    /// (`Event::Attacks::defending`, or `Event::AttackAssigned` for entering attacking and reselected targets).
    /// None for a creature that has never been attacking.
    fn defending_player(&self, attacker: ObjectId) -> Option<PlayerId> {
        if let Some(a) = self.state().attackers.iter().find(|a| a.id == attacker) {
            return Some(a.defending);
        }
        self.history().all().iter().rev().find_map(|r| match r.event {
            crate::Event::Attacks { attacker: a, defending, .. }
            | crate::Event::AttackAssigned { attacker: a, defending, .. } if a == attacker => Some(defending),
            _ => None,
        })
    }

    fn card(&self, id: CardId) -> &'static CardDef;

    /// The card table the game is dealt on: what an object's text is read from beside the state (`words`: the words its
    /// text has, which order its text changes, `text_changes`).
    fn card_table(&self) -> &CardTable;

    /// The activated ability (CR 602) an ability reference names, if it names one: what an activation recorded in the
    /// history was, or one of an object's abilities (`chars(id).abilities()`) is - a printed one, or one an effect grants
    /// (`AbilityRef::delayed`, in the granting card's `delayed` list: Deconstruction Hammer's). The core's own abilities and
    /// the history's markers (madness, rebound, miracle, a granted way used, extra loyalty activations allowed) are none.
    fn activated_ability(&self, ability: AbilityRef) -> Option<&'static ActivatedDef> {
        let card = self.card(ability.card);
        let def = if ability.is_delayed() {
            card.delayed.get((ability.index - AbilityRef::DELAYED) as usize)
        } else {
            card.abilities.get(ability.index as usize)
        };
        match def {
            Some(AbilityDef::Activated(def)) => Some(def),
            _ => None,
        }
    }

    /// The triggered ability (CR 603) an ability reference names, if it names one: as `activated_ability`, for the
    /// abilities of an object (`chars(id).abilities()`), a printed one or one an effect grants.
    fn triggered_ability(&self, ability: AbilityRef) -> Option<&'static TriggeredDef> {
        let card = self.card(ability.card);
        let def = if ability.is_delayed() {
            card.delayed.get((ability.index - AbilityRef::DELAYED) as usize)
        } else {
            card.abilities.get(ability.index as usize)
        };
        match def {
            Some(AbilityDef::Triggered(def)) => Some(def),
            _ => None,
        }
    }

    /// Whether the object's current abilities include a triggered keyword family, after grants, copies and ability
    /// loss (CR 613.1f). Multiple instances still constitute one "has" test; their triggers remain independent.
    fn has_keyword_family(&self, object: ObjectId, family: crate::KeywordFamily) -> bool {
        self.chars(object).abilities().any(|a| self.triggered_ability(a).is_some_and(|t| t.keyword_family == Some(family)))
    }

    /// An object's rules information after every continuous effect (CR 613). A phased-out source is read as it last
    /// existed phased in (CR 608.2h, 702.15c); projected current characteristics are separate from source information.
    fn chars(&self, id: ObjectId) -> Chars;

    /// Whether `source`, whose own colors are `colors`, is colorless as a source of damage now (CR 609.7, 702.16e): a static
    /// ability of a permanent with its abilities says so of it (`CardDef::colorless_damage_sources`, Ghostly Flame). The one
    /// place that decides it; `damage_source_chars` and `damage_colors` are what readers ask.
    fn colorless_as_damage_source(&self, source: ObjectId, colors: ColorSet) -> bool;

    /// `source` as a source of damage (CR 120.1, 609.7): its characteristics (`chars`), colorless where a static ability
    /// makes it a colorless source of damage (Ghostly Flame). Whatever asks about the source of damage asks this -
    /// protection's prevention (CR 702.16e), "a red source" of a prevention or replacement effect, as a source is chosen and
    /// as the effect rechecks it (CR 609.7a-b); whatever asks about the object - targeting, blocking, attaching (CR
    /// 702.16b-d, f), "a red creature or spell" - asks `chars`: the object keeps its colors (Ghostly Flame's rulings).
    fn damage_source_chars(&self, source: ObjectId) -> Chars {
        let mut chars = self.chars(source);
        if self.colorless_as_damage_source(source, chars.colors) {
            chars.colors = ColorSet::NONE;
        }
        chars
    }

    /// The colors damage `source` dealt has as looked at now, from the source's own colors as it dealt it (`own`, its
    /// `Event::Damage`'s `DamageKind::own_colors`): none while a static ability makes such a source colorless as a source of
    /// damage. The rules keep the color; it can't be determined while the effect applies, and is seen again once it ends
    /// (Ghostly Flame's rulings) - "red sources you controlled dealt damage this turn" (Temple of Power) asks this.
    fn damage_colors(&self, source: ObjectId, own: ColorSet) -> ColorSet {
        if self.colorless_as_damage_source(source, own) { ColorSet::NONE } else { own }
    }

    /// Token characteristics at creation, including copy exceptions (CR 614.12, 707.2). Used by token-creation
    /// replacements.
    fn token_chars(&self, card: CardId, copy: Option<Copiable>) -> Chars;

    /// The copy values of a token of `card` that `source`'s text makes (CR 612.4, 612.2a, `token_values`): what a
    /// replacement effect that has a token of a definition of its own created instead sets as `TokenCreation::copy`, so
    /// a text change on its source (Artificial Evolution, Sleight of Mind) changes the token it makes. `None` for
    /// printed words.
    fn token_copy(&self, card: CardId, source: ObjectId) -> Option<Copiable> {
        crate::token_values(self.card(card), card, self.words(source))
    }

    /// Whether `id` has lost all its abilities (CR 613.1f), to a resolved effect or a static ability, so that the
    /// abilities its card prints are gone: the one answer every rule read off a card is judged by - static abilities
    /// from layer 6 on, play rules, cost changes, replacement effects, trigger and block rules - so that they agree with
    /// layer 6. Abilities granted after the loss are the object's own and do not come back through the card. A land an effect
    /// sets the subtype of has lost the abilities of its rules text (CR 305.7), and answers so too.
    fn lost_all_abilities(&self, id: ObjectId) -> bool;

    /// The words an object's text has now (CR 612): every color word, basic land type and creature type its rules text
    /// names is read through these, `words(source).subtype(Subtype::Goblin)` for "Goblin", so a text-changing effect
    /// changes what the card does. Of the ability being asked, its source's are the words of the text that gave it, whatever
    /// its source's own text says (CR 612.3, 113.7a): the engine answers so wherever it reads an ability, and a view that
    /// changes one thing of the game passes the question on (no default, so that none forgets to).
    fn words(&self, id: ObjectId) -> Words;
    /// What `creature` counts as when it is tapped for a cost of `permanent` that counts power (station, CR 702.184a-b; crew,
    /// 702.122b; saddle, 702.171c): its power, `more` greater where it counts "as though its power were 2 greater", or what a
    /// static ability of its own makes it count as ("Sulu stations Spacecraft ... as though his power were tripled",
    /// `CardDef::tap_power`). A creature that has left the battlefield counts as the power it last had. The engine answers for
    /// the static abilities; a view of the game that is not asked for a cost needs no answer of its own.
    fn tapped_power(&self, creature: ObjectId, permanent: ObjectId, more: i32) -> i32 {
        let _ = permanent;
        self.chars(creature).power.unwrap_or(0).saturating_add(more)
    }

    /// Until the guard drops, `words` of any object are its own text's, not those of an ability of it being read: what the
    /// engine asks a static ability, a replacement effect or any other ability through, in the middle of another one.
    fn others_text(&self) -> OthersText<'_>;

    /// The words of a prospective entering permanent (CR 614.12, 707.5),
    /// including `Entering::copy`, and only the old-zone changes that carry
    /// from a permanent spell (CR 400.7a). Independent of a resolving ability's
    /// captured text: an entry choice reads the permanent's own text.
    fn words_as_enters(&self, entering: &Entering) -> Words {
        crate::words_for_entry(self.card_table(), self.state(), entering)
    }

    /// The id of a definition in the card table (a token's, an exception's).
    fn card_id(&self, def: &'static CardDef) -> CardId;

    /// Every event since the game began, in order (`crate::history`).
    fn events(&self) -> &[Record];

    /// The game's event history, for any question about what has happened (`crate::history`).
    fn history(&self) -> History<'_> {
        History::with_receipts(self.events(), self.state().turn.number, &self.state().cost_receipts)
    }

    /// The objects of the batch a "one or more" ability (`TriggeredDef::once_per_batch`) was triggered by
    /// (CR 603.2c, 608.2h).
    fn event_objects(&self, item: &StackItem) -> &[ObjectId] {
        self.state().members(item.members)
    }

    /// The permanents an activated ability's cost chose and tapped, sacrificed or returned (CR 601.2h by way of 602.2b),
    /// in the order chosen: "Put a number of charge counters on this permanent equal to the tapped creature's power"
    /// (station, CR 702.184a), "deals damage equal to the tapped creature's power" (Unerring Sling), "where X is the power of
    /// the creature tapped this way" (Keldon Battlewagon, Impelled Giant). What a part of the cost that is a rule of its own took
    /// comes after them (`PayRule::pay`: a crew or saddle cost's creatures, a card it exiled as it is in exile), and any card the cost revealed from a hand (behold, CR 701.4a). Each is the object as it was chosen:
    /// read its characteristics with `chars`, which gives those it last had on the battlefield once it has left (CR 608.2h).
    /// For a spell, the object its cost chose (`Cost::choose`: "the chosen creature or card", Close Encounter), the object as
    /// it was chosen, and after it any card the cost revealed from a hand; a copy of the spell has the same (CR 707.10).
    /// Not the cards spliced onto it (`StackItem::data`'s first count, CR 702.47a). Empty for a triggered ability.
    fn cost_objects(&self, item: &StackItem) -> &[ObjectId] {
        let members = self.state().members(item.members);
        match item.kind {
            StackKind::Activated => members,
            StackKind::Spell => &members[(item.data[0] as usize).min(members.len())..],
            StackKind::Triggered => &[],
        }
    }

    fn obj(&self, id: ObjectId) -> &Obj {
        self.state().obj(id)
    }

    /// Whether `id` is a permanent on the battlefield now. An object that has left keeps the zone it left from, so one
    /// that has become a new object (CR 400.7) is not: what it became is another object.
    fn is_on_battlefield(&self, id: ObjectId) -> bool {
        let obj = self.obj(id);
        obj.became.is_none() && obj.zone.is(ZoneKind::Battlefield)
    }

    /// Whether destroying this permanent is possible (CR 701.8a, 702.12b), for a direct instruction that chooses what
    /// to destroy (Drop of Honey, Porphyry Nodes). This is not target legality: an indestructible permanent may be
    /// targeted normally. Regeneration replaces destruction rather than prohibiting the choice.
    fn can_destroy(&self, id: ObjectId) -> bool {
        self.is_on_battlefield(id) && !self.chars(id).has(Keyword::Indestructible)
    }

    /// Current controller in the expected public zone, or the source's last controller while absent (CR 608.2h).
    fn controller(&self, id: ObjectId) -> PlayerId {
        self.state().last_known(id).or_else(|| self.state().phased_last_known(id)).map_or(self.obj(id).controller, |last| last.controller)
    }

    /// An object's mana cost (CR 202.1) as its characteristics give it: the card's or the one it copies, none for a copy
    /// that has none (CR 707.9b) or a face-down permanent (CR 708.2a), and a Room's unlocked doors on the battlefield
    /// (CR 709.5). Its {X} symbols are counted in `x`, not valued.
    fn mana_cost(&self, id: ObjectId) -> ManaCost {
        mana_cost_of(&|card| self.card(card), self.obj(id), &self.chars(id))
    }

    /// An object's mana value (CR 202.3): its mana cost's, or 0 for a copy that has none (CR 707.9b). Each {X} in it
    /// is the value chosen while it is a spell on the stack, as it last was there once it has left (CR 202.3e,
    /// 608.2h), and 0 anywhere else.
    ///
    /// The back face of a nonmodal double-faced object, up, has no mana cost but the mana value of its front face's
    /// (CR 202.3b, 712.6b, 712.6d: a transformed permanent, a spell cast transformed); a copy of that face has 0.
    fn mana_value(&self, id: ObjectId) -> u32 {
        mana_value_of(&|card| self.card(card), self.state(), id, &self.chars(id))
    }

    /// The characteristics a face-down permanent would have if it were face up (CR 702.37e, 702.168d: "if the permanent wouldn't
    /// have a morph cost if it were face up"): its normal copiable values - its card's, or the copy effects' on it (CR 708.8,
    /// 708.10) - with every effect that applies to it now, which still apply once it is turned up (CR 708.8), worked out by the
    /// layers as for any object: "loses all abilities" (Humility, Dress Down, Turn to Frog) takes its morph, an effect that
    /// grants an ability gives it. Judged by naming it on `GameState::judged_face_up` for the length of the question, which
    /// keeps the layers' pass for it apart; any other object's are its characteristics.
    fn chars_if_face_up(&self, id: ObjectId) -> Chars {
        let state = self.state();
        let obj = state.obj(id);
        if obj.face_down_values().is_none() || !matches!(obj.zone.kind(), ZoneKind::Battlefield | ZoneKind::PhasedOut) {
            return self.chars(id);
        }
        let was = state.judged_face_up.replace(Some(id));
        let chars = self.chars(id);
        state.judged_face_up.set(was);
        chars
    }

    /// The morph (megamorph's included) or disguise way a face-down permanent would have if it were face up, `by` naming which
    /// (CR 702.37e, 702.168d: "show all players what the permanent's morph cost would be if it were face up"), its `turn_up`
    /// the cost: the way of its normal copiable values - the card's own, or the copy effects' on it (CR 708.8, 708.10) - where
    /// it would have that keyword face up (`chars_if_face_up`: an effect that took its abilities leaves it none).
    fn turn_up_way(&self, id: ObjectId, by: TurnUp) -> Option<&'static WayDef> {
        let obj = self.obj(id);
        let face_up = obj.copy.as_ref().filter(|c| !obj.own_faces(c)).map_or(obj.card, |c| c.card);
        let way = self.card(face_up).ways.iter().find(|w| by.is(w.kind))?;
        let keyword = if by == TurnUp::Disguise { Keyword::Disguise } else { Keyword::Morph };
        self.chars_if_face_up(id).has(keyword).then_some(way)
    }

    /// Mana symbols of `color` in an object's mana cost (CR 700.5, 202.2): hybrid ({U/R}, {2/U}) and Phyrexian symbols of the
    /// color each count once, numeric and other colors' symbols not. A copy counts the cost it copies (CR 707.2, 700.5a),
    /// none if it has none (CR 707.9b). Devotion's measure, and a cost's that counts them (Baron Helmut Zemo's).
    fn mana_symbols(&self, id: ObjectId, color: Color) -> u32 {
        // The mana cost the object has now: a copy's is the one it copies, none if it has none (CR 707.9b), and a Room
        // permanent's is its unlocked doors' alone (CR 709.5).
        self.mana_cost(id).symbols_of(color)
    }

    /// Whether an object is double-faced (CR 712.1): represented by a double-faced card (`CardDef::double_faced`) or by a
    /// double-faced token (CR 707.8a). A card with a copy effect on it is still its card; a Clone copying one is not (its
    /// card is the Clone's), nor a token made as a copy of one face alone (`Obj::represented_double_faced`), nor a meld card
    /// or the melded permanent two of them make (CR 713.1), nor any other merged permanent, whatever its components are (CR
    /// 731.2i). What "a double-faced card" and "a double-faced artifact" ask (Nick Fury, The Golden-Gear Colossus). Whether
    /// it can transform is narrower, and the transform verbs decide it (CR 701.27a).
    fn double_faced(&self, id: ObjectId) -> bool {
        let obj = self.obj(id);
        self.state().merge_of(id).is_none() && obj.represented_double_faced(self.card(obj.card).double_faced())
    }

    /// An object's copiable values (CR 707.2): what a copy of it copies, the exceptions of its own copy effect
    /// included, and the face that is up for a double-faced permanent (CR 707.8). Those of a permanent, card or spell represented
    /// by a double-faced card or token name its front face and whether its back face is up (`Copiable::faces`): a token copy
    /// of it is double-faced too, each face as modified by the copy effects on it (CR 707.8a, 707.10g) - Glasspool Mimic's copy
    /// effect over both of its faces (`Copiable::is_over_both_faces`), whichever card that is: a Delver of Secrets that became a
    /// copy of another is Delver of Secrets on both. Those of a melded permanent are the face up alone (CR 707.8). A Clone, a
    /// token made of one face, a meld card, a face-down permanent are no double-faced object.
    ///
    /// Neither the form a spell was cast as nor what bestow makes of an object is a copy effect on it: a bestowed spell's or
    /// permanent's are its card's, or those it copied (CR 702.103b: effects that "last until ... [it] ceases to be bestowed"), and
    /// a Room spell's are both halves' (CR 709.5b: "the existence of each half of an object with a shared type line is part of that
    /// object's copiable values, even if that object is a spell on the stack"), though it has only the half it was cast as.
    fn copiable_values(&self, id: ObjectId) -> Copiable {
        let obj = self.obj(id);
        if obj.marks.face_down_as.is_some() {
            return obj.copiable().unwrap_or_else(|| Copiable::of(self.chars(id).card));
        }
        let front = self.double_faced(id).then_some(obj.card);
        // Its own faces' (the one up, a token's under its exceptions), or a copy effect's over it.
        let (values, copied) = match obj.copiable() {
            Some(c) if obj.own_faces(&c) => (Copiable { card: self.chars(id).card, ..c }, false),
            Some(c) if self.cast_as_a_door(obj, &c) => (Copiable { card: obj.card, ..c }, false),
            Some(c) => (c, true),
            None => (Copiable::of(self.chars(id).card), false),
        };
        // A copy effect that didn't copy color left the colors beneath it (CR 707.9c): a copy of this copies the colors that
        // gives it now, as a fixed value (CR 707.9b; Vesuvan Doppelganger's ruling).
        let values = if values.color_uncopied() { values.colored(self.copiable_colors(id)) } else { values };
        // What their exceptions couldn't give for want of the card type was never gained (CR 205.3d, 707.9b), whatever card
        // type the copy's own exception adds: left behind here, on each face by itself where they are its faces' (CR 707.8a).
        let values = match front.filter(|_| !copied).map(|front| self.card(front)) {
            Some(front) => settled_subtypes(values, &[front, front.back.unwrap_or(front)]),
            None => settled_subtypes(values, &[self.card(values.card)]),
        };
        let values = values.from_faces(front, obj.transformed);
        if front.is_some() && copied { values.over_both_faces() } else { values }
    }

    /// Whether `values`, the values `obj` has in `Obj::copy`, are those of the half it was cast as, a door of the Room it is (CR
    /// 709.3b, 709.5): no copy effect gives an object a half's, as no object has those of one alone for copiable values (CR 709.5b).
    fn cast_as_a_door(&self, obj: &Obj, values: &Copiable) -> bool {
        let room = self.card(obj.card);
        room.is_room() && room.split.is_some_and(|(left, right)| [left, right].iter().any(|door| std::ptr::eq(*door, self.card(values.card))))
    }

    /// The colors an object's copiable values give it in layer 1 (CR 613.2a, 707.2), before any other effect: where a copy
    /// effect doesn't copy color (`Copiable::uncopied_color`, CR 707.9c), those of the values beneath it. Implemented by the
    /// rules host.
    fn copiable_colors(&self, _id: ObjectId) -> ColorSet {
        panic!("copiable colors require a rules-host query")
    }

    /// The cards `player` owns outside the game (CR 400.11, 108.3b) - in a match, their sideboard (CR 100.4, 400.11a) - in
    /// the order the sideboard lists them: what "a card you own from outside the game" chooses among. Nothing else in the
    /// game sees them (CR 400.11c).
    ///
    /// While another player controls `player` (CR 724), there is nothing: the controller can't see those cards (724.4), so
    /// they can't have the player choose any of them (Emrakul, the Promised End's ruling). In a Commander game there is nothing
    /// either: no card from outside the game is brought into one (CR 903.11) but by the companion's special action, which
    /// looks at the companion itself.
    fn outside_the_game(&self, player: PlayerId) -> Vec<ObjectId> {
        if self.state().commander || self.state().player_controller(player) != player {
            return Vec::new();
        }
        self.state().zone(Zone::sideboard(player)).to_vec()
    }

    /// The permanents a player controls, in battlefield order - of one who has left the game, those they controlled just before
    /// they left, as they were then (CR 800.4i). Those count and are read as any others (`chars`, `obj`), and nothing can be
    /// done to them or chosen among them: they are in no zone (CR 800.4a).
    fn permanents_of(&self, player: PlayerId) -> Vec<ObjectId> {
        if let Some(had) = self.had_on_leaving(player) {
            return self.state().members(had.permanents()).to_vec();
        }
        self.state().battlefield().iter().copied().filter(|&id| self.obj(id).controller == player).collect()
    }

    /// The cards in a player's hand - of one who has left the game, those in it just before they left (CR 800.4i): what an
    /// effect that asks about that player's hand reads.
    fn hand_of(&self, player: PlayerId) -> &[ObjectId] {
        match self.had_on_leaving(player) {
            Some(had) => self.state().members(had.hand()),
            None => self.state().zone(Zone::hand(player)),
        }
    }

    /// The cards in a player's graveyard, in its order - of one who has left the game, those in it just before they left, as
    /// they were there (CR 800.4i).
    fn graveyard_of(&self, player: PlayerId) -> &[ObjectId] {
        match self.had_on_leaving(player) {
            Some(had) => self.state().members(had.graveyard()),
            None => self.state().zone(Zone::graveyard(player)),
        }
    }

    /// What `player` had just before they left the game, if they have (CR 800.4i): the record of their loss says
    /// (`Event::GameLost`). It can't change from then on, so this isn't an effect looking at the history (`Query::history`).
    fn had_on_leaving(&self, player: PlayerId) -> Option<Had> {
        if self.state().in_game(player) {
            return None;
        }
        self.events().iter().rev().find_map(|r| match r.event {
            Event::GameLost { player: p, had, .. } if p == player => Some(had),
            _ => None,
        })?
    }

    /// The targets already chosen for the earlier slots of the spell or ability whose target is being chosen or
    /// checked (CR 601.2c): "up to one target creature they control", where "they" is the player an earlier slot
    /// chose. Empty outside a target filter.
    fn chosen_targets(&self) -> &[Target] {
        &[]
    }

    /// The opponent the target slot being chosen or checked is for, when it is one of a `TargetSpec::EACH_OPPONENT`
    /// ("for each opponent, up to one target creature that player controls", CR 601.2c). `None` outside such a slot.
    /// Whether the targets are being judged as if the gift of the spell they are for were promised (CR 702.174m): asked of a
    /// gift spell with no target without it, to see whether the promise would give it one. `gift::promised` reads it.
    fn gift_assumed(&self) -> bool {
        false
    }

    /// The opponent the target slot being judged is for: its opponent in a `TargetSpec::EACH_OPPONENT` slot, or the opponent
    /// who chooses a slot of an opponent's choice (`TargetSpec::opponent_chooses`, CR 601.7a, 602.3a). None for any other.
    fn slot_opponent(&self) -> Option<PlayerId> {
        None
    }

    /// The recipient the lasting replacement effect whose function is being asked redirects damage to, named as the effect
    /// was made (`EffectKind::Replacement`'s `into`, CR 614.9): Nova Pentacle's "that damage is dealt to target creature of
    /// an opponent's choice instead". `Target::None` outside such an effect's functions.
    fn redirected_to(&self) -> Target {
        Target::None
    }

    /// The number the lasting replacement effect whose function is being asked fixed as it was made
    /// (`EffectKind::Replacement`'s `value`, CR 608.2h): the X of Aladdin's Lamp's "look at the top X cards of your
    /// library", each of its effects its own. Answered for its `applies` and `apply` and, through `Game`, its `then`; 0
    /// outside such an effect's functions.
    fn replacement_value(&self) -> u32 {
        0
    }

    /// The player the lasting replacement effect whose function is being asked names (`EffectKind::ReplacementRule`'s
    /// `player`, CR 608.2h): Lightning, Army of One's "that player", each of its effects its own. `None` outside such an
    /// effect's functions.
    fn replacement_player(&self) -> Option<PlayerId> {
        None
    }

    /// The subject of the event a triggered ability triggered on (`Fired::subject`), for the filter of its targets: "target
    /// planeswalker that player controls", where the player is the one the damage was dealt to (CR 603.3d). `Target::None`
    /// outside a trigger's target filter.
    fn event_subject(&self) -> Target {
        Target::None
    }

    /// What the event a triggered ability triggered on carried (`Fired::data`, `StackItem::data`), for the filter of its targets:
    /// "destroy up to one target artifact or enchantment with mana value X" on "when you cycle this card", where X is the X of
    /// the cycling cost paid (CR 702.29c, 107.3a). `[u32::MAX; 2]` outside a trigger's target filter.
    fn event_data(&self) -> [u32; 2] {
        [u32::MAX; 2]
    }

    /// The value the delayed triggered ability being asked carries (`Game::delayed_trigger_carrying`, CR 607.2d, 603.7), for
    /// its trigger event and condition: the card name its creating resolution chose. None for any other ability, and for one
    /// that carries none. Its effect reads its stack item's (`StackItem::chosen`).
    fn delayed_chosen(&self) -> Option<ChosenValue> {
        None
    }

    /// The X announced for the spell or activated ability whose target is being chosen or checked (CR 107.3a, 601.2b,
    /// 602.2b), for the filter of a target "with mana value X": that spell's or ability's own, as it is announced, as it is
    /// judged again on resolution (CR 608.2b) and as its targets are changed or chosen anew (CR 115.7), never another
    /// activation's of the same source (CR 107.3k). `None` outside a target filter, for a triggered ability, and while it
    /// is only asked whether some announcement could have a legal target, before X is announced: the filter then allows
    /// what some X would.
    fn announced_x(&self) -> Option<u32> {
        None
    }

    /// Objects paid to a part of the own cost of the immediate mana ability currently resolving (CR 605.3, 608.2h), as they were
    /// paid. Empty outside its callback.
    fn mana_ability_cost_objects(&self, _part: crate::CostPart) -> Vec<ObjectId> { Vec::new() }

    /// The X announced for the mana ability currently being activated (CR 107.3k, 605.3). This is that activation's
    /// value, including a variable counter-removal cost, even after paying a cost moves its source. None outside it;
    /// the permanent's original casting X is unchanged.
    fn mana_ability_x(&self) -> Option<u32> {
        None
    }

    /// The spell or ability whose instructions are being carried out now (CR 608.2c): the one resolving, whose effect is
    /// whatever they do, the damage they have any source deal included (CR 120.2b). `None` outside a resolution, and inside
    /// one while what is carried out is not its instructions: a mana ability's, which resolves at once (CR 605.3b), or what a
    /// replacement or prevention effect does besides changing the event (CR 614.1a, 615.5), that effect's own. Silhouette's
    /// "if a spell or ability that targets that creature would cause a source to deal damage to that creature".
    fn instructing(&self) -> Option<&StackItem> {
        None
    }

    /// The activated ability being activated now (CR 602.2): from the moment it is put on the stack (CR 602.2a) until its
    /// costs are paid and it is activated (CR 602.2b-c, 601.2h), the mana abilities activated to pay them (CR 605.3a) among
    /// them. `None` outside an activation, while a spell is cast, and while an ability is on the stack or resolves. A
    /// triggered ability's event is asked as it happens, so "while you're activating a craft ability" is asked of it: Market
    /// Gnome's "when this creature is exiled from the battlefield while you're activating a craft ability". A mana ability
    /// activated on its own, or a special action (CR 116.2), is none: a mana ability's own activation is the span its triggered
    /// mana abilities look back over (CR 605.1b, 605.3a; the rules engine's mana interval), nested inside this one when it
    /// pays this one's costs, and it names no ability on the stack.
    fn activation_under_way(&self) -> Option<ActivationUnderWay> {
        None
    }

    /// The controller of the spell or ability whose effect is being carried out now (CR 609.1), the player whose spell or
    /// ability causes what it has a player do: the controller of the spell or ability resolving, or of the replacement effect
    /// or mana ability whose effect is carried out in the middle of it or of anything else, which is that effect's own (CR
    /// 609.1, 614.1a, 605.3b). `None` for a player's own action (a cost, a special action), the turn's and the rules' (the
    /// cleanup discard). The same answer `may_cause` is asked with (CR 101.2). Wilt-Leaf Liege's "if a spell or ability an
    /// opponent controls causes you to discard this card".
    fn effect_controller(&self) -> Option<PlayerId> {
        None
    }

    /// The cards in exile that were exiled with `by` (CR 607.2a): what an ability linked to the one that exiled them refers
    /// to - an ability of the same object printed in the same text (`Linked`), so cards exiled by an ability of another text
    /// the object has (a copy effect's, a granted one's) are not among them (CR 607.5). A permanent that left and came back
    /// is a new object (CR 400.7) with none; in exile order.
    fn exiled_with(&self, by: Linked) -> Vec<ObjectId> {
        let s = self.state();
        s.seats().flat_map(|p| s.zone(Zone::exile(p)).iter().copied()).filter(|&id| self.obj(id).exiled.is_some_and(|l| l.is_by_in(s, by))).collect()
    }

    /// The ability that made the emblem `emblem` (CR 114.2), where it was made with one (`tokens::emblem_as_enters`,
    /// `tokens::create_emblem_made_by`): the object as it was then (CR 400.7), wherever it is now, and that ability as linked
    /// abilities know it. "Cards exiled with [that object]", on an emblem that names it, is
    /// `exiled_with(made_by(asker.source)?)`: the emblem's own abilities are not linked to anything (CR 607.2a), so nothing
    /// else finds them, and another object of the same name is another object (Tibalt, Cosmic Impostor's ruling).
    fn made_by(&self, emblem: ObjectId) -> Option<Linked> {
        self.state().made_by(emblem)
    }

    /// The card a face's abilities are printed on, as linked abilities know it (CR 607.1, 607.1b): `CardTable::linked_card`.
    fn linked_card(&self, card: CardId) -> CardId;

    /// Whether a waiting delayed triggered ability, or replacement or prevention effect, refers to its own source (CR 609.7a):
    /// `CardTable::names_its_source`, read from its words once, as the card table was made.
    fn names_its_source(&self, waiting: crate::Waiting) -> bool;

    /// A spell or ability on the stack, resolving or about to (`StackItem`), as linked abilities know it (CR 607.1, 607.5): its
    /// source, the card whose text it is printed in, and how its source acquired it (`StackItem::acquired`). What `exile_with` links and `exiled_with` asks for, from a resolving ability.
    fn linked(&self, item: &StackItem) -> Linked {
        Linked { object: item.object, text: self.linked_card(item.ability.card), acquired: item.acquired }
    }

    /// An ability `source` has from the text it has now (CR 607.1, 607.5): its card's, the face that is up, or a copy effect's
    /// (CR 707.2), acquired with that text (`CardTable::linked_to`) - what a card's own hook of that text links and asks for,
    /// one asked with the object alone: a cost change. A function asked with an `Asker` asks `linked_to` of it; a triggered
    /// ability's matcher that reads a choice or an exile is asked with its controller (`when_asked`) for that asker, never
    /// with this, which an ability an effect gave the object would misread (CR 607.5).
    fn text_linked(&self, source: ObjectId) -> Linked;

    /// The ability `asker` asks as, as linked abilities know it (CR 607.1, 607.5): the one an effect gave its source, which
    /// the engine names (`Asker::by`), or else one of the text the source has (`text_linked`). What a triggered or activated
    /// ability's functions - its trigger event and condition, its costs, targets and colors of mana - and a card's own
    /// hooks asked with an `Asker` link and ask for.
    fn linked_to(&self, asker: &Asker) -> Linked {
        asker.by.unwrap_or_else(|| self.text_linked(asker.source))
    }

    /// `item`, a spell or ability resolving, asking with `controller` as its "you" - its own controller, or the player an
    /// instruction names ("that opponent ...") - as linked abilities know it (`linked`, `Asker::by`): what a filter or a choice
    /// it makes as it resolves is asked with.
    fn item_asker(&self, item: &StackItem, controller: PlayerId) -> Asker {
        let by = self.linked(item);
        let asks = if item.kind == StackKind::Spell { crate::Asking::Spell } else { crate::Asking::Ability(item.asked()) };
        Asker::asking(item.object, controller, asks, (by != self.text_linked(item.object)).then_some(by))
    }

    /// The `index`th printed ability of the card `source` is now (`CardTable::current`), asking with `controller` as its "you",
    /// as `source` has it (`CardTable::instance_of`).
    fn ability_asker(&self, source: ObjectId, controller: PlayerId, index: u8) -> Asker {
        let card = self.card_table().current(self.obj(source));
        let instance = self.card_table().instance_of(self.state(), source, None, AbilityRef { card, index });
        Asker::ability(source, controller, instance, None)
    }

    /// The `k`th static ability of `kind` beside the abilities of `def`, a text `source` has, asking with `controller` as its
    /// "you" (`Asker::rule`): what a hook of `def` given only its source asks as, where it asks something that reads the
    /// asker. The text is the one of `source`'s texts (`CardTable::texts_linked`) that is `def` - a merged permanent's other
    /// component's (CR 702.140e) or one a copy effect's exception adds, as well as the card it is now - and of two that are, the
    /// one this hook is read in (`text_linked`), so it names the rule `def` lists, never the card `source` is now.
    fn rule_asker(&self, source: ObjectId, controller: PlayerId, def: &'static crate::CardDef, kind: crate::RuleList, k: usize) -> Asker {
        let cards = self.card_table();
        let mut found = None;
        for (card, by) in cards.texts_linked(self.state(), source).filter(|&(card, _)| std::ptr::eq(cards.get(card), def)) {
            if by.is_some() && by == Some(self.text_linked(source)) {
                found = Some((card, by));
                break;
            }
            found = found.or(Some((card, by)));
        }
        debug_assert!(found.is_some(), "{}: a hook is asked of an object with its text", def.name);
        let (card, by) = found.unwrap_or_else(|| (cards.current(self.obj(source)), None));
        Asker::rule(cards, self.state(), source, controller, by, card, kind, k)
    }

    /// The static ability that replaces how `entering` enters (`CardDef::enters`, CR 614.1c, 614.12) of the text applying it
    /// (`Entering::own`), asking with `controller` as its "you": what a cost it asks is paid as (`Game::may_pay`).
    fn enters_asker(&self, entering: &Entering, controller: PlayerId) -> Asker {
        // Asked only by that replacement as it applies (`CardDef::enters`, run by the engine with `own` naming its text).
        debug_assert!(entering.own.is_some(), "an entering replacement asks as it applies");
        let card = entering.own.unwrap_or_else(|| self.card_table().current(self.obj(entering.object)));
        Asker::rule(self.card_table(), self.state(), entering.object, controller, None, card, crate::RuleList::Enters, 0)
    }

    /// The object `left` became when it moved to a public zone, if that object is still where the move put it (CR 400.7e):
    /// "return it to the battlefield" from a "when this dies" ability finds the card in the graveyard it went to, and
    /// nothing once that card has moved again (a new object, CR 400.7). Persist, earthbend, Enduring Innocence and Enduring Curiosity return it.
    fn found_after_move(&self, left: ObjectId) -> Option<ObjectId> {
        self.obj(left).became.filter(|&new| self.obj(new).became.is_none() && !self.obj(new).zone.is(ZoneKind::Gone))
    }

    /// What `aura` became as it was put into its owner's graveyard, for an ability that triggered when the permanent `host` it
    /// enchanted left the battlefield (CR 400.7f). The Aura's own move says whether it qualifies (`Event::ZoneChange`'s
    /// `enchanted_left`): it reached its owner's graveyard, simultaneously with `host`'s departure or by the unattached-Aura SBA
    /// after it; a later unrelated first move does not qualify. An effect that finds a merged permanent's new object finds all of
    /// them (CR 731.3c), wherever each went: the cards of a token Aura may have been exiled instead (CR 731.3e). Never follows a
    /// card through another zone change, even if it has returned to that graveyard (CR 400.7, `found_all_after_move`); a card of
    /// a merged permanent is found though another has moved on.
    /// `aura` and `host` are the original battlefield identities, not the new objects the moves made.
    fn found_aura_after_enchanted_left(&self, aura: ObjectId, host: ObjectId) -> Vec<ObjectId> {
        let followed = self.events().iter().any(|r| matches!(r.event, Event::ZoneChange { old, enchanted_left: Some(left), .. } if old == aura && left == host));
        if followed { self.found_all_after_move(aura) } else { Vec::new() }
    }

    /// Every new object `left` became as it moved (CR 400.7), wherever each went: the one its `became` names and, for a
    /// merged permanent that left the battlefield, each of its other components' (CR 731.3c: "if an effect can find the new
    /// object that a merged permanent becomes as it leaves the battlefield, it finds all of those objects"). Read from the
    /// event history, which recorded each one's arrival just after the permanent's own move.
    fn became_all(&self, left: ObjectId) -> Vec<ObjectId> {
        let Some(first) = self.obj(left).became else { return Vec::new() };
        let mut all = vec![first];
        if self.state().merge_of(left).is_none() {
            return all;
        }
        let log = self.events();
        let Some(at) = log.iter().rposition(|r| matches!(r.event, Event::ZoneChange { old, new, .. } if old == left && new == first)) else {
            return all;
        };
        for r in &log[at + 1..] {
            match r.event {
                Event::ZoneChange { old, new, from, .. } if old == left && from == Zone::GONE => all.push(new),
                Event::ZoneChange { .. } | Event::Revealed { .. } => {}
                _ => break,
            }
        }
        all
    }

    /// The permanents, by their ids on the battlefield, whose moves made objects among `moved` (the new objects a verb such as
    /// `exile_all` or `return_to_hand` returned), in that order: one for each permanent that left the battlefield, a merged
    /// permanent once however many cards it became (CR 731.2; its other components' arrivals are `ZoneChange::part`, CR
    /// 731.3) - and though only some of them are there: a merged commander's other cards are put into the hand while the
    /// commander goes to the command zone (CR 903.9c) - and none for a card moved from any other zone. "For each creature exiled
    /// this way" counts these of what `exile_all` returned, "for each permanent returned to its owner's hand this way" of what
    /// `return_to_hand` did, which leaves out one that arrived in no hand; `sacrifice` and `destroy_all` return them already
    /// (`LeftBattlefield`). Read from the event history, which recorded each move.
    fn permanents_left(&self, moved: &[ObjectId]) -> Vec<ObjectId> {
        let log = self.events();
        let mut left = Vec::new();
        for &arrived in moved {
            let from = log.iter().rev().find_map(|r| match r.event {
                Event::ZoneChange { old, new, from, part, .. } if new == arrived => Some((part || from.is(ZoneKind::Battlefield)).then_some(old)),
                _ => None,
            });
            if let Some(Some(permanent)) = from
                && !left.contains(&permanent)
            {
                left.push(permanent);
            }
        }
        left
    }

    /// `found_after_move` of every object `left` became (`became_all`): each still where its move put it (CR 400.7e, 731.3c).
    /// "Return it to the battlefield" from a "when this dies" ability returns each card of a merged permanent that died, and
    /// the same is done to each (CR 731.3c).
    fn found_all_after_move(&self, left: ObjectId) -> Vec<ObjectId> {
        self.became_all(left).into_iter().filter(|&new| self.obj(new).became.is_none() && !self.obj(new).zone.is(ZoneKind::Gone)).collect()
    }

    /// What an Aura or Equipment is attached to, if both are still the permanents they were and on the battlefield: one
    /// that has left is attached to nothing (CR 400.7), though its old row still names what it was on.
    fn attached_to(&self, id: ObjectId) -> Option<ObjectId> {
        let o = self.obj(id);
        if o.became.is_some() || !o.zone.is(ZoneKind::Battlefield) {
            return None;
        }
        let host = o.attached_to?;
        let h = self.obj(host);
        (h.became.is_none() && h.zone.is(ZoneKind::Battlefield)).then_some(host)
    }

    /// Whether a battlefield source is enchanted now, or was when it last left or phased out (CR 303.4b,
    /// 608.2h, 113.7a). This does not capture enchantment of objects in other zones. Wall of Putrid Flesh asks
    /// this of a departed damage source; Rayne, Academy Chancellor asks it of her source when her triggered ability
    /// resolves. This does not change `attached_to`'s current-only contract.
    fn battlefield_source_is_enchanted(&self, source: ObjectId) -> bool {
        let s = self.state();
        if source.index() >= s.objects.len() { return false; }
        if let Some(known) = s.last_known(source).or_else(|| s.phased_last_known(source)) {
            known.enchanted
        } else {
            s.obj(source).zone.is(ZoneKind::Battlefield)
                && s.battlefield().iter().any(|&a| self.obj(a).attached_to == Some(source)
                    && self.chars(a).has_subtype(Subtype::Aura))
        }
    }

    /// Whether a creature was declared as an attacker this turn (CR 508.1): still attacking or not, but still the
    /// object that attacked.
    fn attacked_this_turn(&self, id: ObjectId) -> bool {
        self.obj(id).became.is_none() && self.history().attacked_this_turn(id)
    }

    /// Whether an attacking creature is attacking (CR 506.3): declared as an attacker, or put onto the battlefield
    /// attacking (CR 508.4), and not removed from combat since.
    fn is_attacking(&self, id: ObjectId) -> bool {
        self.state().attackers.iter().any(|a| a.id == id)
    }

    /// Whether a creature is blocking (CR 509.1g), even after all creatures it blocked have left combat.
    fn is_blocking(&self, id: ObjectId) -> bool {
        self.state().blockers.contains(&id)
    }

    /// The exact creatures `source` is blocking (CR 509.1g), or was blocking as it last existed on the battlefield
    /// if it has left or phased out (CR 608.2b,h, 113.7a). Tinder Wall's source can be sacrificed while paying its cost;
    /// Ydwen Efreet's source can leave before its trigger resolves. This is source information, not a historical union
    /// of everything it blocked this combat. A live source removed from combat returns an empty list. Referenced creatures
    /// retain their original incarnation IDs, even if they have since left; rules actions and target legality decide
    /// whether they can still be affected. `is_blocking` continues to ask current status only.
    fn creatures_blocked_by(&self, source: ObjectId) -> Vec<ObjectId> {
        let s = self.state();
        if source.index() >= s.objects.len() { return Vec::new(); }
        if let Some(known) = s.last_known(source).or_else(|| s.phased_last_known(source)) {
            crate::history::note_read();
            s.members(known.blocked_creatures).to_vec()
        } else {
            s.blocks.iter().filter(|b| b.blocker == source).map(|b| b.attacker).collect()
        }
    }

    /// The exact creatures blocking `source` (CR 509.1h), using its last-known battlefield relationships after it
    /// leaves or phases out (CR 608.2h). Abu Ja'far's death ability needs this half of the same relationship that Tinder
    /// Wall and Ydwen Efreet ask in the other direction. Current status and stale referenced creatures follow the same
    /// contract as `creatures_blocked_by`; an earlier combat removal is never revived by a subsequent zone change.
    fn creatures_blocking(&self, source: ObjectId) -> Vec<ObjectId> {
        let s = self.state();
        if source.index() >= s.objects.len() { return Vec::new(); }
        if let Some(known) = s.last_known(source).or_else(|| s.phased_last_known(source)) {
            crate::history::note_read();
            s.members(known.blocking_creatures).to_vec()
        } else {
            s.blocks.iter().filter(|b| b.attacker == source).map(|b| b.blocker).collect()
        }
    }

    /// Whether a creature `attacking` controls can be attacking `defender` as it is put onto the battlefield attacking or
    /// stated to be attacking (CR 508.4, 508.4a, 506.3c): a defending player still in the game, a planeswalker a defending
    /// player controls, or a battle a defending player protects (CR 310.9b: a Siege its own controller may attack). The
    /// defending players are the attacking player's opponents still in the game (CR 506.2, 800.4a, 802.1). Restrictions on
    /// declaring attackers - "can't be attacked" among them - don't apply (CR 508.4c). The core asks it as such a creature
    /// arrives; a card asks `enter_attacking_targets`.
    fn could_enter_attacking(&self, attacking: PlayerId, defender: Target) -> bool {
        let s = self.state();
        let defending = |p: PlayerId| s.opponents(attacking).any(|o| o == p);
        match defender {
            Target::Player(p) => defending(p),
            Target::Object(id) => {
                let o = self.obj(id);
                if o.became.is_some() || !o.zone.is(ZoneKind::Battlefield) {
                    return false;
                }
                let chars = self.chars(id);
                (chars.is(CardType::Planeswalker) && defending(o.controller))
                    || (chars.is(CardType::Battle) && o.marks.protector.is_some_and(defending))
            }
            _ => false,
        }
    }

    /// Everything a creature `player` controls could attack as it enters attacking, or is stated to be attacking, with
    /// nothing named (CR 508.4): each defending player, then the planeswalkers and battles on the battlefield that
    /// `could_enter_attacking` allows. What its controller chooses among (`cantrip_mechanics::combat::choose_attack_target`,
    /// and the core's own arrivals a replacement makes attack).
    fn enter_attacking_targets(&self, player: PlayerId) -> Vec<Target> {
        let s = self.state();
        let mut out: Vec<Target> = s.opponents(player).map(Target::Player).collect();
        out.extend(s.battlefield().iter().copied().map(Target::Object).filter(|&t| self.could_enter_attacking(player, t)));
        out
    }

    /// The other creatures in the attacking band `source` is in (CR 702.22c): "all creatures banded with it" (Icatian
    /// Skirmishers, Camel). One that has left the battlefield or phased out is asked of its last-known information - the band
    /// it was in as it last existed there (CR 608.2h, 113.7a) - with the same contract as `creatures_blocked_by`: exact
    /// incarnations, which rules actions decide whether can still be affected. A live source in no band, or removed from
    /// combat (CR 702.22f), has none.
    fn creatures_banded_with(&self, source: ObjectId) -> Vec<ObjectId> {
        let s = self.state();
        if source.index() >= s.objects.len() { return Vec::new(); }
        if let Some(known) = s.last_known(source).or_else(|| s.phased_last_known(source)) {
            crate::history::note_read();
            return s.members(known.banded_creatures).to_vec();
        }
        let band = s.attackers.iter().find(|a| a.id == source).map_or(0, |a| a.band);
        if band == 0 { return Vec::new(); }
        s.attackers.iter().filter(|a| a.band == band && a.id != source).map(|a| a.id).collect()
    }

    /// Whether a creature that has left the battlefield was attacking as it last was there (CR 506.3, 603.10a), from its
    /// last-known information: combat forgets it the moment it leaves (CR 506.4), so `is_attacking` no longer says.
    fn was_attacking(&self, id: ObjectId) -> bool {
        self.state().last_known(id).is_some_and(|row| row.attacking)
    }

    /// What a creature that has left the battlefield was attacking as it last was there (CR 506.4c, 608.2h), from its
    /// last-known information: the player, planeswalker or battle, or `Target::None` if it was attacking nothing (what it
    /// attacked had been removed from combat before it left) or was not attacking - as for one that has not left. Like the
    /// other combat relationships of a last-known row, a read of the past (`history::note_read`). Mangara, the Diplomat's
    /// "the player or planeswalker they were attacking before they left" (its ruling of 2020-06-23).
    fn attacked_as_it_left(&self, id: ObjectId) -> Target {
        match self.state().last_known(id) {
            Some(row) => {
                crate::history::note_read();
                row.attacked
            }
            None => Target::None,
        }
    }

    /// Whether a creature that has left the battlefield was suspected as it last was there (CR 701.60b, 608.2h), from its
    /// last-known information: the designation ended with the object, so `is_suspected` no longer says.
    fn was_suspected(&self, id: ObjectId) -> bool {
        self.state().last_known(id).is_some_and(|row| row.suspected)
    }

    /// Whether an attacking creature has been blocked (CR 509.1h): it stays blocked when its blockers leave.
    fn is_blocked(&self, id: ObjectId) -> bool {
        self.state().attackers.iter().any(|a| a.id == id && a.blocked)
    }

    /// Whether a permanent is saddled (CR 702.171b): it was this turn. One that has left the battlefield is as it last
    /// was there (CR 608.2h).
    fn is_saddled(&self, id: ObjectId) -> bool {
        let o = self.obj(id);
        let here = o.zone.is(ZoneKind::Battlefield) && o.became.is_none();
        o.marks.saddled_turn == self.state().turn.number && (here || self.state().last_known(id).is_some())
    }

    /// Whether a permanent is solved (CR 720.3b): the designation it was given when it became solved, kept until it leaves
    /// the battlefield. One that has left is as it last was there (CR 608.2h); the new object it became is not solved.
    fn is_solved(&self, id: ObjectId) -> bool {
        self.obj(id).marks.solved
    }

    /// Whether `id` is a Ring-bearer (CR 701.54b) - its controller's, the only player whose it can be: a permanent on the
    /// battlefield with the designation. One that has left is not (CR 701.54e, 400.7), nor one phased out (CR 702.26b).
    /// "Protection from Ring-bearers" (Lord of the Nazgûl) asks this.
    fn is_ring_bearer(&self, id: ObjectId) -> bool {
        let o = self.obj(id);
        o.marks.ring_bearer && o.zone.is(ZoneKind::Battlefield) && o.became.is_none()
    }

    /// "Your Ring-bearer" (CR 701.54e): the creature on the battlefield under `player`'s control with the Ring-bearer
    /// designation, if they have one. "If you don't control a Ring-bearer" (Dúnedain Rangers) is its `None`.
    fn ring_bearer(&self, player: PlayerId) -> Option<ObjectId> {
        self.state().battlefield().iter().copied().find(|&id| self.obj(id).controller == player && self.is_ring_bearer(id))
    }

    /// The creature `id` is paired with (CR 702.95b), if it is paired: "the creature it's paired with". `None` is
    /// "unpaired" (CR 702.95b). A pair is broken the moment either creature changes controller, stops being a creature or
    /// leaves the battlefield (CR 702.95e), or phases out (CR 702.26f), so this is never a creature that has gone. Made only
    /// by `Game::pair`, as a soulbond ability resolves (`cantrip_mechanics::soulbond`).
    fn paired_with(&self, id: ObjectId) -> Option<ObjectId> {
        self.state().paired_with(id)
    }

    /// Whether a permanent is suspected (CR 701.60b): the designation lasts until it leaves the battlefield.
    fn is_suspected(&self, id: ObjectId) -> bool {
        self.state().effects.iter().any(|e| e.affected == id && e.kind == EffectKind::Suspected)
    }

    /// Whether `target` could be chosen by `asker` for a spell or ability: hexproof and protection (CR 702.11,
    /// 702.16b). The slot's own filter is the card's; this is the rules'.
    fn can_target(&self, asker: &Asker, target: Target) -> bool;

    /// Whether the attachment's current characteristics allow `host` as an object host (CR 701.3b,
    /// 702.5, 702.16c-d), without targeting: hexproof is irrelevant, protection and every enchant
    /// ability still apply. This judges the host, not movement, timing or a choice's "another" clause.
    /// Crown of the Ages and Aura Graft use this before offering destinations.
    fn can_attach_to(&self, attachment: ObjectId, host: ObjectId) -> bool;

    /// Whether a static ability of a permanent says `host` can't be enchanted by the Aura `aura` (CR 303.4: "can't be
    /// enchanted by other Auras", "can't be enchanted"), as the layers leave that permanent's abilities: as the Aura would
    /// become attached to it (`attaching`), or as it is attached, which a rule that "doesn't remove Auras already attached"
    /// does not forbid (`TargetingRuleKind::NoNewAuras`).
    fn enchanting_forbidden(&self, host: ObjectId, aura: ObjectId, attaching: bool) -> bool;

    /// The object whose effect gave `asker`'s source the ability `asker` asks as (CR 113.2c, 613.1f, 607.5; `Asker::by`), as
    /// the layers have it now: the Equipment or Aura whose static ability gives it, or the source of the resolved spell or
    /// ability that granted it. What a granted ability that names the object giving it reads for that name - each of two
    /// Sunfire Torches (or Spare Daggers, or Dire Blunderbusses) on one creature gives an attack ability naming itself. None for
    /// an ability of the source's own text, or one it no longer has.
    fn ability_giver(&self, asker: &Asker) -> Option<ObjectId>;

    /// Whether untapping this permanent is a payable action (CR 118.3, 701.26b): it is live, tapped and on the
    /// battlefield, and no rule prohibits it from becoming untapped (CR 101.2). A stun counter does not make the cost
    /// unpayable: removing one replaces the untap and still pays it (CR 118.11, 122.1d). Restrictions on the untap step
    /// alone do not prohibit untapping as a cost. Soldevi Golem and Pili-Pala's untap costs use this authority.
    fn can_untap(&self, permanent: ObjectId) -> bool;

    /// Every player goading `creature` (CR 701.15a), in seat order, each once (CR 701.15d): the goader of a resolved goad
    /// effect and, for a static ability that says the creature is goaded ("All Tribbles ... are goaded"), the controller of
    /// its source (CR 701.15b), whatever text the source has it from (CR 707.2, 613.2a) and while it has its abilities (CR
    /// 613.1f). A goaded creature attacks each combat if able and attacks a player other than each of them if able.
    fn goaders(&self, creature: ObjectId) -> Vec<PlayerId>;

    /// Whether `card` has, where it is, an ability given to it that is a way to cast it. A permanent or an emblem gives it to a
    /// card (CR 113.6, 604.1): "each nonland card in your graveyard has escape" (Underworld Breach), flashback (Iroh, Grand
    /// Lotus; Lier, Disciple of the Drowned), mayhem (Norman Osborn), warp, sneak, beam me up - while the card has it there,
    /// whether or not it may be used now (`GrantedWay::condition`). A permission to cast it ("you may cast ... from your
    /// graveyard", Lurrus of the Dream-Den) is the permanent's ability, not the card's, and is no such ability.
    ///
    /// A spell has the one it was cast by, and no other its card had (CR 400.7g, `EffectKind::GivenWay`) - not the permanent it
    /// becomes (CR 400.7b), nor a copy of it (CR 707.2) - and an alternative cost a permanent gives spells as an ability of
    /// theirs, whatever it was cast for (CR 113.6d: Amazing Spider-Man's web-slinging). A card a player is asked whether they
    /// could cast is judged as the spell that cast would make.
    ///
    /// What "with no abilities" asks besides the card's own text (`targets::has_no_abilities`).
    fn has_granted_way(&self, card: ObjectId) -> bool;
}

/// Changing the game.
/// Why a plain move together moves objects (`Game::move_together`), for the triggers that read it (`ZoneReason`): only the
/// reasons no verb of its own carries out. Sacrificing, destroying, discarding, drawing and milling each have theirs, which
/// apply what the rules ask of them (who sacrifices and what they control, CR 701.21a; regeneration and indestructible, CR
/// 701.19); a move can't be made for those reasons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveReason {
    /// "Put ... into", "return ... to": a move no keyword action names.
    Other,
    /// "Exile" a set of objects at once (CR 701.13a).
    Exile,
    /// The cards a search found (CR 701.23), put where it says.
    Search,
}

impl From<MoveReason> for ZoneReason {
    fn from(reason: MoveReason) -> ZoneReason {
        match reason {
            MoveReason::Other => ZoneReason::Other,
            MoveReason::Exile => ZoneReason::Exile,
            MoveReason::Search => ZoneReason::Search,
        }
    }
}


pub trait Game: Query {
    /// Asks `player` a question. The first time, the effect stops here (`Err(Suspend)`); once answered, the effect
    /// runs again from its start and this returns the answer.
    fn ask(&mut self, player: PlayerId, kind: RequestKind) -> Result<Answer, Suspend>;

    /// For an effect written as explicit stages: the stage it is at, and the answer that brought it there.
    fn stage(&self) -> u16;
    fn staged_answer(&self) -> Option<Answer>;
    fn scratch(&self) -> [u32; 4];
    fn set_scratch(&mut self, scratch: [u32; 4]);
    /// Asks, and continues at `next` once answered, without running the stages before it again.
    fn ask_then(&mut self, next: u16, player: PlayerId, kind: RequestKind) -> Suspend;
    /// Whether `player` is still in the game at this point of the resolution: false once they have left (CR 800.4a)
    /// (`cantrip_mechanics::players::reached`). A concession is made at the question it was made at, not here; one made as
    /// the step that reached them asks them leaves the question unasked, by them or anyone else.
    fn still_in_game(&mut self, player: PlayerId) -> bool;
    /// Runs `steps`: with `announced`, the choices of several players asked in turn by one instruction before what they chose
    /// is done together (CR 101.4), each choice told to every player the moment it is made, so a later player chooses
    /// knowing the earlier ones (CR 101.4b; `Event::Chose`): the objects and players chosen (a card in a hidden zone only as a
    /// card, CR 101.4a), a card's labelled option, a number, a "you may" (but one about a card in a hidden zone), a payment
    /// made or declined. Without `announced`, nothing asked inside is told: a question among them whose answer would say what
    /// a hidden card is (`cantrip_mechanics::players::unannounced`). Nothing is told outside it: one player's choice as their
    /// own spell or ability resolves shows in what it does, and a choice made in secret ("each player secretly chooses a
    /// number") is simply not asked inside it. Shared mechanics enter it (`cantrip_mechanics::players::each_in_turn`).
    fn choosing_in_turn(&mut self, announced: bool, steps: &mut dyn FnMut(&mut dyn Game) -> Result<(), Suspend>) -> Result<(), Suspend>;

    fn draw(&mut self, player: PlayerId, count: u32);
    /// Draw cards, returning only the original draws for their follow-up actions (CR 121.6c), as on Sindbad and
    /// Fa'adiyah Seer. Cards drawn by a replacement are excluded, even if the replacement draws the same number.
    /// Each returned identity is the incarnation the draw put into its destination, in draw order. An instruction-level
    /// replacement of the draw count excludes its whole replacement instruction; ordinary draw events still happen.
    fn draw_with_receipt(&mut self, player: PlayerId, count: u32) -> Vec<ObjectId>;
    /// Applies the replacement effects of `creature` conniving N (CR 701.50): "instead you draw a card, then that creature
    /// connives" (Leader, Super-Genius) draws the card, once for each such effect (CR 614.5); the connive itself is the
    /// caller's (`cantrip_mechanics::connive_n`).
    fn would_connive(&mut self, creature: ObjectId, count: u32);
    /// Applies the replacement effects of `creature` exploring (CR 701.44): "instead you scry 1, then that creature
    /// explores" (Twists and Turns) scries, once for each such effect (CR 614.5); the explore itself is the caller's
    /// (`cantrip_mechanics::explore`).
    fn would_explore(&mut self, creature: ObjectId);
    fn discard(&mut self, card: ObjectId);
    /// `player` cycles `card` (CR 702.29c): discards it to pay a cycling ability's cost, the discard and `Event::Cycled` one
    /// batch (`cantrip_mechanics::cycling`).
    fn cycle(&mut self, player: PlayerId, card: ObjectId);
    /// Discards cards at once (CR 701.9): one event for what watches "one or more" discards.
    ///
    /// A card its owner can't be made to discard by this spell or ability stays (CR 101.2), and madness applies
    /// (CR 702.35a). The new objects, in order, of the cards that were discarded.
    fn discard_together(&mut self, cards: &[ObjectId]) -> Vec<ObjectId>;
    /// `discard_together`, where the cards among them in `paying` are discarded to pay a cost that specifies a
    /// characteristic of them (CR 118.12): "discard two cards unless you discard a creature card", "you may discard a land
    /// card instead". Those can't be put into a hidden zone unrevealed (CR 701.9c): no replacement that would is offered
    /// for them (`ZoneChange::pays_characteristic`).
    fn discard_paying(&mut self, cards: &[ObjectId], paying: &[ObjectId]) -> Vec<ObjectId>;
    /// `discard_together` for cards the same instruction revealed ("target opponent reveals their hand. You choose a card
    /// from it. That player discards that card", CR 701.20a): each moves revealed, so a replacement that puts it into a hand
    /// or a library puts it there seen by all, not undefined (CR 603.10a, 701.9c).
    fn discard_revealed(&mut self, cards: &[ObjectId]) -> Vec<ObjectId>;
    /// `player` discards their hand (CR 701.9): every card in it, at once, through `discard_together`. The new objects.
    fn discard_hand(&mut self, player: PlayerId) -> Vec<ObjectId> {
        let hand = self.state().zone(Zone::hand(player)).to_vec();
        self.discard_together(&hand)
    }
    /// Mills `count` cards (CR 701.17): the top cards of the library together. The new objects, in order, of the cards
    /// that were put into a graveyard or, by a replacement effect, into exile instead (CR 701.17c): the cards "from among
    /// them" an effect looks at.
    fn mill(&mut self, player: PlayerId, count: u32) -> Vec<ObjectId>;
    /// Mills as `mill` does, returning the cards and the number the instruction became once replacement effects changed it
    /// (CR 614.1a): "mill N cards. When you do" asks whether the instruction as replaced was carried out in full.
    fn mill_result(&mut self, player: PlayerId, count: u32) -> MillResult;
    /// Several players mill at once (CR 701.17, 101.4): "each player mills", "any number of target players each mill".
    /// Each pair is a player and how many they mill, worked out before any card moves; every card moves in one
    /// simultaneous zone change, one event, so "whenever one or more cards are milled" triggers once (CR 603.2c). The new
    /// objects, as `mill` returns them, player by player.
    fn mill_together(&mut self, mills: &[(PlayerId, u32)]) -> Vec<ObjectId>;
    /// Deals damage (CR 120.3) from `source` to `target`: marked on a creature, removed as loyalty from a planeswalker,
    /// lost as life by a player, each after prevention and replacement. How much was dealt, which is none when the damage
    /// was prevented or the target is gone. Original damage split among recipients
    /// by a redirection is totalled; damage introduced by an additional component is not, even if its source is the same.
    fn damage(&mut self, source: ObjectId, target: Target, amount: u32) -> u32;
    /// Deals damage as `damage` does, returning its actual recipient, amount and excess (CR 120.10), or none if no
    /// damage was dealt. Violent Echoes reads the excess after dealing damage; damage triggers such as Toralf's and
    /// Aegar's can read the same rules information from `Event::Damage::recipient_excess`.
    /// If replacement splits the original damage, this reports its first actual
    /// component; `damage` totals the original components and history records each.
    fn damage_result(&mut self, source: ObjectId, target: Target, amount: u32) -> Option<DamageResult>;
    /// Deals damage to several recipients at once (CR 120.2, 603.2c): "N damage to each creature and each opponent" is one
    /// event, so "whenever this deals damage" triggers once. Each entry is a source, a recipient and an amount; an effect
    /// that heals the damage already marked does not heal what the event itself dealt. How much each was dealt, in order.
    fn damage_together(&mut self, damage: &[(ObjectId, Target, u32)]) -> Vec<u32>;
    /// "[source] deals `amount` damage to [target]. Prevent `prevent` of that damage" (CR 608.2c, 615.1, 615.7): the later
    /// sentence modifies the damage the earlier one deals, so the two are one instruction. The prevention effect - the
    /// definition `card` lists `index`th in its `granted_preventions`, of damage whose source is `source`
    /// (`cantrip_mechanics::prevention::DAMAGE_DEALT_BY`) - is a shield of `prevent` that applies to that one damage event
    /// alone, wherever replacement effects send it: the affected player orders it with the event's other replacement and
    /// prevention effects (CR 616.1), it prevents none of damage that can't be prevented (CR 615.12), and what it has not
    /// used up is gone once the event has been dealt, so it never prevents later damage - which an effect a card makes with
    /// `add_effect` cannot do, since no duration ends with one damage event. It applies though `source` has left its zone
    /// and deals the damage as it last existed. A shield of 0 is no effect at all. How much was dealt, as `damage` says. Errant Minion and Power Leak print it.
    fn damage_preventing(&mut self, source: ObjectId, target: Target, amount: u32, prevent: u32, card: CardId, index: u8) -> u32;
    /// Removes all damage marked on `permanent` (CR 701.69a). A permanent with no marked damage is unchanged.
    fn heal(&mut self, permanent: ObjectId);
    /// Destroys permanents at once (CR 701.8a, 101.4, 603.10a): a leaves-the-battlefield ability sees all of them leave. An
    /// indestructible one stays (CR 702.12b); a regeneration shield replaces its destruction (CR 701.19a); the rest go to
    /// their owners' graveyards. Something that is no longer the object it was is not destroyed (CR 400.7). The new objects,
    /// of what was destroyed, and the permanents that were (`LeftBattlefield`: "for each permanent destroyed this way" counts
    /// a merged permanent once, CR 731.2).
    fn destroy_all(&mut self, permanents: &[ObjectId]) -> LeftBattlefield;
    /// `destroy_all` for permanents that "can't be regenerated" (CR 701.19c): a regeneration shield does not save them.
    fn destroy_all_no_regen(&mut self, permanents: &[ObjectId]) -> LeftBattlefield;
    /// Destroys a permanent (CR 701.8a): the one-object case of `destroy_all`.
    fn destroy(&mut self, permanent: ObjectId) {
        self.destroy_all(&[permanent]);
    }
    /// Destroys a permanent that "can't be regenerated" (CR 701.19c): the one-object case of `destroy_all_no_regen`.
    fn destroy_no_regen(&mut self, permanent: ObjectId) {
        self.destroy_all_no_regen(&[permanent]);
    }
    /// `player` sacrifices permanents (CR 701.21a), together, in the order given. One `player` doesn't control ("a player
    /// can't sacrifice ... a permanent they don't control"), one that can't be sacrificed, or any when an opponent's spell or
    /// ability can't make `player` sacrifice, stays (CR 101.2, `can_sacrifice`). The player is the one the text names: "you"
    /// (the spell's or ability's controller, a delayed ability's included, CR 603.7d-e), "target player", or for "its
    /// controller sacrifices it" that permanent's controller as it resolves. The permanents sacrificed and the new objects
    /// they became (`LeftBattlefield`): "if you do" asks whether it is empty, and "for each creature sacrificed this way",
    /// "that many" count the permanents, a merged one once however many cards it became (CR 731.2, 731.3c).
    fn sacrifice(&mut self, player: PlayerId, permanents: &[ObjectId]) -> LeftBattlefield;
    /// Sacrifices as the entering object's own replacement directs (CR 614.1c, 701.21a). The actual
    /// sacrificed permanents are associated with this entry and its linked text in history; the result has the
    /// same semantics as `sacrifice`. Wood Elemental and Dracoplasm ask what was sacrificed as they entered.
    fn sacrifice_as_enters(&mut self, entering: &Entering, player: PlayerId, permanents: &[ObjectId]) -> LeftBattlefield;
    /// Several players sacrifice at once (CR 701.21a, 101.4): "each player sacrifices", each pair who sacrifices and what,
    /// each judged as `sacrifice` judges it. What was sacrificed, as `sacrifice` returns it.
    fn sacrifice_each(&mut self, sacrifices: &[(PlayerId, ObjectId)]) -> LeftBattlefield;
    /// Whether `player` could sacrifice this permanent now, as `sacrifice` would (CR 701.21a, 101.2): it is on the
    /// battlefield and `player` controls it, nothing says it can't be sacrificed (`Keyword::CantBeSacrificed`,
    /// `EffectKind::CantBeSacrificed`, `CardDef::sacrifice_bans`), and the resolving spell or ability may cause `player` to
    /// sacrifice (`may_cause`). A choice of what to sacrifice asked with `Purpose::Sacrifice` already offers the chooser
    /// only these; an effect that takes what it sacrifices without asking, offers "you may sacrifice it" (CR 608.2d: not
    /// offered when it is impossible), offers a sacrifice as one option among others, or as a cost to pay "unless", asks it
    /// (CR 118.3).
    fn can_sacrifice(&self, player: PlayerId, permanent: ObjectId) -> bool;
    /// Whether `player` could get `kind` counters now (CR 122.1, 101.2): no static ability says they can't (Melira,
    /// Sylvok Outcast's "you can't get poison counters"). A cost of getting counters (ward) is paid only when this holds
    /// (CR 118.3).
    fn can_get_counters(&self, player: PlayerId, kind: PlayerCounter) -> bool;
    /// Whether `attach` would attach `attachment` to `host` now (CR 701.3a-b): both on the battlefield, it not already
    /// attached there, and the host one it could legally be attached to - an Equipment a creature without protection from
    /// it (CR 301.5c, 702.16c-d), an Aura what its enchant ability allows (CR 702.5a). Judged without targeting. A choice of
    /// what to attach to offers only these: "it can't try to attach to a creature it can't legally be attached to".
    fn can_attach(&self, attachment: ObjectId, host: ObjectId) -> bool;
    /// Returns objects to their owners' hands at once (CR 400.3, 101.4): from the battlefield, a graveyard, exile or
    /// anywhere else, whoever controls them. A token that leaves the battlefield ceases to exist (CR 111.7, 704.5d). Something
    /// that is no longer the object it was is not returned (CR 400.7). The new objects, in order, of those that arrived in a
    /// hand: one a replacement sent elsewhere - a commander its owner puts into the command zone instead (CR 903.9b), a
    /// permanent exiled if it would leave the battlefield - was never put there (CR 614.6). So the answer is what a text that
    /// names the hand counts ("returned to your hand this way"). "That many" and a "returned this way" that names no zone
    /// count each object moved, wherever it ended up: `cantrip_mechanics::effects::moved_this_way`. The answer is not paired
    /// with `objects` by position (the new object of one of them is `became`), and it does not say whether "if you do" holds
    /// after "you may return ...", which asks only whether the player chose to, or began to, whatever then happened (CR
    /// 118.12).
    fn return_to_hand(&mut self, objects: &[ObjectId]) -> Vec<ObjectId>;
    /// `return_to_hand` for the instruction that reveals the cards it puts there: "reveal it and put it into your hand",
    /// "reveal the top card ... if it's a land, put it into your hand" (CR 701.20a). The reveal lasts through that
    /// instruction, so each card is one all players can see as it moves (CR 603.10a); it is shown with `reveal` first. A
    /// later instruction that is not about the revealed card (a draw) moves it with `return_to_hand` or its own verb.
    fn return_to_hand_revealed(&mut self, cards: &[ObjectId]) -> Vec<ObjectId>;
    /// Puts cards their owners have outside the game (`Query::outside_the_game`) into their owners' hands, bringing them
    /// into the game (CR 400.11b): each is a new object from then on. One no longer outside the game is not moved. The new
    /// objects, in order, of those that arrived in a hand, as `return_to_hand` returns them.
    fn bring_into_hand(&mut self, cards: &[ObjectId]) -> Vec<ObjectId>;
    /// `bring_into_hand` for the instruction that reveals the cards it brings in ("reveal two cards you own from outside
    /// the game ... put that card into your hand", CR 701.20a): each is a card all players can see as it moves (CR 603.10a).
    fn bring_into_hand_revealed(&mut self, cards: &[ObjectId]) -> Vec<ObjectId>;
    /// Puts objects into their owners' libraries (CR 401.4, 400.3) at once, in `place`. The new objects, in order, of those
    /// that arrived in a library: a replacement may have sent one elsewhere (a commander to the command zone, CR 903.9b), and
    /// it is not arranged and was never put there (CR 614.6). What "shuffled into your library this way" counts, not what
    /// "that many" does; not paired with `objects` by position, nor an answer to "if you do", as `return_to_hand` says.
    fn put_into_library(&mut self, objects: &[ObjectId], place: LibraryPlace) -> Vec<ObjectId>;
    /// Exiles objects at once (CR 406.2, 101.4), each to its owner's exile zone. Something that is no longer the object it
    /// was is not exiled (CR 400.7). The new objects, in order, of what was exiled.
    fn exile_all(&mut self, objects: &[ObjectId]) -> Vec<ObjectId>;
    /// Puts objects into their owners' graveyards at once (CR 400.3, 101.4), in the order given unless their owner arranges
    /// them (CR 404.3, asked by the core as they arrive when the order can matter), from wherever they are but
    /// the battlefield (a permanent among them is not moved): "put the rest into your graveyard" is no discard, no mill and no
    /// destruction. Something that is no longer the object it was is not moved (CR 400.7). The new objects, in order. Malevolent Rumble and Satyr Wayfinder
    /// put what they did not take there.
    fn put_into_graveyard(&mut self, objects: &[ObjectId]) -> Vec<ObjectId>;
    /// Moves an object to a zone (top of a library), returning the new object it becomes. Not for the battlefield:
    /// entering it is `put_onto_battlefield`, which applies entering replacements. Something that is no longer the object
    /// it was - it changed zones or ceased to exist - is not moved (CR 400.7), nor is a phased-out permanent (CR 702.26b):
    /// then `object` itself is returned, still naming the zone it was last in: an "if you do" that reads only the answer's
    /// zone is right only while that zone cannot be where it was sent (Creeping Chill's, from a graveyard to exile). Every
    /// move verb of this trait skips an object that is no longer the object it was, so a card never guards a move by hand;
    /// all but `move_together` and `move_together_revealed` skip a phased-out permanent too.
    fn move_to(&mut self, object: ObjectId, to: Zone) -> ObjectId;
    /// Moves several objects at once (CR 603.10a: a leaves-the-battlefield ability sees all of them leave), for a
    /// reason triggers can read (`MoveReason`: none that a verb of its own carries out, so a sacrifice is `sacrifice` or
    /// `sacrifice_each`, which name who sacrifices, CR 701.21a). Something that is no longer the object it was is not moved
    /// (CR 400.7). A phased-out permanent still is, which CR 702.26b forbids: a card moving permanents uses a named verb
    /// (`exile_all`, `return_to_hand`, ...), which skips it. The new objects, in order, of what moved.
    fn move_together(&mut self, moves: &[(ObjectId, Zone)], reason: MoveReason) -> Vec<ObjectId>;
    /// `move_together` for the instruction that reveals the cards it moves ("reveal it, put it into your hand", "put the
    /// cards revealed this way into your hand and the rest into your graveyard", CR 701.20a): each is a card all players can
    /// see as it moves (CR 603.10a), as `return_to_hand_revealed` says.
    fn move_together_revealed(&mut self, moves: &[(ObjectId, Zone)], reason: MoveReason) -> Vec<ObjectId>;
    /// Puts an object onto the battlefield under `controller` (CR 110.2a), its entering replacements applied.
    fn put_onto_battlefield(&mut self, object: ObjectId, controller: PlayerId, tapped: bool) -> Result<ObjectId, Suspend>;
    /// A player explicitly instructed to put a permanent onto the battlefield (CR 110.2a, 608.2c). `by` performs the
    /// action; `controller` is who it enters under, and replacement effects may change the latter independently.
    fn put_onto_battlefield_by(&mut self, object: ObjectId, controller: PlayerId, tapped: bool, by: PlayerId) -> Result<ObjectId, Suspend>;
    /// Players explicitly instructed to put permanents onto the battlefield simultaneously (CR 101.4, 110.2a).
    /// Each row is (object, entering controller, tapped, player putting it there); the counters apply to all arrivals.
    /// Different actors share one simultaneous move. Show and Tell and shared search/put recipes use this authority.
    fn put_all_onto_battlefield_by(&mut self, objects: &[(ObjectId, PlayerId, bool, PlayerId)], counters: &[(CounterKind, i32)]) -> Result<Vec<ObjectId>, Suspend>;
    /// `put_all_onto_battlefield_by` and `return_to_hand` as one instruction, every object moving at once (CR 101.4, 608.2c):
    /// "put one onto the battlefield tapped and the other into your hand", "you may put one of those cards onto the battlefield
    /// instead of putting it into your hand". One event, so what watches "one or more" cards leave a zone or enter one sees
    /// them once (CR 603.2c), each entering permanent's replacements are worked out as `put_all_onto_battlefield_by`'s are
    /// (CR 614.12), and the cards going to their owners' hands are moved for `reason`, by the instruction that reveals them
    /// if `revealed` (CR 701.20a, as `move_together_revealed`). The new objects, in order, of what moved. Back for Seconds;
    /// Troop of Ponies and Bloomvine Regent (`library::search_two_one_onto_battlefield_tapped_other_into_hand`).
    fn put_onto_battlefield_and_into_hand(
        &mut self,
        onto: &[(ObjectId, PlayerId, bool, PlayerId)],
        into_hand: &[ObjectId],
        reason: MoveReason,
        revealed: bool,
    ) -> Result<Vec<ObjectId>, Suspend>;
    /// `put_onto_battlefield`, the object entering with these counters as well (CR 122.6, 614.1c): persist's and undying's
    /// "return it with a counter on it". They are part of how it enters, so a replacement of counters applies (CR 614.1).
    fn put_onto_battlefield_with_counters(&mut self, object: ObjectId, controller: PlayerId, tapped: bool, counters: &[(CounterKind, i32)]) -> Result<ObjectId, Suspend>;
    /// `put_onto_battlefield`, the object entering with the counters `counters` gives it for what it is ("it enters with X
    /// additional +1/+1 counters on it if it's a creature", CR 614.1c): a replacement effect of the effect putting it there,
    /// applied among the others that modify how it enters, in the order its controller chooses (CR 616.1), and judged on it
    /// as it would exist on the battlefield as it applies (CR 614.12) - after the copy effect it enters with (CR 616.1c), so
    /// a Phyrexian Metamorph entering as a copy of an artifact is no creature, and an artifact March of the Machines makes a
    /// creature is one. Returns the new object.
    fn put_onto_battlefield_with_counters_if(&mut self, object: ObjectId, controller: PlayerId, tapped: bool, counters: CountersIf) -> Result<ObjectId, Suspend>;
    /// Whether a counter of `kind` can't be put on `object`, controlled by `controller`, right now (CR 122.6, 101.2): a static
    /// ability on the battlefield says so (Solemnity's "counters can't be put on creatures", Melira's -1/-1 counters). Asked
    /// of a permanent entering as its own replacement is applied, it is judged as it would exist on the battlefield
    /// (CR 614.12), which is how riot learns that the +1/+1 counter it chose can't be put on it (its ruling).
    fn counters_banned(&self, object: ObjectId, controller: PlayerId, kind: CounterKind) -> bool;
    /// Whether `player` can't draw `n` more cards right now (CR 121.2b, 121.3, 614.17): a static ability of a permanent with its
    /// abilities, or of an emblem, says so (`CardDef::cant_draw`), each rules text of a merged permanent included (CR
    /// 702.140e). With `n` of 1 it is about the card about to be drawn, which then is not drawn and which no replacement
    /// effect may replace (CR 614.17c, Spirit of the Labyrinth's ruling); with more, about an effect that offers the player
    /// the choice to draw that many, which they can't take (CR 121.2b: "you may draw two cards" under "can't draw more than
    /// one card each turn"), the same as a choice to draw one they can't (CR 121.3).
    fn cant_draw(&self, player: PlayerId, n: u32) -> bool;
    /// Puts an object onto the battlefield tapped and attacking `defender` (CR 508.4, 702.49a): attacking, but never
    /// declared as an attacker, so nothing that watches attackers being declared sees it. Outside combat it is just
    /// tapped. The object enters with `counters` as well (CR 122.6, 614.1c: Grim Reaper's finality counter), none for most.
    /// Returns the new object.
    fn put_onto_battlefield_attacking(&mut self, object: ObjectId, controller: PlayerId, defender: Target, counters: &[(CounterKind, i32)]) -> Result<ObjectId, Suspend>;
    /// `put_onto_battlefield_attacking` for several objects at once (CR 101.4), each tapped and attacking what it is paired
    /// with (`Target::None`: nothing to attack, it is only tapped): the cards of a merged permanent The Neutrinos return
    /// (CR 731.3c). The permanents that entered.
    fn put_all_onto_battlefield_attacking(&mut self, objects: &[(ObjectId, Target)], controller: PlayerId) -> Result<Vec<ObjectId>, Suspend>;
    /// Puts an object onto the battlefield and attaches an Aura already on the battlefield to it, which now
    /// enchants "the creature put onto the battlefield with this Aura" (Animate Dead, Necromancy). It enters tapped when
    /// `tapped` (CR 110.5b: Dance of the Dead's "put enchanted creature card onto the battlefield tapped"). Returns the new
    /// object; nothing is attached if the Aura has left or the object did not arrive.
    fn put_onto_battlefield_with_aura(&mut self, object: ObjectId, controller: PlayerId, aura: ObjectId, tapped: bool) -> Result<ObjectId, Suspend>;
    /// Puts an object onto the battlefield under `controller` attached to `host` (CR 303.4f, 303.4i, 301.5e): "return this card from
    /// your graveyard to the battlefield attached to target creature". The effect names what an Aura enchants, so its controller
    /// chooses nothing; an Aura `host` is not a legal object for (its enchant ability, protection from it) stays where it is
    /// (CR 303.4i), and an Equipment that could not equip it enters unattached (CR 301.5e). A card that is neither enters unattached
    /// (CR 303.4h). The permanent, or None if it did not enter. Eagle's Rescue and Gryff's Boon return themselves so; Dragon Breath,
    /// Dragon Fangs, Dragon Scales, Dragon Shadow and Dragon Wings return to the creature that entered.
    fn put_onto_battlefield_attached(&mut self, object: ObjectId, controller: PlayerId, host: ObjectId) -> Result<Option<ObjectId>, Suspend>;
    /// `put_onto_battlefield_attached` for several objects at once, each `(object, controller, host)`: they all enter together,
    /// one event (CR 101.4, 603.6a: a "one or more" ability sees them once), never one at a time. Each one's host is judged
    /// against the game as it is before any of them moves, so an Aura can't enchant another object entering with it, and what
    /// one does to another's host once they are there is for the state-based actions (CR 704.5m); an Aura whose host is not
    /// a legal object for it then stays where it is (CR 303.4i) while the others enter. Each one's entering replacements see
    /// it attached to its host (CR 614.12). For each object in order, the permanent, or None if it did not enter. Storm
    /// Herald's "return any number of Aura cards from your graveyard to the battlefield attached to creatures you control";
    /// Mantle of the Ancients, Cass, Hand of Vengeance, Unfinished Business and Bruna, Light of Alabaster return several so.
    fn put_all_onto_battlefield_attached(&mut self, objects: &[(ObjectId, PlayerId, ObjectId)]) -> Result<Vec<Option<ObjectId>>, Suspend>;
    /// Whether `object`, from wherever it is - an Aura card in a graveyard, a hand or a library - could be put onto the
    /// battlefield under `controller` attached to `host` now (`put_onto_battlefield_attached`, `put_all_onto_battlefield_attached`),
    /// by the one judgement those moves make: it can be put there at all, and as it would exist there (CR 614.12) it could be
    /// attached to `host` - an Aura an object its enchant abilities allow (CR 303.4f, 702.5a), without protection from it
    /// (CR 702.16c), not the Aura itself, and the Aura no creature (CR 303.4d); an Equipment a creature it could equip
    /// (CR 301.5e). Not targeting, so hexproof does not matter. Unlike `can_attach`, for an object not yet on the battlefield.
    /// An effect that has its player choose the Auras and their hosts offers only these (CR 303.4f; Storm Herald's ruling: an
    /// Aura that can't legally enchant a creature you control can't be returned): Storm Herald, Mantle of the Ancients,
    /// Nomad Mythmaker, Bruna, Light of Alabaster, Evershrike, Liberated Livestock, Auratouched Mage and Sovereigns of Lost
    /// Alara's "an Aura card that could enchant it".
    fn could_enter_attached(&mut self, object: ObjectId, controller: PlayerId, host: ObjectId) -> bool;
    /// Puts an object onto the battlefield under `controller` as the effect of `item` says it is (`EntersAs`, CR 614.12):
    /// it enters as that - an Enduring creature's card "is an enchantment" and never enters as a creature, so nothing that
    /// watches creatures enter sees it - and stays so for as long as it is that object (CR 611.2a, 400.7). As an Aura
    /// (`EntersAs::aura`) its controller chooses what it enchants as it enters, a legal object its enchant ability allows,
    /// without targeting (CR 303.4f); with none it stays where it is (CR 303.4g), and it is put into its owner's graveyard
    /// once what it enchants is no longer legal (CR 303.4c, 704.5m). The permanent, or None if it did not enter. Old-Growth
    /// Troll, Harold and Bob, First Numens and Bronzehide Lion return as Auras; Enduring Innocence, Curiosity and Courage
    /// as enchantments.
    fn put_onto_battlefield_as(&mut self, object: ObjectId, controller: PlayerId, item: &StackItem, what: &'static EntersAs) -> Result<Option<ObjectId>, Suspend>;
    /// `put_onto_battlefield_as` for several objects at once (CR 110.2a): they all enter together, one event, each under the
    /// player given and each as `what` says (CR 614.12), so what watches creatures enter does not see Supper for Spiders' Food
    /// artifacts, and what watches artifacts does. Each enters with `counters` as well (CR 122.6, 614.1c): Ghost Vacuum's Spirits, 1/1
    /// with a flying counter. The permanents that entered; one that could not stays where it is.
    fn put_all_onto_battlefield_becoming(&mut self, objects: &[(ObjectId, PlayerId)], item: &StackItem, what: &'static EntersAs, counters: &[(CounterKind, i32)]) -> Result<Vec<ObjectId>, Suspend>;
    /// Puts several objects onto the battlefield at once (CR 110.2a), each under the player given.
    fn put_all_onto_battlefield(&mut self, objects: &[(ObjectId, PlayerId)]) -> Result<Vec<ObjectId>, Suspend>;
    /// The same, each with whether it enters tapped: Winds of Abandon puts the basic lands it found onto the battlefield
    /// tapped, together.
    fn put_all_onto_battlefield_as(&mut self, objects: &[(ObjectId, PlayerId, bool)]) -> Result<Vec<ObjectId>, Suspend>;
    /// `put_all_onto_battlefield_as`, each entering with these counters as well (CR 122.6, 614.1c): Ghost Vacuum puts each
    /// creature card exiled with it onto the battlefield together, each with a flying counter.
    fn put_all_onto_battlefield_with_counters(&mut self, objects: &[(ObjectId, PlayerId, bool)], counters: &[(CounterKind, i32)]) -> Result<Vec<ObjectId>, Suspend>;
    /// `player` sacrifices permanents as cards are put onto the battlefield at the same moment (CR 101.4, 701.21a): Goblin
    /// Welder. What `player` can't sacrifice (`can_sacrifice`) stays.
    fn sacrifice_and_return(&mut self, player: PlayerId, sacrificed: &[ObjectId], returned: &[(ObjectId, PlayerId)]) -> Result<(), Suspend>;
    /// Puts an object onto the battlefield transformed, its back face up (CR 712.11a): "exile it, then return it to
    /// the battlefield transformed", or "tapped and transformed" with `tapped` (CR 110.5b). A card with no back face stays
    /// where it is (CR 712.11a).
    fn put_onto_battlefield_transformed(&mut self, object: ObjectId, controller: PlayerId, tapped: bool) -> Result<ObjectId, Suspend>;
    /// `put_onto_battlefield_transformed`, the object entering with these counters as well (CR 122.6, 614.1c): Esper Origins'
    /// "put it onto the battlefield transformed ... with a finality counter on it". They are part of how it enters, put by its
    /// controller (CR 122.6a), so a replacement of counters applies to them (CR 614.1). A card with no back face stays where it
    /// is (CR 712.11a).
    fn put_onto_battlefield_transformed_with_counters(&mut self, object: ObjectId, controller: PlayerId, tapped: bool, counters: &[(CounterKind, i32)]) -> Result<ObjectId, Suspend>;
    /// Meld (CR 701.42a): "meld them into [name]" - `first` and `second`, the two cards of a meld pair, put onto the battlefield
    /// under `controller`'s control as one permanent, the pair's combined back face (CR 713.1a, 713.5c). Two objects that
    /// can't be melded - a token, a copy of a card, two cards that are no pair - stay where they are (CR 701.42b-c). The
    /// melded permanent, if they melded.
    fn meld(&mut self, first: ObjectId, second: ObjectId, controller: PlayerId) -> Result<Option<ObjectId>, Suspend>;
    /// Transforms a permanent (CR 701.27a): the other face is up. It stays the same object (CR 712.15). Nothing if it is not
    /// a double-faced permanent on the battlefield (CR 701.27d). The face it turns over to applies its "as this transforms"
    /// ability as it does (CR 701.27i, `CardDef::as_transforms`), which may ask a question.
    fn transform(&mut self, permanent: ObjectId) -> Result<(), Suspend>;
    /// `transform` as the instruction of the spell or ability `item`, named explicitly: an ability of the permanent does
    /// nothing if the permanent has transformed since the ability was put on the stack, or since a delayed ability was
    /// created (CR 701.27g, `StackItem::since`).
    fn transform_by(&mut self, permanent: ObjectId, item: &StackItem) -> Result<(), Suspend>;
    /// Creates `count` tokens that are copies of a permanent (CR 707.2, 111.1), all at once, under `controller`.
    fn create_token_copies(&mut self, of: ObjectId, controller: PlayerId, count: u32) -> Result<Vec<ObjectId>, Suspend>;
    /// Creates `count` tokens that are copies of these copiable values (CR 707.2, 111.1), the exceptions the effect
    /// states (CR 707.9b) among them: eternalize's "except it's a black Zombie 4/4 with no mana cost".
    fn create_token_copies_of(&mut self, values: Copiable, controller: PlayerId, count: u32) -> Result<Vec<ObjectId>, Suspend>;
    /// Creates tokens that are copies of different copiable values as one instruction (CR 707.2, 111.1, 603.6a): all enter
    /// together, so each sees the others enter (CR 603.2c). Each is the values and who controls the token. Face Yourself's
    /// "for each creature target player controls, create a token that's a copy of that creature".
    fn create_token_copies_together(&mut self, copies: &[(Copiable, PlayerId)]) -> Result<Vec<ObjectId>, Suspend>;
    /// `create_token_copies_together`, each token entering tapped (CR 110.5b, 614.1c), not tapped afterwards: "for each of them,
    /// create a tapped token that's a copy of it" (Kambal, Profiteering Mayor).
    fn create_tapped_token_copies_together(&mut self, copies: &[(Copiable, PlayerId)]) -> Result<Vec<ObjectId>, Suspend>;
    /// `create_token_copies_of`, each token tapped when `tapped` ("a token that's a copy of ..., tapped" - myriad's, CR 702.116a):
    /// they all enter together, tapped as they enter, not tapped afterwards.
    fn create_token_copies_tapped(&mut self, values: Copiable, controller: PlayerId, count: u32, tapped: bool) -> Result<Vec<ObjectId>, Suspend>;
    /// "For each of them, you may reselect which player or permanent that creature is attacking" (CR 508.4, 508.5): an
    /// attacking creature attacks `defender` from now on - still attacking, still declared as the attacker it was, blocked or
    /// not as it was, and in its band (a band attacks one player, planeswalker or battle, CR 702.22d, so its other members move with it). Nothing if it is
    /// no longer attacking, or if `defender` is not something its controller could attack. Tuvok, Chief Tactical Officer.
    fn set_attack_target(&mut self, attacker: ObjectId, defender: Target);
    /// Makes an attacking creature blocked (CR 509.1h, 509.3c), without adding a blocking creature.
    /// Dazzling Beauty and Curtain of Light print this operation. A creature already blocked causes no new trigger.
    fn become_blocked(&mut self, attacker: ObjectId);
    /// Removes a permanent from combat (CR 506.4), leaving its attackers blocked even if their last blocker leaves.
    /// Disharmony, Imprison, Mijae Djinn and Ydwen Efreet print this operation.
    fn remove_from_combat(&mut self, permanent: ObjectId);
    /// Makes an attacking creature unblocked by an effect (CR 509.1h), rather than by declaring no blockers.
    /// This does not trigger "attacks and isn't blocked" (CR 509.3g). False Orders and Imprison use it.
    fn become_unblocked(&mut self, attacker: ObjectId);
    /// Changes blocking relationships as one instruction (CR 509.3). Remove the named creatures from combat first,
    /// end the specified (blocker, attacker) pairs, then establish the new pairs. Ending a pair alone preserves both
    /// the creature's blocking status and the attacker's blocked status. Banding expands new blocks automatically.
    /// Existing pairs retained by the change do not trigger again; removing a blocker from combat and reassigning it
    /// does. False Orders, Balduvian Warlord, General Jarkeld and Sorrow's Path use this authority.
    /// This carries out the effect, without declaring blockers or checking declaration restrictions, costs or requirements.
    /// A recipe with an explicit "could block" condition must check it separately before making the change.
    fn change_blocks(&mut self, remove_from_combat: &[ObjectId], ending: &[(ObjectId, ObjectId)], starting: &[(ObjectId, ObjectId)]);
    /// Whether a proposed reassignment obeys current blocking restrictions, including the capacities of the changed
    /// blockers and the group limits of the changed attackers. Unchanged unrelated relationships stay fixed facts;
    /// declaration-only untapped eligibility, costs and requirements are not imposed. General Jarkeld and Sorrow's Path
    /// explicitly ask this before changing their blocks. The query changes no state and asks no player a question.
    fn block_reassignment_allowed(&self, ending: &[(ObjectId, ObjectId)], starting: &[(ObjectId, ObjectId)]) -> bool;
    /// Creates token copies entering attacking (CR 508.4, 707.2), tapped only when `tapped`. If `defender` is absent,
    /// each token's controller chooses what it attacks as it enters. Attacking state is visible to ETB abilities.
    fn create_token_copies_attacking(&mut self, values: Copiable, controller: PlayerId, count: u32, tapped: bool, defender: Option<Target>) -> Result<Vec<ObjectId>, Suspend>;
    /// One token for each of `copies`, a copy of its values, all created together as one instruction (CR 101.4, 707.2,
    /// 603.2c), each entering attacking what its own entry names (CR 508.4), tapped only when `tapped`: "for each
    /// opponent, create a tapped token that's a copy of ... attacking that opponent" (Mardu Siegebreaker, a copy of each
    /// card it exiled for each opponent, CR 607.3; Shredder, Shadow Master; myriad). What the tokens a replacement makes
    /// attack is `EntersAttacking`'s.
    fn create_token_copies_attacking_each(&mut self, copies: &[(Copiable, EntersAttacking)], controller: PlayerId, tapped: bool) -> Result<Vec<ObjectId>, Suspend>;
    /// The player gets an emblem (CR 114.2): a new object in the command zone, owned by them, with the abilities
    /// of this definition. It never leaves. None, and no emblem, for a player who has left the game (CR 800.4d).
    fn create_emblem(&mut self, def: CardId, player: PlayerId) -> Option<ObjectId>;
    /// `create_emblem` for an emblem whose text says "the chosen type" (CR 114.2, 607.2d): the creature type chosen as the
    /// ability that makes it resolves is kept on the emblem as a permanent keeps what it chose as it entered, so its
    /// abilities read it with `GameState::chosen_subtype` (`Query::linked_to` of the emblem). Oko, Shadowmoor
    /// Scion's -6 makes one.
    fn create_emblem_choosing_subtype(&mut self, def: CardId, player: PlayerId, subtype: Subtype) -> Option<ObjectId>;
    /// `create_emblem` for an emblem whose text names the object that made it (CR 114.2, 400.7): `by`, the ability making it
    /// as it resolves (`Query::linked` of the resolving ability), is kept on the emblem for its abilities to read
    /// (`Query::made_by`), whatever becomes of that object. One made as a permanent enters is `Entering::emblem`, since the
    /// permanent is not yet the object it will be.
    fn create_emblem_made_by(&mut self, def: CardId, player: PlayerId, by: Linked) -> Option<ObjectId>;
    /// Creates `count` tokens of a definition (CR 111.2), under `controller`.
    /// Creates tokens of several definitions as one instruction (CR 111.1, 101.4): they enter together, so a "one or
    /// more" ability sees one event. Each is a definition and who controls it.
    fn create_tokens_together(&mut self, tokens: &[(CardId, PlayerId)]) -> Result<Vec<ObjectId>, Suspend>;
    fn create_tokens(&mut self, def: CardId, controller: PlayerId, count: u32, tapped: bool) -> Result<Vec<ObjectId>, Suspend>;
    /// `create_tokens`, each token entering with these counters (CR 122.6, 111.1): "create a token with two +1/+1
    /// counters on it", its text having `words` as `create_tokens_worded`'s does (`Words::NONE` for a token a rule defines:
    /// incubate's Incubator, CR 701.53a).
    fn create_tokens_with_counters(&mut self, def: CardId, controller: PlayerId, count: u32, tapped: bool, counters: &[(CounterKind, i32)], words: Words) -> Result<Vec<ObjectId>, Suspend>;
    /// Creates a delayed triggered ability (CR 603.7), controlled by `controller`, about `subject`.
    fn delayed_trigger(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target);
    /// `delayed_trigger`, carrying `chosen`, a value the resolving spell or ability chose for the delayed ability to refer to
    /// (CR 607.2d, 603.7): "Choose a card name. Whenever a creature with the chosen name deals combat damage to a player this
    /// turn, draw a card" (The Clone Saga). The value is the delayed ability's own (`Delayed::chosen`), not its source's: the
    /// ability exists apart from its source (CR 113.7a), so it keeps the value whatever the source becomes or chooses later,
    /// and a copy of the creating ability, making its own choice, makes its own delayed ability with it (CR 707.10). Its
    /// trigger event and condition read it with `Query::delayed_chosen`, its effect with `StackItem::chosen`.
    fn delayed_trigger_carrying(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, chosen: ChosenValue);
    /// `delayed_trigger`, carrying the objects the ability is about to the moment it triggers (`event_objects` of its
    /// stack item): every Warrior a mobilize ability created, which it sacrifices together (CR 603.7c).
    /// `AnyOfObjectsLeaves` watches these exact objects for one battlefield departure (CR 603.7b, 603.10a).
    fn delayed_trigger_about(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, objects: &[ObjectId]);
    /// Creates a step-delayed triggered ability (CR 603.7c-e), retaining both an independent singular `subject` and
    /// the real objects its instructions refer to (`event_objects`). Infinite Authority carries its first creature
    /// separately from the opposing creature; Gift of Immortality and Next of Kin carry a host and an Aura card.
    /// `when` must be a step variant, not an event variant. Event-delayed capture follows its existing separate rules.
    fn delayed_trigger_with(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, objects: &[ObjectId]);
    /// `delayed_trigger`, with an effect that lets `payer` stop it from triggering by taking an action at a later time (CR
    /// 116.2c, 603.7): "[effect] at the beginning of their next draw step unless they pay {1} before that draw step". The
    /// action is `action`, a `special_action` ability of the source card's `delayed` list (its cost what they pay), offered to
    /// `payer` any time they have priority for as long as `until` lasts, as `EffectKind::PlayerSpecialAction` is. Taking it
    /// does its effect, then the delayed ability is gone and the effect with it: it allowed the action once, before then.
    fn delayed_trigger_unless(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, payer: PlayerId, action: AbilityRef, until: Duration);
    /// Copies a spell on the stack (CR 707.10) for `copier`, not cast; with `new_targets` the copier may choose new
    /// targets (CR 707.10c). The copy, or nothing if the spell is not on the stack.
    fn copy_spell(&mut self, spell: ObjectId, copier: PlayerId, new_targets: bool) -> Result<Option<ObjectId>, Suspend>;
    /// `copy_spell` with exceptions (CR 707.9, 707.9b): the copy has `values` as its copiable values, the spell's own
    /// (`Query::copiable_values`) with the exceptions applied - "the copy isn't legendary and has starting loyalty X" is
    /// `g.copiable_values(spell).nonlegendary().with_loyalty(x)`. A copy of a permanent spell becomes a token with them as it
    /// resolves (CR 707.10f).
    fn copy_spell_as(&mut self, spell: ObjectId, copier: PlayerId, new_targets: bool, values: Copiable) -> Result<Option<ObjectId>, Suspend>;
    /// Copies the activated or triggered ability on the stack that `ability` names (`Target::Ability`) for `copier` (CR
    /// 707.10), with the original's source; an activated one that has left the stack is copied as it last was there. With
    /// `new_targets` the copier may choose new targets (CR 707.10c). The copy's serial, or nothing.
    fn copy_ability(&mut self, ability: Target, copier: PlayerId, new_targets: bool) -> Result<Option<u32>, Suspend>;
    /// A reflexive triggered ability (CR 603.12): "when you do, ...", triggered as the effect that made it resolves and
    /// put on the stack, targets chosen, the next time a player would receive priority. `ability` is one of the
    /// source card's `delayed` abilities.
    fn reflexive_trigger(&mut self, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target);
    /// `reflexive_trigger` for an ability that counts what the first part did (CR 603.12): "When you discard one or
    /// more nonland cards this way, tap up to that many target creatures". `count` is that many: a
    /// `TargetSpec::COUNTED` bound of the ability's target slots reads it as the ability is put on the stack, and its
    /// stack item's `x` is it, for an effect that does "that many" of something (and for a copy of the ability).
    fn reflexive_trigger_counted(&mut self, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, count: u32);
    /// `reflexive_trigger`, carrying the objects the first part acted on to the ability (`event_objects` of its stack
    /// item), as `delayed_trigger_about` does (CR 603.12, 603.7c): "When you put one or more Equipment onto the battlefield
    /// this way, you may attach one of them to a Samurai you control" chooses among those Equipment.
    fn reflexive_trigger_about(&mut self, source: ObjectId, controller: PlayerId, ability: AbilityRef, objects: &[ObjectId]);
    /// It becomes day (CR 732.1): every daybound or nightbound permanent whose face disagrees is turned over. Nothing if
    /// it already is day; a game that has had a designation always has one. A permanent turned over applies its face's "as
    /// this transforms" ability (CR 701.27i), which may ask a question.
    fn become_day(&mut self) -> Result<(), Suspend>;
    fn become_night(&mut self) -> Result<(), Suspend>;
    /// Records that the controller of `item`, the triggered ability resolving, did what it lets them do only once each turn (CR
    /// 603.2h), for `History::done`.
    fn note_done(&mut self, item: &StackItem);
    /// Marks a permanent to be exiled instead if it would leave the battlefield, for as long as it is that object (CR 400.7):
    /// the replacement effect "if it would leave the battlefield, exile it instead of putting it anywhere else" (CR 614.1a),
    /// unearth's (CR 702.84a) and any effect's worded so - From the Catacombs' creature, Storm Herald's Auras. Applied among
    /// the other replacements of the move as its controller orders them (CR 616.1).
    fn exile_on_leave(&mut self, permanent: ObjectId);
    fn shuffle(&mut self, player: PlayerId);
    /// A number below `bound`, from the game's own random source ("at random"): journalled, so the same
    /// game and answers give the same result.
    fn random(&mut self, bound: u32) -> u32;
    /// `player` rolls a die with this many sides (CR 706.2) and the roll is recorded as `Event::DieRolled`, which
    /// triggers "whenever you roll a die". The natural result is the face, 1 to `sides`; it is the result too.
    fn roll_die(&mut self, player: PlayerId, sides: u32) -> Roll {
        self.roll_die_modified(player, sides, 0)
    }
    /// A roll whose result is modified (CR 706.4): `modifier` added to the natural result.
    fn roll_die_modified(&mut self, player: PlayerId, sides: u32, modifier: i32) -> Roll;
    /// One of `count` things is chosen at random: its index, below `count`; recorded as
    /// `Event::ChosenAtRandom`. Nothing is drawn when there is no choice (`count` of 0 or 1 gives 0).
    fn choose_at_random(&mut self, count: usize) -> usize;
    /// `player` flips a coin (CR 705.1): true if they win the flip (CR 705.2). A flip is a two-sided die whose first face
    /// wins; it is recorded as `Event::CoinFlipped` and is not a die roll.
    fn flip_coin(&mut self, player: PlayerId) -> bool {
        self.flip_coins(player, 1)[0]
    }
    /// `player` flips `n` coins at once (CR 705.1), as one instruction ("flip five coins"): for each, true if they win it
    /// (CR 705.2). Each flip is recorded as `Event::CoinFlipped`. An effect that fixes the result of the coins a player
    /// flips (CR 705.3, `CardDef::coin_flip_rules`) is asked once, of the whole set, before any of them is flipped.
    fn flip_coins(&mut self, player: PlayerId, n: u32) -> Vec<bool>;
    /// `player` flips a coin that cares only whether it comes up heads (CR 705.2): true for heads. No one wins or loses
    /// it, so "whenever you win a coin flip" does not trigger, and "whenever you flip a coin" does. Its face is the same
    /// two-sided die's (the first face is heads), recorded as `Event::CoinFlipped`.
    fn flip_coin_for_heads(&mut self, player: PlayerId) -> bool {
        self.flip_coins_for_heads(player, 1)[0]
    }
    /// `player` flips `n` coins at once that care only whether they come up heads (CR 705.2), as `flip_coins` does: for
    /// each, true for heads.
    fn flip_coins_for_heads(&mut self, player: PlayerId, n: u32) -> Vec<bool>;
    /// Moves a card already in a library to `from_top` cards from its top (0 is the top): "second from the top".
    fn place_in_library(&mut self, card: ObjectId, from_top: usize);
    /// Inserts phases directly after the named phase (CR 500.8), in the listed order. Repeated insertions at the same
    /// anchor put the most recently created group first. An absent/already completed anchor adds nothing.
    /// Each returned identity names "that phase" in DelayedWhen::PhaseStep (World at War).
    /// PhaseSpec::Only creates the containing phase with its other steps skipped (CR 500.10: Obeka's upkeep).
    /// The card applies "you get" only on its controller's turn (CR 500.10a).
    fn add_phases(&mut self, after: PhaseAnchor, phases: &[PhaseSpec]) -> Vec<u32>;
    /// "After this phase, there is an additional combat phase" (CR 500.8): Aurelia, the Warleader and Fear of Missing Out.
    fn add_combat_phase(&mut self) {
        self.add_phases(PhaseAnchor::Current, &[PhaseSpec::Whole(Phase::Combat)]);
    }
    /// "There is an additional end step after this step", from the end step: another end step follows the one under way,
    /// with no other step between them: Y'shtola Rhul's ruling, "Additional end steps don't come with any other additional
    /// steps (such as cleanup)". Abilities that trigger "at the beginning of the end step" trigger at its beginning too, and
    /// "until end of turn" effects last until the cleanup step that follows the last of them (CR 514.2).
    fn add_end_step(&mut self);
    /// "End the turn" (CR 725.1), from a resolving spell or ability: triggered abilities waiting to be put on the stack
    /// cease to exist (725.1a); every object on the stack is exiled, the resolving one included (725.1b), whose
    /// remaining instructions still happen after this; state-based actions are checked with no player given priority
    /// and no triggered ability put on the stack (725.1c); and once the resolution is over the step under way ends, every
    /// creature and planeswalker is removed from combat, and the game skips straight to the cleanup step (725.1d) - a new
    /// cleanup step when it is ended during one. Abilities that trigger from here on go on the stack in that cleanup step,
    /// and players then get priority, with another cleanup step after it (725.1f, 514.3a).
    fn end_the_turn(&mut self) -> Result<(), Suspend>;
    /// "End the combat phase" (CR 725.2), from a resolving spell or ability, if the game is in a combat phase (nothing
    /// happens outside one, 725.2g): triggered abilities waiting to be put on the stack cease to exist (725.2a); every object
    /// on the stack is exiled, the resolving one included (725.2b), so the spell or ability that ends the phase does not go
    /// to its owner's graveyard; state-based actions are checked with no player given priority (725.2c); and once the
    /// resolution is over the step under way ends with no player given priority again, every attacker and blocker is
    /// removed from combat, "until end of combat" effects expire, and the game skips straight to the next phase, usually the
    /// postcombat main phase (725.2d). The end of combat step is skipped, so "at end of combat" abilities don't trigger
    /// (725.2e); abilities that triggered during the process go on the stack in that next phase (725.2f).
    fn end_the_combat_phase(&mut self) -> Result<(), Suspend>;

    /// `player` wins the game (CR 104.2b): their opponents lose and the game ends at once. Nothing if they have lost, or
    /// are losing to a state-based action (CR 104.3f).
    /// `permanent` becomes a copy of these copiable values for `duration` (CR 707.2, 611.2b): the same object, as another
    /// card. `Duration::EndOfTurn` for "until end of turn" (Shifting Woodland, Saheeli); `Duration::Indefinite` for an
    /// effect that states no duration, which lasts as long as the permanent stays (CR 611.2a-b: Likeness Looter). `source`
    /// is the spell or ability doing it.
    fn become_copy(&mut self, source: ObjectId, permanent: ObjectId, values: Copiable, duration: Duration);
    fn win_game(&mut self, player: PlayerId);
    /// An effect states that `player` loses the game (CR 104.3e): they are out at once, and the last one left has won.
    fn lose_game(&mut self, player: PlayerId);
    /// An effect states that the game is a draw (CR 104.4c): it ends at once, no player having won or lost. A player who
    /// "can't lose the game" or whose opponents "can't win the game" (Platinum Angel) does not stop it: nobody wins or loses.
    fn draw_game(&mut self);
    /// `player` gets poison counters (CR 122.1f); ten lose the game (CR 704.5c).
    fn give_poison(&mut self, player: PlayerId, amount: u32);
    /// `player` gets experience counters (CR 122.1).
    fn give_experience(&mut self, player: PlayerId, amount: u32);
    /// `player` gets rad counters (CR 122.1i): at the beginning of their precombat main phase the rules' own triggered
    /// ability mills them (CR 729.1).
    fn give_rad(&mut self, player: PlayerId, amount: u32) {
        self.give_rad_together(&[(player, amount)]);
    }
    /// Several players get rad counters at once (CR 122.1i, 101.4): "each player gets two rad counters" - each pair a player
    /// and how many, all put in one simultaneous placement, one batch of events (CR 603.2c), the replacement effects of
    /// each player's applied in APNAP order as for any counters put together (CR 616.1).
    fn give_rad_together(&mut self, gifts: &[(PlayerId, u32)]);
    /// `player` removes `amount` counters of `kind` from themselves, or loses them (CR 122.1): as many as they have, if
    /// fewer ("target player loses all rad counters", Survivor's Med Kit; Leeches' poison). How many came off. Not paying
    /// energy, which is a cost's (`change_energy`).
    fn remove_player_counters(&mut self, player: PlayerId, kind: PlayerCounter, amount: u32) -> u32;
    /// `count` extra turns for `player` after the current one (CR 500.7); the most recently created is taken first.
    fn add_extra_turns(&mut self, player: PlayerId, count: u32);
    /// One extra turn for `player` after the current one (CR 500.7), and the number naming it, for an ability that says
    /// "that turn" (`DelayedWhen::ExtraTurnStep`); none for a player who has left the game (CR 800.4a).
    fn add_extra_turn(&mut self, player: PlayerId) -> Option<u32>;
    /// "[player] skips their next `count` turns" (CR 500.11, 614.10), from `source`: a replacement effect for each turn,
    /// applied as each of that player's turns would begin and used up by it; a turn already begun is not skipped, and
    /// two such effects skip a turn each (CR 614.10a). Nothing for a count of zero. The effect is the player's, not the
    /// source's, and outlives it.
    fn skip_next_turns(&mut self, source: ObjectId, player: PlayerId, count: u32) {
        let controller = self.obj(source).controller;
        // "Skips their next X turns": one instruction (CR 608.2c).
        let _ = self.one_instruction(&mut |g| {
            for _ in 0..count {
                g.add_player_effect(controller, source, EffectKind::SkipNextTurn(player), Duration::Indefinite);
            }
            Ok(())
        });
    }
    /// "You control target player during that player's next turn" (CR 724.1), made by the resolving spell or ability `item`:
    /// its controller makes every choice and decision `player` would make during the next turn `player` actually takes
    /// (724.5; a skipped turn is not it, 724.1b), or during the next combat phase they take (`ControlWindow::CombatPhase`,
    /// Secret of Bloodbending), paying with `player`'s resources (724.5a) and seeing what `player` sees of
    /// the game (724.4). The last such effect created on a player is the one that works (724.1a); one on themselves gives
    /// no one else control (724.9). It waits on the player, not on `item`'s source. Mindslaver, Sorin Markov, Worst Fears.
    fn control_next(&mut self, item: &StackItem, player: PlayerId, window: ControlWindow) {
        let kind = EffectKind::ControlNext { player, window };
        self.add_player_effect(item.controller, item.object, kind, Duration::Indefinite);
    }
    /// "You control that player until [this spell] finishes resolving" (CR 724.2, 724.5), made by the resolving spell or
    /// ability `item`: from now until its resolution is over (CR 608.2n, 608.3; `Duration::UntilResolved`), its controller
    /// makes every choice and decision `player` makes - those the rest of its instructions call for, a spell `player` casts
    /// as it resolves included - with `player`'s resources (724.5a), and sees what `player` sees (724.4). The last such
    /// effect created on a player is the one that works (724.1a). Word of Command.
    fn control_until_resolved(&mut self, item: &StackItem, player: PlayerId);
    /// "You control [player] while that spell is resolving" (CR 724.2, 724.5), made by the resolving spell or ability `item`
    /// about `spell`, a spell on the stack: its controller controls `player` from the moment `spell` begins to resolve until it
    /// finishes (`ControlWindow::Resolution`). Nothing if `spell` never resolves - it leaves the stack another way, or is
    /// removed for its every target being illegal (CR 608.2b). Word of Command's "if the chosen card is cast as a spell".
    fn control_while_spell_resolves(&mut self, item: &StackItem, player: PlayerId, spell: ObjectId);
    /// "[Kind of] spells [player] casts this turn cost ... less / more to cast" (CR 611.2a/c, 601.2f), made by the resolving
    /// spell or ability `item`: the `index`th of the `lasting_cost_changes` of its card (the face that is up, for a permanent's
    /// ability) changes the total cost of every spell `player` casts until the turn ends (CR 514.2), whether or not the source
    /// stays on the battlefield. Armor Wars, Urza, Planeswalker, Ballad of the Black Flag, Spellbinding Soprano and Academy
    /// Loremaster print it. The effect is controlled by `item`'s controller (CR 109.5).
    fn spells_cost_this_turn(&mut self, item: &StackItem, player: PlayerId, index: u8) {
        self.spells_cost_this_turn_by(item, player, index, 0);
    }
    /// The same, with a number the words fixed as the spell or ability resolved (CR 608.2h): "cost {X} less to cast, where X is
    /// the amount of life you lost this turn" (Rowan, Scion of War; Will, Scion of Peace). The change reads it as
    /// `Query::replacement_value`, and it does not change as the turn goes on. 0 is no number, as `spells_cost_this_turn`.
    fn spells_cost_this_turn_by(&mut self, item: &StackItem, player: PlayerId, index: u8, value: u32) {
        let kind = EffectKind::SpellCostChange { card: item.ability.card, index, player, value };
        self.add_player_effect(item.controller, item.object, kind, Duration::EndOfTurn);
    }
    /// "The next [kind of] spell [player] casts this turn can be cast without paying its mana cost" (CR 611.2a/c, 118.9, 601.2b),
    /// made by the resolving spell or ability `item`: the `index`th of the `lasting_spell_alternatives` of its card (the face
    /// that is up, for a permanent's ability) gives the first spell of `player`'s it applies to that alternative cost, until the
    /// turn ends (CR 514.2) or that spell is cast, whether or not the source stays on the battlefield. The effect is controlled
    /// by `item`'s controller (CR 109.5). Which spells it is for is read through the words of `item`'s text as it resolves
    /// (CR 612.1, 608.2h), which the effect keeps. World War Hulk's chapter I.
    fn next_spell_alternative_this_turn(&mut self, item: &StackItem, player: PlayerId, index: u8) {
        let kind = EffectKind::SpellAlternative { card: item.ability.card, index, player, words: self.words(item.object) };
        self.add_player_effect(item.controller, item.object, kind, Duration::EndOfTurn);
    }
    /// "For one spell this turn, you may spend mana as though it were mana of any [type or color] to pay that spell's mana cost"
    /// (CR 609.4b, 611.2a), made by the resolving spell or ability `item`: the `index`th of the `mana_cost_spend_rules` of its
    /// card (the face that is up, for a permanent's ability) lets `item`'s controller, "you" (CR 109.5), pay the mana cost's
    /// share of one spell's total cost so until the turn ends (CR 514.2), whether or not the source stays on the battlefield;
    /// additional costs and cost increases are still paid normally. The first spell whose payment needed it uses it up.
    fn mana_cost_rule_for_one_spell_this_turn(&mut self, item: &StackItem, index: u8) {
        let kind = EffectKind::ManaCostRuleForOneSpell { card: item.ability.card, index };
        self.add_player_effect(item.controller, item.object, kind, Duration::EndOfTurn);
    }
    /// "Until end of turn, you may cast [cards] from your graveyard ..." (CR 611.2a, 601.3), made by the resolving spell or
    /// ability `item`: the `index`th of the `lasting_ways` of its card (the face that is up, for a permanent's ability) is a way
    /// `player` may cast cards by until the turn ends (CR 514.2), whether or not the source stays on the battlefield. The effect
    /// is controlled by `item`'s controller (CR 109.5), and reads the words of `item`'s text as it resolves (CR 612.1, 608.2h).
    /// With `once`, it is a way to cast a single card: the first cast by it uses it up (Tarrian's Journal's "a creature spell").
    fn give_a_way_this_turn(&mut self, item: &StackItem, player: PlayerId, index: u8, once: bool) {
        let kind = EffectKind::LastingWay { card: item.ability.card, index, player, words: self.words(item.object), once };
        self.add_player_effect(item.controller, item.object, kind, Duration::EndOfTurn);
    }
    /// A rule about an open set of objects (CR 611.2c), made by the resolving spell or ability `item`: the `index`th of the
    /// `lasting_rules` of its card (the face that is up, for a permanent's ability) applies, for `duration`, to each permanent
    /// its set takes in each time the rule is read, those that arrive later too, whether or not the source stays on the
    /// battlefield (CR 611.2a). `about` is what the words named as it resolved, which the set is asked with: "target opponent"
    /// (Exhaustion), or `Target::None`. Controlled by `item`'s controller (CR 109.5). Falter, Goblin Diplomats, Exhaustion,
    /// Mana Vapors.
    fn add_lasting_rule(&mut self, item: &StackItem, index: u8, about: Target, duration: Duration) {
        // A set has no one controller whose untap step it could wait for.
        debug_assert!(duration != Duration::DuringItsControllersNextUntapStep, "a rule about a set lasts until a named player's untap step");
        let kind = EffectKind::LastingRule { card: item.ability.card, index, about };
        self.add_player_effect(item.controller, item.object, kind, duration);
    }
    /// "This turn, instead of declaring blockers, ..." (CR 614.1a, 509.1), made by the resolving spell or ability `item`: the
    /// `index`th of the `blockers_instead` of its card replaces each defending player's declaration of blockers until the turn
    /// ends (CR 514.2), each declare blockers step of the turn, whether or not the source stays where it is. Controlled by
    /// `item`'s controller (CR 109.5). Camouflage.
    fn blockers_instead_this_turn(&mut self, item: &StackItem, index: u8) {
        let kind = EffectKind::BlockersInstead { card: item.ability.card, index };
        self.add_player_effect(item.controller, item.object, kind, Duration::EndOfTurn);
    }
    /// "You may play [`count`] additional land[s] this turn" (CR 305.2, 611.2c), made by the resolving spell or ability
    /// `item`: a permission for its controller (CR 109.5), asked nothing as it resolves, that adds `count` to the lands they
    /// can play until the turn ends (CR 514.2), whatever happens to the source, and adds to every other effect and static
    /// ability that does the same. Lands already played this turn count against the new total (CR 305.2a), and it lets
    /// nothing be played on another player's turn (CR 305.3). Nothing for a count of zero. Explore, Urban Evolution, Scale
    /// the Heights, Kiora, the Crashing Wave's −1, Way of the Paradox, Sword of Forge and Frontier; Journey of Discovery's
    /// "up to two" is 2 and Nahiri's Lithoforming's "X additional lands" X.
    fn additional_land_plays(&mut self, item: &StackItem, count: u32) {
        if count > 0 {
            self.add_player_effect(item.controller, item.object, EffectKind::ExtraLandPlays(count), Duration::EndOfTurn);
        }
    }
    /// A permanent with a prepare spell becomes prepared (CR 723.3a/c): a copy of the spell is put in exile, which its
    /// controller may cast while it stays prepared. Nothing if it already is, or is not on the battlefield.
    fn become_prepared(&mut self, permanent: ObjectId);
    /// A permanent becomes unprepared (CR 723.3b): removes its prepared designation, ending its prepare copy's
    /// permission and exemption from ceasing to exist (CR 723.3c, 704.5e). Nothing if it is no longer on the battlefield.
    fn become_unprepared(&mut self, permanent: ObjectId);
    /// A Class becomes a level (CR 717.2a), announced to what watches it. Nothing if it is not on the battlefield.
    fn set_class_level(&mut self, permanent: ObjectId, level: u8);
    /// Puts cards of a player's library on its top in this order, the first on top (CR 401.4), or on its bottom,
    /// the first highest and the last lowest. The cards are already in the library; nothing changes zones.
    fn arrange_library(&mut self, player: PlayerId, top: &[ObjectId], bottom: &[ObjectId]);
    /// Puts cards already in a player's library on its bottom in a random order (CR 401.4), drawn from the game's own
    /// random source: "put the rest on the bottom of your library in a random order". Nothing changes zones.
    fn bottom_in_random_order(&mut self, player: PlayerId, cards: &[ObjectId]);
    /// Whether the spell or ability resolving may cause `searcher` to search the library of `library` (CR 701.23)
    /// now: false when a rule forbids it (CR 101.2: "can't" wins, `CardDef.cause_rules` with `CauseKind::Search`, as Ashiok,
    /// Dream Render's "can't cause their controller to search their library"). A search that can't be made finds nothing
    /// and records no search, but a "then shuffle" still shuffles; a "you may search" is not offered (Ashiok's rulings).
    /// The library recipes ask it (`cantrip_mechanics::search_library`, `library::ask_may_search`): a card that picks
    /// cards out of a library some other way asks it itself (Doomsday).
    fn may_search(&self, searcher: PlayerId, library: PlayerId) -> bool;
    /// Records that `player` searched the library of `library` (CR 701.23: a player may search another player's
    /// library, and "searches their library" is only the case where the two are the same), for whatever
    /// watches searches. Called for every search instruction: one that the resolving spell or ability gives again, of the
    /// same library to the same player before that library is shuffled, is part of the search already made and records
    /// nothing (CR 701.23h), which the engine decides from the history.
    fn searched(&mut self, player: PlayerId, library: PlayerId);
    /// Records that `player` scried `count`, having looked at `looked` cards (CR 701.22a, 701.22d), for whatever watches
    /// scries: `cantrip_mechanics::scry` calls it once the scry is complete, and never for scry 0 (CR 701.22b).
    fn scried(&mut self, player: PlayerId, count: u32, looked: u32);
    /// Records that `player` surveilled `count`, having looked at `looked` cards (CR 701.25a, 701.25d):
    /// `cantrip_mechanics::surveil` calls it once the surveil is complete, and never for surveil 0 (CR 701.25c).
    fn surveilled(&mut self, player: PlayerId, count: u32, looked: u32);
    /// Records that `player` manifested dread (CR 701.62a, 701.62b), the cards the process put into their graveyard being
    /// `graveyard` (as the objects they became there): `cantrip_mechanics::manifest_dread` calls it once the process is
    /// complete, even if some or all of it was impossible.
    fn manifested_dread(&mut self, player: PlayerId, graveyard: &[ObjectId]);
    /// Records that `permanent` explored (CR 701.44a, 701.44b): `cantrip_mechanics::explore` calls it once the process is
    /// complete, even if some or all of it was impossible, naming the player who controlled the permanent (CR 701.44c: as it
    /// last did, if it has left the battlefield) and what the reveal showed.
    fn explored(&mut self, permanent: ObjectId, player: PlayerId, revealed: ExploreReveal);
    /// Records that `player` discovered `n` (CR 701.57a): `cantrip_mechanics::discover` calls it once the process is complete, even
    /// when the library ran out first (CR 701.57b).
    fn discovered(&mut self, player: PlayerId, n: u32);
    /// Records that `player` bent (CR 701.65b, 701.66b, 702.189b): the earthbend, airbend or firebending in `cantrip_mechanics`
    /// calls it as the action is done. (A waterbend cost's payment records its own, CR 701.67c.)
    fn bent(&mut self, player: PlayerId, bending: Bending);
    /// `player` gave a gift to `to` (CR 702.174c): the gift triggered ability of a permanent they control resolved. (A
    /// spell's gift is announced by the core as the spell resolves.)
    fn gave_gift(&mut self, player: PlayerId, to: PlayerId, gift: Gift);
    /// Attaches an Aura or Equipment to a permanent (CR 701.3a): nothing happens if it could not be attached there
    /// (CR 701.3b) or already is. It becomes a new object with respect to what it is attached to (CR 701.3c, 613.7e).
    /// Returns whether it became attached (`Event::Attached`): "when one or more Equipment become attached this way".
    fn attach(&mut self, attachment: ObjectId, host: ObjectId) -> bool;
    /// `objects` in the order in which they receive the new timestamp they are about to be given together (CR 613.7m), as one
    /// instruction attaches or turns over several permanents: the active player's first, then each other player's in turn
    /// order, each player's in the order they choose, asked only where it could ever matter
    /// (`cantrip_rules::timestamp_order`). The caller then does it to each in that order.
    fn timestamp_order(&mut self, objects: &[ObjectId], gaining: NewTimestamp) -> Result<Vec<ObjectId>, Suspend>;
    /// Unattaches an Aura or Equipment (CR 701.3d); it stays on the battlefield.
    fn unattach(&mut self, attachment: ObjectId);
    /// Pairs `creature` with `other` (CR 702.95b), as a soulbond ability `player` controls resolves
    /// (`cantrip_mechanics::soulbond`): "for as long as both remain creatures on the battlefield under your control" (CR
    /// 702.95a), which the core ends (CR 702.95e). Neither becomes paired if either is no longer a creature, no longer on
    /// the battlefield or no longer under `player`'s control (CR 702.95c), if either is paired already - a creature is paired
    /// with one other only (CR 702.95d) - or if they are the same creature. Whether they became paired.
    fn pair(&mut self, creature: ObjectId, other: ObjectId, player: PlayerId) -> bool;
    /// Taps a permanent (CR 701.26a): nothing happens to one already tapped, gone (CR 400.7) or phased out (CR 702.26b).
    /// The controller of the spell or ability resolving taps it (`Event::Tapped::player`); so for `tap_together`.
    fn tap(&mut self, permanent: ObjectId);
    /// Taps several permanents as one instruction (CR 701.26a): each that is not tapped, gone (CR 400.7) or phased out is
    /// tapped, then what watches them sees them become tapped together (CR 603.2c), so a "whenever one or more creatures
    /// become tapped" ability triggers once. For "tap X target creatures", "tap five untapped artifacts".
    fn tap_together(&mut self, permanents: &[ObjectId]);
    /// `tap_together` for an effect that has players tap permanents they control (CR 701.26a): each permanent's controller taps
    /// it, not the effect's controller, so "whenever you tap an untapped creature an opponent controls" does not see an opponent
    /// tap their own (Hylda of the Icy Crown, ruling 2023-09-01). Power Sink's "they tap all lands with mana abilities they
    /// control", Raiding Party's "each player may tap any number of untapped white creatures they control".
    fn tap_together_by_controllers(&mut self, permanents: &[ObjectId]);
    /// `tap_together` for an effect that instructs a named player to tap permanents (CR 701.26a): `by` taps them,
    /// whoever controls them and whoever controls the effect, so "whenever you tap an untapped creature an opponent controls"
    /// sees `by` tap (Hylda of the Icy Crown, ruling 2023-09-01). Charismatic Conqueror's "they may tap that permanent",
    /// where "they" is the opponent who controlled it as it entered, though control may have changed since.
    fn tap_together_by(&mut self, by: PlayerId, permanents: &[ObjectId]);
    /// Pays a part of a cost with the permanents `player` chose for it (CR 601.2h, 118.3; `pay::chosen`), as one event, all of
    /// them or none: sacrifices them (CR 701.21a), returns them to their owners' hands - each returned though a replacement
    /// sends it elsewhere (CR 118.11) -, exiles them - with `by` where the cost links them (CR 607.2a, 607.2q) - or taps them.
    /// Nothing is done unless `player` still controls every one of them; where a player leaves the game at a question of it, it
    /// is made whole by what `player` still controls, or not at all (CR 800.4a, 800.4f). Whether each was paid.
    fn pay_with_permanents(&mut self, player: PlayerId, how: crate::PermanentAction, chosen: &[ObjectId], by: Option<Linked>) -> bool;
    /// Untaps a permanent (CR 701.26b). One with a stun counter on it has one removed instead (CR 122.1d).
    fn untap(&mut self, permanent: ObjectId);
    /// Untaps permanents simultaneously (CR 701.26b, 603.2c). Prohibitions and stun replacements are determined before
    /// any changes; durations and control settle after all changes, and triggers see one batch. Repeated ids untap once.
    fn untap_together(&mut self, permanents: &[ObjectId]);
    /// Exerts a permanent (CR 701.43a): it won't untap during its controller's next untap step.
    fn exert(&mut self, permanent: ObjectId);
    /// `by` exerts a permanent to pay a cost ("Exert this permanent", CR 701.43a, `pay::source::EXERT`).
    fn exert_by(&mut self, by: PlayerId, permanent: ObjectId);
    /// `by` taps a permanent to pay a cost's {T} (CR 107.5, `pay::source::TAP`): one event of its own. Whether it became tapped:
    /// not one that is gone, tapped already, or kept untapped by a replacement effect (CR 614.1).
    fn tap_to_pay(&mut self, by: PlayerId, permanent: ObjectId) -> bool;
    /// Monstrosity N (CR 701.37a): if the permanent is not monstrous, it gets N +1/+1 counters and becomes monstrous,
    /// which abilities that watch for it see.
    fn monstrosity(&mut self, permanent: ObjectId, counters: i32);
    /// A creature becomes saddled until end of turn (CR 702.171b), seen as `Event::BecameSaddled` each time it happens.
    fn become_saddled(&mut self, permanent: ObjectId);
    /// A permanent becomes solved (CR 720.3a-b): one on the battlefield that is not solved is given the designation, and
    /// what watches for it sees `Event::Solved`. One that has left the battlefield, or is solved already, is unchanged.
    fn solve(&mut self, permanent: ObjectId);
    /// Suspect a creature (CR 701.60a): a permanent on the battlefield that is not suspected becomes suspected (CR
    /// 701.60d) until it leaves the battlefield, having menace and "This creature can't block" (CR 701.60c).
    fn suspect(&mut self, permanent: ObjectId);
    /// A permanent is no longer suspected (CR 701.60a): a suspected one loses the designation, and the menace and "This
    /// creature can't block" it gave (CR 701.60c). One that is not suspected is unchanged.
    fn unsuspect(&mut self, permanent: ObjectId);
    /// The Ring tempts `player` (CR 701.54a, 701.54d), once they have their Ring (`cantrip_mechanics::the_ring`, CR 701.54c)
    /// and have chosen `bearer`, a creature they control, or none when they control none: `bearer` becomes their
    /// Ring-bearer (CR 701.54b) - whatever was stops being it - which `Event::RingBearerChosen` says even when it was
    /// already, and then `Event::RingTempted` says the Ring has tempted them. A `bearer` that is not a creature on the
    /// battlefield under their control is no choice at all.
    fn the_ring_tempts(&mut self, player: PlayerId, bearer: Option<ObjectId>);
    /// Two creatures fight (CR 701.14a): each deals damage equal to its power to the other, at once; one that fights
    /// itself deals twice its power to itself (CR 701.14c). Nothing happens unless both are creatures on the battlefield
    /// (CR 701.14b).
    fn fight(&mut self, first: ObjectId, second: ObjectId);
    /// Creates tokens that enter attacking `defender` (CR 508.4), tapped when `tapped` ("tapped and attacking"; otherwise they enter untapped): attacking, but never declared as
    /// attackers, so nothing that watches attackers being declared sees them. They are put onto the battlefield
    /// together, as one instruction. Outside combat they are just tokens, tapped or not as `tapped` says.
    fn create_tokens_attacking(&mut self, tokens: &[(CardId, PlayerId)], tapped: bool, defender: Target) -> Result<Vec<ObjectId>, Suspend>;
    /// One `token` of `controller`'s for each of `entries`, all created together as one instruction (CR 101.4, 603.2c),
    /// each entering attacking what its own entry names (CR 508.4) - tapped when `tapped` - and never declared as an
    /// attacker: "for each opponent, create a 1/1 ... token that's tapped and attacking that player" (Adeline, Resplendent
    /// Cathar, Stampede Surfer; Hero of Bladehold's two Soldiers, each attacking what its controller chose). What watches
    /// tokens entering sees one event. A replacement changes that one event (CR 614.1a): what the tokens it makes attack
    /// is `EntersAttacking`'s, each chosen as the token enters.
    fn create_tokens_attacking_each(&mut self, token: CardId, controller: PlayerId, tapped: bool, entries: &[EntersAttacking]) -> Result<Vec<ObjectId>, Suspend>;
    /// Creates tokens together whose text has `words` (CR 612.4), tapped when `tapped`, and attacking `attacking` if one is
    /// given (CR 508.4: tapped only if the effect says "tapped and attacking"). Every other
    /// way of creating tokens gives them the words of the text making them, so a text change reaches the colors and
    /// creature types it names (CR 612.2a); a keyword's own token and a predefined one are the rules' (CR 111.10;
    /// reminder text is no rules text, CR 207.2a), so For Mirrodin!'s Rebel is made with `Words::NONE`, and so is every
    /// token `cantrip_mechanics::tokens::create_by_rule` makes.
    fn create_tokens_worded(&mut self, tokens: &[(CardId, PlayerId)], tapped: bool, attacking: Option<Target>, words: Words) -> Result<Vec<ObjectId>, Suspend>;
    /// Creates a token "attached to" `host` (CR 111.1, 303.4): an Aura token enters attached to it, chosen by the effect
    /// and not targeted, so hexproof and shroud do not matter (the Role rulings, 2023-09-01). If the Aura could not legally
    /// enchant `host` - gone from the battlefield, or protected from it - it is not created (CR 303.4i); an Equipment token
    /// that could not equip it is created unattached (CR 301.5e), and any other token enters unattached (CR 303.4h). Every token a replacement makes of it
    /// (CR 614.1a) enters so. The tokens created. `create_tokens_attached` with one token.
    fn create_token_attached(&mut self, def: CardId, controller: PlayerId, host: ObjectId) -> Result<Vec<ObjectId>, Suspend> {
        self.create_tokens_attached(&[(def, controller, host)])
    }
    /// Creates tokens, each "attached to" its own host, as one instruction (CR 101.4, 111.1, 303.4): `(def, controller,
    /// host)` for each, as `create_token_attached` makes one. All enter at once, and what watches tokens entering sees one
    /// event (CR 603.2c): "for each Rat you control, create a Wicked Role token attached to that Rat" (Twisted Sewer-Witch),
    /// a Role for each card of a merged permanent returned (Not Dead After All). A replacement changes that one event
    /// (CR 614.1a): each token it makes is attached as the token asked for that it is one of "those tokens" for would be
    /// (two Roles on each Rat under Doubling Season), and a token it adds to the event ("those tokens plus a [token]") is
    /// attached to nothing. The tokens created.
    fn create_tokens_attached(&mut self, tokens: &[(CardId, PlayerId, ObjectId)]) -> Result<Vec<ObjectId>, Suspend>;
    /// Exiles cards together and remembers them as exiled with `by`, the ability exiling them (`Query::linked`; CR 607.2a,
    /// 610.3). With `until_leaves` they return to where they were exiled from the moment `by`'s object is no longer on the
    /// battlefield (CR 610.3), no stack and nothing
    /// to respond to; and if `by` has already left, nothing is exiled at all (CR 610.3b). The new objects.
    fn exile_with(&mut self, cards: &[ObjectId], by: Linked, until_leaves: bool) -> Vec<ObjectId>;
    /// Cards already in exile become linked to `by` as though exiled by it (CR 607.2a), for `exiled_with(by)` to find: the
    /// exiled cards used to craft a permanent (CR 702.167c), linked to the craft card in exile that is about to return as it.
    /// Nothing returns them (CR 610.3 does not apply). A card no longer in exile, or no longer the object it was, is left
    /// alone.
    fn link_exiled(&mut self, cards: &[ObjectId], by: Linked);
    /// Exiles a spell card encoded on a creature (CR 702.99a): linked to it as `exile_with` links, and marked encoded
    /// (`ExileLink::encoded`), which only cipher's encoding is. The card in exile, if it got there.
    fn encode(&mut self, card: ObjectId, creature: ObjectId) -> Option<ObjectId>;
    /// Exiles cards together face down (CR 406.3), linked to `by` if an ability exiled them (CR 607.2a). Each is hidden
    /// from every player who could not see where it came from; `look_at` shows it to one more. The new objects.
    fn exile_face_down(&mut self, cards: &[ObjectId], by: Option<Linked>) -> Vec<ObjectId>;
    /// `player` looks at face-down cards in exile (CR 406.3), and may from now on.
    fn look_at(&mut self, player: PlayerId, cards: &[ObjectId]);
    /// Puts an object onto the battlefield face down under `controller`'s control (CR 708.3), tapped if `tapped`: what it is
    /// face down is `how` it was put there (`FaceDown`: manifested, CR 701.40a; cloaked, CR 701.58a; neither, CR 708.2a), and
    /// its controller may turn a manifested or cloaked one face up for its mana cost if it is a creature card (CR 701.40b,
    /// 701.58b), never a `FaceDown::Bare` one. The permanent, or None if it
    /// did not enter face down: a card that changed zones since it was chosen (CR 400.7), or one a rule or effect kept off
    /// the battlefield or sent elsewhere, which keeps its own characteristics (CR 701.40f, 701.58f).
    fn put_onto_battlefield_face_down(&mut self, object: ObjectId, controller: PlayerId, how: FaceDown, tapped: bool) -> Result<Option<ObjectId>, Suspend>;
    /// `put_onto_battlefield_face_down` for several objects at once (CR 110.2a): they enter together, so each sees the others
    /// enter (CR 603.6a). For each object, the permanent it became, or None if it did not enter face down.
    fn put_all_onto_battlefield_face_down(&mut self, objects: &[ObjectId], controller: PlayerId, how: FaceDown, tapped: bool) -> Result<Vec<Option<ObjectId>>, Suspend>;
    /// `player` turns a face-down permanent face up (CR 701.40b, 708.2, 708.8): the player taking the special action, or
    /// the controller of the effect that turns it up. Recorded as `Event::TurnedFaceUp`. Nothing if it is not one.
    fn turn_face_up(&mut self, permanent: ObjectId, player: PlayerId);
    /// `turn_face_up` by the special action of morph or disguise (CR 702.37e, 702.168d), with a +1/+1 counter put on it as it
    /// is turned face up where `megamorph` (its megamorph cost was paid to turn it up, CR 702.37b, 708.11): the rules' own
    /// (`intrinsic`), never a card's.
    fn turn_face_up_as(&mut self, permanent: ObjectId, player: PlayerId, megamorph: bool);
    /// "[These permanents] phase out" (CR 702.26b), all at once: each one still on the battlefield, and indirectly what is
    /// attached to it (CR 702.26g). They phase in during the untap step of the player who controlled them (CR 502.1).
    fn phase_out(&mut self, permanents: &[ObjectId]);
    /// "[It] phases out until [source] leaves the battlefield" (CR 610.4): it phases in once `source` has left, not in an
    /// untap step, and is tapped as it does if `tapped` ("tap that creature as it phases in this way"). Nothing if `source`
    /// has already left (CR 610.4b).
    fn phase_out_until_leaves(&mut self, permanent: ObjectId, source: ObjectId, tapped: bool);
    /// `player` unlocks a door of a Room (CR 709.5f): the permanent is given that half's unlocked designation, which
    /// triggers "when you unlock this door" (CR 709.5h). `door` is `DOOR_LEFT` or `DOOR_RIGHT`. Nothing if the permanent is
    /// not a Room on the battlefield or the door is already unlocked.
    fn unlock_door(&mut self, permanent: ObjectId, door: u8, player: PlayerId);
    /// A Room's door is locked (CR 709.5g): the permanent loses that half's unlocked designation, and is the same object (CR 709.5c).
    /// `door` is `DOOR_LEFT` or `DOOR_RIGHT`. Nothing if the permanent is not a Room on the battlefield or the door is already
    /// locked. No ability triggers on it: only unlocking does (CR 709.5h).
    fn lock_door(&mut self, permanent: ObjectId, door: u8);
    /// A card name chosen for a permanent as `by`, an ability of it, resolves (`Query::linked` of the resolving ability),
    /// remembered by that permanent (CR 607.2d): "When this land enters, choose a land card name" (Petrified Hamlet), "II —
    /// Choose a card name" (Medomai's Prophecy). Kept with that ability (`Chosen`): the abilities linked to it read it with
    /// `GameState::chosen_card`, as they read a name chosen as it entered (`Entering::chosen_card`, CR 614.12a). It is the
    /// object's alone: a new object the permanent becomes has no chosen name (CR 400.7), and a later choice for the same
    /// object replaces the earlier one. Nothing if the permanent is no longer on the battlefield.
    fn remember_chosen_name(&mut self, by: Linked, name: CardId);
    /// Reselect a color or number, replacing the earlier choice of the linked text.
    /// Nothing if its permanent has left the battlefield. See `ChosenValue`.
    fn remember_chosen(&mut self, by: Linked, value: ChosenValue);
    /// An object chosen as `by`, an ability of a permanent, resolves (CR 607.2d), remembered by that permanent: Zenos yae
    /// Galvus's "choose a creature an opponent controls", read by its linked "when the chosen creature leaves the
    /// battlefield". Kept with that ability (`Chosen`) as `remember_chosen_name` keeps a name: the abilities linked to it read
    /// it with `GameState::chosen_object`, as they read an object chosen as it entered (`Entering::chosen_object`). The id is
    /// of the object as it was chosen, wherever it goes after (CR 400.7). Nothing if the permanent is no longer on the
    /// battlefield.
    fn remember_chosen_object(&mut self, by: Linked, object: ObjectId);
    /// A player chosen as `by`, an ability of a permanent, resolves, or as the permanent transforms (CR 607.2d, 701.27i):
    /// Shinryu, Transcendent Rival's "As this creature transforms into Shinryu, choose an opponent", read by its linked "When
    /// the chosen player loses the game". Kept as `remember_chosen_object` keeps an object; read with
    /// `GameState::chosen_player`. Nothing if the permanent is no longer on the battlefield.
    fn remember_chosen_player(&mut self, by: Linked, player: PlayerId);
    /// A creature type `player` chose in secret as `by`, an ability of a permanent, resolved: "secretly choose Human, Merfolk, or
    /// Goblin" (A Killer Among Us). Kept as `remember_chosen_name` keeps a name, and read with `GameState::secret_subtype`, but
    /// no other player is shown it - not in their view of the permanent, nor in what they are asked or told - until it is
    /// revealed as a cost is paid (`pay::source::REVEAL_SECRET_TYPE`). A later choice by the same ability replaces it. Nothing if the
    /// permanent is no longer on the battlefield.
    fn remember_secret_subtype(&mut self, by: Linked, subtype: Subtype, player: PlayerId);
    fn exile(&mut self, object: ObjectId) -> ObjectId {
        let owner = self.obj(object).owner;
        self.move_to(object, Zone::exile(owner))
    }
    /// `player` gains life (CR 119.3): none, if an effect or a static ability says they can't (CR 119.7,
    /// `EffectKind::CantGainLife`, `CardDef::cant_gain_life`). An `amount` of none or fewer gains none and loses none
    /// (CR 107.1b: "gain life equal to its power" with a power below zero is no life); a change of life that can go either
    /// way is `set_life_total` or `together`.
    fn gain_life(&mut self, player: PlayerId, amount: i32);
    /// Whether `player` could gain life now (CR 119.7): not while an effect says they can't gain life, nor while their life
    /// total can't change. "A cost that involves having that player gain life can't be paid" while it is false.
    fn can_gain_life(&self, player: PlayerId) -> bool;

    /// Whether `player` could lose life now (CR 119.8): not while a static ability says they can't lose life, nor while their life
    /// total can't change (CR 119.7). "A cost that involves having that player pay life can't be paid" while it is false.
    fn can_lose_life(&self, player: PlayerId) -> bool;
    /// Whether `creature` stations permanents using its toughness rather than its power (CR 702.184c), by a static ability
    /// on the battlefield now (`CardDef::stations_by_toughness`); asked of the creature as it last existed if it has left.
    fn stations_using_toughness(&self, creature: ObjectId) -> bool;
    /// The life available for a cost paid as an effect resolves (CR 118.12, 119.4), accounting for prohibitions.
    fn payable_resolution_life(&self, player: PlayerId) -> u32;
    /// "Destroy [each of `permanents`] unless any player pays [life]" (Cleansing): the life costs chosen for it, each a
    /// payer, an amount and the permanent it is paid for, and the destruction of every permanent no payment is made for,
    /// as one instruction (CR 101.4, 118.12a, 608.2e). Every payment is its own occurrence. One whose payer has left the
    /// game (CR 800.4a), or that its payer can't pay together with their earlier payments here (CR 118.3), is not made,
    /// and its permanent is destroyed. The caller asks the choices in APNAP order before this call.
    fn pay_life_with_permanents(&mut self, source: ObjectId, permanents: &[ObjectId], payments: &[(PlayerId, u32, ObjectId)]);

    /// `player` loses life (CR 119.3): none, if a static ability says they can't (CR 119.8) or their life total can't change
    /// (CR 119.7). An `amount` of none or fewer loses none and gains none (CR 107.1b: "loses life equal to its power" with a
    /// power below zero is no life).
    fn lose_life(&mut self, player: PlayerId, amount: i32);
    /// The life losses of one instruction, simultaneously (CR 101.4, 119.3): each pair is a player and the amount they
    /// lose, determined before this call (CR 608.2h). Positive amounts for the same player are added; none or fewer do
    /// nothing. Prohibitions and replacements apply in APNAP order before any of the instruction's life totals change,
    /// then the changes are announced together (CR 603.2c). Returns the actual life lost: only final negative changes,
    /// not blocked losses or losses replaced with gains. Gul Dukat, Colonial Prefect; Archfiend of Despair.
    fn lose_life_together(&mut self, losses: &[(PlayerId, i32)]) -> i32;
    /// Carries out `event`, which judges what can be done and does it as one event, such as a cost paid whole or not at all (CR
    /// 118.3): both see the same game. A player may leave the game at a question of what it does, which of two replacement
    /// effects applies first (CR 104.3a, 616.1), and take an object of it along (CR 800.4a) before any of it has happened; `event` is
    /// then carried out from its start, without them. Scavenger's Talent's three permanents; Wall of Shards's life for each age
    /// counter.
    fn one_event(&mut self, event: &mut dyn FnMut(&mut dyn Game));
    /// One instruction whose `parts` happen at once (CR 101.4; [`Together`] says what each is): each change of life its own
    /// occurrence, never added to another (unlike `lose_life_together`'s) - replaced on its own, in APNAP order, and announced as
    /// its own `LifeChange` (CR 603.2c: "whenever a player loses life" triggers for each, "whenever one or more players lose
    /// life" once) - and the damage one damage event, as `damage_together` deals it (CR 120.2). Every replacement and
    /// prohibition of every part is judged against the game as it is before any part happens (CR 616.1), then they all happen
    /// and are announced together: a permanent that leaves in it doesn't see its damage (CR 603.10). Returns the life lost by
    /// the changes of life. Rottenmouth Viper; an exchange of life totals (`exchange::life_totals`, CR 701.12c); Worms of the
    /// Earth's sacrifices and damage. What a replacement or prevention effect does with the others on its event, its `then`
    /// returns instead ([`ReplacementThen`]).
    fn together(&mut self, parts: &[Together]) -> i32;
    /// "`player`'s life total becomes `total`" (CR 119.5): they gain or lose the difference, so a player who can't gain life
    /// keeps a total lower than `total` (CR 119.7).
    fn set_life_total(&mut self, player: PlayerId, total: i32);
    /// Each opponent of `player` still in the game loses `amount` life simultaneously (CR 101.4, 119.3), through
    /// `lose_life_together`. Returns the actual life lost, excluding blocked losses and losses replaced with gains.
    fn each_opponent_loses_life(&mut self, player: PlayerId, amount: i32) -> i32;
    fn add_mana(&mut self, player: PlayerId, mana: Mana, amount: u32);
    /// Adds a full-width count in any combination of the listed colors (CR 106.4, 608.2d):
    /// independently choose each unit, in successive wire-sized requests. Wizard's Rockets and
    /// Vivi Ornitier use this exact procedure. It never summarizes an opaque caller's later steps.
    fn add_mana_in_any_combination(&mut self, asker: &Asker, colors: ColorSet, count: u32) -> Result<(), Suspend>;
    /// `add_mana_in_any_combination`, all of the mana limited by `restriction` if it has one (CR 106.6) and lasting as `lasts`
    /// says (CR 106.4, 500.5): Klauth, Unrivaled Ancient's "add X mana in any combination of colors. Spend this mana only to
    /// cast spells. Until end of turn, you don't lose this mana as steps and phases end."
    fn add_mana_in_any_combination_with(
        &mut self,
        asker: &Asker,
        colors: ColorSet,
        count: u32,
        restriction: Option<ManaRestriction>,
        lasts: ManaLasts,
    ) -> Result<(), Suspend>;
    /// The player loses all unspent mana (CR 106.4, 609.1): normal, restricted and extended-duration mana alike.
    /// Unlike step/phase emptying, this ignores rules keeping mana as steps and phases end. Returns the lost types,
    /// for an instruction that counts them ("add an amount of {C} equal to the amount of mana lost this way", Pygmy Hippo).
    fn empty_mana_pool(&mut self, player: PlayerId) -> ManaPool;
    /// "[`from`] loses all unspent mana and [`to`] adds the mana lost this way" (CR 106.13: Drain Power): the mana `from`
    /// loses (`empty_mana_pool`: none that becomes other mana instead) is put into `to`'s pool, the same mana - what produced
    /// it, and what that was as it did, its restrictions (CR 106.6) and the "when that mana is spent" ability it carries
    /// unchanged. `from` and `to` may be one player, whose pool is then as it was. That "you don't lose this mana as steps and
    /// phases end" was said of `from`, and of nobody else: another player's pool loses it as any mana (CR 500.5).
    fn give_unspent_mana(&mut self, from: PlayerId, to: PlayerId);
    /// "[Player] activates a mana ability of [a permanent]" as the effect of `source` resolves (CR 117.2e, 605.3a): the player
    /// activates one mana ability of one of `of`, choosing which permanent, which ability and its color, mode or amount, as
    /// any mana ability is activated - its whole cost paid (CR 602.2b), its tapping for mana triggering and replaced (CR
    /// 106.12). Not declined: the effect says to. The permanent whose ability was activated, or `None` when none of `of` has a
    /// mana ability that can be activated now (CR 118.3, 602.5, 609.3). Drain Power's and Pygmy Hippo's "activates a mana
    /// ability of each land they control" ask it once for each land still owed.
    fn activate_a_mana_ability_of(&mut self, player: PlayerId, source: ObjectId, of: &[ObjectId]) -> Result<Option<ObjectId>, Suspend>;
    /// Adds mana that lasts until the end of combat (CR 106.4, 500.5a): not lost as the steps before it end.
    fn add_mana_until_end_of_combat(&mut self, player: PlayerId, mana: Mana, amount: u32);
    /// Adds mana that lasts until the end of the turn (CR 106.4, 500.5a): not lost as the steps and phases before it end.
    fn add_mana_until_end_of_turn(&mut self, player: PlayerId, mana: Mana, amount: u32);
    /// Adds mana that can only be spent as `restriction` allows (CR 106.6).
    fn add_restricted_mana(&mut self, player: PlayerId, mana: Mana, amount: u32, restriction: ManaRestriction);
    /// Adds mana limited by `restriction` if it has one (CR 106.6) that lasts as `lasts` says (CR 106.4, 500.5): lost as the
    /// step it was added in ends (`ManaLasts::Step`, plain `add_mana` and `add_restricted_mana`), as the combat phase ends
    /// (CR 500.5a) or as the turn's cleanup step ends ("until end of turn, you don't lose this mana as steps and phases end").
    /// Restricted mana that lasts is still spent only as its restriction allows on every later step it stays for.
    fn add_mana_with(&mut self, player: PlayerId, mana: Mana, amount: u32, restriction: Option<ManaRestriction>, lasts: ManaLasts);
    /// Puts `amount` counters of one kind on an object, as the effect being carried out does (CR 609.1, 122.6): put by the
    /// player whose effect it is (CR 608.2, 122.6a) - the controller of the spell or ability resolving, of the replacement
    /// effect applying, or the player doing the action - and through the replacement effects of counters being put
    /// (CR 614.1a). An `amount` of none or fewer puts none and takes none off (CR 107.1b): "put X counters on it, where X is
    /// its power" with a power below zero is no counters. Taking counters off is `remove_counters`.
    fn add_counters(&mut self, object: ObjectId, kind: CounterKind, amount: i32);
    /// Put counters through replacements, then enforce this effect's maximum resulting total before placement (CR 101.2).
    /// The maximum restricts only this placement and never removes counters already on the object above it.
    fn add_counters_with_limit(&mut self, object: ObjectId, kind: CounterKind, amount: i32, maximum_total: i32);
    /// Puts counters on several objects, or of several kinds on one, as one instruction of the effect being carried out does
    /// (CR 608.2, 101.4, 122.6): one simultaneous event, which "whenever one or more counters are put on one or more ..." sees
    /// once (CR 603.2c). Each entry is `amount` counters of a kind on an object; entries for one object are one placement on
    /// it, its replacements applying once. Each object's counters go through the replacement effects of counters being put on it (CR 614.1a), all of them
    /// before any is put on; then they are put on and announced together. Put by the player `add_counters` names; an object
    /// that has changed zones (CR 400.7) or an amount of none or fewer gets none. "Put a +1/+1 counter on each creature you
    /// control", proliferate's permanents, "two +1/+1 counters and a flying counter on it".
    fn add_counters_together(&mut self, counters: &[(ObjectId, CounterKind, i32)]);
    /// `add_counters` where the effect names the player who puts them (CR 122.6, 608.2c): "target opponent blights 2"
    /// (CR 701.68a), "its controller amasses" (CR 701.47a), "that player puts ... counters". The counters are that player's
    /// in every replacement effect (Innkeeper's Talent's and Vorinclex's "if you would put") and trigger ("whenever you put
    /// one or more counters") that asks who put them; everything else the effect does stays its controller's.
    fn add_counters_by(&mut self, by: PlayerId, object: ObjectId, kind: CounterKind, amount: i32);
    /// Pays a resolving counter cost on already chosen objects (CR 118.3, 118.11, 118.12a). Thelon's Chant and Tourach's
    /// Chant put a -1/-1 counter on a creature the payer chooses; Sheltering Ancient's cumulative upkeep puts +1/+1
    /// counters on chosen opposing creatures. Selection and the choice whether to pay belong to the caller, using the
    /// resolving ability's original source; neither the payer nor an object's controller becomes that source.
    /// Each row is one placement/cost component, including repeated recipients. Every positive placement must be legal
    /// before any is paid; negative amounts, stale/phased recipients and counter bans make the whole payment fail.
    /// Zero amounts do nothing. Replacements apply as to a cost, and a replacement leaving no counters still pays it.
    /// This is not the blight keyword action. Whether the cost was paid, independently of its final counter quantities.
    fn pay_counter_cost(&mut self, payer: PlayerId, puts: &[(ObjectId, CounterKind, i32)]) -> bool;
    /// Pays a resolving cost of several parts, each putting cards already chosen on the bottom of their owners' libraries (CR
    /// 118.3, 702.24a): one after another in the order given, each a move of its own whose cards go there in their order. All of it
    /// or none: nothing is paid where a card is no longer where it was, also where it left with a player who leaves the game as a part
    /// is paid (CR 800.4a). Whether it was paid. Jötun Grunt's cumulative upkeep.
    fn pay_bottom_cost(&mut self, payer: PlayerId, parts: &[Vec<ObjectId>]) -> bool;
    /// `add_counters_together` where each entry names the player who puts its counters (CR 122.6, 101.4): "each player puts
    /// ...", "each opponent blights 1". One simultaneous event; entries for one object by one player are one placement on it.
    fn add_counters_together_by(&mut self, counters: &[(PlayerId, ObjectId, CounterKind, i32)]);
    /// "Move" up to `amount` counters of one kind from `from` onto `to` (CR 122.5): each is removed from the first object and
    /// put onto the second, through the replacement effects of counters being put and from `from` the player doing it. If either
    /// action isn't possible - the objects are the same, `from` has none of the kind, `to` can't have counters of that kind put on
    /// it (Solemnity, Melira, Sylvok Outcast), or either is no longer where it was (CR 400.7) or has phased out - no counter is
    /// removed from or put onto anything. Says how many came off `from`: none when nothing could be moved. Tester of the
    /// Tangential, Costume Closet, Explorer's Cache, Nesting Grounds, Bioshift, Daghatar the Adamant.
    fn move_counters(&mut self, from: ObjectId, to: ObjectId, kind: CounterKind, amount: i32) -> i32;
    /// "Move all counters from `from` onto `to`" (CR 122.5): every counter of every kind on `from` removed from it (each kind
    /// its own removal) and put onto `to` as one instruction - one placement of every kind together, which the replacement
    /// effects of counters being put apply to once (CR 614.1a) and "whenever one or more counters are put" sees once
    /// (CR 603.2c). Each kind is judged as `move_counters` judges its one: a kind `to` can't have put on it stays on `from`
    /// while the rest move, and nothing moves onto the same object or if either is no longer where it was (CR 400.7) or has
    /// phased out. Says how many came off `from`, every kind together. The Ozolith, Fate Transfer, Nexus Mentality.
    fn move_all_counters(&mut self, from: ObjectId, to: ObjectId) -> i32;
    /// Counters moved by one instruction (CR 122.5): each `(from, to, kind, amount)` moves up to `amount` counters of `kind`
    /// from `from` onto `to`, each judged as `move_counters` judges its one, against the state before any counter moves - a
    /// move that can't happen leaves its counters where they are while the others go ahead - and moves drawing on one
    /// object's counters of one kind share what it has, in the order given. What came off goes on as one placement on each
    /// recipient, its replacement effects applying once however many objects its counters came from (CR 614.1a), all put
    /// together as one event "whenever one or more counters are put on one or more ..." sees once (CR 603.2c). Says how many
    /// came off, every move together. One onto several: Forgotten Ancient; several onto one: Aetherborn Marauder, Slippery
    /// Bogbonder.
    fn move_counters_together(&mut self, moves: &[(ObjectId, ObjectId, CounterKind, i32)]) -> i32;
    /// Removes up to `amount` counters of one kind from an object (CR 122.1) and says how many came off: none from an
    /// object that has changed zones (CR 400.7). It answers "if you do" and "for each counter removed this way", as Dawn of a
    /// New Age and Coalition Relic ask.
    fn remove_counters(&mut self, object: ObjectId, kind: CounterKind, amount: i32) -> i32;
    /// "Remove up to `maximum` counters from target creature" as the effect resolves (CR 608.2d, 122.1): `player` (the
    /// effect's controller) chooses which of the counters on `object`, of any kinds and how many of each, from none to
    /// `maximum` in all, asked as `RequestKind::RemoveCounters` with `up_to`, and they come off. `source` is the spell or
    /// ability. Nothing is asked of an object with no counters, or one that has changed zones (CR 400.7). Says how many
    /// came off, for "for each counter removed this way" (Hex Parasite). Heartless Act, Hex Parasite, Price of Betrayal.
    fn remove_counters_up_to(&mut self, player: PlayerId, source: ObjectId, object: ObjectId, maximum: u32) -> Result<u32, Suspend>;
    /// "Remove a counter from a [permanent] you control" as the effect resolves (CR 608.2d, 122.1): `player` chooses one counter
    /// of any kind on any of `permanents` (the ones the effect may take it from), asked as `RequestKind::RemoveCounters`, and it
    /// comes off. Whether one did, for "if you do": none when none of them has a counter or has changed zones (CR 400.7).
    /// Mister Hyde, Monster Within, Sanctuary Warden and Chisei, Heart of Oceans print it.
    fn remove_a_counter_from_among(&mut self, player: PlayerId, source: ObjectId, permanents: &[ObjectId]) -> Result<bool, Suspend>;
    /// Chooses one kind of counter already on `object`, without removing it (CR 122.1, 608.2d). No choice when the object
    /// has changed zones, phased out, or has no counters; otherwise the sole kind is automatic and several kinds are asked.
    fn choose_counter_kind(&mut self, player: PlayerId, source: ObjectId, object: ObjectId) -> Result<Option<CounterKind>, Suspend>;
    /// `choose_counter_kind` for a cost that removes a counter of any kind from `object` (CR 118.3, `pay::source::REMOVE_A_COUNTER`):
    /// the payer may give the payment up instead (CR 734.1), and `None` is that or no counter there.
    fn choose_counter_kind_to_pay(&mut self, player: PlayerId, source: ObjectId, object: ObjectId) -> Result<Option<CounterKind>, Suspend>;
    /// "Remove `total` counters from among [permanents]" as a cost (CR 118.3, 122.1, `pay::chosen::REMOVE_COUNTERS_AMONG`): `payer`
    /// chooses which counters on `permanents` - of `kind`, or of any kinds - and how many of each, exactly `total` in all, asked as
    /// `RequestKind::RemoveCounters` even when the choice is forced, and they come off. The permanents they came off, each once, in
    /// the order chosen; `None` where too few are there, or the payer gives the payment up instead (CR 734.1).
    fn remove_counters_to_pay(&mut self, payer: PlayerId, source: ObjectId, permanents: &[ObjectId], kind: Option<CounterKind>, total: u32) -> Result<Option<Vec<ObjectId>>, Suspend>;
    /// `payer` puts `amount` counters of `kind` on `object` to pay a cost (CR 118.3, 602.2b: `pay::source::PUT_COUNTERS`, a loyalty
    /// cost's +N): through the replacement effects of counters being put (CR 614.1a), not those of counters an effect puts.
    fn put_counters_to_pay(&mut self, payer: PlayerId, object: ObjectId, kind: CounterKind, amount: u32);
    /// `payer` pays `amount` life as a cost (CR 119.4, 118.3: `pay::drawn::LIFE`), which they can pay, the core having judged it: a
    /// life payment, which the effects that replace paying life see (Ashiok, Wicked Manipulator).
    fn pay_life(&mut self, payer: PlayerId, amount: u32);
    /// `payer` pays `amount` energy counters as a cost (CR 107.14, 122.1: `pay::drawn::ENERGY`), which they have.
    fn pay_energy(&mut self, payer: PlayerId, amount: u32);
    /// A continuous effect from `source` on `affected` begins (CR 611.2). It is controlled by the controller of the spell or
    /// ability whose instruction makes it (CR 611.2a, 113.8) - or of the replacement effect or mana ability being carried
    /// out - whoever controls `source` by then: The One Ring's "you gain protection from everything" is its caster's though
    /// another player has taken the Ring before the trigger resolves (CR 603.7d's reasoning), and a goad stays the goader's
    /// (CR 701.15b).
    ///
    /// The changes of layers (CR 613.1) one instruction makes from one source (`one_instruction`, `instruction`; an
    /// `add_effect` outside one is an instruction of its own) are one continuous effect (CR 611.2a, 613.6): "loses all
    /// abilities and becomes a green Elk creature with base power and toughness 3/3", "gets +2/+2 and gains flying". They
    /// take one timestamp (CR 613.7b), and in each layer its parts on an object apply as one: an effect that depends on it
    /// (CR 613.8a: Arcane Adaptation on what the Elk effect makes a creature) waits for all of it (CR 613.8b). An instruction
    /// that ends (`end_sentence`) ends the effect: the next sentence's is another, at a later timestamp.
    fn add_effect(&mut self, source: ObjectId, affected: ObjectId, kind: EffectKind, duration: Duration);
    /// An effect about `controller` and not an object (`EffectKind::outlives_affected`), for the player who controls the
    /// resolving ability or spell (CR 109.5: "you") even if its source has since changed hands or left.
    fn add_player_effect(&mut self, controller: PlayerId, source: ObjectId, kind: EffectKind, duration: Duration);
    /// Whether `player` can't gain control of the permanent `permanent` now (CR 101.2, 613.1b): a static ability says so
    /// (`CardDef::control_bans`: Guardian Beast's "other players can't gain control of them").
    fn cant_gain_control(&self, player: PlayerId, permanent: ObjectId) -> bool;
    /// `player` gains control of a permanent (CR 108.4, 613.1b) for `duration`, by `source`'s spell or ability. Whether they
    /// control it now ("if they do", CR 608.2c): not if it has left the battlefield (CR 400.7), they have left the game
    /// (CR 800.4b), or they can't gain control of it (`cant_gain_control`, CR 101.2). Several permanents changing hands by
    /// one action are `gain_control_of_all`, never a loop of these.
    fn gain_control(&mut self, source: ObjectId, permanent: ObjectId, player: PlayerId, duration: Duration) -> bool {
        self.add_effect(source, permanent, EffectKind::Control(player), duration);
        self.obj(permanent).became.is_none() && self.is_on_battlefield(permanent) && self.controller(permanent) == player
    }
    /// `player` gains control of each of `permanents` for `duration`, by `source`'s spell or ability: one action on a set of
    /// permanents ("gain control of all artifacts that player controls", "of up to two target creatures", "an opponent gains
    /// control of them"), so they change hands at once (CR 611.2c, 613.1b) - one simultaneous event (CR 603.2c) whose triggers
    /// are looked for once, and an ability that triggers on a player losing control of one looks back to the game just
    /// before all of them (CR 603.10d; Zidane, Tantalus Thief taken with another permanent triggers for both) - never one
    /// after another, as a loop of `gain_control` calls would make them. One instruction (`one_instruction`): its effects
    /// are one continuous effect, at one timestamp (CR 613.6, 613.7b). A permanent `gain_control` would pass over is passed
    /// over. Those of them `player` controls once it is done ("each one they gained control of this way", CR 608.2c), in
    /// the order given.
    fn gain_control_of_all(&mut self, source: ObjectId, permanents: &[ObjectId], player: PlayerId, duration: Duration) -> Vec<ObjectId> {
        let _ = self.one_instruction(&mut |g| {
            g.settle_once(&mut |g| {
                for &permanent in permanents {
                    g.add_effect(source, permanent, EffectKind::Control(player), duration);
                }
            });
            Ok(())
        });
        permanents
            .iter()
            .copied()
            .filter(|&permanent| self.obj(permanent).became.is_none() && self.is_on_battlefield(permanent) && self.controller(permanent) == player)
            .collect()
    }
    /// The controllers of two permanents exchange control of them (CR 701.12a), with no end. The exchange is all or nothing:
    /// if either is not on the battlefield, both are controlled by one player (CR 701.12b), or either player can't gain
    /// control of the other's permanent (`cant_gain_control`, CR 101.2), nothing changes hands. Whether it happened.
    fn exchange_control(&mut self, source: ObjectId, first: ObjectId, second: ObjectId) -> bool {
        let on_battlefield = |g: &Self, id: ObjectId| g.obj(id).became.is_none() && g.is_on_battlefield(id);
        if !on_battlefield(self, first) || !on_battlefield(self, second) {
            return false;
        }
        let (a, b) = (self.controller(first), self.controller(second));
        // "If the entire exchange can't be completed, no part of the exchange occurs" (CR 701.12a): both halves are judged
        // before either is made.
        if a == b || self.cant_gain_control(b, first) || self.cant_gain_control(a, second) {
            return false;
        }
        // One exchange (CR 701.12a): nothing is settled between its halves, and the state triggers judge it once it is done,
        // not with one permanent given and the other not yet taken.
        let _ = self.one_instruction(&mut |g| {
            g.settle_once(&mut |g| {
                g.gain_control(source, first, b, Duration::Indefinite);
                g.gain_control(source, second, a, Duration::Indefinite);
            });
            Ok(())
        });
        true
    }
    /// Carries out `instruction` as one instruction (CR 608.2c): what continuous effects say of control and "for as long
    /// as" durations is settled once it has finished, not between its parts (an exchange of control's two halves), and so is
    /// which card a library played with its top card revealed shows (CR 401.5): cards put there by one call and ordered by
    /// the next show only the top they end with (Doomsday).
    fn settle_once(&mut self, instruction: &mut dyn FnMut(&mut dyn Game));
    /// Carries out `f`, several calls that are one instruction of a card's text, as one: what changes the game with no event
    /// (an effect beginning, an object becoming a copy) is judged by the state triggers once it is all done (CR 603.8), not
    /// part-way - an "each" or "all" is never judged half-applied (CR 611.2c). Animating a permanent (types, power and
    /// toughness, abilities), "gets +2/+2 and gains flying", and an exchange of control are each one. [`instruction`] is the
    /// same for code that asks nothing.
    ///
    /// A resolution that changes the game with no event more than once says, between each two such changes, either this or
    /// [`Game::end_sentence`]: which calls are one instruction only the card's text knows, and under `CANTRIP_VERIFY` a
    /// resolution that says neither is refused, so the scenarios find a card that has not said it.
    ///
    /// The continuous effects it begins from one source are one effect (`add_effect`, CR 613.6): one timestamp, and one
    /// application in each layer. Two sentences are two instructions, never one.
    fn one_instruction(&mut self, f: &mut dyn FnMut(&mut dyn Game) -> Result<(), Suspend>) -> Result<(), Suspend>;
    /// An instruction of the card's text ends here - a sentence, or a "then" (CR 608.2c: the instructions are followed in
    /// order): what it changed with no event is judged by the state triggers now (CR 603.8), before the next one, and a
    /// continuous effect begun after it is another effect than one begun before (`add_effect`, CR 613.6). See
    /// [`Game::one_instruction`] for when a card says it.
    fn end_sentence(&mut self);
    /// Counters a spell (CR 701.5): it leaves the stack for its owner's graveyard, or exile if it was flashed back.
    fn counter(&mut self, spell: ObjectId);
    /// Counters a spell with "if that spell is countered this way, put it [`to`] instead of into that player's graveyard": its
    /// owner's hand, the top or bottom of their library, or exile (CR 701.6a). The "instead" is a replacement of the move to the
    /// graveyard (CR 614.1a), which the spell's controller orders with the spell's own and the others (CR 616.1).
    fn counter_to(&mut self, spell: ObjectId, to: CounterTo);
    /// A spell on the stack changes controllers (CR 112.2): it resolves for `player`, and "you" in it means them. Its
    /// targets, modes and X stay as they were chosen.
    fn change_controller(&mut self, spell: ObjectId, player: PlayerId);
    /// A spell on the stack is exiled instead of put into its owner's graveyard as it leaves the stack (CR 614.1a): the effect
    /// that has it so applies as the spell resolves (CR 608.2n), set after the cast - a spell that is countered still goes to
    /// the graveyard, as it does not resolve (CR 701.6a). A spell no longer on the stack is left alone.
    fn exile_spell_instead(&mut self, spell: ObjectId, instead: ExileInstead);
    /// "You may choose new targets for target spell or ability" (CR 115.7d-f): `chooser` may choose new targets for the spell
    /// (a `Target::Object`) or the activated or triggered ability (a `Target::Ability`) on the stack. Each target may be
    /// kept, even an illegal one, or changed to another legal one; only the completed set is judged (CR 115.7e), and a
    /// divided total keeps its division (CR 115.7f). A target with no other choice is not asked about; nothing happens to
    /// what is not on the stack or has no targets. Each new target becomes a target of it. A card's "target spell or
    /// ability" is its target as it is (`item.target(n)`); a spell it knows only by its object is `Target::Object(spell)`.
    fn choose_new_targets(&mut self, of: Target, chooser: PlayerId) -> Result<(), Suspend>;
    /// "Change the target of target spell or ability" (CR 115.7a): the spell or ability (a `Target::Object` spell or a
    /// `Target::Ability`) on the stack has each of its targets changed to another legal one, `chooser` choosing; if any has no
    /// other legal target, none changes. A target with one other choice is not asked.
    fn change_target(&mut self, of: Target, chooser: PlayerId) -> Result<(), Suspend>;
    /// "Change the target of target spell ... The new target must be a [kind]" (CR 115.7a): [`Game::change_target`], each new
    /// target also one `new` allows - "a player" (Rebound, Reflecting Mirror), "a creature" (Silver Wyvern). Each target can
    /// be changed only to another legal target that `new` allows; if any has none, none changes.
    fn change_target_where(&mut self, of: Target, chooser: PlayerId, new: fn(&dyn Query, Target) -> bool) -> Result<(), Suspend>;
    /// "Change a target of target spell or ability to [this]" (CR 115.7b): one target of the spell or ability (a
    /// `Target::Object` spell or a `Target::Ability`) on the stack becomes `to`, if `to` is a legal target for it and the
    /// change leaves its other targets legal; `chooser` chooses which when more than one may change. A target that already
    /// is `to` stays, and nothing changes if no target can, or if `to` has left the battlefield. Spellskite.
    fn change_a_target_to(&mut self, of: Target, to: ObjectId, chooser: PlayerId) -> Result<(), Suspend>;
    /// A spell leaves the stack without being countered (CR 400.3) for its owner's hand, library or exile: Sink into
    /// Stupor, Subtlety. A spell that can't be countered goes too.
    fn remove_spell(&mut self, spell: ObjectId, to: CounterTo);
    /// Counters whatever spell or ability of `object` is on the stack (CR 701.6), at `hint` if it is still there.
    fn counter_item(&mut self, object: ObjectId, hint: usize);
    /// Counters several spells and abilities with one instruction (CR 701.6, 608.2c), each `(object, hint)` found as
    /// [`Game::counter_item`] finds it: the spells go to their owners' graveyards together, so an ability that triggers on "one
    /// or more" of them triggers once (CR 603.2c). Glen Elendra's Answer ("counter all spells your opponents control and all
    /// abilities your opponents control"), Counterflux overloaded ("counter each spell you don't control"). What can't be
    /// countered stays (CR 101.2); returns how many were countered.
    fn counter_items(&mut self, items: &[(ObjectId, usize)]) -> u32;
    /// Whether countering what `countered` names would counter it now (CR 101.2, 701.6a), judged as the counters above judge
    /// it: a spell (`Target::Object`) on the stack that can't be countered stays - printed, given by a static ability, marked
    /// as it was cast (Mistrise Village) or taken in by a resolved rule (Veil of Summer) - and so does an ability (a
    /// `Target::Ability`, by its stack serial) a static ability keeps from being countered (Spider-Punk). False for what is no
    /// longer on the stack. What a "counter it unless [they pay]" question says declining does is worded by it
    /// (`intrinsic::counter_unless_question`).
    fn can_be_countered(&self, countered: Target) -> bool;
    fn reveal(&mut self, player: PlayerId, cards: &[ObjectId]);
    /// Reveal objects until the current instruction is finished with them (CR 701.20a), including while it asks questions.
    /// Each successful call must be paired with `end_effect_reveal` once the revealed objects are no longer relevant.
    fn begin_effect_reveal(&mut self, player: PlayerId, cards: &[ObjectId]);
    /// End the most recent matching effect reveal; a zone change also ends visibility of its old object.
    fn end_effect_reveal(&mut self, cards: &[ObjectId]);
    /// Whether target `slot` of the resolving item is still legal (CR 608.2b).
    fn target_legal(&self, item: &StackItem, slot: usize) -> bool;
    /// A cost paid as the spell or ability resolves (CR 118.12, 608.2d): "[payer] may pay [cost]. If they do, ...", and
    /// "... unless [payer] pays [cost]" (CR 118.12a). `cost` is its mana and its life (`cost("{W}{B}").and(life(2))`), one
    /// payment shown whole: the payer may make mana for it while asked (CR 605.3a), and may pay only once the pool covers
    /// the mana and their life total the life, judged as it is paid (CR 118.3, 119.4) - a payer without the life is not
    /// asked, and one whose mana ability costs them the life they needed (a painland) can only decline. `subject` is what
    /// the payment is about, and `question` says what paying does, in the card's words (`{cost}` and `{subject}` where
    /// the cost and the subject's name go), its verb what the bots read it by. Whether it was paid: "if they do" (CR
    /// 118.12) asks exactly that, not what the paid-for effect did. An {X} the text defines ("unless its controller pays
    /// {X}, where X is ...", CR 107.3c) is `ManaCost::defined_x`: the payer pays it at that X or declines, and chooses nothing,
    /// and it is a cost that contains {X} at any X, 0 included, asked even then (CR 118.5). `asker.controller` pays it, and it
    /// is asked as `asker` says: the spell or ability resolving (`Query::item_asker`), or the static ability whose
    /// replacement asks it (`Query::enters_asker`, the asker a replacement is given) - `asker.source` is the object its
    /// words call "this" (CR 118.12, 612).
    fn may_pay(&mut self, asker: Asker, subject: ObjectId, cost: crate::card::Cost, question: &'static Question) -> Result<bool, Suspend>;
    /// `may_pay` whose words are chosen afresh each time the payment asks (`Wording`): a mana ability activated while it
    /// is paid may change what declining does (sacrificing Frenzied Baloth to Ashnod's Altar makes the creature spell it
    /// kept from being countered counterable), and the question says what is true then.
    fn may_pay_worded(&mut self, asker: Asker, subject: ObjectId, cost: crate::card::Cost, wording: Wording) -> Result<bool, Suspend>;
    /// `may_pay` whose "exile it" (`Cost::exile_self`) is more than one object: `source` and `with`, every object a merged
    /// permanent became as it left the battlefield (CR 731.3c: the same action is taken on each). They are exiled together
    /// as that part is paid, and none of them pays another part of the cost (CR 118.3): collect evidence never exiles one
    /// of them. Paying is offered only while each of them can be exiled. Lamplight Phoenix's "you may exile it and collect
    /// evidence 4".
    fn may_pay_exiling(&mut self, asker: Asker, with: &[ObjectId], cost: crate::card::Cost, question: &'static Question) -> Result<bool, Suspend>;
    /// Pay the cumulative upkeep cost while its keyword ability resolves (CR 702.24a, 106.6).
    fn may_pay_cumulative_upkeep(&mut self, asker: Asker, subject: ObjectId, cost: crate::card::Cost, question: &'static Question) -> Result<bool, Suspend>;
    /// "You may pay {X}" and "unless [payer] pays {X}" (CR 118.12, 608.2d) where the text leaves X to the payer (CR 107.3f),
    /// the cost keeping its {X} whatever X is (`PayX`): X is chosen as it is paid, in one question that raises and lowers it
    /// and makes mana - any X from 0 up, and no higher than the text's bound where it has one ("X can't be greater than
    /// ..."). An X the text defines (CR 107.3c: "where X is the number of +1/+1 counters on it") is no choice: that cost is
    /// `ManaCost::defined_x`, paid with `may_pay`. `cost` is the cost with its {X} (`cost("{X}")`), and `question` what
    /// paying does, as for `may_pay`. The X paid - 0 included, which is still paying (CR 118.5) - or `None` when the payer
    /// declined or could not pay: "if you do" and "when you do" ask whether it was paid (CR 118.12, 603.12), and a reflexive
    /// ability that reads X is given it (`reflexive_trigger_counted`). A removal of X counters from the source
    /// (`pay::source::REMOVE_X_COUNTERS`) chooses only counters actually available, including fixed removals in the same cost; it asks for no mana abilities unless the
    /// cost also includes mana.
    fn may_pay_x(&mut self, asker: Asker, subject: ObjectId, cost: crate::card::Cost, x: crate::card::PayX, question: &'static Question) -> Result<Option<u32>, Suspend>;
    /// `may_pay_x` whose words are chosen afresh each time the payment asks, as `may_pay_worded`'s are.
    fn may_pay_x_worded(&mut self, asker: Asker, subject: ObjectId, cost: crate::card::Cost, x: crate::card::PayX, wording: Wording) -> Result<Option<u32>, Suspend>;
    /// `may_pay` for a cost of one part whose size the payer sets as they pay it ("you may discard one or more land cards",
    /// `pay::chosen::DISCARD_ONE_OR_MORE`; "you may exile any number of tokens"): how many objects it took, read from the
    /// payment's receipts, or `None` when the payer declined - the "that many" of a reflexive "when you do" (CR 603.12,
    /// `reflexive_trigger_counted`).
    fn may_pay_counted(&mut self, asker: Asker, subject: ObjectId, cost: crate::card::Cost, question: &'static Question) -> Result<Option<u32>, Suspend>;
    /// "You may pay [mana] up to `most` times" (`ANY_NUMBER_OF_TIMES`: "any number of times") as the effect resolves (CR
    /// 118.12, 608.2d): one payment whose number the payer chooses as they pay it, from 1 up to `most`, in one question that
    /// raises and lowers it and makes mana, and pays `mana` that many times over. How many times it was paid, 0 when the
    /// payer declined: "when you pay this cost one or more times" (CR 603.12a) triggers once for any number above 0, and
    /// is given it (`reflexive_trigger_counted`): "that many".
    fn may_pay_times(&mut self, asker: Asker, subject: ObjectId, mana: ManaCost, most: u32, question: &'static Question) -> Result<u32, Suspend>;
    /// Whether `card` could be cast now by the ability's controller as an effect resolves (CR 608.2g), from where it
    /// is: it is not a land and has a legal target for every target it needs. The mana is not asked: a player who
    /// finds they cannot pay gives the cast up (CR 734.1). Judged for a cast without paying its mana cost, X 0 (CR
    /// 107.3b): a ban on spells some X would lift (CR 601.3a, Brisela's "mana value 3 or less") still forbids it. A cast
    /// that pays its costs, X announced, asks `cast_ways_during_resolution_as` with its terms.
    fn could_cast_during_resolution(&mut self, card: ObjectId) -> bool;
    /// `could_cast_during_resolution` for `player`, who the effect has cast it (`CastTerms::caster`; CR 608.2g): judged for
    /// them - their targets, what keeps them from casting spells - rather than for the effect's controller.
    fn could_cast_during_resolution_by(&mut self, card: ObjectId, player: PlayerId) -> bool;
    /// Whether the resolving effect's controller could play `card` as a land now (CR 305.1, 608.2g): it is their own turn
    /// (CR 305.3) and they have a land play left (CR 305.2); the phase and the stack do not matter.
    fn could_play_land_during_resolution(&self, card: ObjectId) -> bool;
    /// The resolving effect's controller plays `card` as a land from where it is (CR 305.1, 608.2g), counted as one of the
    /// turn's land plays (CR 305.2a). The effect has already asked whether to ("you may play"). The new object, or none if
    /// it could not be played.
    fn play_land_during_resolution(&mut self, card: ObjectId) -> Result<Option<ObjectId>, Suspend>;
    /// The ways `player` could play `card` as a land now as an effect resolves (CR 305.1, 608.2g): 0 for the card as itself, a
    /// land card, and `WAY_BACK_FACE` for the land back face of a modal double-faced card (CR 712.9). None unless it is
    /// `player`'s own turn (CR 305.3) and they have a land play left (CR 305.2); the phase and the stack do not matter.
    fn land_ways_during_resolution_by(&self, card: ObjectId, player: PlayerId) -> Vec<u8>;
    /// `player` plays `card` as a land from where it is as an effect resolves (CR 305.1, 608.2g), the way `way` names
    /// (`land_ways_during_resolution_by`), counted as one of the turn's land plays (CR 305.2a): "the player plays that card"
    /// (Word of Command), where the effect has a player other than its controller play it. The new object, or none if it
    /// could not be played.
    fn play_land_during_resolution_by(&mut self, card: ObjectId, player: PlayerId, way: u8) -> Result<Option<ObjectId>, Suspend>;
    /// The resolving effect's controller casts `card` from where it is (CR 608.2g, 601.2): its targets are chosen and
    /// its costs paid as for any cast, for `instead` rather than its mana cost if given (CR 118.9: madness). Whether
    /// it was cast; a cast the player gives up (CR 734.1) leaves the card where it was.
    fn cast_during_resolution(&mut self, card: ObjectId, instead: Option<ManaCost>) -> Result<bool, Suspend>;
    /// The same, with terms (CR 608.2g): mana of any type may pay for it, an instant or sorcery is exiled instead of
    /// going to a graveyard.
    fn cast_during_resolution_as(&mut self, card: ObjectId, terms: CastTerms) -> Result<bool, Suspend>;
    /// The cast `cast_during_resolution_as` would make of `card` by `terms` now, to be tried on a hidden copy of the game with
    /// answers of the caller's choosing (`CastTrial`): its caster may give it up there, whatever the terms (`CastTerms::if_able`).
    /// Word of Command's search of whether its card can be played asks it (docs/rules-exceptions.md, RX-13).
    fn cast_trial(&self, card: ObjectId, terms: CastTerms) -> Box<dyn CastTrial>;
    /// Creates a copy of an object in exile, owned and controlled by `player` (CR 707.12, 702.192a: "create a copy of this
    /// object in exile"), and returns it. `of` may have left the zone it was in, a spell that has resolved: the copy is of it
    /// as it last existed (CR 608.2h). The copy is a copy of a card, which ceases to exist as a state-based action unless it
    /// is cast (CR 707.10a, 704.5e). None for a player who has left the game, who would own it (CR 800.4d).
    fn create_copy_in_exile(&mut self, of: ObjectId, player: PlayerId) -> Option<ObjectId>;
    /// Each way the resolving effect's controller could cast `card` now (CR 608.2g), the faces it offers judged one at a time
    /// (CR 709.3a, 716.3a): a split card's halves, an aftermath half only from a graveyard (CR 702.127a); an Adventurer or omen card as itself
    /// and as its Adventure or Omen; a modal double-faced card's two faces. A fused cast of a fuse card in a hand (CR 702.102a,
    /// mana value the sum of both halves, CR 702.102c) is a way too: a limit on mana value is judged against that sum. Empty
    /// when `could_cast_during_resolution` is false: judged, as that is, for a cast without paying its mana cost.
    fn cast_ways_during_resolution(&mut self, card: ObjectId) -> Vec<CastWay>;
    /// `cast_ways_during_resolution` for `player`, who the effect has cast it (`CastTerms::caster`; CR 608.2g).
    fn cast_ways_during_resolution_by(&mut self, card: ObjectId, player: PlayerId) -> Vec<CastWay>;
    /// The ways `card` could be cast by `terms` now (CR 608.2g): `cast_ways_during_resolution_by` for the caster they name, its
    /// morph or disguise casting it face down and its bestow cost beside them where its own costs are paid (CR 118.9a, 601.3e),
    /// as is the card itself where only its overload cost could cast it, with nothing to target (CR 702.96b), whatever their
    /// costs: one that can't be paid is tried and taken back (CR 734.1). Each is one the cast may be made by (`CastTerms::way`). A cast whose terms pay a cost with {X} may be begun where some X it could announce lifts
    /// a ban on casting it (CR 601.3a); the X announced is judged again once its proposal is complete (CR 601.6).
    fn cast_ways_during_resolution_as(&mut self, card: ObjectId, terms: CastTerms) -> Vec<CastWay>;
    /// The characteristics `card` cast by `player` its way `way` (`CastWay::way`) would have as the spell on the stack (CR
    /// 601.3e): the face it would be cast as - face-down values for a way that casts it face down (CR 708.4) - with the
    /// continuous effects that would apply to it there, its own characteristic-defining abilities included (changeling, CR
    /// 702.73a; Maskwood Nexus's "creature spells you control"). What "cast an [Ally / creature / artifact] spell from among
    /// [cards]" reads: Boiling Rock Rioter, and Serpent's Soul-Jar and Idol of Endurance print the same permission.
    fn chars_as_cast(&mut self, card: ObjectId, way: u8, player: PlayerId) -> Chars;
    /// `player` may play or cast `card` from where it is (CR 601.3, 305.1) under `grant`: a card in exile or a
    /// graveyard, a new object after a move (CR 400.7), so the permission is for this object only.
    fn allow_play(&mut self, card: ObjectId, player: PlayerId, grant: PlayGrant);
    /// `card`, in exile, becomes a plotted card (CR 702.170a): its owner may cast it without paying its mana cost, as a sorcery, on a
    /// later turn (CR 702.170d), and `Event::Plotted` says so (a trigger "when this card becomes plotted" watches it). Nothing happens
    /// to a card that is not in exile.
    fn become_plotted(&mut self, card: ObjectId);
    /// "Until end of turn, you may play [a card | cards] exiled with [this]" (CR 607.2a, 611.2c): `player` may play or
    /// cast, under `grant`, the cards in exile linked to `by` (`exiled_with`) - those there now and those its linked
    /// ability exiles later, for as long as `grant.expiry` lasts, whatever becomes of `by` (CR 611.2a). With `one` ("a
    /// card") the permission is used up by the first card played by it. `Playable::ExiledWith`.
    fn allow_play_exiled_with(&mut self, by: Linked, player: PlayerId, grant: PlayGrant, one: bool);
    /// `player` becomes the monarch (CR 726.1) and whoever was stops being it (CR 726.3).
    fn become_monarch(&mut self, player: PlayerId);
    /// `player` takes the initiative (CR 727.1): whoever had it stops, and the taker ventures into Undercity
    /// (CR 727.2), even one who already had it (CR 727.5).
    fn take_initiative(&mut self, player: PlayerId);
    /// `player` ventures into Undercity (CR 701.49): enters it, or moves on to the next room, their choice when
    /// there are two. The room's ability triggers (CR 309.4c). The one who ventures out of the bottommost room
    /// completes the dungeon (CR 701.49c, 309.7) and enters it again.
    fn venture(&mut self, player: PlayerId) -> Result<(), Suspend>;
    /// `player`'s speed increases by `amount` (CR 702.179): from none it becomes `amount` (CR 702.179c), and it goes no
    /// higher than 4, the max speed (CR 702.179e; the Aetherdrift release notes: "can't increase it any higher").
    fn increase_speed(&mut self, player: PlayerId, amount: u8);
    /// `player`'s speed is reduced by `amount`, but not below `minimum` (a card's "can't reduce their speed below 1"). A
    /// player with no speed has none to reduce, and one already at or below `minimum` is unchanged.
    fn reduce_speed(&mut self, player: PlayerId, amount: u8, minimum: u8);
    /// Whether the resolving effect's controller could cast `card` transformed now, from where it is (CR 608.2g,
    /// 712.8a): a double-faced card that is not modal, judged as its back face alone.
    fn could_cast_transformed_during_resolution(&mut self, card: ObjectId) -> bool;
    /// The resolving effect's controller casts `card` transformed, for nothing (CR 712.8a, 118.9): put on the stack
    /// with its back face up, it resolves into a permanent back face up (CR 712.10). Whether it was cast.
    fn cast_transformed_during_resolution(&mut self, card: ObjectId) -> Result<bool, Suspend>;
    /// Whether the resolving effect's controller could cast `card` face down as a 2/2 creature spell now, from where it is
    /// (CR 608.2g, 708.4): judged as that face-down spell, a 2/2 with no text, name, subtypes or mana cost (CR 708.2a).
    fn could_cast_face_down_during_resolution(&mut self, card: ObjectId) -> bool;
    /// The resolving effect's controller casts `card` face down as a 2/2 creature spell without paying its mana cost (CR
    /// 708.4, 118.9; Illusionary Mask): turned face down before it is put on the stack, it resolves into a face-down permanent.
    /// The spell, or none where it was not cast.
    fn cast_face_down_during_resolution(&mut self, card: ObjectId) -> Result<Option<ObjectId>, Suspend>;
    /// "Damage can't be prevented this turn" (CR 615.12): a rule of the game until the turn ends.
    fn damage_cant_be_prevented(&mut self);
    /// Makes the object about to enter a copy (CR 707.2).
    fn set_copy(&mut self, object: ObjectId, copy: Copiable);
    /// `player` gets energy counters (CR 107.14), or with a negative `delta` pays them (CR 122.1), which they must have: a
    /// card checks `energy()` first (CR 118.3) - paying more than they have is a bug, not a payment that stops at none.
    fn change_energy(&mut self, player: PlayerId, delta: i32);
    /// "You may activate this permanent's loyalty abilities `times` more times this turn" (CR 606.3): recorded in the
    /// history, which is what the one-a-turn limit is judged against.
    fn allow_extra_loyalty_activations(&mut self, permanent: ObjectId, times: u8);
    /// `player` proliferates (CR 701.34a): chooses any number of permanents and players that have a counter, each of
    /// which gets another counter of each kind it already has. One question, asked of `player` about `source`'s effect;
    /// nothing is asked when no permanent or player has a counter.
    fn proliferate(&mut self, player: PlayerId, source: ObjectId) -> Result<(), Suspend>;
}

/// Carries out `f`, several calls that are one instruction of a card's text and ask no question, as one
/// (`Game::one_instruction`): "target creature gets +2/+2 and gains hexproof", "each creature you control gets +1/+1".
pub fn instruction(g: &mut dyn Game, f: impl FnOnce(&mut dyn Game)) {
    let mut f = Some(f);
    let _ = g.one_instruction(&mut |g| {
        if let Some(f) = f.take() {
            f(g);
        }
        Ok(())
    });
}
