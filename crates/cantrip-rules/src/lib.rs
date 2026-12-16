//! The core: rules authority and timing (docs/engine-design.md, "Layers: core, shared mechanics, cards").
//!
//! The engine is a step function. [`Game::run`] works the agenda until a frame asks something or the game ends;
//! [`Game::answer`] gives the answer and runs on. Between the two, the game is plain data: copy it with `clone`.

pub mod tree;
mod actions;
mod activate;
mod advice;
mod cast;
mod lands;
mod mana;
mod pay;
mod permissions;
mod special;
mod targets;
mod x_rules;
#[cfg(test)]
mod computed_x_tests;
#[cfg(test)]
mod ability_acquisition_identity_tests;
#[cfg(test)]
mod expend_tests;
#[cfg(test)]
mod forage_tests;
#[cfg(test)]
mod linked_created_tokens_tests;
#[cfg(test)]
mod delayed_capture_tests;
#[cfg(test)]
mod rebound_hand_tests;
mod takeback;
mod required;
mod speculate;
#[cfg(test)]
mod speculate_tests;
#[cfg(test)]
mod base_power_tests;
#[cfg(test)]
mod takeback_tests;
#[cfg(test)]
mod mana_rider_tests;
#[cfg(test)]
mod mana_source_tests;
#[cfg(test)]
mod repeated_option_tests;
#[cfg(test)]
mod legendary_mana_tests;
#[cfg(test)]
mod colorless_eldrazi_mana_tests;
#[cfg(test)]
mod colorless_spells_mana_tests;
#[cfg(test)]
mod as_transforms_tests;
#[cfg(test)]
mod daybound_copy_tests;
#[cfg(test)]
mod dilemma_tests;
#[cfg(test)]
mod token_faces_tests;
#[cfg(test)]
mod copied_subtypes_tests;
#[cfg(test)]
mod intrinsic_counters_tests;
#[cfg(test)]
mod attack_effect_tests;
#[cfg(test)]
mod attack_tap_rule_tests;
#[cfg(test)]
mod attack_limit_tests;
#[cfg(test)]
mod attack_restriction_tests;
#[cfg(test)]
mod lasting_attack_tests;
#[cfg(test)]
mod attack_option_tests;
#[cfg(test)]
mod exert_tests;
#[cfg(test)]
mod history_event_kind_tests;
#[cfg(test)]
mod untap_together_tests;
#[cfg(test)]
mod tap_by_tests;
#[cfg(test)]
mod attacking_tokens_tests;
mod attach;
#[cfg(test)]
mod aura_identity_tests;
mod counters;
#[cfg(test)]
mod effect_scope_tests;
#[cfg(test)]
mod combat_assignment_tests;
mod day_night;
mod designations;
mod pairing;
#[cfg(test)]
mod pairing_tests;
#[cfg(test)]
mod soulbond_tests;
mod layers;
mod timestamp_order;
mod library_visibility;
#[cfg(test)]
mod library_visibility_tests;
#[cfg(test)]
mod mana_under_way_tests;
#[cfg(test)]
mod covered_window_tests;
mod hand_visibility;
#[cfg(test)]
mod hand_visibility_tests;
mod world;
mod given;
mod loops;
mod merge;
#[cfg(test)]
mod merge_tests;
#[cfg(test)]
mod read_ahead_tests;
#[cfg(test)]
mod resolved_trigger_tests;
mod ops;
mod combat_changes;
#[cfg(test)]
mod combat_changes_tests;
mod phasing;
#[cfg(test)]
mod any_color_spell_tests;
#[cfg(test)]
mod spend_any_mana_timing_tests;
#[cfg(test)]
mod spend_any_mana_ability_tests;
#[cfg(test)]
mod spend_as_though_tests;
#[cfg(test)]
mod back_face_targets_tests;
#[cfg(test)]
mod cast_as_spell_tests;
#[cfg(test)]
mod cast_permission_tests;
#[cfg(test)]
mod cloak_tests;
#[cfg(test)]
mod coin_flip_rules_tests;
#[cfg(test)]
mod permission_caption_tests;
#[cfg(test)]
mod sideboard_tests;
#[cfg(test)]
mod morph_tests;
#[cfg(test)]
mod new_timestamp_tests;
#[cfg(test)]
mod timestamp_order_tests;
#[cfg(test)]
mod face_down_reveal_tests;
#[cfg(test)]
mod prototype_tests;
#[cfg(test)]
mod paid_alternative_tests;
#[cfg(test)]
mod permission_instance_tests;
#[cfg(test)]
mod phyrexian_life_tests;
#[cfg(test)]
mod symbol_life_tests;
#[cfg(test)]
mod compleated_tests;
#[cfg(test)]
mod hybrid_phyrexian_tests;
#[cfg(test)]
mod hybrid_kicker_tests;
#[cfg(test)]
mod spell_gains_tests;
#[cfg(test)]
mod spell_replacement_tests;
#[cfg(test)]
mod assist_tests;
#[cfg(test)]
mod extra_turn_history_tests;
#[cfg(test)]
mod turn_skip_tests;
#[cfg(test)]
mod additional_phase_tests;
#[cfg(test)]
mod surge_freerunning_tests;
#[cfg(test)]
mod control_at_once_tests;
#[cfg(test)]
mod control_ban_tests;
#[cfg(test)]
mod rule_sources_tests;
#[cfg(test)]
mod can_gain_life_tests;
#[cfg(test)]
mod life_together_tests;
#[cfg(test)]
mod damage_life_results_tests;
#[cfg(test)]
mod return_at_once_tests;
#[cfg(test)]
mod linked_text_tests;
#[cfg(test)]
mod loser_check_tests;
#[cfg(test)]
mod history_cut_tests;
#[cfg(test)]
mod name_kind_tests;
#[cfg(test)]
mod inherent_trigger_tests;
#[cfg(test)]
mod dungeon_tests;
#[cfg(test)]
mod copy_card_tests;
#[cfg(test)]
mod copy_spell_tests;
#[cfg(test)]
mod cost_parts_tests;
#[cfg(test)]
mod pay_times_tests;
#[cfg(test)]
mod resolution_x_bound_tests;
#[cfg(test)]
mod protection_qualities_tests;
#[cfg(test)]
mod aura_sparing_protection_tests;
#[cfg(test)]
mod bestowed_tests;
#[cfg(test)]
mod no_other_auras_tests;
#[cfg(test)]
mod no_new_auras_tests;
#[cfg(test)]
mod targeter_tests;
#[cfg(test)]
mod mode_counts_tests;
#[cfg(test)]
mod pawprint_tests;
#[cfg(test)]
mod special_action_cost_tests;
#[cfg(test)]
mod slot_targets_cost_tests;
#[cfg(test)]
mod divided_activation_tests;
#[cfg(test)]
mod waterbend_x_tests;
#[cfg(test)]
mod x_mana_tests;
#[cfg(test)]
mod x_paid_tests;
#[cfg(test)]
mod x_minimum_tests;
#[cfg(test)]
mod cost_choice_tests;
#[cfg(test)]
mod triggered_mana_tests;
#[cfg(test)]
mod x_defined_tests;
#[cfg(test)]
mod waterbend_cost_tests;
#[cfg(test)]
mod together_targets_tests;
#[cfg(test)]
mod stale_move_tests;
#[cfg(test)]
mod library_cards_tests;
#[cfg(test)]
mod left_token_tests;
#[cfg(test)]
mod suspend_haste_tests;
#[cfg(test)]
mod suspend_last_counter_tests;
#[cfg(test)]
mod entering_judged_tests;
#[cfg(test)]
mod entering_moves_tests;
#[cfg(test)]
mod entered_known_tests;
#[cfg(test)]
mod enters_attacking_tests;
#[cfg(test)]
mod destroy_selection_tests;
#[cfg(test)]
mod enter_rules_tests;
#[cfg(test)]
mod permanent_enter_rules_tests;
#[cfg(test)]
mod together_damage_tests;
#[cfg(test)]
mod land_play_rules_tests;
#[cfg(test)]
mod given_additional_trigger_tests;
#[cfg(test)]
mod trigger_on_stack_tests;
#[cfg(test)]
mod given_play_rule_tests;
#[cfg(test)]
mod given_way_tests;
#[cfg(test)]
mod exiled_with_permission_tests;
#[cfg(test)]
mod emblem_maker_tests;
#[cfg(test)]
mod secret_choice_tests;
#[cfg(test)]
mod choice_publication_tests;
#[cfg(test)]
mod instant_sorcery_entering_tests;
#[cfg(test)]
mod instructing_tests;
#[cfg(test)]
mod search_once_tests;
#[cfg(test)]
mod attached_entry_tests;
#[cfg(test)]
mod enters_as_tests;
#[cfg(test)]
mod left_battlefield_tests;
#[cfg(test)]
mod land_text_tests;
#[cfg(test)]
mod leave_game_tests;
#[cfg(test)]
mod departed_player_verbs_tests;
#[cfg(test)]
mod concession_tests;
#[cfg(test)]
mod concession_between_questions_tests;
#[cfg(test)]
mod count_width_tests;
#[cfg(test)]
mod left_player_choice_tests;
#[cfg(test)]
mod departed_information_tests;
#[cfg(test)]
mod look_back_tests;
#[cfg(test)]
mod functioning_zone_tests;
#[cfg(test)]
mod mixed_zone_tests;
#[cfg(test)]
mod mana_trigger_tests;
#[cfg(test)]
mod mana_counter_cost_tests;
#[cfg(test)]
mod next_turn_delayed_tests;
#[cfg(test)]
mod watching_until_next_turn_tests;
#[cfg(test)]
mod blocking_status_tests;
#[cfg(test)]
mod end_combat_phase_tests;
#[cfg(test)]
mod own_text_tests;
#[cfg(test)]
mod given_words_tests;
#[cfg(test)]
mod state_trigger_instance_tests;
#[cfg(test)]
mod granting_identity_tests;
#[cfg(test)]
mod given_text_tests;
#[cfg(test)]
mod token_plus_tests;
#[cfg(test)]
mod token_capacity_tests;
#[cfg(test)]
mod draw_doubler_tests;
#[cfg(test)]
mod proliferate_doubler_tests;
#[cfg(test)]
mod effect_text_tests;
#[cfg(test)]
mod resolved_damage_rule_tests;
#[cfg(test)]
mod spells_cant_be_countered_tests;
#[cfg(test)]
mod ward_words_tests;
#[cfg(test)]
mod player_hexproof_from_tests;
#[cfg(test)]
mod player_protection_tests;
#[cfg(test)]
mod mana_cost_change_tests;
#[cfg(test)]
mod mana_replacement_tests;
#[cfg(test)]
mod tap_cost_mana_tests;
#[cfg(test)]
mod repeated_mana_tests;

#[cfg(test)]
mod mana_producible_tests;
#[cfg(test)]
mod replacement_instruction_tests;
#[cfg(test)]
mod unsuspect_tests;
#[cfg(test)]
mod cant_become_suspected_tests;
#[cfg(test)]
mod colorless_damage_source_tests;
#[cfg(test)]
mod damage_expansion_tests;
#[cfg(test)]
mod entry_order_tests;
#[cfg(test)]
mod excess_damage_tests;
#[cfg(test)]
mod must_block_tests;
#[cfg(test)]
mod multi_block_tests;

#[cfg(test)]
mod blocked_transition_tests;
#[cfg(test)]
mod the_ring_tests;
#[cfg(test)]
mod room_door_tests;
#[cfg(test)]
mod play_permission_tests;
#[cfg(test)]
mod preparation_tests;
#[cfg(test)]
mod convoked_tests;
#[cfg(test)]
mod crewed_tests;
#[cfg(test)]
mod cycled_tests;
#[cfg(test)]
mod control_look_back_tests;
#[cfg(test)]
mod bent_event_tests;
#[cfg(test)]
mod discover_event_tests;
#[cfg(test)]
mod explore_event_tests;
#[cfg(test)]
mod counters_putter_tests;
#[cfg(test)]
mod counters_together_tests;
#[cfg(test)]
mod player_counters_put_tests;
#[cfg(test)]
mod pt_counter_tests;
#[cfg(test)]
mod toxic_tests;
#[cfg(test)]
mod remove_up_to_tests;
#[cfg(test)]
mod counters_removed_tests;
#[cfg(test)]
mod room_copy_tests;
#[cfg(test)]
mod uncopied_color_tests;
#[cfg(test)]
mod many_static_sources_tests;
mod replace;
mod resolve;
#[cfg(test)]
mod sacrifice_controller_tests;
mod settle;
mod speed;
mod static_rules;
#[cfg(test)]
mod static_rule_source_tests;
#[cfg(test)]
mod transformed_cast_tests;
mod turn;
mod untap_limits;
#[cfg(test)]
mod cant_become_untapped_tests;
#[cfg(test)]
mod untap_interval_tests;
#[cfg(test)]
mod combat_lki_tests;
#[cfg(test)]
mod entry_actor_tests;
#[cfg(test)]
mod resolving_counter_cost_tests;
#[cfg(test)]
mod cumulative_mana_tests;
#[cfg(test)]
mod counter_ceiling_tests;
#[cfg(test)]
mod identical_replacement_tests;
#[cfg(test)]
mod each_counter_tests;
#[cfg(test)]
mod counter_maximum_tests;
#[cfg(test)]
mod wide_number_tests;
#[cfg(test)]
mod regeneration_ban_tests;
#[cfg(test)]
mod lasting_rules_tests;
#[cfg(test)]
mod lasting_card_rules_tests;
#[cfg(test)]
mod untap_bans_tests;
#[cfg(test)]
mod untap_others_tests;
#[cfg(test)]
mod commander_tests;
#[cfg(test)]
mod command_zone_tests;
#[cfg(test)]
mod command_zone_cost_tests;
mod validate;

use cantrip_api::*;
use cantrip_state::{Frame, FrameKind, Mark, Rng};

pub use advice::{activation_alternative, activation_costs, cast_face_of, cast_total, describe, granted_cast_cost, life_for_cast, option_costs, OptionCosts, Advice, looks_payable, looks_payable_with_mana_to_spare, advice_copies, sacrifices_for_reduction, most_affordable_x, replaced_mana_yields, worked_out_mana_yields, options_with_mana_to_spare, payment_mana_options_with_mana_to_spare, spend_as_though_now};
pub use permissions::exile_cast_texts;
pub use special::{mana_special_action, own_special_actions, own_special_action_cost, OwnSpecialAction, revealed_companion, special_action_costs};
pub use validate::{as_asked, check as check_answer, default_name, distribution_problem, name_problem, nameable, selection_verdict, first_choices, attack_targets};
pub use turn::{counted_mulligans, eligible_companions};
pub use layers::{ApplyContract, apply_contract_check, chars, control_order, live, summoning_sick};

/// One game: the state, what has happened, and the card table it is played with.
pub struct Game {
    pub state: GameState,
    /// The event history (`cantrip_api::history`): every event since the game began, in order, with its serial,
    /// turn, step and cause. Cut back only with the journal, when a run is redone.
    pub log: Vec<Record>,
    /// The game log as the search tree, and the node the working state is at (`tree`).
    pub tree: tree::Tree,
    pub at: tree::NodeId,
    pub cards: &'static CardTable,
    /// Check that every rollback restores the state exactly, and that going up the game tree and back down makes the
    /// journal again as it was written (slow; for tests). See [`Game::verifying`].
    pub verify: bool,
    /// The most events the game records: one that reaches it is a draw (`MAX_GAME_EVENTS`). Smaller in a test.
    pub max_events: usize,
    /// While the triggers of an event are looked for, where the history ends for the triggers' own questions: before the
    /// event, which is already recorded so that the continuous effects that read the history see it (CR 603.10). None
    /// otherwise.
    pub(crate) history_end: Option<usize>,
    /// Where the state triggers stand in the run of a resolution (`StateCheck`). Bookkeeping of a call, not of the game.
    pub(crate) check: StateCheck,
    /// What the offer of the actions a player may take asks of the spells cards would be (`cast::as_cast::SpellsAsCast`), while
    /// `actions::priority_options` answers. Bookkeeping of a call, not of the game.
    pub(crate) spells_as_cast: std::cell::RefCell<cast::as_cast::SpellsAsCast>,
    /// One ability's own text is being read: the one taken up (`Cx::ability_text`, `Cx::as_ability`, with its words in
    /// `effect_words`), or else the resolving one (`Cx::own_text`) - its condition, its targets and its instructions, where
    /// `Query::words` of its source answers the words the ability was put on the stack with (`StackItem::words`, CR
    /// 113.7a). Off while the engine asks other abilities - triggers, replacement effects, state triggers, durations, every
    /// static ability (`Query::others_text`) - in the middle of them: those are their own text, the source's now.
    /// Bookkeeping of a call, not of the game.
    pub(crate) own_text: std::cell::Cell<bool>,
    /// The text being read where it is not the resolving ability's: its source, its words, and the number a resolved
    /// replacement or prevention effect fixed as it was made (`EffectKind::Replacement`'s `value`,
    /// `Query::replacement_value`), whose follow-up instructions are running; or an ability taken up from its source
    /// (`Cx::ability_text`) - offered, announced, paid for, resolving without the stack - in the words of the text that gave
    /// it. Bookkeeping of a call only; other abilities asked during it read their own text, as with a resolving stack ability.
    pub(crate) effect_words: std::cell::Cell<Option<(ObjectId, Words, u32)>>,
    /// The event under way - the innermost, where one is made in the middle of another - with what its replacement and
    /// prevention effects have left to do once it has happened (`replace::event`, CR 121.7, 615.5). Bookkeeping of a call, not
    /// of the game.
    pub(crate) afterward: Option<replace::UnderWay>,
    /// The current mana activation's X, scoped across nested activations and reset before suspension returns.
    pub(crate) mana_activation_x: Option<u32>,
    /// The "when that mana is spent" delayed ability the mana ability being activated gives the mana it produces
    /// (`ManaFrom::rider`, `Adds::when_spent`), 0 for none. Bookkeeping of that activation, scoped with it.
    pub(crate) mana_rider: u32,
    /// The current immediate mana ability's history anchors (CR 605.3, 611.2b), scoped with its activation X.
    /// Bookkeeping of this call, never per-card remembered state; nested abilities restore the enclosing interval.
    mana_interval: Option<ManaInterval>,
    /// The activated ability being activated now (CR 602.2), from its announcement to the end of paying its costs, the mana
    /// abilities that pay them included (`Query::activation_under_way`). Bookkeeping of this call, never per-card state;
    /// restored as the activation ends, however it ends.
    pub(crate) activation: Option<cantrip_api::ActivationUnderWay>,
    /// The permanent dependencies currently being read for CR 106.7. Bookkeeping of a query, not game state:
    /// a dependency with no independently defined output supplies no type (CR 106.5).
    pub(crate) producible_path: std::cell::RefCell<Vec<ObjectId>>,
    /// Chance outcomes tried by a CR 106.7 advice run, independent of the real game's random generator.
    pub(crate) hypothetical_chance: Option<mana::yields::HypotheticalChance>,
    /// What the run under way has done with mana abilities, for taking an action back without reversing the ones that may
    /// not be (`takeback`, CR 734.1). Bookkeeping of a run, not of the game.
    pub(crate) takeback: takeback::Takeback,
    /// The continuous effect the instruction under way is making (`Cx::instruction`, CR 611.2a, 613.6): `Some` while an
    /// instruction is open, holding the timestamp of the effect once its first change of a layer has begun (CR 613.7b);
    /// every other change of a layer the instruction makes takes it too, whatever object it names as its source (a loop
    /// over objects that are each their own source), and the layers make one effect of the changes from one source on one
    /// object (`layers::collect_entries`). A sentence's end (`end_sentence`), a replacement's own instructions and a mana
    /// ability activated or resolving within the instruction (`Cx::with_mana_interval`) begin another. None outside an
    /// instruction. Bookkeeping of a call.
    pub(crate) effect_scope: Option<Option<u32>>,
    /// Whether the choices asked now are those of several players asked in turn by one instruction before what they chose is
    /// done together (CR 101.4), each told to every player as it is made (CR 101.4b, `Event::Chose`): set only inside
    /// `Game::choosing_in_turn`, which restores it as it returns, and cleared as each frame begins. Bookkeeping of a call.
    pub(crate) choices_announced: bool,
    /// The spell being cast (`cast::cast`), from when it is put on the stack until it has become cast (CR 601.2a-i): the cast
    /// goes no further once its caster or the spell leaves the game (`Cx::still_casting`). Cleared as each frame
    /// begins. Bookkeeping of a call.
    pub(crate) casting: Option<Casting>,
    /// While `Cx::ask_anew` asks: whether a player has left the game at the question. None while nothing is asked so.
    /// Bookkeeping of a call.
    pub(crate) asking_anew: Option<bool>,
    /// The event being worked out whole before any of it happens (`Cx::one_event`). Bookkeeping of a run, cleared as each
    /// frame begins.
    pub(crate) one_event: OneEvent,
}

/// What a run knows of the events it judges whole (`Cx::one_event`): what happens at one time - a move of several objects, a
/// check of state-based actions - is worked out, replacement effects and what they ask included, against the game as it is
/// before any of it happens (CR 603.10a, 614.12, 616.1, 704.3).
#[derive(Clone, Copy, Debug)]
pub(crate) struct OneEvent {
    /// How many times the run has begun one or ended one: with the answers given, which point of the run this is.
    pub count: u32,
    /// Where the one being worked out began, if any: the point of the run a player who concedes at one of its questions leaves
    /// the game at (`Frame::leave_at`).
    pub began: Option<(u32, u32)>,
    /// Where the history stood there.
    pub log: usize,
    /// How many moves are being planned, one within another (`ops::move_together`), entries worked out before their move or
    /// the tokens' creation (`Cx::working_out`), and costs being paid part by part (`ops::pay_bottom_cost`): an event within the
    /// planning of another, or a part of such a cost, is no end of it.
    pub planning: u32,
}

impl OneEvent {
    pub const NONE: OneEvent = OneEvent { count: 0, began: None, log: 0, planning: 0 };
}

/// A spell being cast (`Game::casting`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Casting {
    pub player: PlayerId,
    pub spell: ObjectId,
}

/// An immediate mana ability's own declaration, final {T} cost and resolution boundaries (CR 605.3, 611.2b).
/// The records remain the authority for its interval; these are positions in that history, like a resolving frame's mark.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ManaInterval {
    source: ObjectId,
    since: u32,
    tapped_since: u32,
    resolution: u32,
    cost_objects: Vec<(CostOrigin, cantrip_api::CostPart, ObjectId)>,
    /// The spans of the history the mana abilities done within this one took up (CR 605.3b), whose events their own ends
    /// looked at for triggered mana abilities (`pay::window::activation_triggers`): not looked at again as this one ends.
    nested: Vec<(u32, u32)>,
    /// The triggered mana abilities that events of this one which look back in time triggered (CR 603.10a: a sacrifice that
    /// paid its cost), found as any triggered ability is (`settle::collect_batch`, the permanents as they were just before
    /// each event), each with the history's head as it was found: they resolve as it ends (CR 605.4a,
    /// `pay::window::activation_triggers`), never on the stack.
    found: Vec<(u32, cantrip_state::PendingTrigger)>,
}

/// When the state triggers judge a change that records no event (CR 603.8: a state trigger "triggers as soon as the game
/// state matches the condition"): an effect beginning or ending, an object becoming a copy. Outside a resolution, at once.
/// A resolving spell or ability is a run of instructions followed in the order written (CR 608.2c), each a point of the
/// game the state triggers see once it is done, and none of them seen half done - an "each" or "all" is applied to every
/// object at once (CR 611.2c), an exchange of control's two halves together (CR 701.12a). Which calls of a card's code are
/// one instruction only its text says, so a card says it wherever it changes the game with no event more than once:
/// `Game::end_sentence` after an instruction, `Game::one_instruction` around one made of several calls. Under
/// `CANTRIP_VERIFY` a resolution that changes the game with no event twice and says neither between is refused (`unsaid`),
/// so the corpus, which runs every line of every card, finds a card that has not said it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StateCheck {
    /// How many instructions are open: the resolution itself, then each `one_instruction` (and each engine call that is one)
    /// inside it.
    depth: u8,
    /// The object whose spell or ability is resolving, at depth 1, where one is under way.
    resolving: Option<ObjectId>,
    /// A change with no event that the state triggers have not judged.
    due: bool,
    /// Such a change inside the instruction now open within the resolution (depth 2 and more).
    open: bool,
    /// Such a change by an instruction of the resolution that is done: another, before the state triggers judge it, is a
    /// second instruction the card has not said is one with it, nor apart from it.
    done: bool,
    /// An event or explicit instruction boundary judged pending changes in this
    /// callback scope, even if another change became pending afterward. Call
    /// bookkeeping only, not remembered game history (CR 603.8, 608.2c).
    judged: bool,
    /// Replacement or prevention follow-up instructions have their own causal source.
    replacement_callback: bool,
}

impl StateCheck {
    pub(crate) const NONE: StateCheck = StateCheck { depth: 0, resolving: None, due: false, open: false, done: false, judged: false, replacement_callback: false };
}

/// The most events a game records before it is a draw (`docs/rules-exceptions.md`, RX-1): a run of play that never repeats
/// exactly and that nobody ends - a token more each time round while the other players only pass - is neither a loop the
/// rules can tell nor ever ended by them. 2,097,152 records (about 110 MB of history) is more than a thousand times the
/// longest game the bench plays (about 1,600 events), and some 40,000 rounds of a fifty-event loop played by hand.
pub const MAX_GAME_EVENTS: usize = 1 << 21;

/// With `verify`, every rollback is checked while a game has no more objects than this: twice the most any scenario but
/// a loop played out reaches (about 300).
const VERIFY_EVERY_ONE_UP_TO: usize = 512;
/// Past that, one rollback in this many is checked. A loop played to a draw makes thousands of objects (CR 400.7: every
/// zone change is a new one), and copying them all at every step made a quarter-hour of the test suite out of four
/// scenarios that play in a fraction of a second; one in 32 still checks them thousands of times.
const VERIFY_STRIDE: u32 = 32;

/// A whole copy of a game, its path's journal and the tree with it: one that can go on, or move through the tree,
/// exactly as the original would.
impl Clone for Game {
    fn clone(&self) -> Game {
        Game {
            state: self.state.clone_with_journal(),
            log: self.log.clone(),
            tree: self.tree.clone(),
            at: self.at,
            cards: self.cards,
            verify: self.verify,
            max_events: self.max_events,
            history_end: self.history_end,
            check: StateCheck::NONE,
            spells_as_cast: Default::default(),
            own_text: Default::default(), producible_path: Default::default(), hypothetical_chance: None, effect_words: Default::default(), afterward: None, mana_activation_x: None, mana_rider: 0, mana_interval: None, activation: None,
            takeback: Default::default(),
            effect_scope: None, choices_announced: false, casting: None, asking_anew: None, one_event: OneEvent::NONE,
        }
    }
}

impl Game {
    /// A copy of the game to ask "what if" of and throw away: its state (no journal to roll back with), its history and
    /// nothing of the search tree or of a call under way - but the ability whose own text is being read is being read still
    /// (`Cx::ability_text`): what is asked of the copy is asked in the middle of it. Nothing done to it reaches the game.
    pub(crate) fn hypothetical(&self) -> Game {
        Game {
            state: self.state.clone(),
            log: self.log.clone(),
            tree: tree::Tree::new(),
            at: tree::NodeId::ROOT,
            cards: self.cards,
            verify: false,
            max_events: self.max_events,
            history_end: self.history_end,
            check: StateCheck::NONE,
            spells_as_cast: Default::default(),
            own_text: self.own_text.clone(), producible_path: Default::default(), hypothetical_chance: None,
            effect_words: self.effect_words.clone(), afterward: None, mana_activation_x: None, mana_rider: 0, mana_interval: None, activation: None,
            takeback: Default::default(),
            effect_scope: None, choices_announced: false, casting: None, asking_anew: None, one_event: OneEvent::NONE,
        }
    }

    /// A copy made by `hypothetical`, its state rolled back to where it was made, readied for another run from there: the
    /// bookkeeping of a call as `hypothetical` begins it, what the call it was made in was reading (`own_text`,
    /// `effect_words`) as it was then, and the state triggers standing as `check` (`speculate::Trial`).
    pub(crate) fn hypothetical_again(&mut self, own_text: bool, effect_words: Option<(ObjectId, Words, u32)>, check: StateCheck) {
        self.tree = tree::Tree::new();
        self.at = tree::NodeId::ROOT;
        self.check = check;
        self.spells_as_cast = Default::default();
        self.own_text.set(own_text);
        self.producible_path = Default::default();
        self.hypothetical_chance = None;
        self.effect_words.set(effect_words);
        self.afterward = None;
        self.mana_activation_x = None;
        self.mana_rider = 0;
        self.mana_interval = None;
        self.activation = None;
        self.takeback = Default::default();
        self.effect_scope = None;
        self.choices_announced = false;
        self.casting = None;
        self.asking_anew = None;
        self.one_event = OneEvent::NONE;
    }
}

/// What dealing a game needs.
#[derive(Clone, Debug)]
pub struct Setup {
    /// Each seat's deck, top of the library first.
    pub decks: Vec<Vec<CardId>>,
    /// Each seat's sideboard: the cards it owns outside the game (CR 100.4, 400.11a, 108.3b), which effects that bring a
    /// card into the game from outside it choose among. A seat with no entry has none.
    pub sideboards: Vec<Vec<CardId>>,
    /// In a Limited game, the basic land cards the event supplies: a Limited sideboard holds any number of each (Magic
    /// Tournament Rules; North Wind Avatar's ruling), so each seat always has one of each outside the game. Empty otherwise.
    pub basic_lands_outside: Vec<CardId>,
    /// Each seat's companion, chosen as the deck was built: a card with companion it owns outside the game, dealt into its
    /// sideboard beside the cards there (CR 400.11a). It is revealed before the game if the starting deck fulfils its
    /// condition (CR 103.2b); otherwise it is a sideboard card like any other. A seat with no entry, or None, has none.
    pub companions: Vec<Option<CardId>>,
    /// The minimum deck size of the game's format, as the server that deals it says (CR 100.2a: sixty in Constructed; 100.2b:
    /// forty in Limited): what a companion's condition reads as "the minimum deck size" (Yorion, Sky Nomad).
    pub minimum_deck_size: u32,
    pub seed: u64,
    /// Shuffle the libraries and play the real start of a game (CR 103): who goes first, mulligans. Without it the
    /// libraries stay in the order given, the first seat goes first and both opening hands are dealt and kept, as a
    /// scenario wants.
    pub shuffle: bool,
    /// With `shuffle` off: still ask who goes first and offer mulligans (a scenario's `[Opening]`), this seat choosing.
    pub opening_chooser: Option<PlayerId>,
    /// Whether this is a Commander game (CR 903).
    pub commander: bool,
    /// Each seat's designated commander cards, separate from its library deck.
    pub commanders: Vec<Vec<CardId>>,
    /// What a variant sets of each seat's start (CR 103.4, 103.5, 402.2, 902.3): its starting life, its hand sizes and
    /// the emblems it begins the game with. A seat with no entry starts as the format says.
    pub variant: Vec<SeatVariant>,
    /// The seats that start the game without auto-mana (`Player::manual_mana`, #3838): asked a window for mana abilities
    /// whose cost the pool covers. Every other seat has auto-mana until an action it takes says otherwise.
    pub manual_mana: Vec<PlayerId>,
}

/// What a variant sets of one seat's start, each where it differs from the format's (CR 103.4, 103.5a, 902.3-902.5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeatVariant {
    /// The seat's starting life total (CR 103.4): otherwise 20, or 40 in Commander (CR 103.4c).
    pub starting_life: Option<i32>,
    /// The seat's starting hand size, the cards it draws for its opening hand and each mulligan (CR 103.5, 103.5a):
    /// otherwise seven. At most `Player::MOST_STARTING_HAND_SIZE`.
    pub starting_hand_size: Option<u8>,
    /// The seat's maximum hand size before any effect sets it (CR 402.2, 902.5b): otherwise seven.
    pub maximum_hand_size: Option<u32>,
    /// The emblems the seat begins the game with in the command zone, as a Vanguard player begins with their vanguard
    /// card there (CR 902.3): each a definition with no card type, whose abilities function from the command zone
    /// (CR 114.4), owned and controlled by the seat (CR 902.6). They are there before the starting player is chosen.
    pub emblems: Vec<CardId>,
}

impl SeatVariant {
    /// The largest starting hand size a variant may set (`Player::MOST_STARTING_HAND_SIZE`).
    pub const MOST_STARTING_HAND_SIZE: u8 = cantrip_state::Player::MOST_STARTING_HAND_SIZE;
}

/// A deal with nothing in it, for building on: a Freeform game, with no minimum deck size, every other field empty.
impl Default for Setup {
    fn default() -> Setup {
        Setup {
            decks: Vec::new(),
            sideboards: Vec::new(),
            basic_lands_outside: Vec::new(),
            companions: Vec::new(),
            minimum_deck_size: 0,
            seed: 0,
            shuffle: false,
            opening_chooser: None,
            commander: false,
            commanders: Vec::new(),
            variant: Vec::new(),
            manual_mana: Vec::new(),
        }
    }
}

/// An answer the engine refused. The game is as it was, the request still outstanding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejected(pub String);

/// The card code stopped: a question it is waiting on, or a cast given up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stop {
    Suspend,
    /// The player gave up the spell or ability being announced (CR 734.1): everything the frame did is undone.
    Cancel,
}

impl From<Suspend> for Stop {
    fn from(_: Suspend) -> Stop {
        Stop::Suspend
    }
}

pub(crate) type R<T> = Result<T, Stop>;

/// How a frame's run ended.
pub(crate) enum Flow {
    /// Its work is done: take it off the agenda.
    Done,
    /// It stays, to run again from its start with no answers (a priority round, between passes).
    Again,
}

impl Game {
    pub fn new(cards: &'static CardTable, setup: &Setup) -> Game {
        let players = setup.decks.len();
        let mut state = GameState::new(players, setup.seed);
        state.commander = setup.commander;
        if setup.commander {
            for seat in 0..players {
                state.update_player(PlayerId(seat as u8), |player| {
                    player.life = 40;
                    player.starting_life = 40;
                });
            }
        }
        // What a variant sets of a seat's start replaces what the format says (CR 103.4, 103.5a, 902.4, 902.5).
        for (seat, variant) in setup.variant.iter().enumerate().take(players) {
            state.update_player(PlayerId(seat as u8), |player| {
                if let Some(life) = variant.starting_life {
                    player.life = life;
                    player.starting_life = life;
                }
                if let Some(size) = variant.starting_hand_size {
                    debug_assert!(size <= cantrip_state::Player::MOST_STARTING_HAND_SIZE, "a starting hand size of {size}: the deal should have refused it");
                    player.starting_hand_size = size;
                }
                if let Some(size) = variant.maximum_hand_size {
                    player.maximum_hand_size = size;
                }
            });
        }
        for &seat in setup.manual_mana.iter().filter(|p| p.index() < players) {
            state.update_player(seat, |player| player.manual_mana = true);
        }
        state.outside_supply = setup.basic_lands_outside.clone();
        state.minimum_deck_size = setup.minimum_deck_size;
        let mut companions: Vec<(PlayerId, ObjectId)> = Vec::new();
        for (seat, deck) in setup.decks.iter().enumerate() {
            let p = PlayerId(seat as u8);
            // A shuffled library is dealt in its shuffled order, so that an object's id says nothing of where its card
            // was in the decklist. The generator draws as shuffling the dealt library would.
            let mut deck = deck.clone();
            if setup.shuffle {
                turn::permute(&mut state, &mut deck);
            }
            let library = deck.iter().map(|&card| (card, Zone::library(p)));
            let sideboard = setup.sideboards.get(seat).into_iter().flatten().chain(&setup.basic_lands_outside).map(|&card| (card, Zone::sideboard(p)));
            for (card, zone) in library.chain(sideboard).collect::<Vec<_>>() {
                let id = state.push_obj(Obj::new(card, p, zone));
                state.zone_push(zone, id);
            }
            if let Some(&Some(card)) = setup.companions.get(seat) {
                let id = state.push_obj(Obj::new(card, p, Zone::sideboard(p)));
                state.zone_push(Zone::sideboard(p), id);
                companions.push((p, id));
            }
            for &card in setup.commanders.get(seat).into_iter().flatten().filter(|_| setup.commander) {
                let mut commander = Obj::new(card, p, Zone::COMMAND);
                commander.commander = true;
                let id = state.push_obj(commander);
                state.update_obj(id, |obj| obj.commander_id = Some(id));
                state.zone_push(Zone::COMMAND, id);
            }
        }

        let real = setup.shuffle || setup.opening_chooser.is_some();
        let chooser = match (setup.opening_chooser, setup.shuffle) {
            (Some(p), _) => p,
            (None, true) => PlayerId(state.random(players as u32) as u8),
            (None, false) => PlayerId(0),
        };
        state.update_turn(|t| {
            t.active = chooser;
            t.starting = chooser;
            t.priority = chooser;
        });

        let mut game = Game { state, log: Vec::new(), tree: tree::Tree::new(), at: tree::NodeId::ROOT, cards, verify: false, max_events: MAX_GAME_EVENTS, history_end: None, check: StateCheck::NONE, spells_as_cast: Default::default(), own_text: Default::default(), producible_path: Default::default(), hypothetical_chance: None, effect_words: Default::default(), afterward: None, mana_activation_x: None, mana_rider: 0, mana_interval: None, activation: None, takeback: Default::default(), effect_scope: None, choices_announced: false, casting: None, asking_anew: None, one_event: OneEvent::NONE };
        // CR 103.2b: the companion chosen as the deck was built is revealed once the starting player is known, if the starting
        // deck - the library as dealt - fulfils its condition; one that doesn't is a sideboard card, and nothing is said of it.
        for (p, id) in companions {
            if turn::eligible_companions(&game, p).contains(&id) {
                game.state.update_player(p, |pl| pl.companion_to_reveal = Some(id));
            }
        }
        // CR 902.3: a variant's emblems are in the command zone before the game begins, each seat's in turn, in the order
        // given; their abilities function from there (CR 114.4).
        for (seat, variant) in setup.variant.iter().enumerate().take(players) {
            if variant.emblems.is_empty() {
                continue;
            }
            let mut cx = Cx { g: &mut game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            for &emblem in &variant.emblems {
                ops::begin_with_emblem(&mut cx, emblem, PlayerId(seat as u8));
            }
        }
        if real {
            game.state.frame_push(Frame::new(FrameKind::Opening));
        } else {
            // A scenario's deal: each seat's starting hand size, seven unless a variant says otherwise, in turn order, kept.
            for p in game.state.apnap().collect::<Vec<_>>() {
                let size = game.state.player(p).starting_hand_size;
                let mut cx = Cx { g: &mut game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
                for _ in 0..size {
                    ops::draw(&mut cx, p);
                }
                game.state.update_player(p, |pl| pl.kept = true);
            }
            game.log.clear();
            // CR 103.6a: a card in a hand that may begin the game on the battlefield is asked before the first turn, and CR
            // 103.2b: a companion is revealed.
            let begins = game.state.seats().any(|p| {
                game.state.zone(Zone::hand(p)).iter().any(|&id| cards.get(game.state.obj(id).card).opening_hand.is_some())
                    || game.state.player(p).companion_to_reveal.is_some()
            });
            if begins {
                game.state.frame_push(Frame::new(FrameKind::Opening));
            }
        }
        game.state.journal.entries.clear();
        game.state.journal.base = 0;
        // The journal of the path is the tree's record of its nodes' writes (`tree`): it is never dropped.
        game.state.journal.holds = 1;
        game
    }

    /// The question the game is waiting on, if any.
    /// Pool assignments that leave a complete payment in the pool, for shared scripted payment. This is advice:
    /// the payer's other offered assignments remain legal, and the native AI can choose each of them directly.
    pub fn viable_pool_assignments(&self, player: PlayerId, remaining: &ManaCost, options: &[ActionOption]) -> Vec<usize> {
        pay::mana::viable_pool_assignments(&self.state, player, remaining, options, &self.mana_told_apart(player))
    }

    pub fn pending(&self) -> Option<&Request> {
        self.state.agenda.last().and_then(|f| f.pending.as_ref())
    }

    pub fn is_over(&self) -> bool {
        self.state.is_over()
    }

    /// Successful casts of this commander from the command zone, including spells countered after casting.
    pub fn commander_cast_count(&self, commander: ObjectId) -> u32 {
        let Some(identity) = self.state.obj(commander).commander_id.or_else(|| crate::merge::commander_ids(&self.state, commander).into_iter().find(|&id| id != ObjectId::NONE)) else { return 0 };
        self.history().commander_casts_from_command_zone(&self.state, identity)
    }

    /// Actual combat damage dealt to `player` by this physical commander, across all zone changes.
    pub fn commander_damage(&self, commander: ObjectId, player: PlayerId) -> u32 {
        let Some(identity) = self.state.obj(commander).commander_id.or_else(|| crate::merge::commander_ids(&self.state, commander).into_iter().find(|&id| id != ObjectId::NONE)) else { return 0 };
        self.history().commander_damage_to(&self.state, identity, player)
    }

    /// Runs until the game asks something or ends.
    pub fn run(&mut self) {
        // What read the history before this run (a view of the game built between answers) is none of the rules' business.
        cantrip_api::history::take_reads();
        loop {
            if self.state.is_over() {
                return;
            }
            if self.state.agenda.is_empty() {
                turn::next_step(self);
                continue;
            }
            let at = self.state.agenda.len() - 1;
            if self.state.agenda[at].pending.is_some() {
                return;
            }
            // RX-1: a game as long as the engine records is a draw, between two frames, so that no frame is left half done.
            if self.log.len() >= self.max_events {
                let mut cx = Cx { g: self, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
                ops::end_game(&mut cx, Outcome::Draw);
                cx.record(Event::GameDrawn { reason: DrawReason::EventLimit });
                return;
            }

            let mark = self.state.mark();
            let log_mark = self.log.len() as u32;
            {
                let frame = &mut self.state.agenda[at];
                frame.mark = mark.0;
                frame.log_mark = log_mark;
            }
            let before = if self.verifying(mark.0) { Some(self.state.clone()) } else { None };
            self.takeback.reset();

            let kind = self.state.agenda[at].kind;
            // No instruction is open as a frame begins, even after a host caught a panic in one (`effect_scope`), and no
            // ability's text is being read (`Cx::own_text`, `Cx::ability_text`).
            self.effect_scope = None;
            self.own_text.set(false);
            self.effect_words.set(None);
            self.choices_announced = false;
            self.casting = None;
            self.one_event = OneEvent::NONE;
            let (flow, asked_at) = {
                let mut cx = Cx { g: self, frame: at, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
                let flow = match kind {
                    FrameKind::Opening => turn::opening(&mut cx),
                    FrameKind::BeginStep => turn::begin_step(&mut cx),
                    FrameKind::EmptyMana => turn::empty_mana_step(&mut cx),
                    FrameKind::Priority => turn::priority(&mut cx),
                    FrameKind::Settle => settle::settle(&mut cx),
                    FrameKind::Act { player } => actions::act(&mut cx, player),
                    // A card's effect is a run of instructions, each judged by the state triggers once it is done
                    // (`StateCheck`; CR 603.8, 608.2c, 611.2c), never half-done.
                    FrameKind::Resolve { .. } => {
                        // A staged run goes on with what an earlier stage changed and the state triggers have not judged.
                        let carried = cx.s().agenda[at].unjudged;
                        if carried {
                            cx.st().update_frame(at, |f| f.unjudged = false);
                        }
                        let resolving = cx.resolving().map(|item| item.object);
                        cx.g.check = StateCheck { depth: 1, resolving, due: carried, open: false, done: carried, judged: false, replacement_callback: false };
                        let flow = resolve::resolve(&mut cx);
                        let check = std::mem::replace(&mut cx.g.check, StateCheck::NONE);
                        if check.due {
                            match flow {
                                Ok(_) => settle::state_triggers_now(&mut cx),
                                // A staged run stopped at its question keeps what it did (`Game::ask_then`): the change is
                                // judged as the run goes on, as if it had never stopped. A run that is redone from its
                                // start when answered makes it again.
                                Err(Stop::Suspend) if cx.s().agenda.get(at).is_some_and(|f| f.staged) => {
                                    cx.st().update_frame(at, |f| f.unjudged = true);
                                }
                                Err(_) => {}
                            }
                        }
                        flow
                    }
                };
                (flow, cx.asked_at)
            };
            // Whoever read one ability's text gave it back, however the frame ended - done, refused or stopped at a question,
            // which its answer redoes from the start: between frames, where the game is copied, searched and shown, none is read.
            debug_assert!(!self.own_text.get() && self.effect_words.get().is_none(), "an ability's text is still being read after {kind:?}");

            loops::after_frame(&mut self.state);
            // A question was asked and the run went on regardless: its work is thrown away and redone when it is answered.
            let flow = match flow {
                Ok(_) if self.state.agenda.get(at).is_some_and(|f| f.pending.is_some()) => {
                    // The run went on past a question it could not stop at (a replacement effect asking which
                    // applies first, or a question of what one does instead): it is redone with the answer, so what it
                    // did after the question is undone now, and the question is asked of the position it was asked in,
                    // as a run that stops at its question leaves it - the cards a replacement effect drew before it
                    // asked which to discard are still there to be chosen.
                    let Frame { pending, log_kept: kept, leave_at, .. } = self.state.agenda[at].clone();
                    let (back_to, log_to) = asked_at.unwrap_or((mark, log_mark as usize));
                    self.state.revert(back_to);
                    self.log.truncate(log_to);
                    self.state.update_frame(at, |f| {
                        f.pending = pending;
                        f.log_kept = kept.min(log_to as u32);
                        f.leave_at = leave_at;
                    });
                    Err(Stop::Suspend)
                }
                // The same, for a run that went on past such a question (the return of a card exiled "until", CR 610.3) and
                // then stopped at another point that asks, which finds the question waiting: it too is put to the position
                // it was asked in, the answer judged there. A run that stopped at its question is there already.
                Err(Stop::Suspend)
                    if let Some((back_to, log_to)) = asked_at
                        && (back_to != self.state.mark() || log_to != self.log.len())
                        && self.state.agenda.get(at).is_some_and(|f| f.pending.is_some() && !f.staged) =>
                {
                    let Frame { pending, log_kept: kept, leave_at, .. } = self.state.agenda[at].clone();
                    self.state.revert(back_to);
                    self.log.truncate(log_to);
                    self.state.update_frame(at, |f| {
                        f.pending = pending;
                        f.log_kept = kept.min(log_to as u32);
                        f.leave_at = leave_at;
                    });
                    Err(Stop::Suspend)
                }
                other => other,
            };
            match flow {
                Ok(Flow::Done) => {
                    self.state.frame_remove(at);
                }
                Ok(Flow::Again) => {
                    let f = &self.state.agenda[at];
                    if !f.answers.is_empty() || !f.conceded.is_empty() {
                        self.state.update_frame(at, |f| {
                            f.answers.clear();
                            f.conceded.clear();
                        });
                    }
                }
                Err(Stop::Suspend) => {
                    if let Some(before) = before {
                        // Rolling back the run must give back exactly the state it started from.
                        let mut probe = self.state.clone_with_journal();
                        probe.rollback(mark);
                        assert!(probe == before, "a rollback did not restore the state: some write was not journalled");
                    }
                    // A staged run that stopped with nothing to ask (a cost a player who left would have paid, CR 800.4f)
                    // goes on at its next stage.
                    if self.state.agenda.get(at).is_some_and(|f| f.staged && f.pending.is_none()) {
                        continue;
                    }
                    return;
                }
                Err(Stop::Cancel) => {
                    // Everything the announcement did is undone (CR 734.1) but the mana abilities that may not be
                    // (`takeback`), and the frame goes.
                    let cursor = self.state.agenda[at].answers.len();
                    let mut cx = Cx { g: self, frame: at, cursor, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
                    takeback::take_back(&mut cx, mark, log_mark as usize, takeback::Since::default());
                    self.state.frame_remove(at);
                }
            }
            {
                let mut cx = Cx { g: self, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
                library_visibility::sync(&mut cx);
            }
            self.forget();
        }
    }

    /// Answers the outstanding request and runs on.
    pub fn answer(&mut self, request: u32, player: PlayerId, answer: Answer) -> Result<(), Rejected> {
        let Some(at) = self.state.agenda.len().checked_sub(1) else {
            return Err(Rejected("nothing is being asked".into()));
        };
        let Some(pending) = self.state.agenda[at].pending.clone() else {
            return Err(Rejected("nothing is being asked".into()));
        };
        if pending.id != request {
            return Err(Rejected(format!("request {request} is not outstanding (request {} is)", pending.id)));
        }
        if pending.player != player {
            return Err(Rejected(format!("request {request} is not for {player:?}")));
        }
        // An answer given here before leads to the node it made: the working state goes there, nothing is replayed.
        if let Some(child) = self.tree.child(self.at, request, player, &answer) {
            self.goto(child);
            return Ok(());
        }
        validate::check(self, &pending, &answer)?;
        // A required cast's choice that has already led to an attempt that could not be completed (`required`).
        if required::refuses(self, at, &pending.kind, &answer) {
            return Err(Rejected("that choice can't complete the cast, which has to be made: choose another".into()));
        }
        let here = self.marks();
        self.tree.close(self.at, here);
        // A run answered without stages is redone from its start, so the events it had recorded are thrown away and
        // the child's begin where the run did, the child keeping them to give back to its parent; the journal only grows (a
        // revert appends the inverse entries).
        let (child_start, displaced) = if self.state.agenda[at].staged {
            (here, &self.log[..0])
        } else {
            let log_mark = self.state.agenda[at].log_mark as usize;
            ((here.0, log_mark), &self.log[log_mark..])
        };
        let child = self.tree.add(self.at, (request, player, answer.clone()), child_start, displaced);

        let frame = &self.state.agenda[at];
        if frame.staged && let Some(waiting) = frame.stand_in.clone() {
            // The controller has chosen who makes the choice a player who left was asked (CR 800.4g): it is asked of them.
            let (next, kind, words) = *waiting;
            let chosen = match answer {
                Answer::Player(p) => p,
                _ => pending.player,
            };
            loops::asked(&mut self.state, &kind);
            let id = self.state.request_id();
            self.state.update_frame(at, |f| {
                f.stand_in = None;
                f.next_stage = next;
                f.pending = Some(Request { id, player: chosen, kind, may_cancel: false, words });
            });
        } else if frame.staged {
            let next = frame.next_stage;
            self.state.update_frame(at, |f| {
                f.pending = None;
                f.answers = vec![(Some(player), answer)];
                f.stage = next;
            });
        } else {
            let mark = Mark(frame.mark);
            let log_mark = frame.log_mark as usize;
            let mut answers = frame.answers.clone();
            answers.push((Some(player), answer));
            self.state.revert(mark);
            self.log.truncate(log_mark);
            self.state.update_frame(at, |f| f.answers = answers);
        }
        self.run();
        self.at = child;
        if self.verifying(child.0) {
            // Up to the node the answer was given at and back: the working state must come back exactly. The step
            // takes the history back only to where the child began (`goto` splits it off there) and puts it back, so
            // its length and that tail are what can change; copying the whole history at every answer made a long
            // game quadratic (a 256-round loop to a draw took a minute).
            let from = self.tree.start(child).1;
            let (state, len, tail) = (self.state.clone(), self.log.len(), self.log[from.min(self.log.len())..].to_vec());
            // The journal as the answer wrote it, from where the child began: coming back down journals each write's
            // undo entry again from the entry that redoes it (`GameState::step_forward`), and the journal made again
            // must undo to the same states as the one written, entry by entry.
            let child_mark = self.tree.start(child).0;
            let mut written = self.state.clone_with_journal_from(child_mark);
            let parent = self.tree.parent(child).expect("a parent");
            self.goto(parent);
            assert_eq!(self.log.len(), here.1, "going back up to the node the answer was given at did not restore its history");
            self.goto(child);
            assert!(
                self.state == state && self.log.len() == len && self.log[from.min(len)..] == tail[..],
                "moving through the game tree did not restore the position"
            );
            let mut redone = self.state.clone_with_journal_from(child_mark);
            assert_eq!(written.mark(), redone.mark(), "coming back down did not journal as many entries as the answer wrote");
            // The frames' marks too, which are no part of a position's equality: an answer reverts to them.
            let marks = |s: &GameState| s.agenda.iter().map(|f| (f.mark, f.log_mark)).collect::<Vec<_>>();
            for mark in (child_mark.0..redone.mark().0).rev() {
                written.rollback(Mark(mark));
                redone.rollback(Mark(mark));
                assert!(
                    written == redone && marks(&written) == marks(&redone),
                    "the journal made again coming back down does not undo to the states the answer's did"
                );
            }
        }
        Ok(())
    }

    /// Whether this rollback is checked (`verify`): every one in a game of ordinary size, one in `VERIFY_STRIDE` in a
    /// bigger one, picked by `tick` (the journal mark or the node), so a run checks the same ones every time.
    fn verifying(&self, tick: u32) -> bool {
        self.verify && (self.state.objects.len() <= VERIFY_EVERY_ONE_UP_TO || tick % VERIFY_STRIDE == 0)
    }

    /// Where the working state's path ends now: the journal mark and the history's length.
    fn marks(&self) -> (Mark, usize) {
        (self.state.mark(), self.log.len())
    }

    /// Moves the working state to `target` through the tree (`tree`): undoes up to the common ancestor and redoes down
    /// to it. No state is copied.
    pub fn goto(&mut self, target: tree::NodeId) {
        if target == self.at {
            return;
        }
        let here = self.marks();
        self.tree.close(self.at, here);
        let from = self.tree.path(self.at);
        let to = self.tree.path(target);
        let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
        for &node in from[shared..].iter().rev() {
            let (mark, events_from) = self.tree.start(node);
            let redos = self.state.step_back(mark);
            let events = self.log.split_off(events_from);
            self.log.extend_from_slice(self.tree.displaced(node));
            self.tree.put_away(node, redos, events);
        }
        for &node in &to[shared..] {
            let (redos, events) = self.tree.take_back(node);
            self.state.step_forward(redos);
            self.log.truncate(self.tree.start(node).1);
            self.log.extend(events);
        }
        self.at = target;
    }

    /// Lets go of the tree's nodes that are not on the way to one of `keep` or to where the game is (`tree::Tree::prune`):
    /// for a search's fork whose search will only ever go back to those (`cantrip_ai::search`, a kept tree re-rooted).
    /// An answer that led to a node let go is played out again when it is given again, to the same position; its
    /// requests are then asked under new ids, the request counter being no part of a position. The nodes let go.
    pub fn prune(&mut self, keep: &[tree::NodeId]) -> usize {
        let mut keep = keep.to_vec();
        keep.push(self.at);
        self.tree.prune(&keep)
    }

    /// The game ends from outside its rules with `outcome`, whatever is being asked of whom: a draw its players agree to (CR
    /// 104.4a), or a match clock or an abandoned table ending it (`docs/rules-exceptions.md`, RX-4). Its end reveals what
    /// every end does (CR 708.9, `ops::end_game`), and nothing more is asked. Nothing for a game already over.
    pub fn end(&mut self, outcome: Outcome) {
        if self.state.is_over() || outcome == Outcome::InProgress {
            return;
        }
        let mut cx = Cx { g: self, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
        ops::end_game(&mut cx, outcome);
    }

    /// `player` concedes (CR 104.3a), whatever is being asked of whom: they leave the game at once (`ops::concede`), after
    /// everything that has already happened. A run waiting on a question keeps the concession at the point it came
    /// (`Frame::conceded`): its replays redo the work done before it exactly and leave the game for the player there, and the
    /// question is asked again if it still is. While what happens at one time is being worked out, that point is before it
    /// (`Cx::one_event`). The conceding player's own announcement is not wound back: what it has done
    /// stands (mana abilities activated, their triggers) and leaving the game takes their objects (CR 800.4a). A run written
    /// in stages is not replayed: the player leaves at once, and a question it was asking them is made by another player,
    /// or not at all for a cost (CR 800.4f-h, `cantrip_state::stand_in`).
    pub fn concede(&mut self, player: PlayerId) {
        if self.state.player(player).lost || self.state.is_over() {
            return;
        }
        let mut now = true;
        let mut staged_at = None;
        if let Some(at) = self.state.agenda.len().checked_sub(1)
            && self.state.agenda[at].pending.is_some()
        {
            let frame = self.state.agenda[at].clone();
            if frame.kind == (FrameKind::Act { player }) {
                self.state.frame_remove(at);
            } else if frame.staged {
                staged_at = Some(at);
            } else {
                // Wound back as an answer winds it, the concession kept where it came: the replay does the rest.
                self.state.revert(Mark(frame.mark));
                self.log.truncate(frame.log_mark as usize);
                // One that came as an event was worked out comes before it (`Cx::one_event`): what was answered for it until then
                // was about a game that is no more, and is asked again.
                let (answers, events) = frame.leave_at;
                self.state.update_frame(at, |f| {
                    f.pending = None;
                    f.answers.truncate(answers as usize);
                    f.conceded.push((answers, events, player));
                });
                now = false;
            }
        }
        if now {
            let mut cx = Cx { g: self, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            ops::concede(&mut cx, player);
        }
        // A staged run's question is put again without what left with them (CR 800.4a), to whoever makes it now (CR 800.4f-h): the
        // one a choice of who makes it was about too, that choice being worked out anew.
        if let Some(at) = staged_at
            && !self.state.is_over()
        {
            let frame = self.state.agenda[at].clone();
            let Request { player: asked, kind, words, .. } = frame.pending.expect("a question");
            let (next, asked, kind, words) = match frame.stand_in {
                Some(waiting) => (waiting.0, player, waiting.1, waiting.2),
                None => (frame.next_stage, asked, kind, words),
            };
            let mut cx = Cx { g: self, frame: at, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None };
            match cx.without_departed(asked, kind, false) {
                Ok(kind) => cx.ask_staged(next, asked, kind, words),
                Err(answer) => cx.staged_unasked(next, answer),
            }
        }
        self.forget();
        self.run();
        // The replay came to the point the concession was kept at: nobody is asked while a player who conceded is in the game.
        debug_assert!(self.state.is_over() || self.state.player(player).lost, "{player:?} conceded and is still in the game");
    }

    /// Drops journal entries nothing can roll back to: everything before the oldest run still waiting, when no
    /// checkpoint is held.
    fn forget(&mut self) {
        if self.state.journal.holds > 0 {
            return;
        }
        let oldest = self.state.agenda.iter().filter(|f| f.pending.is_some() || !f.answers.is_empty()).map(|f| f.mark).min();
        let keep = oldest.unwrap_or_else(|| self.state.mark().0);
        self.state.forget_before(Mark(keep));
    }

    /// The node the game is at, for a search to come back to with [`Game::goto`].
    pub fn checkpoint(&self) -> tree::NodeId {
        self.at
    }

    /// A copy of the game for a search to play on: the working state, the journal back only as far as a run still
    /// waiting can be redone from (what `forget` keeps), the history, and a tree of its own rooted here. It answers,
    /// cancels and moves through its tree as the game would, at or after the fork and never before it: its tree's ids
    /// begin past the game's, so `goto` to a node of the true past panics. Costs the state and the journal's tail, not
    /// the game so far. The generator is the game's own; [`Game::reseed`] gives it another.
    pub fn fork_for_search(&self) -> Game {
        let waiting = self.state.agenda.iter().filter(|f| f.pending.is_some() || !f.answers.is_empty()).map(|f| f.mark).min();
        let floor = Mark(waiting.unwrap_or(self.state.mark().0));
        let state = self.state.clone_with_journal_from(floor);
        let root = self.tree.next();
        let tree = tree::Tree::rooted(root, (state.mark(), self.log.len()));
        Game { state, log: self.log.clone(), tree, at: root, cards: self.cards, verify: self.verify, max_events: self.max_events, history_end: None, check: StateCheck::NONE, spells_as_cast: Default::default(), own_text: Default::default(), producible_path: Default::default(), hypothetical_chance: None, effect_words: Default::default(), afterward: None, mana_activation_x: None, mana_rider: 0, mana_interval: None, activation: None, takeback: Default::default(), effect_scope: None, choices_announced: false, casting: None, asking_anew: None, one_event: OneEvent::NONE }
    }

    /// Gives the game's generator another seed (`GameState::reseed`): a fork for search that must not shuffle or roll
    /// as the real game will.
    pub fn reseed(&mut self, seed: u64) {
        self.state.reseed(seed);
    }

    /// Asks the waiting question again, of the position as it is now: for a fork whose hidden cards were dealt anew
    /// (`rebind_hidden`, `GameState::reorder_library`) after the question was put to the real ones - a priority's
    /// options, the cards a choice is among, and whatever the run did before it asked. The run that asked is rolled
    /// back to where it began and run again, the answers it was given replayed, as an answer would. A question asked
    /// between the stages of a staged frame (`ask_then`) is left as it was asked: its stage cannot be run again. Only
    /// on a fork still at its root.
    pub fn ask_again(&mut self) {
        assert_eq!(self.tree.len(), 1, "asking again in a game whose tree has left its root");
        assert_ne!(self.tree.root(), tree::NodeId::ROOT, "only a game forked for search (`fork_for_search`) is dealt anew");
        let Some(at) = self.state.agenda.len().checked_sub(1) else { return };
        let frame = &self.state.agenda[at];
        if frame.pending.is_none() || frame.staged {
            return;
        }
        let (mark, log_mark) = (Mark(frame.mark), frame.log_mark as usize);
        self.state.revert(mark);
        self.log.truncate(log_mark);
        self.state.update_frame(at, |f| f.pending = None);
        self.run();
    }

    /// Gives a hidden object another card, for a search's world (`cantrip_ai::determinize`): `id` and the rows it
    /// became from (`chain`, `id` first, every one of them hidden from the player the world is for). Only on a fork
    /// still at its root (`fork_for_search`): the rebind is no part of the journal (`GameState::rebind_hidden`), and a
    /// node the fork's tree had left would bring the old cards back. The history's records of those objects' abilities
    /// are rewritten too (a face-down spell's, a hidden card's ability activated from a hand).
    pub fn rebind_hidden(&mut self, chain: &[ObjectId], card: CardId) {
        assert_eq!(self.tree.len(), 1, "rebinding a hidden object of a game whose tree has left its root");
        assert_ne!(self.tree.root(), tree::NodeId::ROOT, "only a game forked for search (`fork_for_search`) is dealt anew");
        let old = self.state.obj(chain[0]).card;
        if old == card {
            return;
        }
        let mut abilities = vec![(old, card)];
        let (old_back, new_back) = (self.cards.face(old, true), self.cards.face(card, true));
        if old_back != old {
            abilities.push((old_back, new_back));
        }
        let statics = [card, new_back].iter().any(|c| self.cards.statics[c.0 as usize]);
        self.state.rebind_hidden(chain, card, &abilities, statics);
        // The rows an object left as it moved while hidden that showed its face (CR 400.7) show the new card's, printed, as
        // a hidden card is. A face-down object's show its face-down values, the world's too.
        let old_faces: Vec<CardId> = abilities.iter().map(|&(from, _)| from).collect();
        let old_names: Vec<&'static str> = old_faces.iter().map(|&c| self.cards.get(c).name).collect();
        let shows = |l: &LastKnown| old_names.contains(&l.name) || l.abilities.iter().flatten().any(|a| old_faces.contains(&a.card));
        let rows: Vec<(ObjectId, LastKnown)> = self
            .state
            .hidden_rows_showing(chain, shows)
            .into_iter()
            .map(|id| {
                let face = self.cards.face(card, self.state.obj(id).transformed);
                let c = layers::chars_as_face(&self.cards, &self.state, &self.log, id, face);
                let mana_value = cantrip_api::mana_value_of(&|c| self.cards.get(c), &self.state, id, &c);
                let row = LastKnown {
                    id,
                    commander_ids: self.state.obj(id).commander_id.map_or([ObjectId::NONE; 8], |id| [id, ObjectId::NONE, ObjectId::NONE, ObjectId::NONE, ObjectId::NONE, ObjectId::NONE, ObjectId::NONE, ObjectId::NONE]),
                    card: c.card,
                    controller: self.state.obj(id).controller,
                    name: c.name,
                    name_set: false,
                    supertypes: c.supertypes,
                    no_cost: false,
                    types: c.types,
                    subtypes: c.subtypes,
                    colors: c.colors,
                    power: c.power,
                    toughness: c.toughness,
                    base_power: c.base_power,
                    keywords: c.keywords,
                    toxic: c.toxic,
                    protection: c.protection_colors(),
                    protection_colorless: c.protection_colorless,
                    protection_players: c.protection_players,
                    protection_types: c.protection_card_types(),
                    protection_subtypes: c.protection_subtypes,
                    protection_mana_value: c.protection_mana_value,
                    spell: c.spell,
                    protection_colored_spells: c.protection_colored_spells,
                    protection_everything: c.protection_everything,
                    hexproof_from: c.hexproof_from,
                    must_attack: c.must_attack,
                    attacking: false,
                    attacked: Target::None,
                    enchanted: false,
                    suspected: false,
                    blocked_creatures: Default::default(),
                    blocking_creatures: Default::default(),
                    banded_creatures: Default::default(),
                    mana_value,
                    abilities: c.abilities,
                    words: Words::NONE,
                };
                (id, row)
            })
            .collect();
        self.state.rebind_hidden_rows(chain, &rows, shows);
        let patch = |source: ObjectId, ability: &mut AbilityRef| {
            if chain.contains(&source)
                && let Some(&(_, to)) = abilities.iter().find(|(from, _)| *from == ability.card)
            {
                ability.card = to;
            }
        };
        for record in &mut self.log {
            if let Cause::Ability { source, ability, .. } = &mut record.cause {
                patch(*source, ability);
            }
            match &mut record.event {
                Event::TokenCreatedByAbility { by, ability, .. } => {
                    patch(by.object, ability);
                    if chain.contains(&by.object) { by.text = self.cards.linked_card(ability.card); }
                }
                Event::AbilityActivated { source, ability, .. }
                | Event::Resolved { source, ability, .. }
                | Event::Triggered { source, ability }
                | Event::TriggerOnStack { source, ability, .. }
                | Event::ModesChosen { source, ability, .. }
                | Event::Done { source, ability, .. } => patch(*source, ability),
                _ => {}
            }
        }
    }

    /// Back to a node a search left from: [`Game::goto`].
    pub fn rollback(&mut self, to: tree::NodeId) {
        self.goto(to);
    }

    /// An object's characteristics.
    /// The words of the text the `index`th ability `source` has (numbered as its options are) is, for what a player is shown of
    /// it: the ability's own, where an effect gave or lent it (CR 612.3), and not its object's (`activate::ability_words`).
    pub fn ability_words(&self, source: ObjectId, index: usize) -> Words {
        if !self.state.text_changed {
            return Words::NONE;
        }
        layers::nth_ability_words(self.cards, &self.state, &self.log, source, &self.chars(source), index)
    }

    pub fn chars(&self, id: ObjectId) -> Chars {
        layers::chars(self.cards, &self.state, &self.log, id)
    }

    /// The name an object shows (its copiable values' name).
    pub fn name(&self, id: ObjectId) -> &'static str {
        self.chars(id).name
    }

    /// Whether a resolved rule about an open set applies to `id` now (CR 611.2c): the same callback as the rules ask,
    /// through the words captured when the effect began. Projections and diagnostic dumps must not ask it through the
    /// source's later text. Island Sanctuary's attack exception and Falter's blocking restriction use this interface. A rule
    /// about spells (`LastingRuleKind::about_spells`) takes in only a spell on the stack, the only object the rules ask it of.
    pub fn lasting_rule_applies(&self, effect: &ContinuousEffect, id: ObjectId) -> bool {
        let EffectKind::LastingRule { card, index, about } = effect.kind else { return false };
        self.cards.get(card).lasting_rules.get(index as usize).is_some_and(|rule| {
            if rule.rule.about_spells() && !self.state.obj(id).zone.is(ZoneKind::Stack) {
                return false;
            }
            let reads = cast::as_cast::WithWords::effect(self, effect);
            (rule.applies)(&reads, &static_rules::lasting_asker(self, effect, RuleList::LastingRules, card, usize::from(index)), about, id)
        })
    }

    /// The name of what an object is to one who knows every card, as a script or a log does: its name (`name`), but for a
    /// card exiled face down, which has none (CR 406.3a), its card's. Never what a player is shown.
    pub fn known_name(&self, id: ObjectId) -> &'static str {
        let obj = self.state.obj(id);
        if obj.face_down_card() { self.cards.get(obj.card).name } else { self.name(id) }
    }

    /// Whether `player` can't gain life right now (CR 119.7): an effect or a static ability on the battlefield says so.
    pub fn cant_gain_life(&self, player: PlayerId) -> bool {
        static_rules::cant_gain_life(self, self.cards, player)
    }

    /// Whether a tapped permanent would stay tapped through its controller's next untap step as things stand: it doesn't
    /// untap during its controller's untap step (its own `Keyword::DoesNotUntap`, or another permanent's
    /// `CardDef::untap_bans`, CR 502.3, or a resolved effect's, `static_rules::untap_step_skips`), or a stun counter would
    /// replace its untap (CR 122.1d). Reads only: for a player choosing what to tap (`cantrip_ai::pay`); the untap step itself
    /// decides (`turn::untap_step`).
    pub fn stays_tapped(&self, id: ObjectId) -> bool {
        self.chars(id).has(Keyword::DoesNotUntap)
            || static_rules::untap_banned(self, self.cards, id)
            || static_rules::untap_step_skips(self, self.cards, id, self.state.obj(id).controller)
            || self.state.obj(id).counters(CounterKind::Stun) > 0
    }

    /// Whether a static ability on the battlefield gives `player` the keyword ability `keyword` right now (CR 702.18a: "You
    /// have shroud").
    pub fn player_has(&self, player: PlayerId, keyword: Keyword) -> bool {
        layers::player_has(self.cards, &self.state, &self.log, player, keyword)
    }

    /// What the static abilities on the battlefield give `player` protection from right now (CR 702.16: "You have protection
    /// from each of your opponents"), as the protection of `Chars::PLAYER`: none where they give none.
    pub fn player_static_protection(&self, player: PlayerId) -> Option<Chars> {
        layers::player_static_protection(self.cards, &self.state, &self.log, player)
    }

    /// Whether `player` can't lose life right now (CR 119.8): a static ability on the battlefield says so.
    pub fn cant_lose_life(&self, player: PlayerId) -> bool {
        static_rules::cant_lose_life(self, self.cards, player)
    }

    /// Whether `player` doesn't lose the game for `reason` right now (CR 104.3): a static ability on the battlefield says so.
    pub fn doesnt_lose(&self, player: PlayerId, reason: LossReason) -> bool {
        static_rules::doesnt_lose(self, self.cards, player, reason)
    }

    /// Whether `player` can't win the game right now (CR 104.2b): a static ability on the battlefield says so.
    pub fn cant_win(&self, player: PlayerId) -> bool {
        static_rules::cant_win(self, self.cards, player)
    }

    /// Whether damage dealt to `player` right now is dealt as though its source had infect (CR 702.90b).
    pub fn damage_as_though_infect(&self, player: PlayerId) -> bool {
        static_rules::damage_as_though_infect(self, self.cards, player)
    }

    /// Whether `player` can't get `kind` counters right now (CR 122.1, 101.2).
    pub fn player_counters_banned(&self, player: PlayerId, kind: PlayerCounter) -> bool {
        static_rules::player_counters_banned(self, self.cards, player, kind)
    }

    /// What `creature` may attack as though it didn't have defender right now (CR 702.3b, 609.4), among the players,
    /// planeswalkers and battles its controller could attack (CR 508.1b) - an effect or a static ability on the battlefield
    /// says so of each - and whether that is every one of them. Whether it has defender at all is asked of its
    /// characteristics.
    pub fn attackable_despite_defender(&self, creature: ObjectId) -> (Vec<Target>, bool) {
        turn::attackable_despite_defender(self, self.cards, creature)
    }

    /// Whether the static abilities on the battlefield leave `creature` something to attack were its controller attacking
    /// now (CR 508.1c): "this creature can't attack unless ..." (Patchwork Beastie) forbids every attack, "creatures with
    /// flying can't attack you" (Storm, Windrider) only one on that player. A resolved "can't attack" effect is asked of
    /// the effects.
    pub fn attack_rules_allow(&self, creature: ObjectId) -> bool {
        turn::attack_rules_allow(self, self.cards, creature)
    }

    /// The parts of the mana in `player`'s pool that a rule tells apart from other mana (CR 106.3; a source, what it was as it
    /// produced the mana, and the "when that mana is spent" ability that rides it, 0 for none): mana the player spends only by
    /// choosing it, which the pool shows as that source's. While the player is asked to pay for something (`RequestKind::PayCosts`), the
    /// rules of what they pay for are asked too, as the payment asks them: the parts it offers are the parts shown.
    pub fn mana_told_apart(&self, player: PlayerId) -> Vec<cantrip_state::ManaPart> {
        let paying = match self.pending() {
            Some(Request { player: p, kind: RequestKind::PayCosts { source, .. }, .. }) if *p == player => *source,
            _ => ObjectId::NONE,
        };
        static_rules::mana_told_apart(&self.state, self.cards, player, paying)
    }

    /// Continuous public hand visibility, independent of a one-time reveal action.
    pub fn revealed_hands(&self) -> u8 {
        hand_visibility::mask(self, self.cards)
    }

    /// The cards of hands a resolved rule keeps public one by one (`LastingRuleKind::RevealedInHand`: Firestorm Phoenix),
    /// beside the whole hands of `revealed_hands`.
    pub fn revealed_hand_cards(&self) -> Vec<ObjectId> {
        hand_visibility::cards(self, self.cards)
    }

    /// Whether `player` may look at the top card of their library any time (CR 401.2), as a permanent they control says.
    pub fn may_look_at_library_top(&self, player: PlayerId) -> bool {
        permissions::may_look_at_library_top(self, self.cards, player)
    }

    /// Whether `player` may look at `id`, a face-down permanent on the battlefield, as a rule says (CR 708.5): Found Footage,
    /// Lumbering Laundry's ability. Their own they see anyway (`visibility::knows_face`).
    pub fn may_look_at_face_down(&self, player: PlayerId, id: ObjectId) -> bool {
        permissions::may_look_at_face_down(self, self.cards, player, id)
    }

    /// The top eligible for an authorized look/reveal, unless CR 401.5 keeps it hidden.
    /// This supplies timing, not permission; the caller must check the look/reveal rule.
    pub fn visible_library_top(&self, player: PlayerId) -> Option<ObjectId> {
        library_visibility::top(self, player)
    }

    /// The cards in a hand or a library that every player sees now, a reveal of them in effect (CR 701.20a): the cards a
    /// spell or ability on the stack revealed as it was announced or paid for (behold, splice), and a card whose revealing
    /// triggered an ability not yet off the stack (miracle). The card an ability was activated from there is revealed by
    /// the activation's event alone (CR 602.2a, RX-7 in `docs/rules-exceptions.md`).
    pub fn revealed_in_hidden_zones(&self) -> Vec<ObjectId> {
        let mut revealed = ops::revealed_in_hidden_zones(self);
        for player in self.state.seats() {
            if library_visibility::reveals(self, player) {
                revealed.extend(self.visible_library_top(player));
            }
        }
        revealed
    }
}

/// The view of the game a frame's run has: what card code is handed as `&mut dyn Game`.
pub(crate) struct Cx<'a> {
    pub g: &'a mut Game,
    /// The frame being run.
    pub frame: usize,
    /// How many of its answers have been taken.
    pub cursor: usize,
    /// The source of the mana ability running (CR 106.3, 605): what produces the mana it adds. None outside one, where the
    /// mana a resolving spell or ability adds is that spell's or the ability's source's.
    pub mana_source: Option<ObjectId>,
    /// A permanent about to enter the battlefield, as it would exist there (CR 614.12): what `Query::chars`,
    /// `Query::mana_value` and `Query::lost_all_abilities` answer of it while the effects that modify how it enters are judged
    /// (`ops::judged_entering`).
    pub entering: Option<ops::WouldExist>,
    /// The replacement effects that have had their one opportunity at the event whose modified event is being carried out
    /// (CR 614.5, `replace::run_then`): a card Thought Reflection's "draw two cards instead" draws meets every draw replacement
    /// but that Thought Reflection's. Empty outside one.
    pub lineage: Vec<replace::Applied>,
    /// Specific prevention receipts for the current damage formation. Nested damage calls save/restore a fresh
    /// context (CR 615.10); pure components share it. Never retained in a position or observation.
    pub damage: Option<Box<replace::DamageContext>>,
    /// Where the journal and the history stood when this run's question was asked: a run that goes on past a question it
    /// could not stop at (`ask_core`) is wound back to here, so the question is put to the position it was asked in, with
    /// the objects it names, and not to the one the run began from.
    pub asked_at: Option<(Mark, usize)>,
    /// The player whose replacement effect or mana ability is being carried out (CR 609.1, 605): the player `doer` names,
    /// over the frame's. None outside one.
    pub doer: Option<PlayerId>,
    /// The mana a permanent tapped for mana is producing (CR 106.12b), held while its mana ability's effect runs so that the
    /// replacement effects on the production meet all of it before any is added (`pay::window::activate_mana`): each addition,
    /// to whichever player's pool (Spectral Searchlight's "that player adds"). None outside such an ability, and while nothing
    /// could replace its mana.
    pub producing: Option<Vec<Produced>>,
    /// The player the last "each player" step of this run reached (`Game::still_in_game`): a question put to them until the
    /// next step reaches another is theirs as one of "each player" (`ask_core`), however many their step asks. None before any.
    pub reached: Option<PlayerId>,
}

/// One addition of mana to a pool held as part of a production (`Cx::producing`): the player whose pool it goes to, its type,
/// how much, its restriction (CR 106.6) and how long it lasts (CR 106.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Produced {
    pub to: PlayerId,
    pub mana: Mana,
    pub amount: u32,
    pub restriction: Option<ManaRestriction>,
    pub lasts: ManaLasts,
    /// What its source was as the effect added it (`ManaFrom::kinds`).
    pub kinds: SourceKinds,
}

/// The question who makes a choice a player who left the game was to make (CR 800.4g).
fn who_makes_it(source: ObjectId, candidates: Vec<PlayerId>) -> RequestKind {
    RequestKind::ChoosePlayer { source, candidates, verb: "makes the choice", amount: 0, subject: None }
}

/// What the answer to a question asked of one of several players in turn (`Game::choosing_in_turn`, announced) is published
/// as (`Event::Chose`, CR 101.4b), read from the question before it is put: its source, what an object chosen is for, and
/// what kind of answer it takes - for labelled options the card label each one is (none for a label that is no card's words:
/// a pile, a face, what the action that follows shows). Published are the objects and players chosen (nothing, of a choice
/// that allowed none) and the cards a search found, a card's labelled options, a number and a "you may" answered. Not
/// published are where looked-at cards go (`DistributeCards`: hidden), a color, a card name and a creature type (no effect
/// has players choose one in turn before acting together), and a "you may" about a card in a hidden zone, whose answer would
/// say what the card is (CR 101.4a); a question among the turns whose meaning rests on a hidden card is asked unannounced
/// (`cantrip_mechanics::players::unannounced`). A payment is published by the payment (`pay::resolution::pay_during_resolution`).
pub(crate) struct Publishes {
    source: ObjectId,
    to: ChosenTo,
    shape: Shape,
}

/// The kind of answer a published question takes (`Publishes`).
enum Shape {
    Objects,
    Number,
    May,
    /// Each label's card and index, and the words of the text offering it (`Label::WordedCard`), as the player is asked.
    Options(Vec<Option<(CardId, u8, Words)>>),
}

pub(crate) fn publishes(state: &GameState, kind: &RequestKind) -> Option<Publishes> {
    let hidden = |id: ObjectId| id.index() < state.objects.len() && state.obj(id).zone.kind().is_hidden();
    let (source, to, shape) = match kind {
        RequestKind::ChooseCards { source, purpose, .. } | RequestKind::ChooseTarget { source, purpose, .. } => {
            (*source, ChosenTo::of(*purpose), Shape::Objects)
        }
        // A search's cards found (CR 701.23): "each player searches ... then puts them onto the battlefield" has each find
        // theirs in turn before they enter together (Field of Ruin). A card found in a library is one the other seats may
        // not look at: they are told a card was found, or none.
        RequestKind::SearchLibrary { source, destination, .. } => {
            let to = match destination {
                SearchDestination::Hand => ChosenTo::PutIntoHand,
                SearchDestination::TopOfLibrary => ChosenTo::PutOnTop,
                SearchDestination::Graveyard => ChosenTo::PutIntoGraveyard,
                SearchDestination::Battlefield | SearchDestination::BattlefieldTapped => ChosenTo::PutOntoBattlefield,
                SearchDestination::Exile | SearchDestination::ExileFaceDown => ChosenTo::Exile,
                SearchDestination::Cast | SearchDestination::CastFree | SearchDestination::Found | SearchDestination::LandTappedElseHand => ChosenTo::Choose,
            };
            (*source, to, Shape::Objects)
        }
        RequestKind::ChoosePlayer { source, .. } => (*source, ChosenTo::Choose, Shape::Objects),
        RequestKind::ChooseNumber { source, .. } => (*source, ChosenTo::Choose, Shape::Number),
        RequestKind::May { source, purpose } => {
            let about = match *purpose {
                Purpose::AskMove(_, object) => object,
                _ => *source,
            };
            if hidden(about) || matches!(purpose, Purpose::RevealForMiracle(_)) {
                return None;
            }
            (*source, ChosenTo::Choose, Shape::May)
        }
        RequestKind::ChooseModes { source, modes, .. } => {
            let labels: Vec<Option<(CardId, u8, Words)>> = modes
                .iter()
                .map(|label| match *label {
                    Label::Card(card, i) | Label::Option(card, i) => Some((card, i, Words::NONE)),
                    Label::WordedCard(card, i, words) | Label::WordedOption(card, i, words) => Some((card, i, words)),
                    _ => None,
                })
                .collect();
            if labels.iter().all(Option::is_none) {
                return None;
            }
            (*source, ChosenTo::Choose, Shape::Options(labels))
        }
        _ => return None,
    };
    Some(Publishes { source, to, shape })
}

impl<'a> Cx<'a> {
    pub fn s(&self) -> &GameState {
        &self.g.state
    }

    pub fn st(&mut self) -> &mut GameState {
        &mut self.g.state
    }

    pub fn cards(&self) -> &'static CardTable {
        self.g.cards
    }

    /// How the source of the spell or ability resolving now acquired that ability (CR 607.5), where `source` is that source:
    /// what a delayed or reflexive triggered ability it creates is linked by. Own for anything else.
    pub(crate) fn resolving_acquired(&self, source: ObjectId) -> Acquired {
        let s = &self.g.state;
        let serial = s.agenda.iter().rev().find_map(|f| match f.kind {
            cantrip_state::FrameKind::Resolve { serial } => Some(serial),
            _ => None,
        });
        serial
            .and_then(|serial| s.stack.iter().find(|i| i.serial == serial))
            .filter(|i| i.object == source)
            .map_or(Acquired::OWN, |i| i.acquired)
    }

    /// A player who conceded by this point of the run leaves the game here, on every replay (`Game::concede`). Again at the
    /// same point does nothing more: a player who has left does not leave again - but one whose leaving was undone with the
    /// action it came in the middle of (`takeback::take_back`) does. What a leaving brings about - the return of what was exiled
    /// until a permanent leaves - ends events of the run (`Cx::one_event`), and who concedes after those leaves here too.
    pub(crate) fn concessions_here(&mut self) -> bool {
        if self.g.state.agenda.get(self.frame).is_none_or(|f| f.conceded.is_empty()) {
            return false;
        }
        let mut changed = false;
        while !self.g.state.is_over() {
            let conceding = self.conceding_here().next();
            let Some(player) = conceding else { break };
            takeback::leave(self, player);
            changed = true;
        }
        changed
    }

    /// The players who conceded by this point of the run and are still in the game: whom `concessions_here` has leave it.
    pub(crate) fn conceding_here(&self) -> impl Iterator<Item = PlayerId> + '_ {
        self.g.state.agenda.get(self.frame).map_or(&[][..], |f| &*f.conceded).iter()
            .filter(|&&(at, events, p)| at as usize <= self.cursor && events <= self.g.one_event.count && !self.g.state.player(p).lost)
            .map(|&(_, _, p)| p)
    }

    /// Carries out `f`, which works out what is to happen at one time and then makes it happen (`event_happens`), every question
    /// it asks before that included - which of several replacement effects applies first, what is paid as a permanent enters.
    /// All of it is judged on one game: the one before the event (CR 603.10a, 614.12, 616.1, 704.3). So a player who
    /// concedes at one of those questions (CR 104.3a) leaves before the event, of which nothing has happened yet, and it is worked
    /// out again without them and what left with them (CR 800.4a): what moves, what applies to it and who chooses that, what
    /// looks back on it. What was answered for it is asked again. One within the working out of another is a part of that one.
    pub(crate) fn one_event<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        if self.g.one_event.began.is_some() {
            return f(self);
        }
        self.g.one_event.count += 1;
        // What a leaving does is an event of its own, at whose questions another player may concede.
        while self.concessions_here() {
            self.g.one_event.count += 1;
        }
        self.g.one_event.began = Some((self.cursor as u32, self.g.one_event.count));
        self.g.one_event.log = self.g.log.len();
        let result = f(self);
        self.event_happens();
        result
    }

    /// Carries out `f`, which works out a part of the event under way: an event within it is no end of that one
    /// (`OneEvent::planning`).
    pub(crate) fn working_out<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.g.one_event.planning += 1;
        let result = f(self);
        self.g.one_event.planning -= 1;
        result
    }

    /// What `one_event` worked out is worked out, and happens now: who concedes at a question from here on leaves after it.
    pub(crate) fn event_happens(&mut self) {
        let event = &mut self.g.one_event;
        if event.planning == 0 && event.began.take().is_some() {
            event.count += 1;
        }
    }

    /// Stops a cast (`Game::casting`) that a player leaving the game (CR 104.3a) has ended. Where its caster left, the spell left
    /// with them or was exiled (CR 800.4a), so nobody goes on announcing or paying for it, and what they did stands: it stops
    /// with no question waiting, which only `cast::cast_as_it_resolves` sees, and the resolution goes on from there (one who
    /// leaves as they cast with priority ends their action whole, `Game::concede`). Where the spell left with its owner, its
    /// caster can't complete the cast, and it is taken back as any other that can't be (CR 601.2, 734.1).
    pub(crate) fn still_casting(&self) -> R<()> {
        match self.g.casting {
            Some(Casting { player, .. }) if !self.g.state.in_game(player) => Err(Stop::Suspend),
            Some(Casting { spell, .. }) if cantrip_state::departed(&self.g.state, spell) => Err(Stop::Cancel),
            _ => Ok(()),
        }
    }

    /// Whether the question this run puts `player` next is one answered before, which `ask_core` gives back whatever the question
    /// lists: a run is redone from its start once its question is answered (`Game::answer`), so what it works out to ask was
    /// worked out for the answer already, and checked against it then (`validate::check`). Not where a player conceded in the
    /// run, whose question is worked out again without them, nor in a required cast's search, which narrows what is asked.
    pub(crate) fn answered_before(&self, player: PlayerId) -> bool {
        let frame = &self.g.state.agenda[self.frame];
        frame.conceded.is_empty()
            && !self.g.state.player(player).lost
            && !required::searching(self.g, self.frame)
            && frame.answers.get(self.cursor).is_some_and(|&(by, _)| by.is_none_or(|by| by == player))
    }

    /// A question a rule procedure asks a player about their own game action - priority, attacks, blocks, the discard to hand
    /// size, a mulligan, the order of their triggers, a choice of the rules about their own objects: None when the player has
    /// left the game, whether before or as it is asked (a concession at this point of the run), for the action ends with them
    /// and no one makes it (CR 800.4a, 800.4d, 800.4j). The procedure goes on as the player's leaving requires.
    pub(crate) fn ask_rule(&mut self, player: PlayerId, kind: RequestKind) -> R<Option<Answer>> {
        self.concessions_here();
        if self.g.state.player(player).lost {
            return Ok(None);
        }
        self.ask_core(player, kind, false).map(Some)
    }

    /// `ask_core` for a procedure whose question follows from more than what it lists - what is on the stack, what each of several
    /// answers would leave legal: none, and the question not put, where a player leaves the game as it would be, or as it is asked
    /// who makes it for one who has left (CR 104.3a, 800.4g-h). The procedure then reads the game again and asks anew.
    pub(crate) fn ask_anew(&mut self, player: PlayerId, kind: RequestKind, may_cancel: bool) -> R<Option<Answer>> {
        self.g.asking_anew = Some(false);
        let answer = self.ask_core(player, kind, may_cancel);
        let left = self.g.asking_anew.take();
        answer.map(|answer| (left != Some(true)).then_some(answer))
    }

    /// `ask_anew` for a question of a payment (CR 601.2g-h): what it offers is worked out again where another player leaves the
    /// game as it is asked, who may leave the payer with more to pay with (what comes back as a permanent of theirs leaves), not
    /// only with less (CR 800.4a). A payer who leaves pays nothing (CR 800.4f).
    pub(crate) fn ask_paying(&mut self, payer: PlayerId, kind: RequestKind, may_cancel: bool) -> R<Option<Answer>> {
        let answer = self.ask_anew(payer, kind, may_cancel)?;
        Ok(answer.or_else(|| (!self.g.state.in_game(payer)).then_some(Answer::Pass)))
    }

    /// How much of the history the question this run is about to put leaves beyond any answer, cancel or take-back to cut
    /// back (`Frame::log_kept`): an action being taken may be given up whole (CR 734.1, `Game::run`), from its frame's start;
    /// any other run only from the start of an action still under way within it (`takeback::kept_to`), or of an event being
    /// worked out, which a concession has worked out again (`one_event`).
    fn log_kept(&self) -> u32 {
        let frame = &self.g.state.agenda[self.frame];
        let kept = match frame.kind {
            FrameKind::Act { .. } => frame.log_mark,
            _ => takeback::kept_to(self.g) as u32,
        };
        let event = &self.g.one_event;
        if event.began.is_some() { kept.min(event.log as u32) } else { kept }
    }

    pub fn ask_core(&mut self, player: PlayerId, kind: RequestKind, may_cancel: bool) -> R<Answer> {
        self.ask_core_in(player, kind, may_cancel, None)
    }

    /// `ask_core` for a question whose asking text has `text` for words rather than its source's (`Request::words`): a
    /// reflexive or delayed triggered ability's targets, chosen in the words of the text that made it (CR 603.12, 113.7a).
    pub(crate) fn ask_core_in(&mut self, player: PlayerId, kind: RequestKind, may_cancel: bool, text: Option<Words>) -> R<Answer> {
        // A question of a required cast's (`required`): asked without its dead answers, and a dead end where every answer is.
        if required::searching(self.g, self.frame) {
            return self.ask_core_required(player, kind, may_cancel, text);
        }
        self.ask_core_free(player, kind, may_cancel, text)
    }

    /// `ask_core` for a question of a required cast's (`required`), off the ordinary path.
    #[cold]
    #[inline(never)]
    fn ask_core_required(&mut self, player: PlayerId, kind: RequestKind, may_cancel: bool, text: Option<Words>) -> R<Answer> {
        let words = self.asking_words(&kind, text);
        let Ok(kind) = required::narrow(self.g, self.frame, player, kind, words) else { return Err(Stop::Cancel) };
        let shape = kind.clone();
        let answer = self.ask_core_free(player, kind, may_cancel, text)?;
        required::walked(self.g, self.frame, &shape, &answer);
        Ok(answer)
    }

    /// `ask_core` without a required cast's narrowing: its body, in `ask_core` itself on the ordinary path.
    #[inline(always)]
    fn ask_core_free(&mut self, player: PlayerId, kind: RequestKind, may_cancel: bool, text: Option<Words>) -> R<Answer> {
        // An action whose payment has made hidden information known may not be taken back (`takeback::may_take_back`, CR
        // 734.1): its player is offered no cancel.
        let announced = may_cancel;
        let may_cancel = may_cancel && takeback::may_take_back(self.g);
        // A real choice, asked or answered on a re-run, ends a run of passes (`loops`; RX-4).
        // A player who conceded at this point of the run leaves the game here, on every replay (`Game::concede`).
        let any_conceded = !self.g.state.agenda[self.frame].conceded.is_empty();
        // Only at a question that is put to a player still in the game: one to a player who had already left is answered for
        // them or asked of another (below), and a concession comes no earlier than the question it was made at.
        let left = !self.g.state.player(player).lost && self.concessions_here();
        // A cast whose player has just left goes no further, whoever is asked (CR 800.4a).
        self.still_casting()?;
        if left && self.g.asking_anew.is_some() {
            self.g.asking_anew = Some(true);
            return Ok(Answer::Pass);
        }
        // A player who has left the game makes no choice: a cost is not paid, and anything else is chosen by another player
        // (CR 800.4f-h). Any question this asks is one of the run's, replayed as the others are.
        if self.g.state.player(player).lost {
            // But a player who concedes as an "each player" step that reached them, still in the game, asks them is no longer one
            // of "each player" (CR 800.4a, `cantrip_mechanics::players`): no one is asked in their place.
            if self.reached == Some(player) {
                return Ok(Answer::Pass);
            }
            return match cantrip_state::stand_in(&self.g.state, &kind, player) {
                // No one is asked: a procedure that can tell asks through `ask_rule`.
                cantrip_state::StandIn::Unpaid | cantrip_state::StandIn::NotAsked => Ok(Answer::Pass),
                // Nor where all there was to choose among left with them, so that nobody picks who makes a choice there isn't.
                _ if let Err(answer) = cantrip_state::without_departed(&self.g.state, kind.clone(), may_cancel) => Ok(answer),
                cantrip_state::StandIn::By(other) => self.ask_core_in(other, kind, may_cancel, text),
                cantrip_state::StandIn::Chosen { chooser, source, candidates } => {
                    // A player who leaves as this is asked: who chooses, and who may be chosen, is worked out again without them.
                    if self.concessions_here() {
                        if self.g.asking_anew.is_some() {
                            self.g.asking_anew = Some(true);
                            return Ok(Answer::Pass);
                        }
                        return self.ask_core_in(player, kind, may_cancel, text);
                    }
                    let chosen = self.choose_stand_in(chooser, source, candidates, may_cancel)?;
                    self.ask_core_in(chosen, kind, may_cancel, text)
                }
            };
        }
        // After a concession here or earlier in the run, the question offers nothing that left with the player who conceded
        // (CR 800.4a): the code asking it listed what it offers before they left. A question left with nothing to ask is answered
        // unasked. What `as_allowed` let be asked stays allowed: a player leaving only takes away what kept a card from being
        // discarded or sacrificed, and ends no effect that gave the player asked control (CR 800.4a).
        let changed = any_conceded && self.g.state.agenda[self.frame].conceded.iter().any(|&(at, _, _)| at as usize <= self.cursor);
        let kind = if changed {
            match self.without_departed(player, kind, announced) {
                Ok(kind) => kind,
                Err(answer) => return Ok(answer),
            }
        } else {
            kind
        };
        // The answer given here before, replayed: only ever the answer of the player asked, and after a concession earlier in the
        // run only one that still answers the question (the game may have changed under it).
        let replay = {
            let frame = &self.g.state.agenda[self.frame];
            frame
                .answers
                .get(self.cursor)
                .filter(|(by, _)| by.is_none_or(|by| by == player))
                .map(|(_, answer)| answer)
                .filter(|answer| !changed || validate::check(&*self.g, &Request { id: 0, player, kind: kind.clone(), may_cancel, words: self.asking_words(&kind, text) }, answer).is_ok())
                .cloned()
        };
        if replay.is_none() && self.cursor < self.g.state.agenda[self.frame].answers.len() {
            let (at, cursor) = (self.frame, self.cursor);
            self.g.state.update_frame(at, |f| {
                f.answers.truncate(cursor);
            });
        }
        loops::asked(&mut self.g.state, &kind);
        if let Some(answer) = replay {
            self.cursor += 1;
            if Self::shows(&kind) {
                self.shown(player, &kind);
            }
            return Ok(answer);
        }
        let frame = &self.g.state.agenda[self.frame];
        // A question is already waiting: an operation that cannot carry the suspension out (a zone change asking
        // which replacement applies first) went on with the first, and the run is abandoned and replayed once the
        // answer is in (see `Game::run`). No second question replaces it.
        if frame.pending.is_some() {
            return Err(Stop::Suspend);
        }
        settle::verify_control(self);
        let words = self.asking_words(&kind, text);
        let id = self.g.state.request_id();
        let at = self.frame;
        let kept = self.log_kept();
        let event = self.g.one_event;
        let leave_at = event.began.unwrap_or((self.cursor as u32, event.count));
        self.g.state.update_frame(at, |f| {
            f.pending = Some(Request { id, player, kind, may_cancel, words });
            f.log_kept = kept;
            f.leave_at = leave_at;
        });
        // The position the question is asked in: a run that goes on past it is wound back to here (`Game::run`).
        self.asked_at = Some((self.g.state.mark(), self.g.log.len()));
        Err(Stop::Suspend)
    }

    /// Puts the question a run written in stages goes on with at stage `next` once it is answered (`Game::ask_then`). Of a player
    /// who has left the game (CR 800.4f-h), as `ask_core` treats it: a cost is not paid - the run goes on at the next stage with
    /// nothing given - and anything else is asked of the player who makes it instead, once that player has been chosen where
    /// there is a choice.
    fn ask_staged(&mut self, next: u16, player: PlayerId, kind: RequestKind, words: Option<Box<Words>>) {
        let at = self.frame;
        let stands_in = (!self.g.state.in_game(player)).then(|| cantrip_state::stand_in(&self.g.state, &kind, player));
        if matches!(stands_in, Some(cantrip_state::StandIn::By(_) | cantrip_state::StandIn::Chosen { .. }))
            && let Err(answer) = cantrip_state::without_departed(&self.g.state, kind.clone(), false)
        {
            return self.staged_unasked(next, answer);
        }
        let (player, kind, words, waiting) = match stands_in {
            None => (player, kind, words, None),
            Some(cantrip_state::StandIn::By(other)) => (other, kind, words, None),
            Some(cantrip_state::StandIn::Chosen { chooser, source, candidates }) => (chooser, who_makes_it(source, candidates), None, Some(Box::new((next, kind, words)))),
            Some(cantrip_state::StandIn::Unpaid | cantrip_state::StandIn::NotAsked) => return self.staged_unasked(next, Answer::Pass),
        };
        settle::verify_control(self);
        loops::asked(&mut self.g.state, &kind);
        let id = self.g.state.request_id();
        let kept = self.log_kept();
        self.g.state.update_frame(at, |f| {
            f.staged = true;
            f.next_stage = next;
            f.stand_in = waiting;
            f.pending = Some(Request { id, player, kind, may_cancel: false, words });
            f.log_kept = kept;
        });
    }

    /// A run written in stages goes on at stage `next` with an answer nobody was asked for.
    fn staged_unasked(&mut self, next: u16, answer: Answer) {
        let at = self.frame;
        self.g.state.update_frame(at, |f| {
            f.staged = true;
            f.stand_in = None;
            f.pending = None;
            f.answers = vec![(None, answer)];
            f.stage = next;
        });
    }

    /// Which of `candidates` makes a choice a player who left the game was to make, as `chooser` chooses (CR 800.4g-h,
    /// `cantrip_state::StandIn::Chosen`).
    fn choose_stand_in(&mut self, chooser: PlayerId, source: ObjectId, candidates: Vec<PlayerId>, may_cancel: bool) -> R<PlayerId> {
        let first = candidates[0];
        match self.ask_core(chooser, who_makes_it(source, candidates), may_cancel)? {
            Answer::Player(p) => Ok(p),
            _ => Ok(first),
        }
    }

    /// Who makes a choice an object of `controller`'s gives `player`, asked as the rules put that object on the stack: `player`,
    /// or once they have left the game whoever makes it instead (CR 800.4g, `cantrip_state::another_chooser`). None where a player
    /// leaves the game as that is asked (CR 104.3a): what there is to choose is read again first.
    pub(crate) fn who_chooses(&mut self, player: PlayerId, controller: PlayerId, source: ObjectId) -> R<Option<PlayerId>> {
        if self.g.state.in_game(player) {
            return Ok(Some(player));
        }
        Ok(match cantrip_state::another_chooser(&self.g.state, source, controller) {
            cantrip_state::StandIn::By(other) => Some(other),
            cantrip_state::StandIn::Chosen { .. } if self.concessions_here() => None,
            cantrip_state::StandIn::Chosen { chooser, source, candidates } => Some(self.choose_stand_in(chooser, source, candidates, false)?),
            cantrip_state::StandIn::Unpaid | cantrip_state::StandIn::NotAsked => Some(controller),
        })
    }

    /// Whether nothing this run does from here on can matter: it has put a question to a player that it could not stop at
    /// (`asked_at`: which replacement effect applies first, a "you may ... instead") and goes on only with a default answer
    /// no one gave, to be wound back to where the question was asked once it ends (`Game::run`) and run again with the
    /// answer. Every way that run can end is that: one that returns with the question waiting, or stops at a later
    /// question, which finds it waiting. So the work it would do is thrown away whatever it is - the 2^K draws K "draw two
    /// cards instead" make of one (#3451) - and is not done.
    ///
    /// Only where nothing can keep that work or wind the run back past its question instead: in a frame not written in
    /// stages (a staged run that stops keeps what it did, `ask_then`), not an announcement (one given up is taken back to
    /// where it began, `Stop::Cancel`), with no action under way that began before the question (a cast or payment an
    /// effect makes, a mana ability activated for one, a declaration with costs: a take-back winds it back to its start,
    /// before the question, `takeback::none_under_way_since_before`), and outside a hypothetical game whose chance is
    /// enumerated (a speculation or a judge of mana counts the chance operations its runs meet).
    #[inline]
    pub(crate) fn past_its_question(&self) -> bool {
        match self.asked_at {
            None => false,
            Some((asked, _)) => self.question_waits_unkept(asked),
        }
    }

    #[cold]
    #[inline(never)]
    fn question_waits_unkept(&self, asked: Mark) -> bool {
        let Some(frame) = self.g.state.agenda.get(self.frame) else { return false };
        frame.pending.is_some()
            && !frame.staged
            && !matches!(frame.kind, FrameKind::Act { .. })
            && self.g.hypothetical_chance.is_none()
            && takeback::none_under_way_since_before(self.g, asked)
    }

    /// `cantrip_state::without_departed`, with a choice of exactly so many cards judged by the rest of its rule too: where no
    /// such choice is left among the cards there are ("a land card that player owns", that player gone), a cost is given up (CR
    /// 118.3), what is done as far as it can be takes as many as it can (`Selection::or_fewer`, CR 609.3), and where that is
    /// none, or it is done whole or not at all, it is answered with none, unasked.
    #[cold]
    fn without_departed(&self, player: PlayerId, kind: RequestKind, may_cancel: bool) -> Result<RequestKind, Answer> {
        let mut kind = cantrip_state::without_departed(&self.g.state, kind, may_cancel)?;
        let search = matches!(kind, RequestKind::SearchLibrary { .. });
        if let RequestKind::ChooseCards { source, cards, rule, .. } | RequestKind::SearchLibrary { source, library: cards, rule, .. } = &mut kind
            && let Count::Exactly(n) = rule.count
            && !cantrip_api::select::can_answer(self, rule, player, *source, cards)
        {
            if may_cancel {
                return Err(Answer::Cancel);
            }
            rule.count = Count::AsManyAsCan(n);
            let none = cantrip_api::select::Choice { chooser: player, source: *source, candidates: cards, selected: &[] };
            if !search && !rule.or_fewer || !cantrip_api::select::judge(self, rule, &none).addable.any() {
                return Err(Answer::Cards(Vec::new()));
            }
        }
        Ok(kind)
    }

    /// Whether a question shows its player the cards it names (`shown`).
    fn shows(kind: &RequestKind) -> bool {
        matches!(
            kind,
            RequestKind::DistributeCards { .. } | RequestKind::SearchLibrary { .. } | RequestKind::ChooseCards { .. } | RequestKind::ChooseName { .. } | RequestKind::ChooseTarget { .. }
        )
    }

    /// The hidden cards a question showed its player, recorded as it is answered (`Event::Shown`): the cards a scry,
    /// surveil or look at the top looked at, a library searched, a hand chosen from. Only the questions that show cards;
    /// priority and combat name nothing hidden.
    #[inline(never)]
    fn shown(&mut self, player: PlayerId, kind: &RequestKind) {
        let mut hidden: Vec<ObjectId> = Vec::new();
        kind.objects(&mut |id| {
            if id.index() < self.g.state.objects.len() && !hidden.contains(&id) && hidden_from(&self.g.state, player, id) {
                hidden.push(id);
            }
        });
        for card in hidden {
            self.record(Event::Shown { player, card });
        }
    }

    /// Whether a choice `player` is asked now is published as they make it (`Event::Chose`, CR 101.4b): one an effect asks
    /// as a spell or ability resolves (CR 608.2d) of several players in turn before acting on their choices together (CR
    /// 101.4: inside `Game::choosing_in_turn`, announced), outside a mana ability's (whose choices are its own), of a
    /// player still in the game - a choice made for one who left is another player's (CR 800.4g).
    pub(crate) fn publishes_choices_of(&self, player: PlayerId) -> bool {
        self.g.choices_announced
            && self.mana_source.is_none()
            && self.g.state.agenda.get(self.frame).is_some_and(|f| matches!(f.kind, FrameKind::Resolve { .. }))
            && !self.g.state.player(player).lost
    }

    /// A choice `player` made as a spell or ability resolved, recorded as they made it so that every player knows it from
    /// then on (`Event::Chose`, CR 101.4b): what `answer` chose of the question `publishes` was read from. Recorded only:
    /// nothing triggers on it, and it changes nothing.
    #[inline(never)]
    fn publish_choice(&mut self, player: PlayerId, publishes: &Publishes, answer: &Answer) {
        let (source, to) = (publishes.source, publishes.to);
        let chose = |cx: &mut Self, choice: ChoiceMade| cx.record_only(Event::Chose { player, source, choice, to });
        let before = self.g.log.len();
        match (&publishes.shape, answer) {
            (Shape::Objects, Answer::Cards(cards)) => {
                for &card in cards {
                    chose(self, ChoiceMade::Object(card));
                }
            }
            (Shape::Objects, Answer::Targets(targets)) => {
                for &target in targets {
                    match target {
                        Target::Object(object) => chose(self, ChoiceMade::Object(object)),
                        Target::Player(p) => chose(self, ChoiceMade::Player(p)),
                        Target::Ability(_) | Target::None => {}
                    }
                }
            }
            (Shape::Objects, Answer::Player(p)) => chose(self, ChoiceMade::Player(*p)),
            (Shape::Options(labels), Answer::Modes(indices)) => {
                for &i in indices {
                    // In the words the player was asked it in (CR 612.1), kept in the record as they were then: every
                    // player is told the same, now and on every replay.
                    if let Some(&Some((card, index, words))) = labels.get(usize::from(i)) {
                        chose(self, ChoiceMade::Option(card, index, words.key()));
                    }
                }
            }
            (Shape::Number, Answer::Announce(n)) => chose(self, ChoiceMade::Number(*n)),
            (Shape::May, Answer::Yes | Answer::No) => chose(self, ChoiceMade::May(*answer == Answer::Yes)),
            _ => {}
        }
        // A choice of objects that chose none ("you may put a card from your hand onto the battlefield", answered with
        // nothing) is a choice too: the players after know it was nothing.
        let none = match answer {
            Answer::Cards(cards) => cards.is_empty(),
            Answer::Targets(targets) => targets.is_empty(),
            Answer::Pass => true,
            _ => false,
        };
        if matches!(publishes.shape, Shape::Objects) && none && self.g.log.len() == before {
            chose(self, ChoiceMade::Nothing);
        }
    }

    /// A delayed triggered ability is created (CR 603.7) about `subject`, carrying `chosen` (`Delayed::chosen`).
    fn delayed(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, chosen: Option<ChosenValue>) {
        let since = self.g.log.len() as u32;
        let acquired = self.resolving_acquired(source);
        let words = Some(Query::words(&*self, source));
        self.g.state.delayed_push(cantrip_state::Delayed { when, source, controller, ability, subject, members: cantrip_state::Span::default(), since, acquired, words, unless: None, chosen });
    }

    /// A reflexive triggered ability triggers (CR 603.12): `count` is the number its "that many" counts, if it has one.
    fn reflexive(&mut self, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, count: Option<u32>, objects: &[ObjectId]) {
        // A reflexive triggered ability is an ordinary one (CR 603.12): its intervening "if" must hold for it to trigger at all
        // (CR 603.4), not only as it resolves.
        // Asked as the ability it is, acquired as the resolving one that makes it trigger was (CR 607.5).
        let acquired = self.resolving_acquired(source);
        let by = layers::given_link(self.g.cards, &self.g.state, source, ability, acquired);
        if let AbilityDef::Triggered(TriggeredDef { condition: Some(condition), .. }) = self.g.cards.ability(ability)
            && !condition(&*self, &Asker { instance: Some(AbilityInstance::new(ability, acquired)), source, controller, by, spell: false })
        {
            return;
        }
        let members = self.g.state.members_push(objects);
        self.g.state.trigger_push(cantrip_state::PendingTrigger { chosen: None, cause: None, event_amount: None,
            source,
            ability,
            controller,
            subject,
            data: [0; 2],
            members,
            count,
            since: None,
            acquired,
            instance: acquired,
            // Made to trigger by the resolving ability, it is part of that ability's text, as it was put on the stack
            // (CR 603.12, 113.7a), whatever has changed its source's text since.
            words: Some(Query::words(&*self, source)),
        });
    }

    /// The game state changed with no event to ask the state triggers after (an effect began, an object became a copy): they
    /// are asked now (CR 603.8), or, inside an instruction the card performs as several calls (`Game::one_instruction`), once
    /// it is done - an exchange of control is not judged with one permanent given and the other not yet taken.
    pub(crate) fn state_changed(&mut self) {
        takeback::settled(self, takeback::Rule::Changed, |cx| cx.settle_change());
    }

    fn settle_change(&mut self) {
        library_visibility::sync(self);
        // An attacking or blocking creature that is no longer a creature, and a planeswalker or battle being attacked that is
        // no longer one, leave combat as they stop being one (CR 506.4), not when an event next settles the game; inside an
        // instruction, once it is done (`ops::as_one_instruction`).
        if self.s().settle_held.get() == 0 {
            ops::settle_combat(self);
            // So does a paired creature that is no longer a creature on the battlefield leave its pair (CR 702.95e).
            pairing::settle(self);
            hand_visibility::sync(self);
            world::sync(self);
        }
        given::sync(self);
        let check = &mut self.g.check;
        if check.depth == 0 {
            settle::state_triggers_now(self);
            return;
        }
        check.due = true;
        // A change by an instruction after another's that is not judged yet: the card has not said whether they are one.
        let unsaid = check.done;
        if check.resolving.is_some() && check.depth == 1 {
            check.done = true;
        } else {
            check.open = true;
        }
        if unsaid {
            self.unsaid();
        }
    }

    /// A continuous effect begins (`Game::add_effect`). Its controller is the controller of what made it (CR 611.2a, 113.8,
    /// 603.3a): the replacement effect or mana ability being carried out (`Cx::doer`), else the spell or ability resolving -
    /// whoever controls its source by then (CR 603.7d) - and only for an effect no instruction makes, whoever controls the
    /// source now.
    fn begin_effect(&mut self, source: ObjectId, affected: ObjectId, kind: EffectKind, duration: Duration) {
        // An object that has changed zones is a new object the effect knows nothing of (CR 400.7, 611.2c), and "for as long
        // as [the source] remains on the battlefield" is over before it begins once the source has left (CR 611.2b).
        if !(live(&self.g.state, affected) || kind.outlives_affected()) {
            return;
        }
        // A player who has left the game controls nothing: an effect that would give them control ends as they leave, so one
        // that would begin after they left never does: the object doesn't change to their control (CR 800.4a, 800.4b).
        if let EffectKind::Control(player) = kind
            && self.g.state.player(player).lost
        {
            return;
        }
        // A phased-out permanent is in no set of objects an effect affects, even one naming it (CR 702.26e).
        if self.g.state.obj(affected).zone.is(ZoneKind::PhasedOut) && !kind.outlives_affected() {
            return;
        }
        // "During its controller's next turn" counts from the turn it begins in, which the core reads, never the card.
        let duration = match duration {
            Duration::DuringControllersNextTurn(_) => {
                debug_assert!(
                    matches!(kind, EffectKind::MustAttackAt(_) | EffectKind::CantAttack),
                    "only the declaration of attackers reads whether it is the controller's next turn"
                );
                Duration::DuringControllersNextTurn(self.g.state.turn.number)
            }
            // Only the untap step reads it, of a permanent's untapping.
            Duration::DuringItsControllersNextUntapStep | Duration::DuringControllersNextUntapSteps(_) => {
                debug_assert!(kind == EffectKind::DoesntUntap, "only an effect on untapping lasts until its controller's next untap step");
                duration
            }
            other => other,
        };
        let controller = self.effect_controller().unwrap_or(self.g.state.obj(source).controller);
        // The changes of layers one instruction makes are made at one time, the timestamp its first took (CR 613.7b,
        // `effect_scope`); the layers apply those from one source on one object as one effect (CR 613.6,
        // `layers::collect_entries`). A replacement or prevention effect, found by its timestamp, has one of its own, as
        // does what a mana ability activated within the instruction makes (`with_mana_interval` begins its own scope).
        let layered = layers::effect_layer(kind).is_some();
        let timestamp = match self.g.effect_scope {
            Some(Some(shared)) if layered => shared,
            Some(None) if layered => {
                let first = self.g.state.timestamp();
                self.g.effect_scope = Some(Some(first));
                first
            }
            _ => self.g.state.timestamp(),
        };
        let words = self.granting_words(source, kind);
        let effect = ContinuousEffect { source, controller, timestamp, affected, kind, duration, words };
        // A duration already over as the effect would begin never starts, and the effect does nothing (CR 611.2b).
        if !ops::duration_begins(self, &effect) {
            return;
        }
        self.g.state.effect_push(effect);
        // A static ability given to a permanent that affects other objects makes it a source of static abilities.
        if let EffectKind::AddAbility(ability) = kind
            && matches!(self.cards().ability(ability), AbilityDef::Static(s) if !s.own)
        {
            self.g.state.see_statics();
        }
        // Control is settled as the effect begins; inside an instruction that holds settling (an exchange of control's
        // two halves, CR 701.12a), once it is done (`ops::as_one_instruction`), so what the changes trigger sees them both.
        if matches!(kind, EffectKind::Control(_)) && self.g.state.settle_held.get() == 0 {
            ops::settle_control(self);
        }
        // What it changes may end a "for as long as" (Old Man of the Sea's "that creature's power remains less than or
        // equal to"), and with it the control it gave, at once (CR 611.2b).
        ops::settle_at_once(self);
        self.state_changed();
    }

    /// An action the rules make a point of the game is done (a draw, CR 121.2): what it changed with no event is judged now.
    pub(crate) fn judge_if_due(&mut self) {
        if takeback::leaves_again(self.g) {
            return;
        }
        if self.g.check.due {
            settle::state_triggers_now(self);
        } else {
            takeback::nothing_to_judge(self);
        }
    }

    /// The state triggers have judged the game as it is now (`StateCheck`): every change so far is seen.
    pub(crate) fn state_judged(&mut self) {
        let StateCheck { depth, resolving, replacement_callback, .. } = self.g.check;
        self.g.check = StateCheck { depth, resolving, replacement_callback, judged: true, ..StateCheck::NONE };
    }

    /// Carries out `f` as one instruction (`StateCheck`): what it changes with no event is judged once it is done, and, within
    /// a resolution, is one change however many it makes.
    /// The outermost one open is the unit of one continuous effect too (`effect_scope`, CR 613.6): every change of a layer
    /// it makes from one source is a part of that effect, until a sentence ends inside it (`end_sentence`).
    pub(crate) fn instruction<T>(&mut self, f: impl FnOnce(&mut Self) -> T, done: impl FnOnce(&T) -> bool) -> T {
        let outermost = self.g.effect_scope.is_none();
        if outermost {
            self.g.effect_scope = Some(None);
        }
        self.g.check.depth = self.g.check.depth.saturating_add(1);
        let result = f(self);
        if outermost {
            self.g.effect_scope = None;
        }
        self.g.check.depth = self.g.check.depth.saturating_sub(1);
        given::sync(self);
        let check = &mut self.g.check;
        if check.resolving.is_some() && check.depth == 1 && std::mem::take(&mut check.open) {
            check.done = true;
        } else if check.depth == 0 && done(&result) {
            // A run that suspended is redone with its answer, and judged then.
            self.judge_if_due();
        }
        result
    }

    /// A resolution changed the game with no event twice, and its card said neither that the two are one instruction nor
    /// that an instruction ended between them (`StateCheck`). Under `CANTRIP_VERIFY` (or a game's `verify`) that is refused, naming the card; a game
    /// goes on judging them together.
    #[cold]
    fn unsaid(&self) {
        if self.g.verify || layers::verifying() {
            let name = self.g.check.resolving.map_or("?", |id| self.cards().get(self.g.state.obj(id).card).name);
            panic!(
                "{name}'s resolution changed the game twice with no event between and said neither that the changes are one \
                 instruction (`Game::one_instruction`) nor that an instruction ended between them (`Game::end_sentence`): \
                 the state triggers can't tell when to judge it (CR 603.8, 608.2c)"
            );
        }
    }

    /// An event happened: it is recorded, then the triggers it causes are found - the continuous effects that read the
    /// history seeing it (CR 603.10), each trigger's own question about the past seeing the history as it was just before it
    /// (`Game::history_end`, `cantrip_api::history`).
    pub fn emit(&mut self, event: Event) {
        ops::settle_at_once(self);
        let start = self.g.log.len();
        self.record(event);
        library_visibility::sync(self);
        settle::collect_triggers(self, &event, None, start);
    }

    /// `emit`, of an event that names an ability, and `record_by`'s word of which instance of it: in the history before anything
    /// the event triggers is.
    pub(crate) fn emit_by(&mut self, event: Event, instance: AbilityAcquisition) {
        ops::settle_at_once(self);
        let start = self.g.log.len();
        self.record_by(event, instance);
        library_visibility::sync(self);
        settle::collect_triggers(self, &event, None, start);
    }

    /// Records an event that names an ability and, where that is not its source's own text, which instance of it
    /// (`Event::ByInstance`, CR 113.2c).
    pub(crate) fn record_by(&mut self, event: Event, instance: AbilityAcquisition) {
        self.record(event);
        if instance != AbilityAcquisition::OWN {
            self.record(Event::ByInstance { instance });
            // A permission or an alternative cost an ability gives, used: an activation is kept as it begins.
            let grant = match event {
                Event::PaidAlternative { by, .. } | Event::LandPlayed { granted_by: by, .. } => by,
                Event::Cast(cast) => cast.by,
                _ => return,
            };
            given::used(self, grant.object, self.g.cards.linked_card(grant.ability.card), instance.acquired);
        }
    }

    /// Events that happened together (CR 603.2c): triggers are collected over the whole batch, so a "one or more"
    /// ability triggers once. `before` is the battlefield before them and the journal's mark then, for look-back
    /// abilities (CR 603.10a).
    pub fn emit_batch(&mut self, events: &[Event], before: Option<settle::Before>) {
        self.emit_batch_at(events, before);
    }

    /// `emit_batch`, returning the serial of the batch's first record.
    pub(crate) fn emit_batch_at(&mut self, events: &[Event], before: Option<settle::Before>) -> usize {
        let start = self.record_batch(events);
        library_visibility::sync(self);
        settle::collect_batch(self, events, before, start);
        start
    }

    /// `player` flips `n` coins together (CR 705.1), each made a result by `natural` from its face (the first face wins, or is
    /// heads), unless an effect says what they come to (CR 705.3, `static_rules::coin_flips_won_on_heads`): asked once of the
    /// whole set before any is flipped, it ignores the coins' faces, and each comes up heads and is won. The flips happen
    /// together (CR 603.2c).
    fn flip_together(&mut self, player: PlayerId, n: u32, natural: fn(bool) -> CoinFlip) -> Vec<CoinFlip> {
        let fixed = static_rules::coin_flips_won_on_heads(self, self.cards(), player);
        let results: Vec<CoinFlip> =
            (0..n).map(|_| if fixed { CoinFlip::WonHeads } else { natural(self.roll_face(2) == 1) }).collect();
        let events: Vec<Event> = results.iter().map(|&result| Event::CoinFlipped { player, result }).collect();
        self.emit_batch(&events, None);
        results
    }

    /// Records simultaneous events that have occurred, returning their prior-history boundary. Damage records its
    /// dealt-damage events before damage triggers (CR 120.4b), then only its results when they occur (CR 120.4c-d).
    /// Both trigger phases retain the first boundary for matchers; layer queries see all events recorded so far.
    pub(crate) fn record_batch(&mut self, events: &[Event]) -> usize {
        ops::settle_at_once(self);
        let start = self.g.log.len();
        for &event in events {
            self.record_only(event);
        }
        if self.s().settle_held.get() == 0 { world::sync(self); }
        given::sync(self);
        start
    }

    /// Records an event in the history without looking for triggers: the records no ability triggers on, or an event
    /// whose triggers are collected separately at the time the rules require.
    /// Random choices in a hypothetical resolution branch over every possible outcome (CR 106.7, 705, 706).
    /// Actual games keep their ordinary generator and scripted faces.
    fn roll_face(&mut self, sides: u32) -> u32 {
        if self.g.hypothetical_chance.is_some() {
            self.chance(sides) + 1
        } else {
            self.g.state.roll_die(sides)
        }
    }

    pub(crate) fn random_below(&mut self, bound: u32) -> u32 {
        if self.g.hypothetical_chance.is_some() {
            self.chance(bound)
        } else {
            self.g.state.random(bound)
        }
    }

    /// A chance operation's outcome in a hypothetical run (`mana::yields::HypotheticalChance`), one of `count`.
    fn chance(&mut self, count: u32) -> u32 {
        let run = speculate::Run::of(self);
        let cursor = self.cursor;
        self.g.hypothetical_chance.as_mut().map_or(0, |chance| chance.choose(count, cursor, run))
    }
    pub fn record(&mut self, event: Event) {
        self.record_only(event);
        if self.s().settle_held.get() == 0 { world::sync(self); }
        given::sync(self);
    }

    /// A batch appends all its events before history-dependent characteristics are synchronized.
    fn record_only(&mut self, event: Event) {
        let turn = self.g.state.turn;
        let cause = self.cause();
        let serial = self.g.log.len() as u32;
        self.g.log.push(Record { serial, turn: turn.number, step: turn.step(), active: turn.active, cause, event });
    }

    /// The controller of the spell or ability whose effect is running (CR 101.2): what it causes a player to do - discard,
    /// sacrifice, search - it is "a spell or ability [that player] controls" that causes. What a replacement effect or a mana
    /// ability does is that effect's own, so its controller's (`Cx::doer`, CR 609.1, 614.1a, 605.3b): a discard Chains of
    /// Mephistopheles has a player make in place of a draw is caused by Chains, not by the spell that had them draw. None for
    /// a player's own action, the turn's, or the rules'.
    pub fn effect_controller(&self) -> Option<PlayerId> {
        if let Some(doer) = self.doer {
            return Some(doer);
        }
        match self.cause() {
            Cause::Spell(_) | Cause::Ability { .. } => self.resolving().map(|i| i.controller),
            _ => None,
        }
    }

    /// The player doing what card code is doing now (CR 608.2, 609.1): the controller of the replacement effect or mana
    /// ability whose effect is being carried out (`Cx::doer`), else the player whose action the frame is, else the
    /// controller of the spell or ability resolving. What the rules themselves do names its player itself (the turn's lore
    /// counters, CR 715.3c; damage's counters, CR 120.3b-d), so no frame of the rules' own runs card code that puts counters
    /// without one of these; the active player stands in should one ever do, and a debug build stops there.
    pub fn doer(&self) -> PlayerId {
        self.acting_player().unwrap_or_else(|| {
            debug_assert!(false, "card code acted with no player doing it");
            self.g.state.turn.active
        })
    }

    /// The action's actual player, if it has one. Unlike `doer`, this never substitutes a player for rules/setup.
    pub(crate) fn acting_player(&self) -> Option<PlayerId> {
        if let Some(p) = self.doer {
            return Some(p);
        }
        match self.g.state.agenda.get(self.frame).map(|f| f.kind) {
            Some(FrameKind::Act { player }) => Some(player),
            Some(FrameKind::Resolve { .. }) => self.resolving().map(|item| item.controller),
            _ => None,
        }
    }

    /// Runs `f` as `player`'s doing (`doer`): the effect of a replacement effect or a mana ability they control. Not for a
    /// player a resolving effect names to put counters (`Game::add_counters_by`): the rest of that effect - the continuous
    /// effects it begins (CR 611.2a) - stays its controller's.
    pub(crate) fn acting_as<T>(&mut self, player: PlayerId, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.doer.replace(player);
        let done = f(self);
        self.doer = outer;
        done
    }

    /// Counters one instruction of an effect puts (`Game::add_counters_together`, `add_counters_together_by`): what it puts on
    /// an object by one player is one placement on it, every kind together (CR 122.6, 608.2), and all of them are one event.
    fn put_counters_together(&mut self, puts: impl Iterator<Item = (PlayerId, ObjectId, CounterKind, i32)>, len: usize) {
        let mut placements: Vec<counters::Placement> = Vec::with_capacity(len);
        for (by, object, kind, amount) in puts.filter(|&(_, _, _, amount)| amount > 0) {
            match placements.iter_mut().find(|p| p.object == object && p.by == by) {
                Some(p) => p.counts[kind as usize] += amount,
                None => {
                    let mut counts = [0; CounterKind::COUNT];
                    counts[kind as usize] = amount;
                    placements.push(counters::Placement { object, counts, by });
                }
            }
        }
        counters::put_together(self, &placements, counters::How::Effect);
    }

    /// What the frame being run is doing, as an event's cause.
    pub(crate) fn cause(&self) -> Cause {
        let Some(frame) = self.g.state.agenda.get(self.frame) else { return Cause::Rules };
        match frame.kind {
            FrameKind::Act { player } => Cause::Player(player),
            FrameKind::BeginStep | FrameKind::Opening | FrameKind::EmptyMana => Cause::Turn,
            FrameKind::Resolve { .. } => match self.resolving() {
                Some(item) if item.kind == StackKind::Spell => Cause::Spell(item.object),
                Some(item) => Cause::Ability { source: item.object, ability: item.ability },
                None => Cause::Rules,
            },
            _ => Cause::Rules,
        }
    }

    /// Records mana being judged (`Cx::producing`), whoever's pool it goes to. A mana source holds it whole for tap
    /// replacements; a hypothetical stack resolution also adds it to its private pool for later instructions.
    fn hold(&mut self, produced: Produced) -> bool {
        match &mut self.producing {
            Some(held) if produced.amount > 0 => {
                held.push(produced);
                self.mana_source.is_some()
            }
            _ => false,
        }
    }


    /// Runs one immediate mana ability with its own history interval and activation X. Restores the enclosing
    /// activation even if this one suspends or cannot pay its costs (CR 605.3, 107.3k, 611.2b).
    pub(crate) fn with_mana_interval<T>(&mut self, source: ObjectId, f: impl FnOnce(&mut Self) -> T) -> T {
        let head = self.g.log.len() as u32;
        let outer_interval = self.g.mana_interval.replace(ManaInterval { source, since: head, tapped_since: head, resolution: head, cost_objects: Vec::new(), nested: Vec::new(), found: Vec::new() });
        let outer_x = self.g.mana_activation_x.take();
        let outer_rider = std::mem::take(&mut self.g.mana_rider);
        // A mana ability activated or resolving within an instruction (paying a cost the resolving ability asks for) is
        // another ability's: the continuous effects it makes are never parts of the instruction's (CR 613.6, `effect_scope`).
        let outer_effect = self.g.effect_scope.take();
        let done = f(self);
        self.g.effect_scope = outer_effect;
        self.g.mana_rider = outer_rider;
        self.g.mana_activation_x = outer_x;
        self.g.mana_interval = outer_interval;
        let end = self.g.log.len() as u32;
        if let Some(outer) = &mut self.g.mana_interval
            && end > head
        {
            outer.nested.push((head, end));
        }
        done
    }

    /// Whether a mana ability is being activated or is resolving (CR 605.3, 605.4a): what happens now is part of it, and the
    /// triggered mana abilities it triggers (CR 605.1b) resolve as it ends rather than wait on the stack.
    pub(crate) fn within_mana_ability(&self) -> bool {
        self.g.mana_interval.is_some()
    }

    /// A triggered mana ability that an event of the mana ability under way triggered (CR 605.1b), kept to resolve as that
    /// ends (CR 605.4a, `ManaInterval::found`). False, and kept nowhere, when no mana ability is under way.
    pub(crate) fn mana_trigger_found(&mut self, trigger: cantrip_state::PendingTrigger) -> bool {
        let head = self.g.log.len() as u32;
        let Some(interval) = &mut self.g.mana_interval else { return false };
        interval.found.push((head, trigger));
        true
    }

    /// The first of the triggered mana abilities kept for the mana ability under way (`mana_trigger_found`) that was found by
    /// the history's position `at`, taken out to resolve.
    pub(crate) fn take_mana_trigger_found(&mut self, at: u32) -> Option<cantrip_state::PendingTrigger> {
        let interval = self.g.mana_interval.as_mut()?;
        if interval.found.first().is_some_and(|&(head, _)| head <= at) { Some(interval.found.remove(0).1) } else { None }
    }

    /// What the source of mana added now is (CR 106.3, 107.4h), kept with the mana (`ManaFrom::kinds`): its type line as it
    /// produces it, or as it last was if it has left, sacrificed for its own mana (CR 608.2h). A player's own mana ability has
    /// no source and is nothing.
    fn mana_source_kinds(&self) -> SourceKinds {
        let source = self.mana_source();
        if source == ObjectId::NONE {
            return SourceKinds::NONE;
        }
        // A type line is settled by layer 4 at the latest: the layers after it are not worked out for it. One that has phased
        // out is as it last was, as one that has left is (CR 608.2h, `layers::source_chars`).
        let chars = match self.g.state.phased_last_known(source) {
            Some(_) => layers::source_chars(self.g.cards, &self.g.state, &self.g.log, source),
            None => layers::chars_before(self.g.cards, &self.g.state, &self.g.log, source, Layer::Color),
        };
        // An object that has left keeps the zone it was in as it did.
        let zone = self.g.state.obj(source).zone;
        let permanent = zone.is(ZoneKind::Battlefield) || zone.is(ZoneKind::PhasedOut);
        SourceKinds::of_source(chars.supertypes, chars.types, chars.subtypes, permanent)
    }

    /// The source of mana added now (CR 106.3): the mana ability's source while one runs, else the spell resolving or the
    /// source of the ability resolving; none for a player's own mana ability (CR 605.1a) or anything else.
    pub(crate) fn mana_source(&self) -> ObjectId {
        self.mana_source.or_else(|| self.resolving().map(|i| i.object)).unwrap_or(ObjectId::NONE)
    }

    /// The spell or ability resolving, when the frame being run is its resolution: the item the frame was made for, found by
    /// its serial (`FrameKind::Resolve`) - not the top of the stack, where a spell it casts or a copy it makes goes (CR
    /// 608.2g, 707.10). One that has left the stack as it resolves (Time Spiral exiling itself) is as it last was there.
    pub(crate) fn resolving(&self) -> Option<&StackItem> {
        let FrameKind::Resolve { serial } = self.g.state.agenda.get(self.frame)?.kind else { return None };
        let s = &self.g.state;
        s.stack.iter().rev().find(|i| i.serial == serial).or_else(|| s.left_stack.iter().rev().find(|i| i.serial == serial))
    }

    /// Whether a search of `library`'s library by `player` now is part of a search the effect being carried out has already
    /// had them make (`Game::searched`): "An effect may instruct a player to search a library for one or more cards more than
    /// once before instructing a player to shuffle that library. This is the same as a single instruction for that player to
    /// search that library for all those cards. The player searches that library only once." (CR 701.23h). The effect is the
    /// resolving spell's or ability's own instructions (`instructing`): a search a replacement effect or a mana ability has a
    /// player make in the middle of it is another effect's. Asked of the history, back from now: a search of that library by
    /// that player that this resolution recorded (its cause, `Cx::cause`) says yes, unless a shuffle of that library came
    /// after it, whatever shuffled it; an earlier resolution of the same ability - two activations resolving one after the
    /// other, each its own effect - ends at its `Event::Resolved`, recorded with the same cause, and the walk stops there, as it
    /// does where the item was put on the stack (`StackItem::since`). A search of another library, or another player's
    /// search, in between changes nothing: the rule is of one player and one library.
    pub(crate) fn search_goes_on(&self, player: PlayerId, library: PlayerId) -> bool {
        let Some(item) = self.instructing() else { return false };
        let since = (item.since as usize).min(self.g.log.len());
        let cause = self.cause();
        cantrip_api::history::note_read();
        for r in self.g.log[since..].iter().rev() {
            match r.event {
                Event::Shuffled { player: shuffled, .. } if shuffled == library => return false,
                Event::Searched { player: p, library: l } if r.cause == cause && p == player && l == library => return true,
                Event::Resolved { .. } if r.cause == cause => return false,
                _ => {}
            }
        }
        false
    }

    /// The spell or ability resolving while its own instructions are carried out (CR 608.2c, `Query::instructing`): not while
    /// a mana ability resolves in the middle of it (CR 605.3b), nor while a replacement or prevention effect does what it
    /// does besides changing the event (CR 614.1a, 615.5).
    pub(crate) fn instructing(&self) -> Option<&StackItem> {
        if self.g.check.replacement_callback || self.mana_source.is_some() || self.g.mana_interval.is_some() {
            return None;
        }
        self.resolving()
    }

    /// Runs `f` reading the resolving ability's own text, or (`own` false) every other ability's: `Game::own_text`. What the
    /// resolving ability's condition, targets and instructions read of its source's words is the ability's text as it was put
    /// on the stack (CR 113.7a); what the engine asks of other abilities in the middle of them - what triggers, what replaces
    /// an event - is each one's own text, its source's now.
    pub(crate) fn own_text<T>(&mut self, own: bool, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.g.own_text.replace(own);
        let effect = self.g.effect_words.replace(None);
        let result = f(self);
        self.g.effect_words.set(effect);
        self.g.own_text.set(outer);
        result
    }

    /// Reads `source`'s text as an ability of it that is taken up has it, until the guard drops: every function of the ability
    /// - its condition, its costs, its targets and what its effect names - asks `Query::words` of its source, and reads
    /// `words`, the words of the text that gave the ability (CR 612.3: a text change on an object changes no ability an effect
    /// gave it; `activate::ability_words`), or its source's where the ability is its source's own. One scope is set where the
    /// ability is taken up - as it is offered, as it is announced, as its forecast is made - so no question asked of it has to
    /// name them, and a card's file never does. What the engine asks of other abilities meanwhile is their text
    /// (`Query::others_text`). Nothing in a game no text change has touched: `words` isn't worked out, and no text reads
    /// anything but its printed words.
    #[inline]
    pub(crate) fn ability_text(&self, source: ObjectId, words: impl FnOnce() -> Words) -> AbilityText<'_> {
        let mut scope = AbilityText { own: &self.g.own_text, text: &self.g.effect_words, outer: None };
        if self.g.state.text_changed {
            let words = words();
            scope.outer = Some((self.g.own_text.replace(true), self.g.effect_words.replace(Some((source, words, 0)))));
        }
        scope
    }

    /// `ability_text` around a run that changes the game: `f` announces, pays for or carries out the ability of `source` whose
    /// text is `words`, kept as the ability was taken up, whatever becomes of the source or its text meanwhile (CR 113.7a).
    pub(crate) fn as_ability<T>(&mut self, source: ObjectId, words: Words, f: impl FnOnce(&mut Self) -> T) -> T {
        if !self.g.state.text_changed && words.is_printed() {
            return f(self);
        }
        self.own_text(true, |cx| {
            cx.g.effect_words.set(Some((source, words, 0)));
            f(cx)
        })
    }

    /// Execute the remaining instructions of a resolved effect using its creation text.
    pub(crate) fn effect_text<T>(&mut self, effect: &ContinuousEffect, f: impl FnOnce(&mut Self) -> T) -> T {
        self.own_text(true, |cx| {
            cx.g.effect_words.set(Some((effect.source, effect.words, effect.kind.replacement_value())));
            f(cx)
        })
    }

    /// The creation text retained by a granted ability, replacement, prevention or lasting rule (CR 611.2c, 113.7a).
    pub(crate) fn granting_words(&self, source: ObjectId, kind: EffectKind) -> Words {
        if matches!(kind, EffectKind::AddAbility(_) | EffectKind::Replacement { .. } | EffectKind::ReplacementRule { .. } | EffectKind::Prevention { .. } | EffectKind::LastingRule { .. }
            | EffectKind::BlockRestriction { .. } | EffectKind::SpellCostChange { .. }) {
            Query::words(self, source)
        } else { Words::NONE }
    }

    /// The words of the text asking `kind` (`Request::words`): its source's, as this run reads them where it asks - a
    /// resolving ability's own text as it was put on the stack (CR 113.7a), a resolved effect's as it was created - for a
    /// question its card words (`RequestKind::worded_by`) - or `text`, where the asking text's words are not its source's
    /// (`ask_core_in`). None where they are printed - which the question is then judged in (`validate::as_asked`), whatever
    /// its source's text says now - and for any other question, so no other question pays for them and only a text change in
    /// effect allocates.
    fn asking_words(&self, kind: &RequestKind, text: Option<Words>) -> Option<Box<Words>> {
        // No text has read anything but its printed words in a game no text-changing effect has touched
        // (`GameState::text_changed`): one branch, and nothing looked up.
        if !self.g.state.text_changed {
            return None;
        }
        self.asking_words_changed(kind, text)
    }

    /// `asking_words` once a text change has been made: out of line so the `#[inline(always)]` asking path keeps only the guard.
    #[cold]
    #[inline(never)]
    fn asking_words_changed(&self, kind: &RequestKind, text: Option<Words>) -> Option<Box<Words>> {
        let source = kind.worded_by()?;
        let words = match text {
            Some(text) => text,
            // A choice of modes or of the ways of paying a cost its text names is asked as a spell is announced or an ability
            // activated (CR 601.2b, 602.2b): in the words of the ability being announced (`ability_text`), or the spell's own
            // text now - never in that of an ability of it resolving meanwhile, which `Query::words` reads while its own text
            // is (`own_text`). A triggered ability's modes are asked in its words (`text`, `settle::announce_trigger`).
            None if matches!(kind, RequestKind::ChooseModes { .. }) && !self.g.effect_words.get().is_some_and(|(of, ..)| of == source) => {
                cantrip_api::words(self.g.cards, &self.g.state, source)
            }
            None => Query::words(self, source),
        };
        (!words.is_printed()).then(|| Box::new(words))
    }

    /// `own_text(false, ..)` for a question asked of a shared `Cx`: the other abilities' text is read until the guard drops
    /// (`Query::others_text`).
    #[inline]
    pub(crate) fn others_text(&self) -> OthersText<'_> {
        OthersText::of(&self.g.own_text)
    }
}

/// Reads one ability's text while it lives (`Cx::ability_text`), and puts back what was read before as it drops.
pub(crate) struct AbilityText<'a> {
    own: &'a std::cell::Cell<bool>,
    text: &'a std::cell::Cell<Option<(ObjectId, Words, u32)>>,
    outer: Option<(bool, Option<(ObjectId, Words, u32)>)>,
}

impl Drop for AbilityText<'_> {
    #[inline]
    fn drop(&mut self) {
        if let Some((own, text)) = self.outer {
            self.own.set(own);
            self.text.set(text);
        }
    }
}

impl Query for Game {
    fn words(&self, id: ObjectId) -> Words {
        cantrip_api::words(self.cards, &self.state, id)
    }

    fn others_text(&self) -> OthersText<'_> {
        OthersText::of(&self.own_text)
    }

    fn activation_under_way(&self) -> Option<ActivationUnderWay> {
        self.activation
    }

    fn can_attach_to(&self, attachment: ObjectId, host: ObjectId) -> bool {
        crate::attach::host_allows(self, attachment, host, true)
    }

    fn enchanting_forbidden(&self, host: ObjectId, aura: ObjectId, attaching: bool) -> bool {
        layers::enchanting_forbidden(self.cards, &self.state, &self.log, host, aura, attaching)
    }

    fn ability_giver(&self, asker: &Asker) -> Option<ObjectId> {
        layers::ability_giver(self.cards, &self.state, &self.log, asker.by?)
    }

    fn can_untap(&self, permanent: ObjectId) -> bool {
        ops::can_untap(self, self.cards, permanent)
    }

    fn goaders(&self, creature: ObjectId) -> Vec<PlayerId> {
        static_rules::goaders(self, self.cards, creature)
    }

    fn colorless_as_damage_source(&self, source: ObjectId, colors: ColorSet) -> bool {
        static_rules::colorless_as_damage_source(self, self.cards, source, colors)
    }

    fn has_granted_way(&self, card: ObjectId) -> bool {
        permissions::has_granted_way(self, self.cards, card)
    }

    fn mana_could_pay(&self, mana: &[(Mana, u32, bool)], at_most: u32, cost: &ManaCost) -> bool {
        crate::mana::search::mana_could_pay(mana, at_most, cost)
    }

    fn producible_types(&self, permanent: ObjectId) -> (ColorSet, bool) {
        mana::yields::producible_types_in(self, permanent)
    }

    fn speculate_resolution(&self, item: Target, settled: &dyn Fn(&cantrip_api::Speculated<'_>) -> bool, visit: &mut dyn FnMut(&cantrip_api::Speculated<'_>) -> std::ops::ControlFlow<()>) -> cantrip_api::Speculation<()> {
        speculate::speculate(self, item, settled, visit)
    }

    fn seen_by_all(&self, id: ObjectId) -> bool {
        ops::seen_by_all_in(self, id, false)
    }

    fn state(&self) -> &GameState {
        &self.state
    }

    fn linked_card(&self, card: CardId) -> CardId {
        self.cards.linked_card(card)
    }

    fn names_its_source(&self, waiting: Waiting) -> bool {
        self.cards.names_its_source(waiting)
    }

    fn text_linked(&self, source: ObjectId) -> Linked {
        self.cards.linked_to(&self.state, source)
    }

    fn events(&self) -> &[Record] {
        &self.log
    }

    fn card_id(&self, def: &'static CardDef) -> CardId {
        self.cards.id_of(def)
    }

    fn card(&self, id: CardId) -> &'static CardDef {
        self.cards.get(id)
    }

    fn card_table(&self) -> &CardTable {
        self.cards
    }

    fn chars(&self, id: ObjectId) -> Chars {
        layers::source_chars(self.cards, &self.state, &self.log, id)
    }

    fn token_chars(&self, card: CardId, copy: Option<Copiable>) -> Chars {
        layers::token_chars(self.cards, card, copy)
    }

    fn copiable_colors(&self, id: ObjectId) -> ColorSet {
        layers::copiable_colors(self.cards, self.state(), id)
    }

    fn lost_all_abilities(&self, id: ObjectId) -> bool {
        layers::lost_all_abilities(self.cards, &self.state, &self.log, id)
    }

    fn can_target(&self, asker: &Asker, target: Target) -> bool {
        layers::can_target(self.cards, &self.state, &self.log, asker, target)
    }
}

impl Query for Cx<'_> {
    /// A lasting replacement effect's `then` reads the number it fixed (`Cx::effect_text`).
    fn replacement_value(&self) -> u32 {
        self.g.effect_words.get().map_or(0, |(_, _, value)| value)
    }

    fn can_attach_to(&self, attachment: ObjectId, host: ObjectId) -> bool {
        crate::attach::host_allows(self, attachment, host, true)
    }

    fn enchanting_forbidden(&self, host: ObjectId, aura: ObjectId, attaching: bool) -> bool {
        layers::enchanting_forbidden(self.g.cards, &self.g.state, &self.g.log, host, aura, attaching)
    }

    fn tapped_power(&self, creature: ObjectId, permanent: ObjectId, more: i32) -> i32 {
        static_rules::tapped_power(self, creature, self.chars(creature).power.unwrap_or(0).saturating_add(more), permanent)
    }

    fn ability_giver(&self, asker: &Asker) -> Option<ObjectId> {
        layers::ability_giver(self.g.cards, &self.g.state, &self.g.log, asker.by?)
    }
    fn mana_ability_cost_objects(&self, part: cantrip_api::CostPart) -> Vec<ObjectId> {
        self.g.mana_interval.as_ref().into_iter().flat_map(|i| &i.cost_objects)
            .filter_map(|&(origin, p, o)| (origin == CostOrigin::CastingWay && p == part).then_some(o)).collect()

    }

    fn can_untap(&self, permanent: ObjectId) -> bool {
        ops::can_untap(self, self.cards(), permanent)
    }

    fn goaders(&self, creature: ObjectId) -> Vec<PlayerId> {
        static_rules::goaders(self, self.cards(), creature)
    }

    fn colorless_as_damage_source(&self, source: ObjectId, colors: ColorSet) -> bool {
        static_rules::colorless_as_damage_source(self, self.cards(), source, colors)
    }

    fn has_granted_way(&self, card: ObjectId) -> bool {
        permissions::has_granted_way_as_cast(self, card, None).unwrap_or_else(|| permissions::has_granted_way(self, self.cards(), card))
    }

    fn mana_ability_x(&self) -> Option<u32> {
        self.g.mana_activation_x
    }

    fn instructing(&self) -> Option<&StackItem> {
        Cx::instructing(self)
    }

    fn activation_under_way(&self) -> Option<ActivationUnderWay> {
        self.g.activation
    }

    fn effect_controller(&self) -> Option<PlayerId> {
        Cx::effect_controller(self)
    }

    fn mana_could_pay(&self, mana: &[(Mana, u32, bool)], at_most: u32, cost: &ManaCost) -> bool {
        crate::mana::search::mana_could_pay(mana, at_most, cost)
    }

    fn producible_types(&self, permanent: ObjectId) -> (ColorSet, bool) {
        mana::yields::producible_types(self, permanent)
    }

    fn speculate_resolution(&self, item: Target, settled: &dyn Fn(&cantrip_api::Speculated<'_>) -> bool, visit: &mut dyn FnMut(&cantrip_api::Speculated<'_>) -> std::ops::ControlFlow<()>) -> cantrip_api::Speculation<()> {
        speculate::speculate(self.g, item, settled, visit)
    }

    fn seen_by_all(&self, id: ObjectId) -> bool {
        ops::seen_by_all(self, id, false)
    }

    fn state(&self) -> &GameState {
        &self.g.state
    }

    fn linked_card(&self, card: CardId) -> CardId {
        self.g.cards.linked_card(card)
    }

    fn names_its_source(&self, waiting: Waiting) -> bool {
        self.g.cards.names_its_source(waiting)
    }

    fn text_linked(&self, source: ObjectId) -> Linked {
        self.g.cards.linked_to(&self.g.state, source)
    }

    fn events(&self) -> &[Record] {
        &self.g.log[..self.g.history_end.unwrap_or(self.g.log.len()).min(self.g.log.len())]
    }

    fn card_id(&self, def: &'static CardDef) -> CardId {
        self.g.cards.id_of(def)
    }

    fn card(&self, id: CardId) -> &'static CardDef {
        self.g.cards.get(id)
    }

    fn card_table(&self) -> &CardTable {
        self.g.cards
    }

    fn chars(&self, id: ObjectId) -> Chars {
        match self.entering {
            Some(e) if e.object == id => e.chars,
            _ => layers::source_chars(self.g.cards, &self.g.state, &self.g.log, id),
        }
    }

    fn token_chars(&self, card: CardId, copy: Option<Copiable>) -> Chars {
        layers::token_chars(self.g.cards, card, copy)
    }

    /// A permanent about to enter has the mana value it would have on the battlefield (CR 614.12): an {X} in its cost is 0
    /// there (CR 202.3e), whatever was chosen for it as a spell.
    fn mana_value(&self, id: ObjectId) -> u32 {
        match self.entering {
            Some(e) if e.object == id => e.mana_value,
            _ => cantrip_api::mana_value_of(&|card| self.card(card), self.state(), id, &self.chars(id)),
        }
    }

    fn copiable_colors(&self, id: ObjectId) -> ColorSet {
        layers::copiable_colors(self.g.cards, &self.g.state, id)
    }

    fn lost_all_abilities(&self, id: ObjectId) -> bool {
        match self.entering {
            Some(e) if e.object == id => e.lost,
            _ => layers::lost_all_abilities(self.g.cards, &self.g.state, &self.g.log, id),
        }
    }

    fn can_target(&self, asker: &Asker, target: Target) -> bool {
        layers::can_target(self.g.cards, &self.g.state, &self.g.log, asker, target)
    }

    /// The words of `id`'s text (CR 612) - but, while one ability's own text is read, its source's are the ability's: for one
    /// taken up (`Cx::ability_text`) or a resolved effect (`Cx::effect_text`) the words it was given in or made with, and for
    /// the resolving one (`Cx::own_text`) the words it was put on the stack with (`StackItem::words`), whatever has changed the
    /// source's text since (CR 113.7a, 612.1). A spell reads its own, which a text change on the stack does change.
    fn words(&self, id: ObjectId) -> Words {
        if self.g.own_text.get() {
            match self.g.effect_words.get() {
                Some((source, words, _)) if source == id => return words,
                Some(_) => {}
                None => {
                    if let Some(item) = self.resolving()
                        && item.kind != StackKind::Spell
                        && item.object == id
                    {
                        return item.words;
                    }
                }
            }
        }
        cantrip_api::words(self.g.cards, &self.g.state, id)
    }

    fn others_text(&self) -> OthersText<'_> {
        Cx::others_text(self)
    }
}

impl Cx<'_> {
    /// `Query::chars`, borrowed where the object has its card's own values and nothing changes them (`layers::CharsRef`):
    /// for the hot reads that only look, so a card's printed values are not copied for each.
    pub(crate) fn chars_ref(&self, id: ObjectId) -> layers::CharsRef<'_> {
        match &self.entering {
            Some(e) if e.object == id => layers::CharsRef::Printed(&e.chars),
            _ => layers::source_chars_ref(self.g.cards, &self.g.state, &self.g.log, id),
        }
    }

    /// What a sacrifice or a destruction did (`LeftBattlefield`): the new objects it returned, and the permanents whose own
    /// moves made them, a merged permanent once (CR 731.2, 731.3c; `Query::permanents_left`).
    fn left_battlefield(&self, objects: Vec<ObjectId>) -> LeftBattlefield {
        LeftBattlefield::new(self.permanents_left(&objects), objects)
    }

    /// Gives `player` a permission to play `what` under `grant` (CR 601.3, 305.1), made by the spell or ability resolving,
    /// which a cast or land play by it is recorded as made by - or, outside a resolution, by `fallback`'s own card.
    fn permit(&mut self, what: Playable, fallback: ObjectId, player: PlayerId, grant: PlayGrant) {
        let turn = self.g.state.turn.number;
        let by = match self.cause() {
            Cause::Spell(spell) => Grant { object: spell, ability: AbilityRef::spell(self.g.state.obj(spell).card) },
            Cause::Ability { source, ability, .. } => Grant { object: source, ability },
            _ => Grant { object: fallback, ability: AbilityRef::spell(self.g.state.obj(fallback).card) },
        };
        let permission = PlayPermission { what, player, grant, by, turn };
        // "Until you exile another card with [this]": this card is that other card, so the holder's last one from the same
        // object ends (CR 611.2a).
        if let Expiry::UntilAnotherExiledWith(_) = grant.expiry {
            self.g.state.permissions_retain(|p| !(p.player == player && p.grant.expiry == grant.expiry));
        }
        // A "for as long as you control" duration that is already over as it would begin does nothing (CR 611.2b).
        if self.g.state.permission_lasts(&permission) {
            self.g.state.permission_push(permission);
        }
    }

    /// The ability in the `nth` place of `source`'s abilities (`Chars::abilities()`), as linked abilities know it where an
    /// effect gave it (`layers::given_link`): what an `Asker` for it asks as (`Asker::by`). None, worked out at no cost, where nothing could
    /// have given anything an ability.
    pub(crate) fn link_nth(&self, source: ObjectId, chars: &Chars, nth: usize) -> Option<Linked> {
        if !layers::acquisition_possible(self.cards(), self.s()) {
            return None;
        }
        let slot = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).nth(nth).map(|(slot, _)| slot)?;
        let ability = chars.abilities[slot]?;
        let acquired = layers::acquired(self.cards(), self.s(), &self.g.log, source, chars, slot);
        layers::given_link(self.cards(), self.s(), source, ability, acquired)
    }

    /// The triggered ability `ability`, in the `nth` place of `source`'s abilities (`chars`), asked under `controller` as the
    /// ability it is (CR 113.2c, 607.5): its instance and its link (`layers::acquired_instance`), worked out only where an
    /// effect could have given anything an ability.
    pub(crate) fn triggered_asker(&self, source: ObjectId, controller: PlayerId, chars: &Chars, nth: usize, ability: AbilityRef) -> Asker {
        let (instance, by) = self.triggered_instance(source, chars, nth, ability);
        Asker::ability(source, controller, instance, by)
    }

    /// The instance of `triggered_asker`'s ability, and its link.
    pub(crate) fn triggered_instance(&self, source: ObjectId, chars: &Chars, nth: usize, ability: AbilityRef) -> (AbilityInstance, Option<Linked>) {
        let (mut by, mut instance) = (None, Acquired::OWN);
        if layers::acquisition_possible(self.cards(), self.s())
            && let Some(slot) = chars.abilities.iter().enumerate().filter(|(_, a)| a.is_some()).nth(nth).map(|(slot, _)| slot)
        {
            let acquired;
            (acquired, instance) = layers::acquired_instance(self.cards(), self.s(), &self.g.log, source, chars, slot);
            by = layers::given_link(self.cards(), self.s(), source, ability, acquired);
        }
        (AbilityInstance::new(ability, instance), by)
    }

    /// `link_nth` of `source` as it is now, its characteristics worked out only where an effect could have given it an
    /// ability.
    pub(crate) fn link_of_nth(&self, source: ObjectId, nth: usize) -> Option<Linked> {
        if !layers::acquisition_possible(self.cards(), self.s()) {
            return None;
        }
        self.link_nth(source, &self.chars(source), nth)
    }

    /// A spell or ability on the stack, as linked abilities know it (`Query::linked`), where that differs from an ability of
    /// its source's text: what an `Asker` for it asks as (`Asker::by`).
    pub(crate) fn link_of(&self, item: &StackItem) -> Option<Linked> {
        let by = self.linked(item);
        (by != self.g.cards.linked_to(&self.g.state, item.object)).then_some(by)
    }
    /// A question card code asks, as the rules let it be asked (CR 101.2): a discard the resolving spell or ability can't
    /// cause `player` to make is answered with nothing, unasked; and a choice of what to sacrifice takes only the permanents
    /// `player` can sacrifice now (`ops::sacrificeable`: not one another player controls, CR 701.21a, nor one that can't be
    /// sacrificed, nor any when `player` can't be made to sacrifice) - the rulings' "you can't try to sacrifice [it], fail,
    /// and therefore ignore the effect" - answered with
    /// nothing, unasked, when the rule then lets nothing be chosen. A choice of exactly N with fewer that can be then takes
    /// as many as it can (CR 701.21a). What is chosen to change zones as a permanent enters - to exile, discard, return or put
    /// anywhere - is never that object or one that moves with it (CR 614.13a, `ops::moves_already`); a choice that moves
    /// nothing (what to copy, what to reveal) is not narrowed. Asked with nothing left to choose among public objects, it is
    /// answered with nothing, unasked. What left the game with a player who has left is not there to be chosen (CR 800.4a),
    /// though what they had is still known (CR 800.4i, `Query::permanents_of`).
    fn as_allowed(&self, player: PlayerId, kind: RequestKind) -> Result<RequestKind, Answer> {
        // Whoever has left, at this question or long before it, and whatever the rest of the rule asks of what is left.
        let mut kind = if self.s().seats().all(|p| self.s().in_game(p)) { kind } else { self.without_departed(player, kind, false)? };
        // `cards` as `rule` lists them, but for those `allowed` refuses.
        let narrow = |rule: &mut Selection, cards: &[ObjectId], allowed: &dyn Fn(ObjectId) -> bool| {
            if cards.iter().any(|&c| rule.listed_card(c) && !allowed(c)) {
                let among: Vec<ObjectId> = cards.iter().copied().filter(|&c| rule.listed_card(c) && allowed(c)).collect();
                if let Count::Exactly(n) = rule.count
                    && among.len() < n as usize
                {
                    rule.count = Count::AsManyAsCan(n);
                }
                rule.among = Some(among);
            }
        };
        match &mut kind {
            RequestKind::ChooseCards { purpose: Purpose::Discard, .. }
                if self.effect_controller().is_some_and(|causer| !cantrip_api::may_cause(self, causer, player, CauseKind::Discard)) =>
            {
                Err(Answer::Cards(Vec::new()))
            }
            RequestKind::ChooseCards { purpose: Purpose::Sacrifice, source, cards, rule } => {
                narrow(rule, cards, &|c| ops::sacrificeable(self, player, c));
                // The player's own permanents are nothing to be shown: with none the rule lets be chosen, nothing is asked.
                let none = cantrip_api::select::Choice { chooser: player, source: *source, candidates: cards, selected: &[] };
                if !cantrip_api::select::judge(self, rule, &none).addable.any() {
                    return Err(Answer::Cards(Vec::new()));
                }
                Ok(kind)
            }
            RequestKind::ChooseCards { purpose, source, cards, rule } if !self.s().moving_together.borrow().is_empty() && changes_zones(*purpose) => {
                if !cards.iter().any(|&c| ops::moves_already(self, c)) {
                    return Ok(kind);
                }
                narrow(rule, cards, &|c| !ops::moves_already(self, c));
                let none = cantrip_api::select::Choice { chooser: player, source: *source, candidates: cards, selected: &[] };
                let hidden = cards.iter().any(|&c| matches!(self.s().obj(c).zone.kind(), ZoneKind::Hand | ZoneKind::Library));
                if !hidden && !cantrip_api::select::judge(self, rule, &none).addable.any() {
                    return Err(Answer::Cards(Vec::new()));
                }
                Ok(kind)
            }
            _ => Ok(kind),
        }
    }
}

/// Whether what is chosen for `purpose` changes zones.
fn changes_zones(purpose: Purpose) -> bool {
    use cantrip_api::ChosenTo;
    match ChosenTo::of(purpose) {
        ChosenTo::Sacrifice
        | ChosenTo::Discard
        | ChosenTo::Exile
        | ChosenTo::Destroy
        | ChosenTo::ReturnToHand
        | ChosenTo::PutIntoHand
        | ChosenTo::PutOntoBattlefield
        | ChosenTo::PutOnTop
        | ChosenTo::PutOnBottom
        | ChosenTo::PutIntoGraveyard => true,
        // What is kept is what does not move.
        ChosenTo::Choose | ChosenTo::Keep | ChosenTo::Tap | ChosenTo::Untap | ChosenTo::Reveal | ChosenTo::Vote => false,
    }
}

impl cantrip_api::Game for Cx<'_> {
    fn ask(&mut self, player: PlayerId, kind: RequestKind) -> Result<Answer, Suspend> {
        match self.as_allowed(player, kind) {
            Ok(kind) => {
                // A choice made as one of several players in turn is published as it is made (CR 101.4b): only an answer
                // the player gave (the cursor moves past it), not one the rules gave for them.
                let publishes = if self.publishes_choices_of(player) { publishes(&self.g.state, &kind) } else { None };
                let before = self.cursor;
                let answer = self.ask_core(player, kind, false).map_err(|_| Suspend)?;
                if let Some(publishes) = publishes
                    && self.cursor > before
                {
                    self.publish_choice(player, &publishes, &answer);
                }
                Ok(answer)
            }
            Err(answer) => Ok(answer),
        }
    }

    fn can_sacrifice(&self, player: PlayerId, permanent: ObjectId) -> bool {
        ops::sacrificeable(self, player, permanent)
    }

    fn can_get_counters(&self, player: PlayerId, kind: PlayerCounter) -> bool {
        !static_rules::player_counters_banned(self, self.cards(), player, kind)
    }

    fn can_attach(&self, attachment: ObjectId, host: ObjectId) -> bool {
        ops::attachable(self, attachment, host)
    }

    fn stage(&self) -> u16 {
        self.g.state.agenda[self.frame].stage
    }

    fn staged_answer(&self) -> Option<Answer> {
        let frame = &self.g.state.agenda[self.frame];
        if frame.staged { frame.answers.first().map(|(_, answer)| answer.clone()) } else { None }
    }

    fn scratch(&self) -> [u32; 4] {
        self.g.state.agenda[self.frame].scratch
    }

    fn set_scratch(&mut self, scratch: [u32; 4]) {
        let at = self.frame;
        self.g.state.update_frame(at, |f| f.scratch = scratch);
    }

    fn still_in_game(&mut self, player: PlayerId) -> bool {
        // A concession at this point of the run is made at the question it was made at (`ask_core`), not at a step that comes
        // before it (CR 104.3a).
        self.reached = Some(player);
        !self.g.state.player(player).lost
    }

    fn choosing_in_turn(&mut self, announced: bool, steps: &mut dyn FnMut(&mut dyn cantrip_api::Game) -> Result<(), Suspend>) -> Result<(), Suspend> {
        let was = std::mem::replace(&mut self.g.choices_announced, announced);
        let done = steps(self);
        self.g.choices_announced = was;
        done
    }

    fn ask_then(&mut self, next: u16, player: PlayerId, kind: RequestKind) -> Suspend {
        // A question the rules let be asked only in part, or not at all (`as_allowed`): the run goes on at the next stage with
        // the answer they give.
        let kind = match self.as_allowed(player, kind) {
            Ok(kind) => kind,
            Err(answer) => {
                self.staged_unasked(next, answer);
                return Suspend;
            }
        };
        let words = self.asking_words(&kind, None);
        self.ask_staged(next, player, kind, words);
        Suspend
    }

    fn draw(&mut self, player: PlayerId, count: u32) {
        ops::draw_cards(self, player, count);
    }

    fn draw_with_receipt(&mut self, player: PlayerId, count: u32) -> Vec<ObjectId> {
        ops::draw_cards_with_receipt(self, player, count)
    }

    fn would_connive(&mut self, creature: ObjectId, count: u32) {
        replace::would_connive(self, creature, count);
    }

    fn would_explore(&mut self, creature: ObjectId) {
        replace::would_explore(self, creature);
    }

    fn discard(&mut self, card: ObjectId) {
        ops::discard(self, card);
    }

    fn cycle(&mut self, player: PlayerId, card: ObjectId) {
        ops::cycle(self, player, card);
    }

    fn discard_together(&mut self, cards: &[ObjectId]) -> Vec<ObjectId> {
        ops::discard_together(self, cards)
    }

    fn discard_paying(&mut self, cards: &[ObjectId], paying: &[ObjectId]) -> Vec<ObjectId> {
        ops::discard_paying(self, cards, paying)
    }

    fn discard_revealed(&mut self, cards: &[ObjectId]) -> Vec<ObjectId> {
        ops::discard_revealed(self, cards)
    }

    fn create_tokens_together(&mut self, tokens: &[(CardId, PlayerId)]) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_tokens_batch(self, tokens, false, None, &[]).map_err(|_| Suspend)
    }

    fn mill(&mut self, player: PlayerId, count: u32) -> Vec<ObjectId> {
        ops::mill(self, player, count)
    }

    fn mill_result(&mut self, player: PlayerId, count: u32) -> MillResult {
        ops::mill_result(self, player, count)
    }

    fn mill_together(&mut self, mills: &[(PlayerId, u32)]) -> Vec<ObjectId> {
        ops::mill_together(self, mills)
    }

    fn damage(&mut self, source: ObjectId, target: Target, amount: u32) -> u32 {
        ops::damage(self, source, target, amount, false)
    }

    fn damage_result(&mut self, source: ObjectId, target: Target, amount: u32) -> Option<DamageResult> {
        ops::damage_result(self, source, target, amount, false)
    }

    fn damage_together(&mut self, damage: &[(ObjectId, Target, u32)]) -> Vec<u32> {
        ops::damage_together(self, damage)
    }

    fn damage_preventing(&mut self, source: ObjectId, target: Target, amount: u32, prevent: u32, card: CardId, index: u8) -> u32 {
        if prevent == 0 {
            return ops::damage(self, source, target, amount, false);
        }
        // CR 608.2c: "Prevent X of that damage" modifies the damage the sentence before deals - one instruction.
        self.instruction(
            |cx| {
                // A shield (CR 615.7) of damage from `source` to anyone: about no object, so it begins and lasts though
                // its source has left its zone and deals the damage as it last existed (CR 113.7a).
                let before = cx.s().effects.len();
                let kind = EffectKind::Prevention { card, index, to: Target::None, shield: Shield::Next(prevent) };
                cx.begin_effect(source, source, kind, Duration::EndOfTurn);
                let shield = cx.s().effects.get(before).map(|e| e.timestamp);
                let dealt = ops::damage(cx, source, target, amount, false);
                // What it has not used up is about no other damage (CR 608.2c): it ends with the event, which no duration
                // says. A shield used up has already ended (CR 615.7).
                cx.st().effects_retain(|e| Some(e.timestamp) != shield);
                dealt
            },
            |_| true,
        )
    }

    fn heal(&mut self, permanent: ObjectId) {
        ops::heal(self, permanent)
    }

    fn each_opponent_loses_life(&mut self, player: PlayerId, amount: i32) -> i32 {
        ops::each_opponent_loses_life(self, player, amount)
    }

    fn destroy_all(&mut self, permanents: &[ObjectId]) -> LeftBattlefield {
        let objects = ops::destroy_together(self, permanents, ZoneReason::Destroy);
        self.left_battlefield(objects)
    }

    fn destroy_all_no_regen(&mut self, permanents: &[ObjectId]) -> LeftBattlefield {
        let objects = ops::destroy_together(self, permanents, ZoneReason::DestroyNoRegen);
        self.left_battlefield(objects)
    }

    fn sacrifice(&mut self, player: PlayerId, permanents: &[ObjectId]) -> LeftBattlefield {
        let objects = ops::sacrifice(self, player, permanents);
        self.left_battlefield(objects)
    }

    fn sacrifice_as_enters(&mut self, entering: &Entering, player: PlayerId, permanents: &[ObjectId]) -> LeftBattlefield {
        let text = self.cards().linked_card(ops::entering_card(self, entering));
        let objects = ops::sacrifice(self, player, permanents);
        let left = self.left_battlefield(objects);
        for &sacrificed in left.permanents() {
            self.record(Event::EntrySacrifice { entering: entering.object, text, sacrificed });
        }
        left
    }

    fn sacrifice_each(&mut self, sacrifices: &[(PlayerId, ObjectId)]) -> LeftBattlefield {
        let objects = ops::sacrifice_each(self, sacrifices);
        self.left_battlefield(objects)
    }

    fn return_to_hand(&mut self, objects: &[ObjectId]) -> Vec<ObjectId> {
        ops::return_to_hand(self, objects)
    }

    fn return_to_hand_revealed(&mut self, cards: &[ObjectId]) -> Vec<ObjectId> {
        ops::return_to_hand_as(self, cards, true)
    }

    fn bring_into_hand(&mut self, cards: &[ObjectId]) -> Vec<ObjectId> {
        ops::bring_into_hand(self, cards)
    }

    fn bring_into_hand_revealed(&mut self, cards: &[ObjectId]) -> Vec<ObjectId> {
        ops::bring_into_hand_as(self, cards, true)
    }

    fn put_into_library(&mut self, objects: &[ObjectId], place: LibraryPlace) -> Vec<ObjectId> {
        ops::put_into_library(self, objects, place)
    }

    fn exile_all(&mut self, objects: &[ObjectId]) -> Vec<ObjectId> {
        ops::exile_all(self, objects)
    }

    fn put_into_graveyard(&mut self, objects: &[ObjectId]) -> Vec<ObjectId> {
        ops::put_into_graveyard(self, objects)
    }

    fn move_to(&mut self, object: ObjectId, to: Zone) -> ObjectId {
        // A phased-out permanent can't be affected by anything (CR 702.26b).
        if self.g.state.obj(object).zone.is(ZoneKind::PhasedOut) {
            return object;
        }
        ops::move_to(self, object, to)
    }

    fn exile_with(&mut self, cards: &[ObjectId], by: Linked, until_leaves: bool) -> Vec<ObjectId> {
        ops::exile_with(self, cards, by, until_leaves)
    }

    fn link_exiled(&mut self, cards: &[ObjectId], by: Linked) {
        ops::link_exiled(self, cards, by);
    }

    fn exile_face_down(&mut self, cards: &[ObjectId], by: Option<Linked>) -> Vec<ObjectId> {
        ops::exile_face_down(self, cards, by)
    }

    fn encode(&mut self, card: ObjectId, creature: ObjectId) -> Option<ObjectId> {
        ops::encode(self, card, creature)
    }

    fn look_at(&mut self, player: PlayerId, cards: &[ObjectId]) {
        ops::look_at(self, player, cards);
    }

    fn put_onto_battlefield_face_down(&mut self, object: ObjectId, controller: PlayerId, how: FaceDown, tapped: bool) -> Result<Option<ObjectId>, Suspend> {
        ops::put_onto_battlefield_face_down(self, object, controller, how, tapped).map_err(|_| Suspend)
    }

    fn put_all_onto_battlefield_face_down(&mut self, objects: &[ObjectId], controller: PlayerId, how: FaceDown, tapped: bool) -> Result<Vec<Option<ObjectId>>, Suspend> {
        ops::put_all_onto_battlefield_face_down(self, objects, controller, how, tapped).map_err(|_| Suspend)
    }

    fn turn_face_up(&mut self, permanent: ObjectId, player: PlayerId) {
        ops::turn_face_up(self, permanent, player);
    }

    fn turn_face_up_as(&mut self, permanent: ObjectId, player: PlayerId, megamorph: bool) {
        ops::turn_face_up_as(self, permanent, player, megamorph);
    }

    fn phase_out(&mut self, permanents: &[ObjectId]) {
        self.instruction(|cx| phasing::phase_out(cx, permanents, None, false), |_| true);
    }

    fn phase_out_until_leaves(&mut self, permanent: ObjectId, source: ObjectId, tapped: bool) {
        self.instruction(|cx| phasing::phase_out(cx, &[permanent], Some(source), tapped), |_| true);
    }

    fn unlock_door(&mut self, permanent: ObjectId, door: u8, player: PlayerId) {
        ops::unlock_door(self, permanent, door, player);
    }

    fn lock_door(&mut self, permanent: ObjectId, door: u8) {
        ops::lock_door(self, permanent, door);
    }

    fn remember_chosen_name(&mut self, by: Linked, name: CardId) {
        ops::remember_chosen(self, by, cantrip_state::Kept::Name(name));
    }

    fn remember_chosen(&mut self, by: Linked, value: ChosenValue) {
        let value = match value {
            ChosenValue::Color(color) => cantrip_state::Kept::Color(color),
            ChosenValue::Number(number) => cantrip_state::Kept::Number(number),
            ChosenValue::Name(name) => cantrip_state::Kept::Name(name),
        };
        ops::remember_chosen(self, by, value);
    }

    fn remember_chosen_object(&mut self, by: Linked, object: ObjectId) {
        ops::remember_chosen(self, by, cantrip_state::Kept::Object(object));
    }

    fn remember_chosen_player(&mut self, by: Linked, player: PlayerId) {
        ops::remember_chosen(self, by, cantrip_state::Kept::Player(player));
    }

    fn remember_secret_subtype(&mut self, by: Linked, subtype: Subtype, player: PlayerId) {
        ops::remember_chosen(self, by, cantrip_state::Kept::SecretSubtype(subtype, player));
    }

    fn move_together(&mut self, moves: &[(ObjectId, Zone)], reason: MoveReason) -> Vec<ObjectId> {
        let moves: Vec<ops::Moving> = moves.iter().map(|&(id, to)| ops::Moving::to(id, to)).collect();
        ops::move_together(self, &moves, reason.into())
    }

    fn move_together_revealed(&mut self, moves: &[(ObjectId, Zone)], reason: MoveReason) -> Vec<ObjectId> {
        let moves: Vec<ops::Moving> = moves.iter().map(|&(id, to)| ops::Moving { revealed: true, ..ops::Moving::to(id, to) }).collect();
        ops::move_together(self, &moves, reason.into())
    }

    fn put_onto_battlefield(&mut self, object: ObjectId, controller: PlayerId, tapped: bool) -> Result<ObjectId, Suspend> {
        ops::put_onto_battlefield(self, &[(object, controller, tapped)], ZoneReason::Other)
            .map(|v| v.first().copied().unwrap_or(object))
            .map_err(|_| Suspend)
    }

    fn put_onto_battlefield_by(&mut self, object: ObjectId, controller: PlayerId, tapped: bool, by: PlayerId) -> Result<ObjectId, Suspend> {
        ops::put_onto_battlefield_by(self, &[(object, controller, tapped, by)], &[])
            .map(|v| v.first().copied().unwrap_or(object)).map_err(|_| Suspend)
    }

    fn put_all_onto_battlefield_by(&mut self, objects: &[(ObjectId, PlayerId, bool, PlayerId)], counters: &[(CounterKind, i32)]) -> Result<Vec<ObjectId>, Suspend> {
        ops::put_onto_battlefield_by(self, objects, counters).map_err(|_| Suspend)
    }

    fn put_onto_battlefield_and_into_hand(
        &mut self,
        onto: &[(ObjectId, PlayerId, bool, PlayerId)],
        into_hand: &[ObjectId],
        reason: MoveReason,
        revealed: bool,
    ) -> Result<Vec<ObjectId>, Suspend> {
        ops::put_onto_battlefield_and_into_hand(self, onto, into_hand, reason.into(), revealed).map_err(|_| Suspend)
    }

    fn put_onto_battlefield_attacking(&mut self, object: ObjectId, controller: PlayerId, defender: Target, counters: &[(CounterKind, i32)]) -> Result<ObjectId, Suspend> {
        ops::put_onto_battlefield_attacking(self, object, controller, defender, counters).map_err(|_| Suspend)
    }

    fn put_all_onto_battlefield_attacking(&mut self, objects: &[(ObjectId, Target)], controller: PlayerId) -> Result<Vec<ObjectId>, Suspend> {
        ops::put_all_onto_battlefield_attacking(self, objects, controller, &[]).map_err(|_| Suspend)
    }

    fn put_onto_battlefield_with_aura(&mut self, object: ObjectId, controller: PlayerId, aura: ObjectId, tapped: bool) -> Result<ObjectId, Suspend> {
        let new = self.put_onto_battlefield(object, controller, tapped)?;
        if new != object && live(&self.g.state, aura) && self.g.state.obj(aura).zone.is(ZoneKind::Battlefield) {
            self.g.state.update_obj(new, |o| o.entered_with = Some(aura));
            ops::attach(self, aura, new);
        }
        Ok(new)
    }

    fn put_onto_battlefield_as(&mut self, object: ObjectId, controller: PlayerId, item: &StackItem, what: &'static EntersAs) -> Result<Option<ObjectId>, Suspend> {
        let becomes = Becomes { what, card: item.ability.card, words: self.words(item.object) };
        ops::put_onto_battlefield_becoming(self, object, controller, becomes).map_err(|_| Suspend)
    }

    fn put_all_onto_battlefield_becoming(&mut self, objects: &[(ObjectId, PlayerId)], item: &StackItem, what: &'static EntersAs, counters: &[(CounterKind, i32)]) -> Result<Vec<ObjectId>, Suspend> {
        let becomes = Becomes { what, card: item.ability.card, words: self.words(item.object) };
        let all: Vec<(ObjectId, PlayerId, bool)> = objects.iter().map(|&(id, p)| (id, p, false)).collect();
        ops::put_onto_battlefield_becoming_all(self, &all, counters, becomes).map_err(|_| Suspend)
    }

    fn put_onto_battlefield_attached(&mut self, object: ObjectId, controller: PlayerId, host: ObjectId) -> Result<Option<ObjectId>, Suspend> {
        ops::put_onto_battlefield_attached(self, object, controller, host).map_err(|_| Suspend)
    }

    fn put_all_onto_battlefield_attached(&mut self, objects: &[(ObjectId, PlayerId, ObjectId)]) -> Result<Vec<Option<ObjectId>>, Suspend> {
        ops::put_all_onto_battlefield_attached(self, objects).map_err(|_| Suspend)
    }

    fn could_enter_attached(&mut self, object: ObjectId, controller: PlayerId, host: ObjectId) -> bool {
        ops::could_enter_attached(self, object, controller, host)
    }

    fn sacrifice_and_return(&mut self, player: PlayerId, sacrificed: &[ObjectId], returned: &[(ObjectId, PlayerId)]) -> Result<(), Suspend> {
        ops::sacrifice_and_return(self, player, sacrificed, returned).map_err(|_| Suspend)
    }

    fn put_all_onto_battlefield_as(&mut self, objects: &[(ObjectId, PlayerId, bool)]) -> Result<Vec<ObjectId>, Suspend> {
        ops::put_onto_battlefield(self, objects, ZoneReason::Other).map_err(|_| Suspend)
    }

    fn put_all_onto_battlefield_with_counters(&mut self, objects: &[(ObjectId, PlayerId, bool)], counters: &[(CounterKind, i32)]) -> Result<Vec<ObjectId>, Suspend> {
        ops::put_onto_battlefield_with(self, objects, ZoneReason::Other, counters).map_err(|_| Suspend)
    }

    fn put_all_onto_battlefield(&mut self, objects: &[(ObjectId, PlayerId)]) -> Result<Vec<ObjectId>, Suspend> {
        let all: Vec<(ObjectId, PlayerId, bool)> = objects.iter().map(|&(id, p)| (id, p, false)).collect();
        ops::put_onto_battlefield(self, &all, ZoneReason::Other).map_err(|_| Suspend)
    }

    fn counters_banned(&self, object: ObjectId, controller: PlayerId, kind: CounterKind) -> bool {
        static_rules::counters_banned(self, self.cards(), object, controller, kind)
    }

    fn cant_draw(&self, player: PlayerId, n: u32) -> bool {
        static_rules::cant_draw(self, self.cards(), player, n)
    }

    fn cant_gain_control(&self, player: PlayerId, permanent: ObjectId) -> bool {
        static_rules::cant_gain_control(self, self.cards(), permanent, player)
    }

    fn put_onto_battlefield_with_counters(&mut self, object: ObjectId, controller: PlayerId, tapped: bool, counters: &[(CounterKind, i32)]) -> Result<ObjectId, Suspend> {
        ops::put_onto_battlefield_with(self, &[(object, controller, tapped)], ZoneReason::Other, counters)
            .map(|v| v.first().copied().unwrap_or(object))
            .map_err(|_| Suspend)
    }

    fn put_onto_battlefield_with_counters_if(&mut self, object: ObjectId, controller: PlayerId, tapped: bool, counters: CountersIf) -> Result<ObjectId, Suspend> {
        ops::put_onto_battlefield_with_counters_if(self, object, controller, tapped, counters)
            .map(|v| v.first().copied().unwrap_or(object))
            .map_err(|_| Suspend)
    }

    fn create_tokens_with_counters(&mut self, def: CardId, controller: PlayerId, count: u32, tapped: bool, counters: &[(CounterKind, i32)], words: Words) -> Result<Vec<ObjectId>, Suspend> {
        let tokens = vec![(def, controller); ops::tokens_asked(count)];
        ops::create_tokens_worded(self, &tokens, tapped, None, counters, words, None, None).map_err(|_| Suspend)
    }

    fn create_token_copies(&mut self, of: ObjectId, controller: PlayerId, count: u32) -> Result<Vec<ObjectId>, Suspend> {
        let values = self.copiable_values(of);
        ops::create_token_copies(self, values, controller, count).map_err(|_| Suspend)
    }

    fn create_token_copies_of(&mut self, values: Copiable, controller: PlayerId, count: u32) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_token_copies(self, values, controller, count).map_err(|_| Suspend)
    }

    fn create_token_copies_together(&mut self, copies: &[(Copiable, PlayerId)]) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_token_copies_together(self, copies).map_err(|_| Suspend)
    }

    fn create_tapped_token_copies_together(&mut self, copies: &[(Copiable, PlayerId)]) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_token_copies_together_tapped(self, copies, true).map_err(|_| Suspend)
    }

    fn create_token_copies_tapped(&mut self, values: Copiable, controller: PlayerId, count: u32, tapped: bool) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_token_copies_tapped(self, values, controller, count, tapped).map_err(|_| Suspend)
    }

    fn create_token_copies_attacking(&mut self, values: Copiable, controller: PlayerId, count: u32, tapped: bool, defender: Option<Target>) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_token_copies_attacking(self, values, controller, count, tapped, defender).map_err(|_| Suspend)
    }

    fn set_attack_target(&mut self, attacker: ObjectId, defender: Target) {
        self.instruction(|cx| ops::set_attack_target(cx, attacker, defender), |_| true);
    }

    fn create_token_copies_attacking_each(&mut self, copies: &[(Copiable, EntersAttacking)], controller: PlayerId, tapped: bool) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_token_copies_attacking_each(self, copies, controller, tapped).map_err(|_| Suspend)
    }

    fn become_blocked(&mut self, attacker: ObjectId) {
        ops::set_blocked(self, attacker, true);
    }

    fn remove_from_combat(&mut self, permanent: ObjectId) {
        let before = self.s().mark();
        ops::remove_from_combat(self, &[permanent]);
        if self.s().mark() != before {
            self.state_changed();
        }
    }

    fn become_unblocked(&mut self, attacker: ObjectId) {
        ops::set_blocked(self, attacker, false);
    }

    fn change_blocks(&mut self, remove_from_combat: &[ObjectId], ending: &[(ObjectId, ObjectId)], starting: &[(ObjectId, ObjectId)]) {
        combat_changes::change_blocks(self, remove_from_combat, ending, starting);
    }

    fn block_reassignment_allowed(&self, ending: &[(ObjectId, ObjectId)], starting: &[(ObjectId, ObjectId)]) -> bool {
        turn::block_reassignment_allowed(self, ending, starting)
    }

    fn put_onto_battlefield_transformed(&mut self, object: ObjectId, controller: PlayerId, tapped: bool) -> Result<ObjectId, Suspend> {
        ops::put_onto_battlefield_as(self, object, controller, tapped, true, ZoneReason::Other, &[]).map_err(|_| Suspend)
    }

    fn put_onto_battlefield_transformed_with_counters(&mut self, object: ObjectId, controller: PlayerId, tapped: bool, counters: &[(CounterKind, i32)]) -> Result<ObjectId, Suspend> {
        ops::put_onto_battlefield_as(self, object, controller, tapped, true, ZoneReason::Other, counters).map_err(|_| Suspend)
    }

    fn meld(&mut self, first: ObjectId, second: ObjectId, controller: PlayerId) -> Result<Option<ObjectId>, Suspend> {
        ops::meld(self, first, second, controller).map_err(|_| Suspend)
    }

    fn transform(&mut self, permanent: ObjectId) -> Result<(), Suspend> {
        ops::transform(self, permanent, None).map_err(|_| Suspend)
    }

    fn transform_by(&mut self, permanent: ObjectId, item: &StackItem) -> Result<(), Suspend> {
        ops::transform(self, permanent, Some(item)).map_err(|_| Suspend)
    }

    fn create_emblem(&mut self, def: CardId, player: PlayerId) -> Option<ObjectId> {
        ops::create_emblem(self, def, player, None, None)
    }

    fn create_emblem_choosing_subtype(&mut self, def: CardId, player: PlayerId, subtype: Subtype) -> Option<ObjectId> {
        ops::create_emblem(self, def, player, Some(subtype), None)
    }

    fn create_emblem_made_by(&mut self, def: CardId, player: PlayerId, by: Linked) -> Option<ObjectId> {
        ops::create_emblem(self, def, player, None, Some(by))
    }

    fn create_tokens(&mut self, def: CardId, controller: PlayerId, count: u32, tapped: bool) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_tokens(self, def, controller, count, tapped).map_err(|_| Suspend)
    }

    fn copy_spell(&mut self, spell: ObjectId, copier: PlayerId, new_targets: bool) -> Result<Option<ObjectId>, Suspend> {
        ops::copy_spell(self, spell, copier, new_targets).map_err(|_| Suspend)
    }

    fn copy_spell_as(&mut self, spell: ObjectId, copier: PlayerId, new_targets: bool, values: Copiable) -> Result<Option<ObjectId>, Suspend> {
        ops::copy_spell_as(self, spell, copier, new_targets, Some(values)).map_err(|_| Suspend)
    }

    fn copy_ability(&mut self, ability: Target, copier: PlayerId, new_targets: bool) -> Result<Option<u32>, Suspend> {
        ops::copy_ability(self, ability, copier, new_targets).map_err(|_| Suspend)
    }

    fn delayed_trigger_about(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, objects: &[ObjectId]) {
        let members = self.g.state.members_push(objects);
        let since = self.g.log.len() as u32;
        let acquired = self.resolving_acquired(source);
        // The creating text's words as it is now (CR 603.7, 113.7a): a resolving ability's as it was put on the stack.
        let words = Some(Query::words(&*self, source));
        self.g.state.delayed_push(cantrip_state::Delayed { when, source, controller, ability, subject: Target::None, members, since, acquired, words, unless: None, chosen: None });
    }

    fn delayed_trigger(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target) {
        self.delayed(when, source, controller, ability, subject, None);
    }

    fn delayed_trigger_carrying(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, chosen: ChosenValue) {
        self.delayed(when, source, controller, ability, subject, Some(chosen));
    }

    fn delayed_trigger_unless(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, payer: PlayerId, action: AbilityRef, until: Duration) {
        // The effect that allows the action first (CR 116.2c), for the player who may take it; the delayed ability names it
        // by its timestamp, which no other effect has.
        let timestamp = self.g.state.timestamp();
        let kind = EffectKind::PlayerSpecialAction { ability: action, about: Target::None, timing: SpecialActionTiming::Priority };
        let words = self.granting_words(source, kind);
        self.g.state.effect_push(ContinuousEffect { source, controller: payer, timestamp, affected: source, kind, duration: until, words });
        self.state_changed();
        let since = self.g.log.len() as u32;
        let acquired = self.resolving_acquired(source);
        let words = Some(Query::words(&*self, source));
        let members = cantrip_state::Span::default();
        self.g.state.delayed_push(cantrip_state::Delayed { when, source, controller, ability, subject, members, since, acquired, words, unless: Some(timestamp), chosen: None });
    }

    fn delayed_trigger_with(&mut self, when: DelayedWhen, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, objects: &[ObjectId]) {
        assert!(!when.is_event(), "combined delayed captures require a step trigger");
        let members = self.g.state.members_push(objects);
        let since = self.g.log.len() as u32;
        let acquired = self.resolving_acquired(source);
        let words = Some(Query::words(&*self, source));
        self.g.state.delayed_push(cantrip_state::Delayed { when, source, controller, ability, subject, members, since, acquired, words, unless: None, chosen: None });
    }

    fn reflexive_trigger(&mut self, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target) {
        self.reflexive(source, controller, ability, subject, None, &[]);
    }

    fn reflexive_trigger_counted(&mut self, source: ObjectId, controller: PlayerId, ability: AbilityRef, subject: Target, count: u32) {
        self.reflexive(source, controller, ability, subject, Some(count), &[]);
    }

    fn reflexive_trigger_about(&mut self, source: ObjectId, controller: PlayerId, ability: AbilityRef, objects: &[ObjectId]) {
        self.reflexive(source, controller, ability, Target::None, None, objects);
    }

    fn exile_on_leave(&mut self, permanent: ObjectId) {
        self.g.state.update_obj(permanent, |o| o.exile_on_leave = true);
    }

    fn shuffle(&mut self, player: PlayerId) {
        turn::shuffle_library(self, player);
    }

    fn roll_die_modified(&mut self, player: PlayerId, sides: u32, modifier: i32) -> Roll {
        let natural = self.roll_face(sides);
        let result = natural as i32 + modifier;
        self.emit(Event::DieRolled { player, sides: sides as u8, natural: natural as u8, result: result as i32 });
        Roll { natural, result }
    }

    fn choose_at_random(&mut self, count: usize) -> usize {
        if count <= 1 {
            return 0;
        }
        let index = if count <= 20 { self.roll_face(count as u32) as usize - 1 } else { self.random_below(count as u32) as usize };
        self.emit(Event::ChosenAtRandom { count: count_u32(count), index: count_u32(index) });
        index
    }

    fn flip_coins(&mut self, player: PlayerId, n: u32) -> Vec<bool> {
        self.flip_together(player, n, |won| if won { CoinFlip::Won } else { CoinFlip::Lost }).into_iter().map(CoinFlip::won).collect()
    }

    fn flip_coins_for_heads(&mut self, player: PlayerId, n: u32) -> Vec<bool> {
        self.flip_together(player, n, |heads| if heads { CoinFlip::Heads } else { CoinFlip::Tails }).into_iter().map(CoinFlip::heads).collect()
    }

    fn random(&mut self, bound: u32) -> u32 {
        if bound <= 1 {
            return 0;
        }
        self.random_below(bound)
    }

    fn place_in_library(&mut self, card: ObjectId, from_top: usize) {
        let zone = self.g.state.obj(card).zone;
        if !zone.is(ZoneKind::Library) || !self.g.state.zone_remove(zone, card) {
            return;
        }
        let at = from_top.min(self.g.state.zone(zone).len());
        self.g.state.zone_insert(zone, at, card);
    }

    fn become_prepared(&mut self, permanent: ObjectId) {
        ops::become_prepared(self, permanent);
    }

    fn become_unprepared(&mut self, permanent: ObjectId) {
        ops::become_unprepared(self, permanent);
    }

    fn set_class_level(&mut self, permanent: ObjectId, level: u8) {
        if !live(&self.g.state, permanent) || !self.g.state.obj(permanent).zone.is(ZoneKind::Battlefield) {
            return;
        }
        let was = self.g.state.obj(permanent).class_level.max(1);
        self.g.state.update_obj(permanent, |o| o.class_level = level);
        if level != was {
            self.emit(Event::ClassLevel { object: permanent, level });
        }
    }

    fn arrange_library(&mut self, player: PlayerId, top: &[ObjectId], bottom: &[ObjectId]) {
        ops::arrange_library(self, player, top, bottom);
    }

    fn bottom_in_random_order(&mut self, player: PlayerId, cards: &[ObjectId]) {
        ops::bottom_in_random_order(self, player, cards);
    }

    fn add_phases(&mut self, after: PhaseAnchor, phases: &[PhaseSpec]) -> Vec<u32> {
        turn::add_phases(self, after, phases)
    }

    fn add_end_step(&mut self) {
        self.g.state.update_turn(|t| t.extra_end_steps = t.extra_end_steps + 1);
    }

    fn end_the_turn(&mut self) -> Result<(), Suspend> {
        turn::end_the_turn(self).map_err(|_| Suspend)
    }

    fn end_the_combat_phase(&mut self) -> Result<(), Suspend> {
        turn::end_the_combat_phase(self).map_err(|_| Suspend)
    }

    fn lose_game(&mut self, player: PlayerId) {
        ops::lose_game(self, player);
    }

    fn draw_game(&mut self) {
        ops::draw_game(self);
    }

    fn give_experience(&mut self, player: PlayerId, amount: u32) {
        // Counters the effect's controller puts on the player (CR 122.6, 608.2), a replacement of counters being put
        // applying (Vorinclex's "on a permanent or player").
        let by = self.doer();
        counters::put_on_player(self, player, counters::PlayerCounts { experience: amount, ..Default::default() }, by);
    }

    fn give_rad_together(&mut self, gifts: &[(PlayerId, u32)]) {
        // As experience: the effect's controller puts them (CR 122.6, 608.2), and what replaces counters being put on a
        // player, or says they can't get them, applies.
        let by = self.doer();
        counters::put_on_players(self, gifts.iter().map(|&(player, rad)| (player, counters::PlayerCounts { rad, ..Default::default() })), by);
    }

    fn remove_player_counters(&mut self, player: PlayerId, kind: PlayerCounter, amount: u32) -> u32 {
        counters::remove_from_player(self, player, kind, amount)
    }

    fn give_poison(&mut self, player: PlayerId, amount: u32) {
        let by = self.doer();
        ops::give_poison(self, player, amount, by);
    }

    fn become_copy(&mut self, source: ObjectId, permanent: ObjectId, values: Copiable, duration: Duration) {
        self.instruction(|cx| ops::become_copy(cx, source, permanent, values, duration), |_| true);
    }

    fn win_game(&mut self, player: PlayerId) {
        ops::win_game(self, player);
    }

    fn add_extra_turns(&mut self, player: PlayerId, count: u32) {
        for _ in 0..count {
            self.add_extra_turn(player);
        }
    }

    fn add_extra_turn(&mut self, player: PlayerId) -> Option<u32> {
        if self.g.state.player(player).lost {
            return None;
        }
        // A number no other extra turn has had (the timestamps only count up), never 0, which names an ordinary turn.
        let id = self.g.state.timestamp() + 1;
        let mut turns = self.g.state.extra_turns.clone();
        turns.push(cantrip_state::ExtraTurn { player, id });
        self.g.state.set_extra_turns(turns);
        Some(id)
    }

    fn gave_gift(&mut self, player: PlayerId, to: PlayerId, gift: Gift) {
        self.emit(Event::GaveGift { player, to, gift });
    }

    fn may_search(&self, searcher: PlayerId, library: PlayerId) -> bool {
        // CR 101.2, 701.23: only a spell or ability can be forbidden to cause a search; outside one there is no causer.
        self.effect_controller().is_none_or(|causer| cantrip_api::may_cause(self, causer, searcher, CauseKind::Search { library }))
    }

    fn searched(&mut self, player: PlayerId, library: PlayerId) {
        // CR 701.23h: a further search of the same library by the same player that the same effect instructs before that
        // library is shuffled is part of the search already made, which is recorded once.
        if !self.search_goes_on(player, library) {
            self.emit(Event::Searched { player, library });
        }
    }

    fn scried(&mut self, player: PlayerId, count: u32, looked: u32) {
        self.emit(Event::Scried { player, count, looked });
    }

    fn surveilled(&mut self, player: PlayerId, count: u32, looked: u32) {
        self.emit(Event::Surveilled { player, count, looked });
    }

    fn manifested_dread(&mut self, player: PlayerId, graveyard: &[ObjectId]) {
        // At most two cards are looked at, so at most two go to the graveyard (CR 701.62a).
        let mut cards = [None; 2];
        for (slot, &card) in cards.iter_mut().zip(graveyard) {
            *slot = Some(card);
        }
        self.emit(Event::ManifestedDread { player, graveyard: cards });
    }

    fn explored(&mut self, permanent: ObjectId, player: PlayerId, revealed: ExploreReveal) {
        self.emit(Event::Explored { permanent, player, revealed });
    }

    fn discovered(&mut self, player: PlayerId, n: u32) {
        self.emit(Event::Discovered { player, n });
    }

    fn bent(&mut self, player: PlayerId, bending: Bending) {
        self.emit(Event::Bent { player, bending });
    }

    fn attach(&mut self, attachment: ObjectId, host: ObjectId) -> bool {
        ops::attach(self, attachment, host)
    }

    fn timestamp_order(&mut self, objects: &[ObjectId], gaining: NewTimestamp) -> Result<Vec<ObjectId>, Suspend> {
        timestamp_order::on_the_battlefield(self, objects, gaining).map_err(|_| Suspend)
    }

    fn unattach(&mut self, attachment: ObjectId) {
        ops::unattach(self, attachment);
    }

    fn pair(&mut self, creature: ObjectId, other: ObjectId, player: PlayerId) -> bool {
        pairing::pair(self, creature, other, player)
    }

    fn tap(&mut self, permanent: ObjectId) {
        let by = self.doer();
        ops::tap(self, permanent, by);
    }

    fn tap_together(&mut self, permanents: &[ObjectId]) {
        let by = self.doer();
        ops::tap_together(self, permanents, by);
    }

    fn tap_together_by_controllers(&mut self, permanents: &[ObjectId]) {
        ops::tap_together_by_controllers(self, permanents);
    }

    fn tap_together_by(&mut self, by: PlayerId, permanents: &[ObjectId]) {
        ops::tap_together(self, permanents, by);
    }

    fn pay_with_permanents(&mut self, player: PlayerId, how: PermanentAction, chosen: &[ObjectId], by: Option<Linked>) -> bool {
        crate::pay::executor::pay_permanents(self, player, how, chosen, by).len() == chosen.len()
    }

    fn untap(&mut self, permanent: ObjectId) {
        ops::untap(self, permanent);
    }

    fn untap_together(&mut self, permanents: &[ObjectId]) {
        ops::untap_together(self, permanents);
    }

    fn exert(&mut self, permanent: ObjectId) {
        let player = self.doer();
        ops::exert(self, permanent, player);
    }

    fn exert_by(&mut self, by: PlayerId, permanent: ObjectId) {
        ops::exert(self, permanent, by);
    }

    fn tap_to_pay(&mut self, by: PlayerId, permanent: ObjectId) -> bool {
        if !ops::tap_quietly(self, permanent) {
            return false;
        }
        self.emit(Event::Tapped { permanent, player: by });
        true
    }

    fn monstrosity(&mut self, permanent: ObjectId, counters: i32) {
        let by = self.doer();
        ops::monstrosity(self, permanent, counters, by);
    }

    fn become_saddled(&mut self, permanent: ObjectId) {
        ops::saddle(self, permanent);
    }

    fn solve(&mut self, permanent: ObjectId) {
        ops::solve(self, permanent);
    }

    fn suspect(&mut self, permanent: ObjectId) {
        ops::suspect(self, permanent);
    }

    fn the_ring_tempts(&mut self, player: PlayerId, bearer: Option<ObjectId>) {
        designations::ring_tempts(self, player, bearer);
    }

    fn unsuspect(&mut self, permanent: ObjectId) {
        ops::unsuspect(self, permanent);
    }

    fn fight(&mut self, first: ObjectId, second: ObjectId) {
        ops::fight(self, first, second);
    }

    fn create_tokens_attacking(&mut self, tokens: &[(CardId, PlayerId)], tapped: bool, defender: Target) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_tokens_attacking(self, tokens, tapped, defender).map_err(|_| Suspend)
    }

    fn create_tokens_attacking_each(&mut self, token: CardId, controller: PlayerId, tapped: bool, entries: &[EntersAttacking]) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_tokens_attacking_each(self, token, controller, tapped, entries).map_err(|_| Suspend)
    }

    fn create_tokens_worded(&mut self, tokens: &[(CardId, PlayerId)], tapped: bool, attacking: Option<Target>, words: Words) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_tokens_worded(self, tokens, tapped, None, &[], words, None, attacking).map_err(|_| Suspend)
    }

    fn create_tokens_attached(&mut self, tokens: &[(CardId, PlayerId, ObjectId)]) -> Result<Vec<ObjectId>, Suspend> {
        ops::create_tokens_attached(self, tokens).map_err(|_| Suspend)
    }

    fn gain_life(&mut self, player: PlayerId, amount: i32) {
        // CR 107.1b: an amount that works out below zero is zero - no life gained, and none lost.
        if amount > 0 {
            ops::change_life(self, player, amount);
        }
    }

    fn can_gain_life(&self, player: PlayerId) -> bool {
        !static_rules::cant_gain_life(self, self.cards(), player) && !ops::life_total_cant_change(self.s(), player)
    }


    fn can_lose_life(&self, player: PlayerId) -> bool {
        !static_rules::cant_lose_life(self, self.cards(), player) && !ops::life_total_cant_change(self.s(), player)
    }

    fn stations_using_toughness(&self, creature: ObjectId) -> bool {
        static_rules::stations_by_toughness(self, creature)
    }

    fn payable_resolution_life(&self, player: PlayerId) -> u32 {
        pay::bans::payable_life(self, player).max(0) as u32
    }

    fn pay_life_with_permanents(&mut self, source: ObjectId, permanents: &[ObjectId], payments: &[(PlayerId, u32, ObjectId)]) {
        ops::pay_life_with_permanents(self, source, permanents, payments)
    }

    fn lose_life(&mut self, player: PlayerId, amount: i32) {
        // CR 107.1b: an amount that works out below zero is zero - no life lost, and none gained.
        if amount > 0 {
            ops::change_life(self, player, -i64::from(amount));
        }
    }

    fn lose_life_together(&mut self, losses: &[(PlayerId, i32)]) -> i32 {
        ops::lose_life_together(self, losses)
    }

    fn one_event(&mut self, event: &mut dyn FnMut(&mut dyn cantrip_api::Game)) {
        Cx::one_event(self, |cx| event(cx));
    }

    fn together(&mut self, parts: &[Together]) -> i32 {
        let parts: Vec<_> = parts.iter().map(|&part| (None, part)).collect();
        ops::together(self, &parts)
    }

    fn set_life_total(&mut self, player: PlayerId, total: i32) {
        let life = self.g.state.player(player).life;
        ops::change_life(self, player, i64::from(total) - i64::from(life));
    }

    fn add_mana(&mut self, player: PlayerId, mana: Mana, amount: u32) {
        self.add_mana_with(player, mana, amount, None, ManaLasts::Step);
    }

    fn add_mana_with(&mut self, player: PlayerId, mana: Mana, amount: u32, restriction: Option<ManaRestriction>, lasts: ManaLasts) {
        let kinds = self.mana_source_kinds();
        if self.hold(Produced { to: player, mana, amount, restriction, lasts, kinds }) {
            return;
        }
        let source = self.mana_source();
        takeback::add_mana(self, player, mana, amount, source, restriction, lasts, kinds);
    }

    fn add_mana_in_any_combination(&mut self, asker: &Asker, colors: ColorSet, count: u32) -> Result<(), Suspend> {
        pay::window::add_in_any_combination(self, asker, colors, count, None, ManaLasts::Step)
    }

    fn add_mana_in_any_combination_with(
        &mut self,
        asker: &Asker,
        colors: ColorSet,
        count: u32,
        restriction: Option<ManaRestriction>,
        lasts: ManaLasts,
    ) -> Result<(), Suspend> {
        pay::window::add_in_any_combination(self, asker, colors, count, restriction, lasts)
    }

    fn empty_mana_pool(&mut self, player: PlayerId) -> ManaPool {
        let mut lost = self.g.state.player(player).pool;
        for (_, restricted) in self.g.state.restricted_of(player) {
            for (total, amount) in lost.0.iter_mut().zip(restricted.0) { *total += amount; }
        }
        // `Turn` is the longest intrinsic mana lifetime. An explicit loss is unrelated to step/phase boundaries,
        // so no static `mana_kept` rule applies. This also removes source, snow and restriction provenance. A static ability
        // that turns the mana that would be lost into other mana does apply (CR 614.1a, Ozai, the Phoenix King): that mana stays,
        // and nothing is lost. With more than one, the player chooses which applies (CR 616.1), and the others then have nothing
        // to replace. This operation cannot stop at the question: until it is answered the run goes on with the first, and it is
        // replayed with the answer (`Cx::ask_core`, as `replace::choose` is). Outside a frame no one can be asked.
        let all = static_rules::mana_lost_becomes(self);
        let mut becomes = static_rules::only_mana_lost_becomes(&all, player);
        if static_rules::mana_lost_becomes_choice(&all, player) && self.g.state.would_lose_mana(player, ManaLasts::Turn, [false; 6]) {
            let first = all.iter().find(|&&(p, _, _)| p == player).map(|&(_, mana, _)| mana);
            becomes = if self.frame < self.g.state.agenda.len() { static_rules::choose_mana_lost_becomes(self, player, &all).unwrap_or(first) } else { first };
        }
        self.g.state.empty_mana_keeping(player, ManaLasts::Turn, [false; 6], becomes);
        if becomes.is_some() {
            lost = ManaPool::default();
        }
        lost
    }

    fn give_unspent_mana(&mut self, from: PlayerId, to: PlayerId) {
        let held: Vec<ManaFrom> = self.g.state.mana_from_of(from).copied().collect();
        // All of it is lost, or none: a rule that turns it into other mana turns all of it (`empty_mana_pool`).
        if self.empty_mana_pool(from).is_empty() {
            return;
        }
        for e in held {
            let lasts = if to == from { e.lasts } else { ManaLasts::Step };
            for mana in Mana::ALL.into_iter().filter(|&m| e.pool.get(m) > 0) {
                self.g.state.add_mana_riding(to, mana, e.pool.get(mana), e.source, e.restriction, lasts, e.kinds, e.rider);
            }
        }
    }

    fn activate_a_mana_ability_of(&mut self, player: PlayerId, source: ObjectId, of: &[ObjectId]) -> Result<Option<ObjectId>, Suspend> {
        pay::window::activate_mana_ability_of(self, player, source, of).map_err(|_| Suspend)
    }

    fn become_day(&mut self) -> Result<(), Suspend> {
        day_night::become_designation(self, DayNight::Day).map_err(|_| Suspend)
    }

    fn become_night(&mut self) -> Result<(), Suspend> {
        day_night::become_designation(self, DayNight::Night).map_err(|_| Suspend)
    }

    fn note_done(&mut self, item: &StackItem) {
        self.record_by(Event::Done { source: item.object, ability: item.ability, player: item.controller }, item.instance);
    }

    fn add_mana_until_end_of_combat(&mut self, player: PlayerId, mana: Mana, amount: u32) {
        self.add_mana_with(player, mana, amount, None, ManaLasts::Combat);
    }

    fn add_mana_until_end_of_turn(&mut self, player: PlayerId, mana: Mana, amount: u32) {
        self.add_mana_with(player, mana, amount, None, ManaLasts::Turn);
    }

    fn add_restricted_mana(&mut self, player: PlayerId, mana: Mana, amount: u32, restriction: ManaRestriction) {
        self.add_mana_with(player, mana, amount, Some(restriction), ManaLasts::Step);
    }

    fn add_counters(&mut self, object: ObjectId, kind: CounterKind, amount: i32) {
        // Taking counters off is `remove_counters`. A number of counters that works out below zero is zero (CR 107.1b):
        // `counters::put` puts none, and takes none off.
        let by = self.doer();
        counters::put(self, object, kind, amount, by, counters::How::Effect);
    }

    fn add_counters_with_limit(&mut self, object: ObjectId, kind: CounterKind, amount: i32, maximum_total: i32) {
        let by = self.doer();
        counters::put_with_limit(self, object, kind, amount, by, maximum_total);
    }

    fn add_counters_together(&mut self, puts: &[(ObjectId, CounterKind, i32)]) {
        let by = self.doer();
        self.put_counters_together(puts.iter().map(|&(object, kind, amount)| (by, object, kind, amount)), puts.len());
    }

    fn add_counters_by(&mut self, by: PlayerId, object: ObjectId, kind: CounterKind, amount: i32) {
        counters::put(self, object, kind, amount, by, counters::How::Effect);
    }

    fn pay_counter_cost(&mut self, payer: PlayerId, puts: &[(ObjectId, CounterKind, i32)]) -> bool {
        counters::pay_cost(self, payer, puts)
    }

    fn pay_bottom_cost(&mut self, payer: PlayerId, parts: &[Vec<ObjectId>]) -> bool {
        ops::pay_bottom_cost(self, payer, parts)
    }

    fn add_counters_together_by(&mut self, puts: &[(PlayerId, ObjectId, CounterKind, i32)]) {
        self.put_counters_together(puts.iter().copied(), puts.len());
    }

    fn move_counters(&mut self, from: ObjectId, to: ObjectId, kind: CounterKind, amount: i32) -> i32 {
        counters::mv(self, from, to, kind, amount)
    }

    fn move_all_counters(&mut self, from: ObjectId, to: ObjectId) -> i32 {
        counters::move_all(self, from, to)
    }

    fn move_counters_together(&mut self, moves: &[(ObjectId, ObjectId, CounterKind, i32)]) -> i32 {
        counters::move_among(self, moves)
    }

    fn remove_counters(&mut self, object: ObjectId, kind: CounterKind, amount: i32) -> i32 {
        let before = self.g.state.obj(object).counters(kind);
        counters::remove(self, object, kind, amount);
        before - self.g.state.obj(object).counters(kind)
    }

    fn remove_counters_up_to(&mut self, player: PlayerId, source: ObjectId, object: ObjectId, maximum: u32) -> Result<u32, Suspend> {
        counters::remove_up_to(self, player, source, object, maximum).map_err(|_| Suspend)
    }

    fn remove_a_counter_from_among(&mut self, player: PlayerId, source: ObjectId, permanents: &[ObjectId]) -> Result<bool, Suspend> {
        counters::remove_one_from_among(self, player, source, permanents).map_err(|_| Suspend)
    }

    fn choose_counter_kind(&mut self, player: PlayerId, source: ObjectId, object: ObjectId) -> Result<Option<CounterKind>, Suspend> {
        // A permanent that has left, or is phased out (CR 702.26b), has no counters to choose among.
        if !layers::live(self.s(), object) || self.s().obj(object).zone.is(ZoneKind::PhasedOut) {
            return Ok(None);
        }
        counters::choose_kind(self, player, source, object, false).map_err(|_| Suspend)
    }

    fn choose_counter_kind_to_pay(&mut self, player: PlayerId, source: ObjectId, object: ObjectId) -> Result<Option<CounterKind>, Suspend> {
        match counters::choose_kind(self, player, source, object, true) {
            Ok(kind) => Ok(kind),
            Err(Stop::Cancel) => Ok(None),
            Err(Stop::Suspend) => Err(Suspend),
        }
    }

    fn remove_counters_to_pay(&mut self, payer: PlayerId, source: ObjectId, permanents: &[ObjectId], kind: Option<CounterKind>, total: u32) -> Result<Option<Vec<ObjectId>>, Suspend> {
        match counters::remove_to_pay(self, payer, source, permanents, kind, total) {
            Ok(from) => Ok(Some(from)),
            Err(Stop::Cancel) => Ok(None),
            Err(Stop::Suspend) => Err(Suspend),
        }
    }

    fn put_counters_to_pay(&mut self, payer: PlayerId, object: ObjectId, kind: CounterKind, amount: u32) {
        counters::put(self, object, kind, amount as i32, payer, counters::How::Cost);
    }

    fn pay_life(&mut self, payer: PlayerId, amount: u32) {
        ops::pay_life(self, payer, pay::bans::life_paid(amount));
    }

    fn pay_energy(&mut self, payer: PlayerId, amount: u32) {
        ops::pay_energy(self, payer, amount);
    }

    fn add_effect(&mut self, source: ObjectId, affected: ObjectId, kind: EffectKind, duration: Duration) {
        // One change, though control and the "for as long as" durations it ends are settled with it.
        self.instruction(|cx| cx.begin_effect(source, affected, kind, duration), |_| true);
    }

    fn add_player_effect(&mut self, controller: PlayerId, source: ObjectId, kind: EffectKind, duration: Duration) {
        debug_assert!(kind.outlives_affected(), "a player's effect is about the player, not an object");
        let timestamp = self.g.state.timestamp();
        let words = self.granting_words(source, kind);
        self.g.state.effect_push(ContinuousEffect { source, controller, timestamp, affected: source, kind, duration, words });
        self.state_changed();
    }

    fn control_until_resolved(&mut self, item: &StackItem, player: PlayerId) {
        // One who has left the game controls no one: what would give them control of a player never begins (CR 800.4a).
        if !self.g.state.in_game(item.controller) {
            return;
        }
        let controllers = resolve::player_controllers(self.s());
        let timestamp = self.g.state.timestamp();
        let kind = EffectKind::ControlsPlayer(player);
        let duration = Duration::UntilResolved(item.serial);
        self.g.state.effect_push(ContinuousEffect { source: item.object, controller: item.controller, timestamp, affected: item.object, kind, duration, words: Words::NONE });
        self.g.takeback.controls_until_resolved = true;
        self.state_changed();
        ops::record_player_control(self, &controllers);
    }

    fn control_while_spell_resolves(&mut self, item: &StackItem, player: PlayerId, spell: ObjectId) {
        if !self.g.state.stack.iter().any(|i| i.kind == StackKind::Spell && i.object == spell) || !self.g.state.in_game(item.controller) {
            return;
        }
        let timestamp = self.g.state.timestamp();
        let kind = EffectKind::ControlNext { player, window: ControlWindow::Resolution };
        self.g.state.effect_push(ContinuousEffect { source: item.object, controller: item.controller, timestamp, affected: spell, kind, duration: Duration::Indefinite, words: Words::NONE });
        self.state_changed();
    }

    fn settle_once(&mut self, instruction: &mut dyn FnMut(&mut dyn cantrip_api::Game)) {
        ops::as_one_instruction(self, |cx| instruction(cx));
    }

    fn counter(&mut self, spell: ObjectId) {
        resolve::counter(self, spell);
    }

    fn counter_to(&mut self, spell: ObjectId, to: CounterTo) {
        resolve::counter_to(self, spell, to);
    }

    fn change_controller(&mut self, spell: ObjectId, player: PlayerId) {
        // One change, though the "for as long as" durations it ends are settled with it.
        self.instruction(|cx| ops::change_spell_controller(cx, spell, player), |_| true);
    }

    fn exile_spell_instead(&mut self, spell: ObjectId, instead: ExileInstead) {
        self.instruction(|cx| ops::set_spell_exile_instead(cx, spell, instead), |_| true);
    }

    fn change_target(&mut self, of: Target, chooser: PlayerId) -> Result<(), Suspend> {
        ops::change_target(self, of, chooser, None).map_err(|_| Suspend)
    }

    fn change_target_where(&mut self, of: Target, chooser: PlayerId, new: fn(&dyn Query, Target) -> bool) -> Result<(), Suspend> {
        ops::change_target(self, of, chooser, Some(new)).map_err(|_| Suspend)
    }

    fn change_a_target_to(&mut self, of: Target, to: ObjectId, chooser: PlayerId) -> Result<(), Suspend> {
        ops::change_a_target_to(self, of, to, chooser).map_err(|_| Suspend)
    }

    fn choose_new_targets(&mut self, of: Target, chooser: PlayerId) -> Result<(), Suspend> {
        ops::choose_new_targets(self, of, chooser).map_err(|_| Suspend)
    }

    fn remove_spell(&mut self, spell: ObjectId, to: CounterTo) {
        resolve::remove_spell(self, spell, to);
    }

    fn counter_item(&mut self, object: ObjectId, hint: usize) {
        resolve::counter_item(self, object, hint);
    }

    fn counter_items(&mut self, items: &[(ObjectId, usize)]) -> u32 {
        resolve::counter_items(self, items)
    }

    fn can_be_countered(&self, countered: Target) -> bool {
        resolve::would_counter(self, countered)
    }

    fn reveal(&mut self, player: PlayerId, cards: &[ObjectId]) {
        for &card in cards {
            self.emit(Event::Revealed { player, card });
        }
    }

    fn begin_effect_reveal(&mut self, player: PlayerId, cards: &[ObjectId]) {
        let frame = self.frame;
        let start = count_u32(self.g.log.len());
        if frame < self.s().agenda.len() { self.st().update_frame(frame, |f| { f.effect_reveal_start.get_or_insert(start); }); }
        for &card in cards { self.record(Event::EffectRevealScope { card, open: true }); }
        self.reveal(player, cards);
    }

    fn end_effect_reveal(&mut self, cards: &[ObjectId]) {
        for &card in cards { self.record(Event::EffectRevealScope { card, open: false }); }
    }

    fn target_legal(&self, item: &StackItem, slot: usize) -> bool {
        resolve::target_legal(self.g.cards, &self.g.state, &self.g.log, item, slot)
    }

    fn may_pay(&mut self, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: Cost, question: &'static Question) -> Result<bool, Suspend> {
        pay::resolution::may_pay(self, payer, source, subject, &cost, question).map_err(|_| Suspend)
    }

    fn may_pay_worded(&mut self, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: Cost, wording: cantrip_api::Wording) -> Result<bool, Suspend> {
        pay::resolution::may_pay(self, payer, source, subject, &cost, wording).map_err(|_| Suspend)
    }

    fn may_pay_x_worded(&mut self, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: Cost, x: PayX, wording: cantrip_api::Wording) -> Result<Option<u32>, Suspend> {
        pay::resolution::may_pay_x(self, payer, source, subject, &cost, x, wording).map_err(|_| Suspend)
    }

    fn may_pay_exiling(&mut self, payer: PlayerId, source: ObjectId, with: &[ObjectId], cost: Cost, question: &'static Question) -> Result<bool, Suspend> {
        pay::resolution::may_pay_exiling(self, payer, source, with, &cost, question).map_err(|_| Suspend)
    }

    fn may_pay_cumulative_upkeep(&mut self, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: Cost, question: &'static Question) -> Result<bool, Suspend> {
        pay::resolution::may_pay_cumulative_upkeep(self, payer, source, subject, &cost, question).map_err(|_| Suspend)
    }

    fn may_pay_x(&mut self, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: Cost, x: PayX, question: &'static Question) -> Result<Option<u32>, Suspend> {
        pay::resolution::may_pay_x(self, payer, source, subject, &cost, x, question).map_err(|_| Suspend)
    }

    fn may_pay_counted(&mut self, payer: PlayerId, source: ObjectId, subject: ObjectId, cost: Cost, question: &'static Question) -> Result<Option<u32>, Suspend> {
        pay::resolution::may_pay_counted(self, payer, source, subject, &cost, question).map_err(|_| Suspend)
    }

    fn may_pay_times(&mut self, payer: PlayerId, source: ObjectId, subject: ObjectId, mana: ManaCost, most: u32, question: &'static Question) -> Result<u32, Suspend> {
        pay::resolution::may_pay_times(self, payer, source, subject, mana, most, question).map_err(|_| Suspend)
    }

    fn could_cast_during_resolution(&mut self, card: ObjectId) -> bool {
        let Some(player) = self.resolving().map(|i| i.controller) else { return false };
        cast::ways::could_cast_during_resolution(self, card, player, false)
    }

    fn could_cast_during_resolution_by(&mut self, card: ObjectId, player: PlayerId) -> bool {
        cast::ways::could_cast_during_resolution(self, card, player, false)
    }

    fn could_play_land_during_resolution(&self, card: ObjectId) -> bool {
        lands::could_play_land_during_resolution(self, card)
    }

    fn play_land_during_resolution(&mut self, card: ObjectId) -> Result<Option<ObjectId>, Suspend> {
        lands::play_land_during_resolution(self, card).map_err(|_| Suspend)
    }

    fn land_ways_during_resolution_by(&self, card: ObjectId, player: PlayerId) -> Vec<u8> {
        lands::land_ways_during_resolution(self, card, player)
    }

    fn play_land_during_resolution_by(&mut self, card: ObjectId, player: PlayerId, way: u8) -> Result<Option<ObjectId>, Suspend> {
        lands::play_land_during_resolution_by(self, card, player, way).map_err(|_| Suspend)
    }

    fn cast_during_resolution(&mut self, card: ObjectId, instead: Option<ManaCost>) -> Result<bool, Suspend> {
        cast::cast_during_resolution(self, card, CastTerms { instead, ..Default::default() }).map_err(|_| Suspend)
    }

    fn cast_ways_during_resolution(&mut self, card: ObjectId) -> Vec<CastWay> {
        let Some(player) = self.resolving().map(|i| i.controller) else { return Vec::new() };
        cast::ways::cast_ways_during_resolution(self, card, player, false)
    }

    fn cast_ways_during_resolution_by(&mut self, card: ObjectId, player: PlayerId) -> Vec<CastWay> {
        cast::ways::cast_ways_during_resolution(self, card, player, false)
    }

    fn cast_ways_during_resolution_as(&mut self, card: ObjectId, terms: CastTerms) -> Vec<CastWay> {
        cast::ways::cast_ways_as(self, card, terms)
    }

    fn chars_as_cast(&mut self, card: ObjectId, way: u8, player: PlayerId) -> Chars {
        cast::as_cast::spell_chars_as_cast(self, card, way, player)
    }

    fn cast_during_resolution_as(&mut self, card: ObjectId, terms: CastTerms) -> Result<bool, Suspend> {
        cast::cast_during_resolution(self, card, terms).map_err(|_| Suspend)
    }

    fn cast_trial(&self, card: ObjectId, terms: CastTerms) -> Box<dyn cantrip_api::CastTrial> {
        Box::new(speculate::cast_trial(self, card, terms))
    }

    fn create_copy_in_exile(&mut self, of: ObjectId, player: PlayerId) -> Option<ObjectId> {
        ops::copy_card_into(self, of, player, Zone::exile(player))
    }

    fn allow_play(&mut self, card: ObjectId, player: PlayerId, grant: PlayGrant) {
        self.permit(Playable::Card(card), card, player, grant);
    }

    fn become_plotted(&mut self, card: ObjectId) {
        if !self.g.state.obj(card).zone.is(ZoneKind::Exile) {
            return;
        }
        let owner = self.g.state.obj(card).owner;
        self.permit(Playable::Card(card), card, owner, PlayGrant::PLOT);
        self.emit(Event::Plotted { card, player: owner });
    }

    fn allow_play_exiled_with(&mut self, by: Linked, player: PlayerId, grant: PlayGrant, one: bool) {
        self.permit(Playable::ExiledWith { by, one }, by.object, player, grant);
    }

    fn could_cast_transformed_during_resolution(&mut self, card: ObjectId) -> bool {
        cast::ways::could_cast_transformed_during_resolution(self, card)
    }

    fn cast_transformed_during_resolution(&mut self, card: ObjectId) -> Result<bool, Suspend> {
        cast::cast_transformed_during_resolution(self, card).map_err(|_| Suspend)
    }

    fn could_cast_face_down_during_resolution(&mut self, card: ObjectId) -> bool {
        cast::ways::could_cast_face_down_during_resolution(self, card)
    }

    fn cast_face_down_during_resolution(&mut self, card: ObjectId) -> Result<Option<ObjectId>, Suspend> {
        cast::cast_face_down_during_resolution(self, card).map_err(|_| Suspend)
    }

    fn become_monarch(&mut self, player: PlayerId) {
        designations::become_monarch(self, player);
    }

    fn take_initiative(&mut self, player: PlayerId) {
        designations::take_initiative(self, player);
    }

    fn venture(&mut self, player: PlayerId) -> Result<(), Suspend> {
        designations::venture(self, player).map_err(|_| Suspend)
    }

    fn increase_speed(&mut self, player: PlayerId, amount: u8) {
        speed::increase(self, player, amount);
    }

    fn reduce_speed(&mut self, player: PlayerId, amount: u8, minimum: u8) {
        speed::reduce(self, player, amount, minimum);
    }

    fn damage_cant_be_prevented(&mut self) {
        let number = self.g.state.turn.number;
        self.g.state.update_turn(|t| t.no_prevention_turn = number);
    }

    fn allow_extra_loyalty_activations(&mut self, permanent: ObjectId, times: u8) {
        let player = self.g.state.obj(permanent).controller;
        let ability = AbilityRef { card: self.g.state.obj(permanent).card, index: activate::EXTRA_LOYALTY_ALLOWED };
        for _ in 0..times {
            self.record(Event::AbilityActivated { source: permanent, ability, player, by: Grant::NONE });
        }
    }

    fn change_energy(&mut self, player: PlayerId, delta: i32) {
        let by = self.doer();
        ops::change_energy(self, player, delta, by);
    }

    fn proliferate(&mut self, player: PlayerId, source: ObjectId) -> Result<(), Suspend> {
        ops::proliferate(self, player, source).map_err(|_| Suspend)
    }

    fn set_copy(&mut self, object: ObjectId, copy: Copiable) {
        self.g.state.update_obj(object, |o| o.copy = Some(copy));
        if self.cards().statics[copy.card.0 as usize] {
            self.g.state.see_statics();
        }
        self.state_changed();
    }

    fn end_sentence(&mut self) {
        // The next sentence's continuous effect is another (CR 613.6), even within an instruction the engine holds open.
        if self.g.effect_scope.is_some() {
            self.g.effect_scope = Some(None);
        }
        self.judge_if_due();
    }

    fn one_instruction(&mut self, f: &mut dyn FnMut(&mut dyn cantrip_api::Game) -> Result<(), Suspend>) -> Result<(), Suspend> {
        self.instruction(|cx| f(cx), Result::is_ok)
    }
}

/// The ContinuousEffect type card code builds through `add_effect`.
pub use cantrip_state::ContinuousEffect;

#[allow(dead_code)]
fn _assert_rng_is_state(_: Rng) {}

/// Whether `player` may not see what `id` is: a card in a library, in another player's hand or sideboard, or face down
/// where they have not seen it (CR 401.2, 402.3, 406.3, 708.5).
fn hidden_from(state: &GameState, player: PlayerId, id: ObjectId) -> bool {
    let obj = state.obj(id);
    match obj.zone.kind() {
        ZoneKind::Library => true,
        ZoneKind::Hand | ZoneKind::Sideboard => obj.zone.player != player,
        // A face-down permanent or spell: its controller may look at it (CR 708.5).
        ZoneKind::Battlefield | ZoneKind::PhasedOut | ZoneKind::Stack => obj.face_down && obj.controller != player,
        _ => obj.face_down && obj.seen_by & (1 << player.0) == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zero-cost 1/1, to cast and attack with.
    static BODY: CardDef = CardDef {
        name: "Fork Body",
        types: TypeSet::of(&[CardType::Creature]),
        power: Some(1),
        toughness: Some(1),
        ..CardDef::BLANK
    };

    static OTHER: CardDef = CardDef { name: "Fork Other", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

    /// A real deal (shuffled, mulligans asked) of twenty bodies each, checked as it plays.
    fn deal() -> Game {
        let cards: &'static CardTable = Box::leak(Box::new(CardTable::new([&BODY])));
        let deck = vec![cards.id_of(&BODY); 20];
        let mut game = Game::new(cards, &Setup { decks: vec![deck.clone(), deck], seed: 7, shuffle: true, ..Setup::default() });
        game.verify = true;
        game.run();
        game
    }

    /// The same answer to the same question every time: keep, cast what is free, attack with everything, never block.
    fn answer_for(request: &Request) -> Answer {
        match &request.kind {
            RequestKind::Mulligan { .. } => Answer::No,
            RequestKind::ChooseStartingPlayer { candidates } => Answer::Player(candidates[0]),
            RequestKind::Priority { options } => match options.iter().find(|o| o.kind == ActionKind::CastSpell && o.targets_required == 0) {
                Some(cast) => Answer::Act(Action::of(cast)),
                None => Answer::Pass,
            },
            RequestKind::DeclareAttackers { eligible, players, .. } => Answer::Attack(eligible.iter().map(|&a| (a, Target::Player(players[0]))).collect()),
            RequestKind::DeclareBlockers { .. } => Answer::Block(Vec::new()),
            RequestKind::DiscardToHandSize { count, hand } => Answer::Cards(hand[..*count as usize].to_vec()),
            RequestKind::OrderTriggers { sources, .. } => Answer::Order((0..sources.len() as u32).collect()),
            other => panic!("no answer for {other:?}"),
        }
    }

    /// Plays up to `n` answers, and gives them back.
    fn play(game: &mut Game, n: usize) -> Vec<(u32, PlayerId, Answer)> {
        let mut given = Vec::new();
        for _ in 0..n {
            let Some(request) = game.pending().cloned() else { break };
            let answer = answer_for(&request);
            game.answer(request.id, request.player, answer.clone()).expect("legal");
            given.push((request.id, request.player, answer));
        }
        given
    }

    fn replay(game: &mut Game, answers: &[(u32, PlayerId, Answer)]) {
        for (request, player, answer) in answers {
            game.answer(*request, *player, answer.clone()).expect("legal");
        }
    }

    /// A fork plays on, goes back to its root and plays the same answers again to the same position, as a second fork and
    /// the real game do; the real game is untouched by any of it, and the fork holds only the journal's tail.
    #[test]
    fn a_game_forked_for_search_plays_on_and_comes_back_as_the_game_would() {
        let mut game = deal();
        while game.state.turn.number < 3 {
            assert!(!play(&mut game, 1).is_empty());
        }
        let (state, log, entries, nodes, at) = (game.state.clone(), game.log.clone(), game.state.journal.entries.len(), game.tree.len(), game.at);

        let mut fork = game.fork_for_search();
        let root = fork.checkpoint();
        assert!(root.0 as usize >= nodes, "the fork's ids begin past the game's");
        assert!(fork.state.journal.entries.len() < entries / 2, "the fork holds the journal's tail, not the game's");
        assert!(fork.state == state && fork.log == log);
        let answers = play(&mut fork, 40);
        assert!(answers.len() == 40 && fork.state.turn.number > state.turn.number);
        let (after, after_log) = (fork.state.clone(), fork.log.clone());

        fork.goto(root);
        assert!(fork.state == state && fork.log == log, "back at the root of the fork");
        // Another branch, then the same answers again: the tree's nodes are found and gone back down.
        play(&mut fork, 3);
        fork.goto(root);
        replay(&mut fork, &answers);
        assert!(fork.state == after && fork.log == after_log);

        let mut again = game.fork_for_search();
        replay(&mut again, &answers);
        assert!(again.state == after && again.log == after_log, "a second fork plays the answers out to the same position");

        assert!(game.state == state && game.log == log && game.tree.len() == nodes && game.at == at, "the real game is untouched");
        assert_eq!(game.state.journal.entries.len(), entries);
        replay(&mut game, &answers);
        assert!(game.state == after && game.log == after_log, "the real game plays the same answers to the same position");
    }

    /// A fork lets go of the branches a search will not go back to (`Game::prune`): the branch kept is gone back to as
    /// before, and the answers of a branch let go, given again, are played out again to the position they led to.
    #[test]
    fn a_fork_pruned_keeps_the_lines_asked_for_and_plays_the_others_again() {
        let mut game = deal();
        while game.state.turn.number < 3 {
            assert!(!play(&mut game, 1).is_empty());
        }
        let mut fork = game.fork_for_search();
        let root = fork.checkpoint();
        let (state, log) = (fork.state.clone(), fork.log.clone());
        let kept_answers = play(&mut fork, 12);
        let kept = fork.checkpoint();
        let (kept_state, kept_log) = (fork.state.clone(), fork.log.clone());
        // Another line: the same first answers, then a pass where the line kept cast, or no attack where it attacked.
        let (at, other) = kept_answers
            .iter()
            .enumerate()
            .find_map(|(i, (_, _, a))| match a {
                Answer::Act(_) => Some((i, Answer::Pass)),
                Answer::Attack(with) if !with.is_empty() => Some((i, Answer::Attack(Vec::new()))),
                _ => None,
            })
            .expect("the line kept has a choice to make otherwise");
        fork.goto(root);
        replay(&mut fork, &kept_answers[..at]);
        let branch = fork.checkpoint();
        let request = fork.pending().cloned().expect("a request");
        let mut gone_answers = vec![(request.id, request.player, other.clone())];
        fork.answer(request.id, request.player, other).expect("legal");
        gone_answers.extend(play(&mut fork, 8));
        let gone = fork.checkpoint();
        let (gone_state, gone_log) = (fork.state.clone(), fork.log.clone());
        let nodes = fork.tree.len();

        // From the line let go, the working state there: nothing is let go of the path it is on.
        assert_eq!(fork.prune(&[kept]), 0, "the game is on the other line: it is kept with the line asked for");
        fork.goto(branch);
        let let_go = fork.prune(&[kept]);
        assert!(let_go >= gone_answers.len(), "the other line is let go");
        assert_eq!(fork.tree.len(), nodes, "ids are not reused");
        fork.goto(kept);
        assert!(fork.state == kept_state && fork.log == kept_log, "the line kept is gone back to");
        fork.goto(root);
        assert!(fork.state == state && fork.log == log);
        // Played again, its requests are asked again, under new ids.
        fork.goto(branch);
        for (_, player, answer) in &gone_answers {
            let request = fork.pending().cloned().expect("a request");
            fork.answer(request.id, *player, answer.clone()).expect("legal");
        }
        assert!(fork.state == gone_state && fork.log == gone_log, "the line let go is played again to the same position");
        assert_ne!(fork.checkpoint(), gone, "as new nodes");
        assert_eq!(fork.tree.len(), nodes + gone_answers.len());
        fork.goto(kept);
        assert!(fork.state == kept_state && fork.log == kept_log);
    }

    /// A fork cannot go back into the true past: the game's own nodes are before its root.
    #[test]
    #[should_panic(expected = "before the root of a game forked for search")]
    fn a_fork_cannot_go_to_a_node_before_its_root() {
        let mut game = deal();
        play(&mut game, 10);
        let past = game.checkpoint();
        play(&mut game, 1);
        let mut fork = game.fork_for_search();
        fork.goto(past);
    }

    /// A reseeded fork draws from its own generator, and rolling back past a draw in the journal's tail does not bring the
    /// game's back.
    #[test]
    fn a_reseeded_fork_keeps_its_own_generator_through_its_journal() {
        let mut game = deal();
        play(&mut game, 10);
        let mut fork = game.fork_for_search();
        // A draw from the game's generator in the tail, before the reseed.
        fork.state.random(1000);
        fork.reseed(99);
        let seeded = fork.state.rng;
        assert_ne!(seeded, game.state.rng);
        let floor = Mark(fork.state.journal.base);
        fork.state.random(1000);
        fork.state.rollback(floor);
        assert_eq!(fork.state.rng, seeded, "every generator entry of the fork's journal is its own");
    }

    /// A shuffled library is dealt in the order shuffling the decklist's cards in place would have given, the generator drawing
    /// as it did, and its objects are numbered in that order: an id says where a card was dealt, not where it was listed.
    #[test]
    fn a_shuffled_library_is_dealt_in_shuffled_order_with_ids_in_that_order() {
        let cards: &'static CardTable = Box::leak(Box::new(CardTable::new([&BODY, &OTHER])));
        let decks: Vec<Vec<CardId>> = (0..2).map(|seat| (0..30).map(|i| cards.id_of(if (i * 7 + seat) % 3 == 0 { &OTHER } else { &BODY })).collect()).collect();
        let game = Game::new(cards, &Setup { decks: decks.clone(), seed: 7, shuffle: true, ..Setup::default() });
        // As it was dealt before: objects numbered in decklist order, each library shuffled in place, then the chooser drawn.
        let mut before = GameState::new(2, 7);
        for (seat, deck) in decks.iter().enumerate() {
            for &card in deck {
                let id = before.push_obj(Obj::new(card, PlayerId(seat as u8), Zone::library(PlayerId(seat as u8))));
                before.zone_push(Zone::library(PlayerId(seat as u8)), id);
            }
        }
        for p in before.seats() {
            turn::shuffle(&mut before, Zone::library(p));
        }
        let chooser = PlayerId(before.random(2) as u8);
        for p in game.state.seats() {
            let library = game.state.zone(Zone::library(p));
            let order = |s: &GameState, z: &[ObjectId]| z.iter().map(|&id| s.obj(id).card).collect::<Vec<_>>();
            assert_eq!(order(&game.state, library), order(&before, before.zone(Zone::library(p))));
            assert!(library.windows(2).all(|w| w[0] < w[1]), "ids in library order");
        }
        assert_eq!(game.state.turn.starting, chooser);
        assert_eq!(game.state.rng, before.rng);
    }
}

#[cfg(test)]
mod snow_cost_tests;

#[cfg(test)]
mod colored_reduction_tests;

#[cfg(test)]
mod shared_exile_helpers_tests;

#[cfg(test)]
mod non_target_attachment_tests;

#[cfg(test)]
mod copy_retarget_tests;

#[cfg(test)]
#[path = "empty_mana_tests.rs"]
mod empty_mana_tests;

#[cfg(test)]
mod lasting_restricted_mana_tests;

#[cfg(test)]
mod untap_limit_tests;

#[cfg(test)]
mod nonmana_mana_tap_tests;

#[cfg(test)]
mod attack_haste_tests;

#[cfg(test)]
mod attack_despite_defender_tests;

#[cfg(test)]
mod skip_step_tests;

#[cfg(test)]
mod entry_sacrifice_history_tests;

#[cfg(test)]
mod combat_payment_tests;

mod banding;

#[cfg(test)]
mod banding_tests;

#[cfg(test)]
#[path = "keyword_family_tests.rs"]
mod keyword_family_tests;

#[cfg(test)]
mod combat_group_tests;

#[cfg(test)]
mod combat_delayed_tests;
