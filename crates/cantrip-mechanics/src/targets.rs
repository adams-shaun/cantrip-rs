//! Target slots many cards print (CR 115).

use cantrip_api::*;

pub(crate) fn on_battlefield(q: &dyn Query, id: ObjectId) -> bool {
    q.is_on_battlefield(id) && q.obj(id).became.is_none()
}

fn any_target_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    match t {
        Target::Player(_) => true,
        Target::Object(id) => creature_planeswalker_or_battle(q, id),
        Target::None | Target::Ability(_) => false,
    }
}

/// A creature, planeswalker or battle on the battlefield (CR 110.4).
fn creature_planeswalker_or_battle(q: &dyn Query, id: ObjectId) -> bool {
    on_battlefield(q, id) && {
        let c = q.chars(id);
        c.is(CardType::Creature) || c.is(CardType::Planeswalker) || c.is(CardType::Battle)
    }
}

fn creature_planeswalker_or_battle_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if creature_planeswalker_or_battle(q, id))
}

/// "Target creature, planeswalker, or battle" (CR 115.1, 110.4). Volcanic Spite, Cosmic Hunger, Nahiri's Warcrafting, Shatter
/// the Source and Tandem Takedown print it.
pub const CREATURE_PLANESWALKER_OR_BATTLE: TargetSpec = target(creature_planeswalker_or_battle_filter);

fn is_rule_source(_: &dyn LayerQuery, source: ObjectId, subject: ObjectId) -> bool {
    subject == source
}

fn aura_spells_cant_target(q: &dyn LayerQuery, source: ObjectId, by: &Asker, by_source: &Chars) -> bool {
    by.spell && by_source.has_subtype(q.words(source).subtype(Subtype::Aura))
}

/// "[This creature] can't be the target of Aura spells" (CR 303.4a, 604.1) as a `CardDef::targeting_rules` entry: an Aura spell
/// (the Aura word read through the rule source's words, CR 612) can't target its source. Bartel Runeaxe and Tetsuo Umezawa print it.
pub const CANT_BE_TARGET_OF_AURA_SPELLS: TargetingRule =
    TargetingRule { kind: TargetingRuleKind::Forbid(aura_spells_cant_target), applies: is_rule_source };

pub fn creature_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && q.types(id).has(CardType::Creature))
}

fn tapped_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.obj(id).tapped)
}

fn creature_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

fn untapped_creature_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_you_control_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.obj(id).tapped)
}

fn creature_you_dont_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

fn player_or_planeswalker_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    match t {
        Target::Player(_) => true,
        Target::Object(id) => on_battlefield(q, id) && q.types(id).has(CardType::Planeswalker),
        Target::None | Target::Ability(_) => false,
    }
}

fn creature_or_planeswalker_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && {
        let c = q.chars(id);
        c.is(CardType::Creature) || c.is(CardType::Planeswalker)
    })
}

fn player_filter(_: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Player(_))
}

fn opponent_filter(_: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Player(p) if p != asker.controller)
}

fn spell_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.state().stack().iter().any(|i| i.kind == StackKind::Spell && i.object == id))
}

/// Any target (CR 115.4): a creature, a player, a planeswalker or a battle.
pub const ANY: TargetSpec = target(any_target_filter);

fn any_other_target_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    t != Target::Object(asker.source) && any_target_filter(q, asker, t)
}

/// "Any other target" (CR 115.1, 115.4): any target but the ability's own source. Screaming Nemesis, Iron Fist, Living Weapon and
/// Red Hulk print it.
pub const ANY_OTHER_TARGET: TargetSpec = target(any_other_target_filter);

fn any_target_other_than_those_chosen_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    any_target_filter(q, asker, t) && !q.chosen_targets().contains(&t)
}

/// "Any other target" after an earlier target of the same spell or ability (CR 115.1, 115.3): any target but those already
/// chosen for it; the same object can be chosen for two instances of the word "target" unless "other" forbids it. Callous
/// Sell-Sword (Burn Together) and Boulder Dash print it.
pub const ANY_TARGET_OTHER_THAN_THOSE_CHOSEN: TargetSpec = target(any_target_other_than_those_chosen_filter);
pub const CREATURE: TargetSpec = target(creature_filter);

/// "Target creature that crewed it this turn" (CR 115.1, 702.122c): a creature on the battlefield that was tapped to pay the cost of
/// this Vehicle's crew ability this turn, asked of the history. Subterranean Schooner and Turtle Van print it.
pub fn creature_that_crewed_it_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.history().crewed(asker.source).any(|c| c == id))
}
pub const CREATURE_THAT_CREWED_IT: TargetSpec = target(creature_that_crewed_it_filter);

/// "Target creature token" as a filter (CR 115.1, 111.1): a creature permanent on the battlefield that is a token, any controller's.
/// Hivespine Wolverine and Conduct Electricity print it.
pub fn creature_token_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.obj(id).token)
}

/// "Target creature token" (CR 115.1, 111.1). Hivespine Wolverine and Conduct Electricity print it.
pub const CREATURE_TOKEN: TargetSpec = target(creature_token_filter);

fn creature_other_than_those_chosen_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && !q.chosen_targets().contains(&t)
}

/// "Other target creature" after an earlier target of the same spell or ability (CR 115.1, 115.3): a creature, but not one already
/// chosen for it. The Super Hero Civil War (III) and Mabel's Mettle print it.
pub const CREATURE_OTHER_THAN_THOSE_CHOSEN: TargetSpec = target(creature_other_than_those_chosen_filter);

/// "Target Wall creature" (CR 115.1, 205.3m): any controller's Wall creature on the battlefield.
/// Glyph of Life and Glyph of Doom print it. The subtype is read through the source's text (CR 612.2).
pub const WALL_CREATURE: TargetSpec = target(wall_creature_filter);

fn wall_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t)
        && matches!(t, Target::Object(id) if q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Wall)))
}

/// "Creature defending player controls" for a trigger about an attacking creature (its subject): the ability refers to the
/// attacking creature and a defending player, so that is the player the creature attacked, or the controller of the
/// planeswalker or the protector of the battle it attacked as it attacked - still so once that planeswalker has changed
/// controller, or the creature has left combat (CR 508.5, `Query::defending_player`).
pub fn creature_defending_player_controls(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    let Target::Object(attacker) = q.event_subject() else { return false };
    let Some(defending) = q.defending_player(attacker) else { return false };
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == defending)
}

/// "Target creature defending player controls" on a spell, which refers to no attacking creature: a creature an opponent of
/// the active player controls, during combat. CR 506.2 has a defending player only during the combat phase, and the
/// nonactive player is it in a two-player game whether or not they are attacked; CR 802.2 makes every opponent one in a
/// multiplayer game. Blaze of Glory, Yare and False Orders print it. (For a trigger about an attacking creature, which
/// has its own defending player, see `creature_defending_player_controls`.)
pub fn spell_creature_defending_player_controls(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    let state = q.state();
    crate::combat::during_combat(q)
        && creature_filter(q, asker, t)
        && matches!(t, Target::Object(id) if state.opponents(state.turn.active).any(|p| p == q.controller(id)))
}

/// "Target creature defending player controls": see `creature_defending_player_controls`. Captain America's Shield prints it
/// (Greatsword of Tyr's is "up to one").
pub const CREATURE_DEFENDING_PLAYER_CONTROLS: TargetSpec = target(creature_defending_player_controls);

fn nonlegendary_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.chars(id).supertypes.legendary)
}

/// "Target nonlegendary creature" (CR 115.1, 205.4a): a creature on the battlefield without the legendary supertype.
/// Mirrorweave and Yoshimaru, Scrappy Stray print it; checked again as the ability resolves (CR 608.2b).
pub const NONLEGENDARY_CREATURE: TargetSpec = target(nonlegendary_creature_filter);

fn nonlegendary_creature_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonlegendary_creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Target nonlegendary creature you control" (CR 115.1, 205.4a, 109.5): a creature on the battlefield, as the layers give it now,
/// without the legendary supertype, under the ability's controller; checked again as the ability resolves (CR 608.2b). Kiki-Jiki,
/// Mirror Breaker, Naga Fleshcrafter and Niko, Light of Hope print it.
pub const NONLEGENDARY_CREATURE_YOU_CONTROL: TargetSpec = target(nonlegendary_creature_you_control_filter);

fn legendary_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.chars(id).supertypes.legendary)
}

/// "Target legendary creature" (CR 115.1, 205.4a), whoever controls it. Karakas and Yoshimaru, Beloved Companion print it.
pub const LEGENDARY_CREATURE: TargetSpec = target(legendary_creature_filter);

fn legendary_creature_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    legendary_creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Target legendary creature you control" (CR 115.1, 205.4a, 109.5): a creature on the battlefield, as the layers give it now,
/// with the legendary supertype, under the ability's controller; checked again as the ability resolves (CR 608.2b), and only
/// then (Blackblade Reforged's ruling: a creature that stops being legendary later keeps the Equipment). Mirkwood Spider and
/// Mithril Coat's enters trigger print it, and so does "Equip legendary creature" (CR 702.6c): Wrecking Ball Arm and Blackblade
/// Reforged.
pub const LEGENDARY_CREATURE_YOU_CONTROL: TargetSpec = target(legendary_creature_you_control_filter);

fn legendary_permanent_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && q.chars(id).supertypes.legendary)
}

/// "Target legendary permanent" (CR 115.1, 110.1, 205.4a): a permanent on the battlefield with the legendary supertype as the
/// layers give it now, whoever controls it. Minamo, School at Water's Edge and Empress Galina print it.
pub const LEGENDARY_PERMANENT: TargetSpec = target(legendary_permanent_filter);

fn creature_with_toughness_four_or_greater_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.chars(id).toughness.is_some_and(|v| v >= 4))
}
/// "Target creature with toughness 4 or greater" (CR 115.1) as the layers give the toughness now, so a counter or an
/// effect moves a creature in and out of range. Valorous Stance, Surgical Precision and Destroy Evil print it.
pub const CREATURE_WITH_TOUGHNESS_4_OR_GREATER: TargetSpec = target(creature_with_toughness_four_or_greater_filter);
fn creature_with_power_four_or_greater_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.chars(id).power.is_some_and(|v| v >= 4))
}
/// "Target creature with power 4 or greater" (CR 115.1) as the layers give the power now, so a counter or an effect moves a
/// creature in and out of range. Bring Down, Big Game Hunter, Command Decision and Stone by Sunlight print it.
pub const CREATURE_WITH_POWER_4_OR_GREATER: TargetSpec = target(creature_with_power_four_or_greater_filter);
/// "Target creature with power `N` or less" (CR 115.1, 208.1) as the layers give the power now, so a counter or an effect moves a
/// creature in and out of range, judged as it is chosen and again as the spell or ability resolves (CR 608.2b). A creature with no
/// power cannot be one. Escape Tunnel and Silverquill Charm (2), Petty Revenge (3) and The Fire Nation Drill (4) print it.
pub fn creature_with_power_at_most<const N: i32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.chars(id).power.is_some_and(|v| v <= N))
}
/// "Target creature with power 2 or less". Escape Tunnel and Silverquill Charm print it.
pub const CREATURE_WITH_POWER_2_OR_LESS: TargetSpec = target(creature_with_power_at_most::<2>);
/// "Target creature you control with power 2 or less" (CR 115.1, 109.5, 208.1): a creature on the battlefield under the
/// activating player's control whose power, as the layers make it, is at most 2, judged as it is chosen and again as the ability
/// resolves (CR 608.2b). Underfoot Underdogs and Apocalypse Runner print it.
pub fn creature_you_control_with_power_two_or_less_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_you_control_filter(q, asker, t) && creature_with_power_at_most::<2>(q, asker, t)
}
pub const CREATURE_YOU_CONTROL_WITH_POWER_2_OR_LESS: TargetSpec = target(creature_you_control_with_power_two_or_less_filter);
/// "A creature with flying" (CR 702.9) as the layers give it now: a creature on the battlefield that has flying. Pick Your Poison
/// sacrifices one; `CREATURE_WITH_FLYING` is the target slot. Bow of Nylea and Konstrari Charm print the target.
pub fn has_flying_creature(q: &dyn Query, id: ObjectId) -> bool {
    let c = q.chars(id);
    c.is(CardType::Creature) && c.has(Keyword::Flying)
}
/// "Another target creature", "other target creature" (CR 115.1, 109.5): a creature on the battlefield other than the source
/// of the spell or ability. Arwen, Mortal Queen, Restless Vinestalk, Wolverine, Fierce Fighter, Solitude, Abigale, Eloquent First-Year, Lyna, Veil of Vengeance
/// and Super-Adaptoid print it; a slot of up to one
/// is `up_to_one(other_creature_filter)`.
pub fn other_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && t != Target::Object(asker.source)
}
pub const OTHER_CREATURE: TargetSpec = target(other_creature_filter);
/// "Target tapped creature" (CR 115.1, 608.2b): tapped when chosen and, legality being checked again on resolution, still
/// tapped then. Ajani, Outland Chaperone, Cryogen Relic and The Wandering Emperor print it.
pub const TAPPED_CREATURE: TargetSpec = target(tapped_creature_filter);
fn tapped_creature_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    tapped_creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}
/// "Target tapped creature an opponent controls" (CR 115.1, 608.2b). Spring-Loaded Sawblades and Super Villain Lockup print it.
pub const TAPPED_CREATURE_AN_OPPONENT_CONTROLS: TargetSpec = target(tapped_creature_an_opponent_controls_filter);

/// "This spell costs {`N`} less to cast if it targets a tapped creature" (CR 601.2c, 601.2f): the target as the total cost is
/// determined, once it is announced; generic mana only (CR 118.7a). What happens to the creature afterwards changes nothing
/// paid. A tapped permanent that is no creature does not count, which matters to a spell that may target any permanent. Ajani's
/// Response, Grounded for Life, Magnificent End and Fate of the Sun-Cryst print it (`CardDef::own_cost_changes`).
pub fn costs_less_if_it_targets_a_tapped_creature<const N: u8>(q: &dyn Query, _: ObjectId, _: PlayerId, _: Costed, targets: &[Target]) -> CostDelta {
    let tapped = targets.iter().filter_map(|t| t.object()).any(|creature| q.obj(creature).tapped && q.types(creature).has(CardType::Creature));
    if tapped { CostDelta::less(N as u32) } else { CostDelta::NONE }
}
/// "This spell costs {`N`} less to cast if it targets an attacking creature" (CR 601.2c, 601.2f): the target as the total cost
/// is determined, once it is announced; generic mana only (CR 118.7a). Only a creature can be attacking. Depower, Guidance
/// Failure and Run Behind print it (`CardDef::own_cost_changes`).
pub fn costs_less_if_it_targets_an_attacking_creature<const N: u8>(q: &dyn Query, _: ObjectId, _: PlayerId, _: Costed, targets: &[Target]) -> CostDelta {
    let attacking = targets.iter().filter_map(|t| t.object()).any(|creature| q.is_attacking(creature));
    if attacking { CostDelta::less(N as u32) } else { CostDelta::NONE }
}
pub fn attacking_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.is_attacking(id))
}

/// "Target attacking creature" (CR 115.1, 506.4): a creature on the battlefield that is attacking when it is chosen and
/// still is as the ability resolves, or the target is illegal. Raffine, Scheming Seer and Raubahn, Bull of Ala Mhigo print it.
pub const ATTACKING_CREATURE: TargetSpec = target(attacking_creature_filter);

fn attacking_creature_token_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    attacking_creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.obj(id).token)
}

/// "Target attacking creature token" (CR 115.1, 111.1, 506.4): an attacking creature that is a token, any controller's. Old Hob,
/// Alleycat Blues and A Killer Among Us print it.
pub const ATTACKING_CREATURE_TOKEN: TargetSpec = target(attacking_creature_token_filter);

fn another_attacking_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    attacking_creature_filter(q, asker, t) && t != Target::Object(asker.source)
}

/// "Another target attacking creature" (CR 115.1, 506.4): an attacking creature other than the source.
/// Helitrooper and Thousand-Faced Shadow print it.
pub const ANOTHER_ATTACKING_CREATURE: TargetSpec = target(another_attacking_creature_filter);

/// "Target attacking or blocking creature" (CR 506.4, 508.1, 509.1): a creature on the battlefield that is attacking or
/// blocking now. Gideon's Memorial and Eiganjo, Seat of the Empire print it.
pub fn attacking_or_blocking_creature_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if permanent(q, id)
        && q.types(id).has(CardType::Creature)
        && (q.is_attacking(id) || q.is_blocking(id)))
}
pub const ATTACKING_OR_BLOCKING_CREATURE: TargetSpec = target(attacking_or_blocking_creature_filter);

fn attacking_creature_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    attacking_creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Target attacking creature you control" (CR 115.1, 508.1, 109.5): a creature on the battlefield under your control that is
/// attacking when it is chosen. Ebony Horse and Elvish Scout print it.
pub const ATTACKING_CREATURE_YOU_CONTROL: TargetSpec = target(attacking_creature_you_control_filter);

fn blocking_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.is_blocking(id))
}

/// "Target blocking creature" (CR 115.1, 509.1): a creature on the battlefield that is blocking when it is chosen. Righteousness
/// and Elven Fortress print it.
pub const BLOCKING_CREATURE: TargetSpec = target(blocking_creature_filter);

/// "Target creature it's blocking" (CR 115.1, 509.1g): a creature on the battlefield among `creatures_blocked_by` the ability's
/// source, which reads the source as it last existed if it has left (CR 608.2h). Tinder Wall and Goblin Snowman print it.
fn creature_blocked_by_source_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.creatures_blocked_by(asker.source).contains(&id))
}
pub const CREATURE_IT_IS_BLOCKING: TargetSpec = target(creature_blocked_by_source_filter);

/// "Target creature blocking or blocked by this creature" (CR 115.1, 509.1g-h): a creature on the battlefield among
/// `creatures_blocking` or `creatures_blocked_by` the ability's source, which read the source as it last existed if it has
/// left (CR 608.2h). Lesser Werewolf and Sentinel print it.
fn creature_blocking_or_blocked_by_source_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t)
        && matches!(t, Target::Object(id) if q.creatures_blocking(asker.source).contains(&id)
            || q.creatures_blocked_by(asker.source).contains(&id))
}
pub const CREATURE_BLOCKING_OR_BLOCKED_BY_SOURCE: TargetSpec = target(creature_blocking_or_blocked_by_source_filter);

fn artifact_creature_or_land_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id)
        && (q.types(id).has(CardType::Artifact) || q.types(id).has(CardType::Creature) || q.types(id).has(CardType::Land)))
}

/// "Target artifact, creature, or land" (CR 115.1, 205.2a): a permanent that is any of the three types. Icy Manipulator and
/// Enervate print it.
pub const ARTIFACT_CREATURE_OR_LAND: TargetSpec = target(artifact_creature_or_land_filter);

fn artifact_creature_or_planeswalker_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && {
        let c = q.chars(id);
        c.is(CardType::Artifact) || c.is(CardType::Creature) || c.is(CardType::Planeswalker)
    })
}

/// "Target artifact, creature, or planeswalker" (CR 115.1, 205.2a): a permanent that is any of the three types. Bedevil and
/// Underdark Rift print it.
pub const ARTIFACT_CREATURE_OR_PLANESWALKER: TargetSpec = target(artifact_creature_or_planeswalker_filter);

fn opponent_or_planeswalker_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    player_or_planeswalker_filter(q, asker, t) && t != Target::Player(asker.controller)
}

/// "Target opponent or planeswalker" (CR 115.1, 109.5): a player other than the spell's controller, or a planeswalker on the
/// battlefield, whoever controls it. Bedeck // Bedazzle and Eternal Flame print it.
pub const OPPONENT_OR_PLANESWALKER: TargetSpec = target(opponent_or_planeswalker_filter);
pub const CREATURE_YOU_CONTROL: TargetSpec = target(creature_you_control_filter);

/// "Untapped creature you control" as a target (CR 115.1, 701.26): a creature on the battlefield its caster controls that is untapped when
/// the spell or ability is put on the stack and again as it resolves, a tapped creature no longer being a legal target (CR 608.2b). Energy
/// Tap and Coordinated Clobbering print it.
pub const UNTAPPED_CREATURE_YOU_CONTROL: TargetSpec = target(untapped_creature_you_control_filter);

/// "Target creature you own": a creature on the battlefield whose owner is the caster, whoever controls it (CR 108.3, 115.1).
/// The Eagles Are Coming! and Northampton Farm print it.
pub fn creature_you_own_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.obj(id).owner == asker.controller)
}

/// "Target creature you own": see `creature_you_own_filter`.
pub const CREATURE_YOU_OWN: TargetSpec = target(creature_you_own_filter);

/// "A creature is attacking alone if it's attacking but no other creatures are" (CR 506.5): attacking now, whether declared as an
/// attacker or put onto the battlefield attacking, and the only attacking creature.
pub fn attacking_alone(q: &dyn Query, id: ObjectId) -> bool {
    q.is_attacking(id) && q.state().attackers().len() == 1
}
fn creature_attacking_alone_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if attacking_alone(q, id))
}
/// "Target creature that's attacking alone" (CR 115.1, 506.5): judged as it is chosen and again as the ability resolves. Viper,
/// Cruel Conspirator prints it.
pub const CREATURE_ATTACKING_ALONE: TargetSpec = target(creature_attacking_alone_filter);
fn creature_you_control_attacking_alone_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_attacking_alone_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}
/// "Target creature you control that's attacking alone" (CR 115.1, 506.5). Crowd of True Believers prints it.
pub const CREATURE_YOU_CONTROL_ATTACKING_ALONE: TargetSpec = target(creature_you_control_attacking_alone_filter);
/// "Another target creature you control", "other target creature you control" (CR 115.1, 109.5): a creature on the battlefield
/// under your control other than the source. Dour Port Mage, Giver of Runes, Oliphaunt, Flock Impostor and the reconfigure
/// ability print it; a slot of up to one is `up_to_one(other_creature_you_control_filter)`.
pub fn other_creature_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_you_control_filter(q, asker, t) && t != Target::Object(asker.source)
}
pub const OTHER_CREATURE_YOU_CONTROL: TargetSpec = target(other_creature_you_control_filter);
/// "Another target creature you control with power 2 or less" (CR 115.1, 109.5, 208.1): another creature under your control, with
/// the power the layers give it now, so a counter or an effect moves a creature in and out of range. Eardrum Rattler and
/// Deserter's Disciple print it.
pub fn other_creature_you_control_with_power_two_or_less_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    other_creature_you_control_filter(q, asker, t) && creature_with_power_at_most::<2>(q, asker, t)
}
pub const OTHER_CREATURE_YOU_CONTROL_WITH_POWER_2_OR_LESS: TargetSpec = target(other_creature_you_control_with_power_two_or_less_filter);

/// "Creature or Vehicle" (CR 205.3g, 301.7): a permanent on the battlefield that is a creature, or a Vehicle whether or not
/// it is crewed into a creature right now. Bounce Off and Perilous Snare target one; Reckoner Shakedown chooses one.
pub fn creature_or_vehicle(q: &dyn Query, id: ObjectId) -> bool {
    on_battlefield(q, id) && is_creature_or_vehicle(&q.chars(id))
}

/// Whether these are the characteristics of a creature or a Vehicle (CR 205.3g, 301.7), wherever the object is: the creature type, or
/// the Vehicle subtype whether or not it is crewed into a creature. Bounce Off and Perilous Snare target a permanent that is one;
/// Back on Track and Carrion Cruiser take a card from a graveyard that is one.
pub fn is_creature_or_vehicle(c: &Chars) -> bool {
    c.is(CardType::Creature) || c.has_subtype(Subtype::Vehicle)
}

fn creature_or_vehicle_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if creature_or_vehicle(q, id))
}

fn creature_or_vehicle_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if creature_or_vehicle(q, id) && q.controller(id) == asker.controller)
}

fn other_creature_or_vehicle_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_or_vehicle_you_control_filter(q, asker, t) && t != Target::Object(asker.source)
}

/// "Target creature or Vehicle" (CR 115.1). Bounce Off prints it.
pub const CREATURE_OR_VEHICLE: TargetSpec = target(creature_or_vehicle_filter);
/// "Target creature or Vehicle you control" (CR 115.1, 109.5). Perilous Snare prints it.
pub const CREATURE_OR_VEHICLE_YOU_CONTROL: TargetSpec = target(creature_or_vehicle_you_control_filter);
/// "Another target creature or Vehicle you control" (CR 115.1, 109.5): a creature, or a Vehicle whether or not it is crewed
/// right now, under your control, other than the source. Fang Guardian prints it.
pub const OTHER_CREATURE_OR_VEHICLE_YOU_CONTROL: TargetSpec = target(other_creature_or_vehicle_you_control_filter);

fn creature_or_vehicle_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if creature_or_vehicle(q, id) && q.controller(id) != asker.controller)
}

/// "Target creature or Vehicle an opponent controls" (CR 115.1, 109.5). Howler's Heavy, Roadside Blowout and Spikeshell
/// Harrier print it.
pub const CREATURE_OR_VEHICLE_AN_OPPONENT_CONTROLS: TargetSpec = target(creature_or_vehicle_an_opponent_controls_filter);

/// "Creature or Spacecraft" (CR 205.3g), as Beyond the Quiet's "all creatures and Spacecraft" reads it too: a permanent
/// on the battlefield that is a creature, or a Spacecraft whether or not it is a creature right now (it is one only while
/// stationed).
pub fn creature_or_spacecraft(q: &dyn Query, id: ObjectId) -> bool {
    on_battlefield(q, id) && {
        let c = q.chars(id);
        c.is(CardType::Creature) || c.has_subtype(Subtype::Spacecraft)
    }
}

fn creature_or_spacecraft_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if creature_or_spacecraft(q, id))
}

/// "Target creature or Spacecraft" (CR 115.1). 70,000 Light-Years from Home, Gravkill and Embrace Oblivion print it.
pub const CREATURE_OR_SPACECRAFT: TargetSpec = target(creature_or_spacecraft_filter);
/// "Target creature you don't control" (CR 109.5): any other player's creature, a teammate's included. Winds of Abandon and
/// Bushwhack print it.
pub const CREATURE_YOU_DONT_CONTROL: TargetSpec = target(creature_you_dont_control_filter);
/// "Target player or planeswalker" (CR 115.1, 115.4): any target narrowed to players and planeswalkers. Boros Charm, Kyren
/// Negotiations and Quicksilver Dagger print it.
pub const PLAYER_OR_PLANESWALKER: TargetSpec = target(player_or_planeswalker_filter);
/// "Target creature or planeswalker" (CR 115.1). Unholy Heat and Baleful Mastery print it.
pub const CREATURE_OR_PLANESWALKER: TargetSpec = target(creature_or_planeswalker_filter);
pub const PLAYER: TargetSpec = target(player_filter);
pub const OPPONENT: TargetSpec = target(opponent_filter);

fn opponent_whose_turn_it_is_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Player(p) if p != asker.controller && p == q.state().turn.active)
}

/// "Target opponent whose turn it is" (CR 102.1, 115.1): only the opponent whose turn it is now, so in a two-player game
/// the opponent whenever the ability's controller is not the active player. Cmdr. Troi, Outgoing Empath prints it.
pub const OPPONENT_WHOSE_TURN_IT_IS: TargetSpec = target(opponent_whose_turn_it_is_filter);
pub const SPELL: TargetSpec = target(spell_filter);

fn spell_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Target spell you control" (CR 115.1, 109.5): a spell on the stack, of any kind, that the ability's controller controls.
/// Slick Imitator and Overloaded Mage-Ring (Invasion of Vryn's back face) print it.
pub const SPELL_YOU_CONTROL: TargetSpec = target(spell_you_control_filter);

/// "A spell or ability with a single target" (CR 115.1, 601.2c): exactly one target across every slot, as the item was
/// announced, counted with repeats - the same object chosen for two slots is two targets. An unchosen optional slot keeps its
/// position with None; it announces no target (CR 601.2c). Untimely Malfunction's target and Spinerock Tyrant's trigger ask it.
pub fn has_a_single_target(q: &dyn Query, item: &StackItem) -> bool {
    q.state().targets(item).iter().filter(|&&target| target != Target::None).take(2).count() == 1
}

fn spell_or_ability_with_a_single_target_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    let stack = q.state().stack();
    let single = |item: &StackItem| has_a_single_target(q, item);
    match t {
        Target::Object(id) => stack.iter().any(|i| i.kind == StackKind::Spell && i.object == id && single(i)),
        Target::Ability(serial) => stack.iter().any(|i| i.kind != StackKind::Spell && i.serial == serial && single(i)),
        _ => false,
    }
}

fn spell_or_ability_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    let stack = q.state().stack();
    match t {
        Target::Object(id) => stack.iter().any(|i| i.kind == StackKind::Spell && i.object == id),
        Target::Ability(serial) => stack.iter().any(|i| i.kind != StackKind::Spell && i.serial == serial),
        _ => false,
    }
}

/// "Target spell or ability" and "target spell, activated ability, or triggered ability" (CR 115.1): a spell or an ability on
/// the stack (a mana ability never is, CR 605.3b). Spellskite and Ertai Resurrected print it.
pub const SPELL_OR_ABILITY: TargetSpec = target(spell_or_ability_filter);

/// "Target activated or triggered ability" (CR 115.1): an ability on the stack, which a mana ability never is (CR 605.3b).
/// Stifle ("target") and Tishana's Tidebinder ("up to one target") print it.
pub fn activated_or_triggered_ability_filter(_: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Ability(_))
}

/// "Target activated or triggered ability you control from a [type] source" (CR 115.1, 113.3, 113.7a): an ability on the stack (a
/// mana ability never is, CR 605.3b) that the asker controls and whose source has one of the card types in `TYPES`, a bitset of
/// `CardType` positions (`TypeSet(..).0`), as the source last existed if it has left the battlefield. Echo, Perceptive Prodigy
/// (a creature source) and Scientist Supreme of A.I.M. (an artifact source) copy one.
pub fn your_ability_from_a_source_of_types<const TYPES: u16>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    let Target::Ability(serial) = t else { return false };
    q.state()
        .stack
        .iter()
        .any(|i| i.kind != StackKind::Spell && i.serial == serial && i.controller == asker.controller && q.chars(i.object).types.0 & TYPES != 0)
}
/// "Target activated ability from an artifact source" (CR 115.1, 113.3, 113.7a, 602.1): an activated ability on the stack (a mana
/// ability never is, CR 605.3b; a triggered ability is not activated) whose source is an artifact, as it last existed if it has
/// left the battlefield. Ayesha Tanaka and Brown Ouphe print it.
pub fn activated_ability_from_an_artifact_source(q: &dyn Query, _: &Asker, t: Target) -> bool {
    let Target::Ability(serial) = t else { return false };
    q.state().stack().iter().any(|i| i.serial == serial && i.kind == StackKind::Activated && q.types(i.object).has(CardType::Artifact))
}

pub const ACTIVATED_OR_TRIGGERED_ABILITY: TargetSpec = target(activated_or_triggered_ability_filter);

/// "Target activated or triggered ability you control" (CR 115.1): an ability on the stack (a mana ability never is, CR
/// 605.3b) that the asker controls. Gogo, Master of Mimicry, Lithoform Engine, Adric, Mathematical Genius and Peter Parker's
/// Camera copy one.
pub fn your_activated_or_triggered_ability_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    let Target::Ability(serial) = t else { return false };
    q.state().stack().iter().any(|i| i.kind != StackKind::Spell && i.serial == serial && i.controller == asker.controller)
}
pub const YOUR_ACTIVATED_OR_TRIGGERED_ABILITY: TargetSpec = target(your_activated_or_triggered_ability_filter);

/// "Target triggered ability you control" (CR 115.1, 113.3c): a triggered ability on the stack whose controller is the asker. An
/// activated ability is not one, nor is a spell, nor a triggered ability an opponent controls. Kirol, Attentive First-Year and
/// Strionic Resonator copy one.
pub fn your_triggered_ability_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    let Target::Ability(serial) = t else { return false };
    q.state().stack().iter().any(|i| i.kind == StackKind::Triggered && i.serial == serial && i.controller == asker.controller)
}
pub const YOUR_TRIGGERED_ABILITY: TargetSpec = target(your_triggered_ability_filter);

/// "Target spell or ability with a single target" (CR 115.1, 115.7a): exactly one target across every slot, counted with
/// repeats, as the item was announced; re-asked as the spell resolves (CR 608.2b). Untimely Malfunction and Bolt Bend print it.
pub const SPELL_OR_ABILITY_WITH_A_SINGLE_TARGET: TargetSpec = target(spell_or_ability_with_a_single_target_filter);
/// "Target spell with a single target" (CR 115.1, 115.7a): a spell, never an ability, with exactly one target as
/// `SPELL_OR_ABILITY_WITH_A_SINGLE_TARGET` counts them. Deflection and Reflecting Mirror print it.
pub const SPELL_WITH_A_SINGLE_TARGET: TargetSpec = target(spell_with_a_single_target_filter);

/// The filter of `SPELL_WITH_A_SINGLE_TARGET`, for a card that narrows it further (Hydroelectric Specimen: instant or sorcery).
pub fn spell_with_a_single_target_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(_)) && spell_or_ability_with_a_single_target_filter(q, asker, t)
}
/// "Target spell or permanent" (CR 115.1): Artificial Evolution and Venser, Shaper Savant print it.
pub const SPELL_OR_PERMANENT: TargetSpec = target(spell_or_permanent_filter);

/// "Target spell or creature" (CR 115.1): a spell on the stack, of any kind, or a creature on the battlefield. Fatehold Charm and
/// Swat Away print it.
pub const SPELL_OR_CREATURE: TargetSpec = target(spell_or_creature_filter);

fn spell_or_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) || creature_filter(q, asker, t)
}

fn spell_or_permanent_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) || permanent_filter(q, asker, t)
}

/// "Target spell or nonland permanent" (CR 115.1): a spell on the stack, of any kind, or a permanent on the battlefield that is not a
/// land. Sudden Setback prints it; Sink into Stupor narrows it to an opponent's (`spell_or_nonland_permanent_filter`).
pub const SPELL_OR_NONLAND_PERMANENT: TargetSpec = target(spell_or_nonland_permanent_filter);

/// The filter of `SPELL_OR_NONLAND_PERMANENT`, for a card that narrows it further.
pub fn spell_or_nonland_permanent_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) || nonland_permanent_filter(q, asker, t)
}

/// Whether a target is a card in a graveyard with one of these types.
pub fn card_in_graveyard(q: &dyn Query, t: Target, types: &[CardType]) -> bool {
    match t {
        Target::Object(id) => {
            let obj = q.obj(id);
            obj.zone.is(ZoneKind::Graveyard) && obj.became.is_none() && types.iter().any(|&ty| q.types(id).has(ty))
        }
        _ => false,
    }
}

fn instant_or_sorcery_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_graveyard(q, t, &[CardType::Instant, CardType::Sorcery])
        && matches!(t, Target::Object(id) if q.obj(id).zone == Zone::graveyard(asker.controller))
}

/// "Target instant or sorcery card in your graveyard" (CR 115.1). Snapcaster Mage and Flashback print it.
pub const INSTANT_OR_SORCERY_IN_YOUR_GRAVEYARD: TargetSpec =
    target(instant_or_sorcery_in_your_graveyard_filter);

fn exiled_card_with_flashback_you_own_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if {
        let obj = q.obj(id);
        obj.zone.is(ZoneKind::Exile) && obj.became.is_none() && obj.owner == asker.controller && crate::flashback::has_flashback(q, id)
    })
}

/// "Target exiled card with flashback you own" (CR 115.1, 702.34a): a card in exile that the controller owns, whoever exiled it,
/// that has flashback itself. Runic Repetition, Rootcoil Creeper and Sorceress's Schemes print it.
pub const EXILED_CARD_WITH_FLASHBACK_YOU_OWN: TargetSpec = target(exiled_card_with_flashback_you_own_filter);

fn artifact_or_enchantment_card_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_graveyard(q, t, &[CardType::Artifact, CardType::Enchantment])
        && matches!(t, Target::Object(id) if q.obj(id).zone == Zone::graveyard(asker.controller))
}

/// "Target artifact or enchantment card in your graveyard" (CR 115.1, 404.1): a card there is the types it has in a graveyard.
/// White Widow, Free Agent, Argivian Find, Cavalier of Dawn, Hanna, Ship's Navigator and Trusty Retriever print it.
pub const ARTIFACT_OR_ENCHANTMENT_CARD_IN_YOUR_GRAVEYARD: TargetSpec =
    target(artifact_or_enchantment_card_in_your_graveyard_filter);

fn noncreature_artifact_or_enchantment_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    match t {
        Target::Object(id) if q.is_on_battlefield(id) => {
            let c = q.chars(id);
            !c.is(CardType::Creature) && (c.is(CardType::Artifact) || c.is(CardType::Enchantment))
        }
        _ => false,
    }
}

/// "Target noncreature artifact or noncreature enchantment" (CR 115.1). Guerrilla Gorilla and Haywire Mite print it.
pub const NONCREATURE_ARTIFACT_OR_ENCHANTMENT: TargetSpec =
    target(noncreature_artifact_or_enchantment_filter);

fn noncreature_artifact_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    match t {
        Target::Object(id) if q.is_on_battlefield(id) => {
            let c = q.chars(id);
            c.is(CardType::Artifact) && !c.is(CardType::Creature)
        }
        _ => false,
    }
}

/// "Target noncreature artifact" (CR 115.1): an artifact on the battlefield that is not also a creature, as the layers have it.
/// Crush, Blinkmoth Well and HULK SMASH! print it.
pub const NONCREATURE_ARTIFACT: TargetSpec = target(noncreature_artifact_filter);

/// "... that player controls" in a slot of "for each opponent, up to one target [permanent] that player controls" (CR 601.2c, 115.1): a
/// permanent on the battlefield controlled by the opponent whose slot (`TargetSpec::EACH_OPPONENT`) is being chosen or checked, which
/// the core says through `Query::slot_opponent`. A slot's filter adds the kind of permanent. The Theorist, Jace Beleren's minus two and
/// Lich's Relic's reflexive destroy print it.
pub fn controlled_by_slot_opponent(q: &dyn Query, id: ObjectId) -> bool {
    permanent(q, id) && Some(q.controller(id)) == q.slot_opponent()
}

fn nonland_permanent_the_slots_opponent_controls(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if controlled_by_slot_opponent(q, id) && !q.types(id).has(CardType::Land))
}

/// "For each opponent, ... up to one target nonland permanent that player controls" (CR 601.2c, 115.1, 115.1d): a slot for each
/// opponent, in seat order, of a nonland permanent that opponent controls, none chosen allowed. A card words its own prompt
/// with `.labelled(..)`. Riptide Gearhulk and Omega, Heartless Evolution print it.
pub const UP_TO_ONE_NONLAND_PERMANENT_OF_EACH_OPPONENT: TargetSpec =
    target(nonland_permanent_the_slots_opponent_controls).between(0, TargetSpec::EACH_OPPONENT);

/// "With mana value X" in a target filter (CR 107.3a, 202.3): `id`'s mana value is the X announced for the spell or ability
/// whose target is judged (`Query::announced_x`): its own X, as it is announced, as it is judged again on resolution
/// (CR 608.2b) and as its targets change (CR 115.7), never another activation's of the same source (CR 107.3k). Before X
/// is announced, when it is only asked whether some announcement could have a legal target, anything is, since some X would
/// allow it; so the slot is chosen after X (`late_targets`, `targets_after_x`, CR 601.2b-c). An object with {X} in its
/// mana cost has X of 0 off the stack, which `Query::mana_value` gives. Repeal, Likeness Looter and The Mycosynth Gardens
/// print it.
pub fn mana_value_is_x(q: &dyn Query, id: ObjectId) -> bool {
    q.announced_x().is_none_or(|x| q.mana_value(id) == x)
}

/// "A spell that targets only a single [thing]" (CR 115.1, 601.2c): the spell's stack item (on the stack, or as it last was when
/// it has left it, CR 608.2h) and the one object that every target it was announced with is, however many times it is chosen. A
/// player or a second object among the targets, or no target at all, disqualifies it (`None`). The caller adds its own
/// conditions on the object and the spell (a creature, one you control, the one damaged). Leyline of Resonance, Imodane, the
/// Pyrohammer, Precursor Golem and the other "targets only a single ..." cards print it.
pub fn spell_targeting_only_one_object<'a>(q: &'a dyn Query, spell: ObjectId) -> Option<(&'a StackItem, ObjectId)> {
    let state = q.state();
    let item = state.stack.iter().find(|i| i.kind == StackKind::Spell && i.object == spell).or_else(|| state.left_stack(spell))?;
    let mut chosen = state.targets(item).iter();
    let first = chosen.next()?.object()?;
    if chosen.any(|t| t.object() != Some(first)) {
        return None;
    }
    Some((item, first))
}

/// The object a resolving item targeted in `slot`, if the target is still legal (CR 608.2b) and is an object (not a
/// player). Every effect that acts on "target [thing]" begins here rather than pairing `target_legal` with a pattern
/// match. Used by `destroy_target`, `exile_target` and by most of the cards that act on one target.
pub fn object(g: &dyn Game, item: &StackItem, slot: usize) -> Option<ObjectId> {
    if slot < item.target_count as usize && g.target_legal(item, slot) { g.state().target(item, slot).object() } else { None }
}

/// The player a resolving item targeted in `slot`, if the target is still legal (CR 608.2b) and is a player: `object`'s twin
/// for "target player". Used by `effects::target_player_draws`.
pub fn player(g: &dyn Game, item: &StackItem, slot: usize) -> Option<PlayerId> {
    if slot < item.target_count as usize && g.target_legal(item, slot) { g.state().target(item, slot).player() } else { None }
}

/// Every player target of the item that is still legal (CR 608.2b), in the order they were chosen: "any number of target
/// players each ..." resolves for the ones still legal. Riverchurn Monument and Tinybones Joins Up print it.
pub fn legal_players(g: &dyn Game, item: &StackItem) -> Vec<PlayerId> {
    (0..item.target_count as usize).filter_map(|slot| player(g, item, slot)).collect()
}

/// Every object target of the item that is still legal (CR 608.2b), in slot order. Fiery Confluence-style spells and
/// Echoing Truth-style "each target" effects read it.
pub fn legal_objects(g: &dyn Game, item: &StackItem) -> Vec<ObjectId> {
    (0..item.target_count as usize).filter_map(|slot| object(g, item, slot)).collect()
}

fn equipment_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if permanent(q, id) && q.chars(id).has_subtype(Subtype::Equipment))
}
/// "Target Equipment" (CR 115.1, 301.5), whoever controls it. Stolen Uniform, Rustspore Ram and Turn to Dust print it.
pub const EQUIPMENT: TargetSpec = target(equipment_filter);

fn equipment_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if permanent(q, id) && q.controller(id) == asker.controller && q.chars(id).has_subtype(Subtype::Equipment))
}
/// "Target Equipment you control" (CR 115.1, 301.5). Super-Soldier Serum, Raubahn and Thorin print it.
pub const EQUIPMENT_YOU_CONTROL: TargetSpec = target(equipment_you_control_filter);

fn vehicle_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if permanent(q, id) && q.controller(id) == asker.controller && q.chars(id).has_subtype(Subtype::Vehicle))
}
/// "Target Vehicle you control" (CR 115.1, 301.7): a permanent with the Vehicle subtype under the ability's controller. Guidelight
/// Matrix prints it, and Chandra, Spark Hunter as "up to one" (`.optional()`).
pub const VEHICLE_YOU_CONTROL: TargetSpec = target(vehicle_you_control_filter);

/// A permanent that is still the object it was on the battlefield (CR 400.7): the start of every battlefield filter.
pub fn permanent(q: &dyn Query, id: ObjectId) -> bool {
    on_battlefield(q, id)
}

/// "Enchanted" (CR 303.4b, 303.4e): an Aura is attached to the object, whoever controls the Aura.
/// Ramses Overdark's "target enchanted creature" reads it.
pub fn is_enchanted(q: &dyn Query, id: ObjectId) -> bool {
    q.state().battlefield().iter().any(|&a| q.state().obj(a).attached_to == Some(id) && q.chars(a).has_subtype(Subtype::Aura))
}

/// The objects a spell targeted as it was cast, in the order it chose them (CR 601.2c), wherever they are now: "those
/// permanents" of a trigger on the cast (Dack Fayden's emblem, "gain control of those permanents"; Storm, Windrider, "those
/// creatures gain flying") are what the spell targeted when the ability triggered. A later change of targets (CR 115.7) is
/// a separate event and changes none of them, and neither does the spell leaving the stack. Asked of the event history:
/// the cast's own `BecameTarget` records (`by` the spell, not an ability's) are those with the same `Record::cause` as its
/// `Cast` record: the player casting it. A change of targets happens while some spell or ability resolves, so its records
/// have another cause, whatever else was recorded in between (a limited trigger's `Triggered`, mana abilities). Each object
/// once, though it filled several slots (CR 115.3). A trigger on the cast is asked before those records are made, when the
/// spell is just as cast: its stack item's targets stand in. A spell is cast and resolves in one turn.
pub fn objects_targeted_as_cast(q: &dyn Query, spell: ObjectId) -> Vec<ObjectId> {
    let turn = q.history().this_turn();
    let Some(cast) = turn.iter().rposition(|r| matches!(r.event, Event::Cast(c) if c.spell == spell)) else {
        return Vec::new();
    };
    let mut objects = Vec::new();
    let mut recorded = false;
    for r in turn[cast + 1..].iter().take_while(|r| r.cause == turn[cast].cause) {
        if let Event::BecameTarget { target, by, ability: false, .. } = r.event
            && by == spell
        {
            recorded = true;
            if let Some(id) = target.object()
                && !objects.contains(&id)
            {
                objects.push(id);
            }
        }
    }
    if !recorded {
        // Not recorded yet: the cast is the event being answered.
        let state = q.state();
        if let Some(item) = state.stack.iter().find(|i| i.kind == StackKind::Spell && i.object == spell) {
            for id in state.targets(item).iter().filter_map(|t| t.object()) {
                if !objects.contains(&id) {
                    objects.push(id);
                }
            }
        }
    }
    objects
}

/// The permanents a spell targeted as it was cast (`objects_targeted_as_cast`) that are on the battlefield right now
/// (CR 110.1): what Dack Fayden's emblem gains control of.
pub fn permanents_targeted_as_cast(q: &dyn Query, spell: ObjectId) -> Vec<ObjectId> {
    objects_targeted_as_cast(q, spell).into_iter().filter(|&id| permanent(q, id)).collect()
}

/// Whether this spell currently targets a permanent `player` controls (CR 115.1, 608.2b).
/// Avoid Fate and Hindering Light check this both when cast and when their targets are rechecked.
pub fn spell_targets_permanent_controlled_by(q: &dyn Query, item: &StackItem, player: PlayerId) -> bool {
    q.state().targets(item).iter().any(|target| {
        target.object().is_some_and(|id| permanent(q, id) && q.controller(id) == player)
    })
}

/// "[This permanent]'s power" read by an ability of it: the power it has now, or the power it last had on the battlefield
/// once it is no longer there (CR 608.2h, 113.7a) - left it, or phased out, which treats it as though it doesn't exist
/// (CR 702.26b); zero for one with none. Read through `Query::chars`, the engine's one answer for all three. Ouroboroid's
/// "where X is Ouroboroid's power" and Loki Laufeyson's "less than or equal to Loki's power" read it.
pub fn power_or_last_known(q: &dyn Query, id: ObjectId) -> i32 {
    q.chars(id).power.unwrap_or(0)
}

fn nonartifact_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    (CREATURE.filter)(q, asker, t) && matches!(t, Target::Object(id) if !q.types(id).has(CardType::Artifact))
}

/// "Target nonartifact creature" (CR 115.1): Go for the Throat and Ashnod's Transmogrant.
pub const NONARTIFACT_CREATURE: TargetSpec = target(nonartifact_creature_filter);

fn artifact_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && q.types(id).has(CardType::Artifact))
}

fn creature_with_flying_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if has_flying_creature(q, id))
}

fn creature_without_flying_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.chars(id).has(Keyword::Flying))
}

/// "Target creature without flying" (CR 115.1, 702.9): flying as the layers give it when it is chosen and again as the ability or
/// spell resolves (CR 608.2b), so a creature that gains flying in response is no longer a legal target. High-Flying Ace, Twinmaw
/// Stormbrood (Charring Bite) and Flood print it.
pub const CREATURE_WITHOUT_FLYING: TargetSpec = target(creature_without_flying_filter);

fn creature_you_control_without_flying_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_you_control_filter(q, asker, t) && creature_without_flying_filter(q, asker, t)
}

/// "Target creature you control without flying" (CR 115.1, 702.9): flying as the layers give it when it is chosen and again as
/// the ability resolves (CR 608.2b). Pileated Provisioner and Salvation Swan print it.
pub const CREATURE_YOU_CONTROL_WITHOUT_FLYING: TargetSpec = target(creature_you_control_without_flying_filter);

fn nontoken_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.obj(id).token)
}

/// "Target nontoken creature" (CR 115.1, 111.1): a creature on the battlefield that is a card, not a token. Parting Gust and
/// Dance of Many print it.
pub const NONTOKEN_CREATURE: TargetSpec = target(nontoken_creature_filter);

fn attacking_creature_without_flying_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    attacking_creature_filter(q, asker, t) && creature_without_flying_filter(q, asker, t)
}

/// "Target attacking creature without flying" (CR 115.1, 506.4, 702.9). Oteclan Landmark (Oteclan Levitator) and Pit Trap print it.
pub const ATTACKING_CREATURE_WITHOUT_FLYING: TargetSpec = target(attacking_creature_without_flying_filter);

fn creature_without_flying_attacking_you_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_without_flying_filter(q, asker, t)
        && matches!(t, Target::Object(id) if q.state().attackers().iter().any(|a| a.id == id && a.target == Target::Player(asker.controller)))
}

/// "Target creature without flying that's attacking you" (CR 115.1, 506.3, 508.1b, 702.9): "attacking you" is attacking the
/// player, so a creature attacking a planeswalker or battle you control is not one. Ice Floe and Snow Fortress print it.
pub const CREATURE_WITHOUT_FLYING_ATTACKING_YOU: TargetSpec = target(creature_without_flying_attacking_you_filter);

/// "Target creature with flying" (CR 115.1, 702.9), read from its computed characteristics. Bow of Nylea, Pawpatch
/// Formation, Glorious Decay, Warg Tactics and Konstrari Charm print it.
pub const CREATURE_WITH_FLYING: TargetSpec = target(creature_with_flying_filter);

/// The filter of `ARTIFACT_ENCHANTMENT_OR_CREATURE_WITH_FLYING`, for a slot that is "up to one" of them.
pub fn artifact_enchantment_or_creature_with_flying_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    artifact_or_enchantment_filter(q, asker, t) || creature_with_flying_filter(q, asker, t)
}
/// "Target artifact, enchantment, or creature with flying" (CR 115.1, 702.9): flying as the layers give it now. Vivien Reid,
/// Mutant Chain Reaction (up to one) and Shattered Wings print it.
pub const ARTIFACT_ENCHANTMENT_OR_CREATURE_WITH_FLYING: TargetSpec = target(artifact_enchantment_or_creature_with_flying_filter);

/// "Target creature or enchantment" (CR 115.1): the filter itself, for a card that adds to it ("an opponent controls").
/// Shredder's Technique prints it as it is and Feed the Swarm adds the opponent.
pub fn creature_or_enchantment(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && {
        let c = q.chars(id);
        c.is(CardType::Creature) || c.is(CardType::Enchantment)
    })
}

fn artifact_or_enchantment_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && {
        let c = q.chars(id);
        c.is(CardType::Artifact) || c.is(CardType::Enchantment)
    })
}

fn artifact_or_enchantment_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    artifact_or_enchantment_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

/// "A token you control" as an object filter (a cost's "sacrifice a token", CR 701.21): a token its controller controls,
/// whatever it is. Fountainport sacrifices one.
pub fn token_you_control(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.obj(id).token && q.controller(id) == asker.controller
}

fn token_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && token_you_control(q, asker, id))
}

/// "Target token you control" (CR 115.1). Esika's Chariot prints it.
pub const TOKEN_YOU_CONTROL: TargetSpec = target(token_you_control_filter);

fn artifact_token_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    token_you_control_filter(q, asker, t) && matches!(t, Target::Object(id) if q.types(id).has(CardType::Artifact))
}

/// "Target artifact token you control" (CR 115.1, 111.1): a token on the battlefield its controller controls that is an artifact
/// as the layers make it now. The Mechanist, Aerial Artisan and Worldwalker Helm print it.
pub const ARTIFACT_TOKEN_YOU_CONTROL: TargetSpec = target(artifact_token_you_control_filter);

fn permanent_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id))
}

/// "Target permanent you control" (CR 115.1, 110.2): a permanent on the battlefield that the ability's or spell's controller
/// controls, judged again as it resolves (CR 608.2b), so one whose control changed in response is no longer a legal target.
pub fn permanent_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Up to one other target permanent you control" (CR 115.1, 109.1, 109.5): a permanent on the battlefield under your control other
/// than the source, a land, an artifact or a creature among them. Mirkwood Nurturer and Exosuit Savior print it as
/// `up_to_one(other_permanent_you_control_filter)`.
pub fn other_permanent_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    permanent_you_control_filter(q, asker, t) && t != Target::Object(asker.source)
}

fn nonland_permanent_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && !q.types(id).has(CardType::Land))
}

/// "Target nonland, nontoken permanent" as a filter (CR 115.1, 111.1): a permanent on the battlefield that is not a land and
/// is a card, not a token. A card that narrows it further ("another") or asks for it as "up to one" calls it. Justice, Vance
/// Astrovik and Wiccan, Rising Magician print it.
pub fn nonland_nontoken_permanent_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.obj(id).token)
}

/// "Target nonland permanent you control" as a filter (CR 115.1), for a card that narrows it further or asks for it
/// as "up to one". Displacer Kitten and Nurturing Pixie print it.
pub fn nonland_permanent_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Other target nonland permanent" as a filter (CR 115.1): a nonland permanent that is not the source of the ability, for a
/// slot of "up to one" or "up to two". Aang's Iceberg, Phelia, Exuberant Shepherd and Marang River Regent print it.
pub fn other_nonland_permanent_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_filter(q, asker, t) && t != Target::Object(asker.source)
}

/// "Another target nonland permanent you control", "other target nonland permanent you control" (CR 115.1, 109.5): a nonland
/// permanent on the battlefield under your control other than the source, for a slot of "up to one", "any number" or "up to
/// two". Appa, Loyal Sky Bison, Appa, Steadfast Guardian, Elrond, Moon-Reader and The Mind Stone print it.
pub fn other_nonland_permanent_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_you_control_filter(q, asker, t) && t != Target::Object(asker.source)
}

fn nonland_permanent_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

/// "Target nonland permanent an opponent controls with mana value `N` or less" (CR 115.1, 202.3: X on the battlefield is 0).
/// Portable Hole and Seam Rip (2) and Thundering Broodwagon (4) print it.
pub fn nonland_permanent_an_opponent_controls_with_mana_value_at_most<const N: u32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_an_opponent_controls_filter(q, asker, t) && matches!(t, Target::Object(id) if q.mana_value(id) <= N)
}

fn creature_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

fn land_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && q.types(id).has(CardType::Land))
}

/// "Target creature or land" (CR 115.1, 205.2): a permanent on the battlefield that is a creature or a land as the layers have
/// it now (a land that is a creature too is both). Quake, Agent of S.H.I.E.L.D., Fissure, Lava Flow, Wrecking Ball, Minion of
/// Leshrac and Civic Gardener print it.
pub fn creature_or_land_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && { let c = q.chars(id); c.is(CardType::Creature) || c.is(CardType::Land) })
}
pub const CREATURE_OR_LAND: TargetSpec = target(creature_or_land_filter);

/// The filter of `NONBASIC_LAND`, for a card that narrows it further.
pub fn nonbasic_land_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    land_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.chars(id).supertypes.basic)
}

fn nonbasic_land_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonbasic_land_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

fn land_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    land_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

fn card_in_a_graveyard_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if { let o = q.obj(id); o.zone.is(ZoneKind::Graveyard) && o.became.is_none() })
}

fn creature_spell_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) && matches!(t, Target::Object(id) if q.types(id).has(CardType::Creature))
}

/// "Target creature spell" (CR 115.1, 111.1): a spell on the stack with the card type creature, whatever else it is (an
/// artifact creature, an enchantment creature). Essence Scatter prints it; Stern Scolding's "creature spell with power or
/// toughness 2 or less" starts from it.
pub const CREATURE_SPELL: TargetSpec = target(creature_spell_filter);

fn artifact_or_creature_spell_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) && matches!(t, Target::Object(id) if q.types(id).has(CardType::Artifact) || q.types(id).has(CardType::Creature))
}

/// "Target artifact or creature spell" (CR 115.1a): a spell on the stack with the card type artifact, creature, or both (an artifact
/// creature is one spell, not two). Spectral Interference and Voracious Greatshark print it.
pub const ARTIFACT_OR_CREATURE_SPELL: TargetSpec = target(artifact_or_creature_spell_filter);

fn noncreature_spell_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.types(id).has(CardType::Creature))
}

fn artifact_or_creature_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && q.controller(id) == asker.controller && {
        let c = q.chars(id);
        c.is(CardType::Artifact) || c.is(CardType::Creature)
    })
}

/// "Target artifact" (CR 115.1). Abrade and Embereth Shieldbreaker print it.
pub const ARTIFACT: TargetSpec = target(artifact_filter);

fn other_artifact_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    artifact_filter(q, asker, t) && t != Target::Object(asker.source)
}

/// "Another target artifact" (CR 115.1, 109.5): an artifact on the battlefield other than the source of the ability, whoever
/// controls it. Aetherjacket and Manifold Key print it.
pub const OTHER_ARTIFACT: TargetSpec = target(other_artifact_filter);

fn artifact_creature_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && q.types(id).has(CardType::Artifact) && q.types(id).has(CardType::Creature))
}

/// "Target artifact creature" (CR 115.1): on the battlefield, an artifact and a creature, whoever controls it. Argivian
/// Blacksmith and the modular trigger (Arcbound Wanderer) print it.
pub const ARTIFACT_CREATURE: TargetSpec = target(artifact_creature_filter);

fn artifact_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    artifact_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

fn artifact_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    artifact_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Target artifact you control" (CR 115.1). Does Machines and Donatello, Mutant Mechanic print it.
pub const ARTIFACT_YOU_CONTROL: TargetSpec = target(artifact_you_control_filter);

/// "Target artifact an opponent controls" (CR 115.1). Burn, Burn, Tree and Fern, Fall of the First Civilization, Hyperion
/// Blacksmith, Sawblade Slinger and Shrapnel Slinger print it.
pub const ARTIFACT_AN_OPPONENT_CONTROLS: TargetSpec = target(artifact_an_opponent_controls_filter);

fn enchantment_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && q.types(id).has(CardType::Enchantment))
}

/// "Target enchantment" (CR 115.1). Requisition Raid, Heritage Reclamation, Pawpatch Formation and Insidious Fungus print it.
pub const ENCHANTMENT: TargetSpec = target(enchantment_filter);

fn planeswalker_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && q.types(id).has(CardType::Planeswalker))
}

/// "Target planeswalker" (CR 115.1): a planeswalker on the battlefield, whoever controls it. Casualties of War and Urgent
/// Necropsy print it.
pub const PLANESWALKER: TargetSpec = target(planeswalker_filter);
/// "Target artifact or creature you control" (CR 115.1, 205.2a). Concerted Care, Oko, Thief of Crowns (the permanent it exchanges),
/// Ozolith, the Shattered Spire and Three Steps Ahead print it.
pub const ARTIFACT_OR_CREATURE_YOU_CONTROL: TargetSpec = target(artifact_or_creature_you_control_filter);
fn another_artifact_or_creature_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    t != Target::Object(asker.source) && artifact_or_creature_you_control_filter(q, asker, t)
}
/// "Another target creature or artifact you control" (CR 115.1, 109.5): `ARTIFACT_OR_CREATURE_YOU_CONTROL` other than the source.
/// Abuelo, Ancestral Echo, Miles O'Brien, Transporter Ops and Saheeli, the Sun's Brilliance print it.
pub const ANOTHER_ARTIFACT_OR_CREATURE_YOU_CONTROL: TargetSpec = target(another_artifact_or_creature_you_control_filter);
/// "Target artifact or creature": a permanent that is either (CR 115.1). Oko, Thief of Crowns, Tezzeret, Cruel Captain, Touch
/// the Spirit Realm, Iceberg Titan and Lodestone Needle print it.
pub const ARTIFACT_OR_CREATURE: TargetSpec = target(artifact_or_creature_filter);
fn artifact_or_creature_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    artifact_or_creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

/// "Target artifact or creature an opponent controls" (CR 115.1). Dusk Rose Reliquary, Mechanozoa, Ice Flan, Annex Sentry and
/// Berg Strider print it.
pub const ARTIFACT_OR_CREATURE_AN_OPPONENT_CONTROLS: TargetSpec = target(artifact_or_creature_an_opponent_controls_filter);
/// The filter of `ARTIFACT_OR_CREATURE`, for a slot that is "up to one" of them.
pub fn artifact_or_creature_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && {
        let c = q.chars(id);
        c.is(CardType::Artifact) || c.is(CardType::Creature)
    })
}
/// "Target nontoken artifact or creature" as a filter (CR 115.1, 111.1): a permanent that is an artifact or a creature and is a
/// card, not a token, for a slot that is "up to one" of them. The Mighty Thor, Jane Foster and The Measure of a Man print it.
pub fn nontoken_artifact_or_creature_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    artifact_or_creature_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.obj(id).token)
}
/// "Target artifact or enchantment". Disenchant and Cathar Commando print it.
pub const ARTIFACT_OR_ENCHANTMENT: TargetSpec = target(artifact_or_enchantment_filter);

fn other_artifact_or_enchantment_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    t != Target::Object(asker.source) && artifact_or_enchantment_filter(q, asker, t)
}

/// "Up to one other target artifact or enchantment" (CR 115.1, 601.2c): the slot may be left unchosen, and the source
/// itself is not one of them. Balance of Terror's first chapter and Return to Dust's second slot print it.
pub const UP_TO_ONE_OTHER_ARTIFACT_OR_ENCHANTMENT: TargetSpec = up_to_one(other_artifact_or_enchantment_filter);
/// "Target artifact, creature, or enchantment": a permanent that is any of them (CR 115.1). March of Otherworldly Light (with
/// a mana value limit of its own) and Teferi, Time Raveler (up to one) print it.
pub fn artifact_creature_or_enchantment_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id) && {
        let c = q.chars(id);
        c.is(CardType::Artifact) || c.is(CardType::Creature) || c.is(CardType::Enchantment)
    })
}
/// "Target artifact, creature, or enchantment an opponent controls" as a filter (CR 115.1, 109.5): a permanent that is any of them
/// and is controlled by a player other than the ability's controller, for a slot that is "up to one" or carries a further limit.
/// Earth Kingdom Jailer (with a mana value of at least 3) and Trapped in the Screen print it.
pub fn artifact_creature_or_enchantment_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    artifact_creature_or_enchantment_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}
/// "Target artifact, creature, or enchantment an opponent controls" (CR 115.1).
pub const ARTIFACT_CREATURE_OR_ENCHANTMENT_AN_OPPONENT_CONTROLS: TargetSpec = target(artifact_creature_or_enchantment_an_opponent_controls_filter);
/// "Target permanent". Alpha Deathclaw and Argentum Armor print it.
pub const PERMANENT: TargetSpec = target(permanent_filter);
fn other_permanent_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    t != Target::Object(asker.source) && permanent_filter(q, asker, t)
}

/// "Another target permanent" (CR 115.1, 109.5): any permanent except the source itself.
/// Flickerwisp, Formidable Speaker and D'Vana Tendi, Optimistic Ensign print it.
pub const OTHER_PERMANENT: TargetSpec = target(other_permanent_filter);

/// "Target permanent you control". Harmless Offering and Deceiver Exarch print it.
pub const PERMANENT_YOU_CONTROL: TargetSpec = target(permanent_you_control_filter);

fn another_permanent_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    t != Target::Object(asker.source) && permanent_you_control_filter(q, asker, t)
}

/// "Another target permanent you control" (CR 115.1, 109.5): a permanent its controller controls, other than the source itself.
/// Rescue Girl, First Responder, North Pole Patrol and Stiltzkin, Moogle Merchant print it.
pub const ANOTHER_PERMANENT_YOU_CONTROL: TargetSpec = target(another_permanent_you_control_filter);

/// "Up to one other target permanent you control" (CR 115.1, 601.2c): the slot may be left unchosen. Balance of Terror's
/// second and third chapters print it.
pub const UP_TO_ONE_ANOTHER_PERMANENT_YOU_CONTROL: TargetSpec = up_to_one(another_permanent_you_control_filter);

/// "Target nonland permanent". Banishing Knack and Boomerang Basics print it.
pub const NONLAND_PERMANENT: TargetSpec = target(nonland_permanent_filter);

/// "Target nonland permanent with mana value `N` or less" (CR 115.1, 202.3: X in a mana cost is 0 on the battlefield), whoever
/// controls it. Abrupt Decay (3), Vraska, Golgari Queen (3) and Witherbloom Charm (2) print it.
pub fn nonland_permanent_with_mana_value_at_most<const N: u32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if q.mana_value(id) <= N)
}

/// "Target spell with mana value `N` or less" (CR 115.1, 202.3): a spell on the stack, its mana value asked of the spell as it
/// is (an {X} counts as the value chosen for it, CR 202.3e; a face-down spell is 0, CR 708.2), as it is cast and again as it
/// resolves (CR 608.2b). Change the Equation (2) and Spell Queller (4) print it.
pub fn spell_with_mana_value_at_most<const N: u32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) && matches!(t, Target::Object(id) if q.mana_value(id) <= N)
}

/// "Target creature with mana value `N` or less" (CR 115.1, 202.3: X in a mana cost is 0 on the battlefield), whoever
/// controls it. Requiting Hex (2) and Claim the Firstborn (3) print it.
pub fn creature_with_mana_value_at_most<const N: u32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.mana_value(id) <= N)
}

/// "Target creature with mana value `N` or greater" (CR 115.1, 202.3: X in a mana cost is 0 on the battlefield), whoever
/// controls it. Epic Downfall and Pyrrhic Strike (3) print it.
pub fn creature_with_mana_value_at_least<const N: u32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if q.mana_value(id) >= N)
}

/// "Target artifact, enchantment, or creature with power `N` or greater" (CR 115.1): the power condition belongs to the
/// creature alone, so an artifact or enchantment of any size (an artifact creature too) is a legal target. Exorcise and Make
/// Your Move print it (4).
pub fn artifact_enchantment_or_creature_with_power_at_least<const N: i32>(q: &dyn Query, _: &Asker, t: Target) -> bool {
    let Target::Object(id) = t else { return false };
    if !permanent(q, id) {
        return false;
    }
    let c = q.chars(id);
    c.is(CardType::Artifact) || c.is(CardType::Enchantment) || (c.is(CardType::Creature) && c.power.is_some_and(|p| p >= N))
}

/// "Target artifact, enchantment, or creature with power 4 or greater". Exorcise and Make Your Move print it.
pub const ARTIFACT_ENCHANTMENT_OR_CREATURE_WITH_POWER_4_OR_GREATER: TargetSpec =
    target(artifact_enchantment_or_creature_with_power_at_least::<4>);

/// "Target noncreature, nonland permanent" (CR 115.1): a permanent that is neither, so no creature that is also a land.
/// Archive Arbiter and Witherbloom Command (with a mana value limit) print it.
pub fn noncreature_nonland_permanent(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.types(id).has(CardType::Creature))
}

/// "Target noncreature, nonland permanent with mana value `N` or less" (CR 115.1, 202.3: X in a mana cost is 0 on the
/// battlefield), whoever controls it. Witherbloom Command (2) and Molten Collapse (1) print it.
pub fn noncreature_nonland_permanent_with_mana_value_at_most<const N: u32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    noncreature_nonland_permanent(q, asker, t) && matches!(t, Target::Object(id) if q.mana_value(id) <= N)
}

/// "Target permanent with mana value `N` or greater" (CR 115.1, 202.3: X in a mana cost is 0 on the battlefield, a copy has
/// its copiable mana value, a face-down permanent 0): any permanent, land or not, whoever controls it. Despark (4) and
/// Kin-Tree Severance (3) print it.
pub fn permanent_with_mana_value_at_least<const N: u32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if q.mana_value(id) >= N)
}

/// "Target artifact or enchantment an opponent controls". Cathartic Parting, Witch Enchanter, Wistfulness and Scrapshooter print it.
pub const ARTIFACT_OR_ENCHANTMENT_AN_OPPONENT_CONTROLS: TargetSpec = target(artifact_or_enchantment_an_opponent_controls_filter);
fn permanent_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

/// "Target permanent an opponent controls" (CR 115.1). Assassin's Trophy and the emblem of Teferi, Hero of Dominaria print it.
pub const PERMANENT_AN_OPPONENT_CONTROLS: TargetSpec = target(permanent_an_opponent_controls_filter);
/// "Target nonland permanent an opponent controls". Conclave Tribunal and Sheltered by Ghosts print it.
pub const NONLAND_PERMANENT_AN_OPPONENT_CONTROLS: TargetSpec =
    target(nonland_permanent_an_opponent_controls_filter);
/// "Target nonland permanent you don't control" (CR 115.1, 109.5): any other player's nonland permanent. Cyclonic Rift,
/// Gust of Wind, Ugin's Binding and Buried in the Garden print it.
pub const NONLAND_PERMANENT_YOU_DONT_CONTROL: TargetSpec = target(nonland_permanent_you_dont_control_filter);
fn nonland_permanent_you_dont_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}
/// "Target nonland permanent an opponent controls with mana value 2 or less" (CR 115.1, 202.3: X on the battlefield is
/// 0). Portable Hole and Seam Rip print it.
pub const NONLAND_PERMANENT_AN_OPPONENT_CONTROLS_WITH_MANA_VALUE_2_OR_LESS: TargetSpec =
    target(nonland_permanent_an_opponent_controls_with_mana_value_at_most::<2>);
fn creature_or_planeswalker_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_or_planeswalker_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

/// "Target creature or planeswalker an opponent controls" (CR 115.1), worded "you don't control" by Hard-Hitting Question. A
/// creature or a planeswalker under any other player's control. Compel Brutality and Hard-Hitting Question print it.
pub const CREATURE_OR_PLANESWALKER_AN_OPPONENT_CONTROLS: TargetSpec = target(creature_or_planeswalker_an_opponent_controls_filter);
/// "Target creature an opponent controls". Palace Jailer and Mawloc print it.
pub const CREATURE_AN_OPPONENT_CONTROLS: TargetSpec = target(creature_an_opponent_controls_filter);

/// "Target creature an opponent controls with mana value `N` or less" (CR 115.1, 202.3: X in a mana cost is 0 on the battlefield, a
/// copy has its copiable mana value, a face-down permanent 0): its mana value as it is chosen and again as the ability resolves
/// (CR 608.2b). Glass Casket, Kobayashi Maru Scenario's Hail mode and Unwind History (3) print it.
pub fn creature_an_opponent_controls_with_mana_value_at_most<const N: u32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_an_opponent_controls_filter(q, asker, t) && matches!(t, Target::Object(id) if q.mana_value(id) <= N)
}
/// "Target creature an opponent controls with mana value 3 or less". Glass Casket, Kobayashi Maru Scenario and Unwind History print it.
pub const CREATURE_AN_OPPONENT_CONTROLS_WITH_MANA_VALUE_3_OR_LESS: TargetSpec =
    target(creature_an_opponent_controls_with_mana_value_at_most::<3>);

/// "Target creature an opponent controls with power `N` or less" (CR 115.1, 208.1): its power as the layers make it, as it is
/// chosen and again as the ability resolves. A creature with no power cannot be a creature.
pub fn creature_an_opponent_controls_with_power_at_most<const N: i32>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_an_opponent_controls_filter(q, asker, t) && matches!(t, Target::Object(id) if q.chars(id).power.is_some_and(|power| power <= N))
}
/// "Target creature an opponent controls with power 3 or less". Elektra, Daughter of the Hand and Oko, Thief of Crowns print it.
pub const CREATURE_AN_OPPONENT_CONTROLS_WITH_POWER_3_OR_LESS: TargetSpec = target(creature_an_opponent_controls_with_power_at_most::<3>);

fn creature_that_dealt_damage_this_turn_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if crate::history::dealt_damage_this_turn(q.history(), id))
}
/// "Target creature that dealt damage this turn" (CR 115.1, 120.2): judged as it is chosen and again as the ability resolves.
/// Avenging Arrow and Executioner's Swing print it.
pub const CREATURE_THAT_DEALT_DAMAGE_THIS_TURN: TargetSpec = target(creature_that_dealt_damage_this_turn_filter);
fn creature_that_was_dealt_damage_this_turn_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_filter(q, asker, t) && matches!(t, Target::Object(id) if crate::history::was_dealt_damage_this_turn(q.history(), id))
}
/// "Target creature that was dealt damage this turn" (CR 115.1, 120.2): judged as it is chosen and again as the ability resolves.
/// Qutrub Forayer, Fatal Blow and Final-Sting Faerie print it.
pub const CREATURE_THAT_WAS_DEALT_DAMAGE_THIS_TURN: TargetSpec = target(creature_that_was_dealt_damage_this_turn_filter);
fn creature_an_opponent_controls_that_dealt_damage_this_turn_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_that_dealt_damage_this_turn_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}
/// "Target creature an opponent controls that was dealt damage this turn" (CR 115.1, 120.2): judged as it is chosen and again as the
/// ability resolves (CR 608.2b). Unsparing Boltcaster and Downwind Ambusher print it.
pub const CREATURE_AN_OPPONENT_CONTROLS_THAT_WAS_DEALT_DAMAGE_THIS_TURN: TargetSpec =
    target(creature_an_opponent_controls_that_was_dealt_damage_this_turn_filter);
fn creature_an_opponent_controls_that_was_dealt_damage_this_turn_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_that_was_dealt_damage_this_turn_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}
/// "Target creature an opponent controls that dealt damage this turn" (CR 115.1, 120.2). Red Guardian, Super-Soldier prints it.
pub const CREATURE_AN_OPPONENT_CONTROLS_THAT_DEALT_DAMAGE_THIS_TURN: TargetSpec =
    target(creature_an_opponent_controls_that_dealt_damage_this_turn_filter);
/// "Target land". Candelabra of Tawnos and Strip Mine print it.
pub const LAND: TargetSpec = target(land_filter);
fn snow_land_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    land_filter(q, asker, t) && matches!(t, Target::Object(id) if q.chars(id).supertypes.snow)
}
/// "Target snow land" (CR 115.1, 205.4g). Avalanche, Balduvian Conjurer, Arcum's Weathervane, Balduvian Frostwaker
/// and Sculptor of Winter print it.
pub const SNOW_LAND: TargetSpec = target(snow_land_filter);
/// "Target nonbasic land" (CR 115.1, 205.4a). Wasteland prints it.
pub const NONBASIC_LAND: TargetSpec = target(nonbasic_land_filter);
/// "Target nonbasic land an opponent controls" (CR 115.1, 205.4a). Demolition Field and Magmatic Hellkite print it.
pub const NONBASIC_LAND_AN_OPPONENT_CONTROLS: TargetSpec = target(nonbasic_land_an_opponent_controls_filter);
/// "Target land you control". Earthbend (Badgermole Cub) and Sea Drake print it.
pub const LAND_YOU_CONTROL: TargetSpec = target(land_you_control_filter);

/// "Target noncreature land you control" (CR 115.1, 205.2): a land on the battlefield under the ability's controller's control that is not
/// a creature as the layers made it, judged as the ability is put on the stack and again as it resolves (CR 608.2b). Nissa, Who Shakes the World
/// and Tendril of the Mycotyrant print it.
pub fn noncreature_land_you_control(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    land_you_control_filter(q, asker, t) && matches!(t, Target::Object(id) if !q.types(id).has(CardType::Creature))
}

fn basic_land_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    land_you_control_filter(q, asker, t) && matches!(t, Target::Object(id) if q.chars(id).supertypes.basic)
}
/// "Enchant basic land you control" (CR 303.4, 205.4a): a land under the Aura's controller's control with the basic supertype,
/// judged as the Aura is cast and again as it resolves (CR 608.2b). Dimensional Exile and Ossification print it.
pub const BASIC_LAND_YOU_CONTROL: TargetSpec = target(basic_land_you_control_filter);

/// "Target [creature type] you control" (CR 115.1, 109.5, 205.3m): a permanent on the battlefield under the ability's controller's
/// control that has the creature type `SUBTYPE` (`lands::sub`) as the layers made it, a changeling included. The type is read
/// through the words of the text of the card that asks (CR 612.2). Ashling's Command (Elemental), Bejeweled Warg (Wolf), Dwarven
/// Mattock and Iron Hills (Dwarf), Elvenking's Halls (Elf) and Lake-town (Human) print it.
pub fn permanent_of_subtype_you_control<const SUBTYPE: u16>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id)
        && q.controller(id) == asker.controller
        && q.chars(id).has_subtype(crate::lands::word(q, asker.source, SUBTYPE)))
}

/// "Another target [creature type] you control" (CR 115.1, 109.5, 205.3m): `permanent_of_subtype_you_control` other than the source
/// itself. Dropkick Bomber (Goblin), Earth Kingdom Protectors (Ally) and Tributary Vaulter (Merfolk) print it.
pub fn another_permanent_of_subtype_you_control<const SUBTYPE: u16>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    t != Target::Object(asker.source) && permanent_of_subtype_you_control::<SUBTYPE>(q, asker, t)
}

/// "Target [creature type] creature you control" (CR 115.1, 109.5, 205.3m): `permanent_of_subtype_you_control` that is also a
/// creature. Equip [creature type] (CR 702.6a) targets one: Wizard's Staff (Equip Wizard) and Thinking Cap (Equip Detective).
pub fn creature_of_subtype_you_control<const SUBTYPE: u16>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    permanent_of_subtype_you_control::<SUBTYPE>(q, asker, t) && matches!(t, Target::Object(id) if q.types(id).has(CardType::Creature))
}

/// "Target attacking [creature type] you control" (CR 115.1, 506.4, 109.5, 205.3m): `creature_of_subtype_you_control` that is
/// attacking when it is chosen. The type is read through the words of the text of the card that asks (CR 612.2). Boggart Prankster
/// (Goblin) and Totentanz, Swarm Piper (Rat) print it.
pub fn attacking_creature_of_subtype_you_control<const SUBTYPE: u16>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_of_subtype_you_control::<SUBTYPE>(q, asker, t) && matches!(t, Target::Object(id) if q.is_attacking(id))
}

/// "Target [type], [type], or [type]" (CR 115.1, 205.3): a permanent on the battlefield, any controller's, with at least one of
/// the creature types `subtypes` as the layers made it. Each type is read through the words of the text of the object that asks
/// (CR 612.2). Phoenix Down (Skeleton, Spirit, Zombie) and Animal Sanctuary (Bird, Cat, Dog, Goat, Ox, Snake) print it.
pub fn permanent_of_any_subtype(q: &dyn Query, asker: &Asker, t: Target, subtypes: &[Subtype]) -> bool {
    let words = q.words(asker.source);
    matches!(t, Target::Object(id) if on_battlefield(q, id)
        && subtypes.iter().any(|&s| q.chars(id).has_subtype(words.subtype(s))))
}

fn mount_or_vehicle_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    permanent_of_any_subtype(q, asker, t, &[Subtype::Mount, Subtype::Vehicle])
}

/// "Target Mount or Vehicle" (CR 115.1, 205.3m, 301.7): a permanent of either type on the battlefield, any controller's, whether or not
/// it is a creature right now. Lagorin, Soul of Alacria ("each of up to two") and Daring Mechanic print it.
pub const MOUNT_OR_VEHICLE: TargetSpec = target(mount_or_vehicle_filter);

fn wall_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    permanent_of_any_subtype(q, asker, t, &[Subtype::Wall])
}

/// "Target Wall" and "Enchant Wall" (CR 115.1, 205.3m, 303.4a): a permanent on the battlefield, any controller's, with the
/// creature type Wall as the layers made it, read through the words of the text of the object that asks (CR 612.2). Ali Baba,
/// Dwarven Demolition Team, Goblin Digging Team, Tunnel, Word of Blasting and Glyph of Reincarnation target it; Animate Wall
/// enchants it.
pub const WALL: TargetSpec = target(wall_filter);

/// "Target card from your graveyard" (CR 115.1): any card in the graveyard of the ability's controller, still the card that
/// was there (CR 400.7). Eternal Witness, Emeritus of Abundance, Bala Ged Recovery, Cathartic Parting, Tamiyo, Collector of Tales
/// and Quintorius Kand ("any number of target cards from your graveyard") print it.
pub fn any_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[])
}

/// "Target card from your graveyard": see `any_card_in_your_graveyard`.
pub const CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(any_card_in_your_graveyard);

fn creature_or_land_card_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[CardType::Creature, CardType::Land])
}

/// "Target creature or land card from your graveyard" (CR 115.1, 205.2a): a creature card or a land card in the asker's own
/// graveyard. Awaken the Honored Dead's reflexive ability and Garenbrig Growth print it.
pub const CREATURE_OR_LAND_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(creature_or_land_card_in_your_graveyard_filter);

fn creature_card_in_a_graveyard_filter(q: &dyn Query, _: &Asker, t: Target) -> bool {
    card_in_graveyard(q, t, &[CardType::Creature])
}

/// "Target creature card from a graveyard" (CR 115.1): a creature card in any player's graveyard. Reanimate, Necromancy, From
/// the Catacombs, Portal to Phyrexia and Virtue of Persistence print it.
pub const CREATURE_CARD_IN_A_GRAVEYARD: TargetSpec = target(creature_card_in_a_graveyard_filter);

fn creature_card_exiled_with_this_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if q.types(id).has(CardType::Creature) && q.exiled_with(q.linked_to(asker)).contains(&id))
}

/// "Target creature card exiled with [this]" (CR 115.1, 607.2a, 607.2b): a creature card in exile that the ability linked
/// to this one exiled, from this object as it is now (CR 400.7). The Darkness Crystal and Dino DNA print it.
pub const CREATURE_CARD_EXILED_WITH_THIS: TargetSpec = target(creature_card_exiled_with_this_filter);

fn creature_put_onto_the_battlefield_with_this(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    (CREATURE.filter)(q, asker, t) && matches!(t, Target::Object(id) if q.obj(id).entered_with == Some(asker.source))
}

/// "Enchant creature put onto the battlefield with [this]" (CR 303.4a, 704.5m): legal exactly for the creature that entered
/// with this permanent as its Aura (`Game::put_onto_battlefield_with_aura`). The enchant ability Animate Dead gains and the
/// one Necromancy becomes an Aura with (`CardDef::becomes_aura_enchant`).
pub const CREATURE_PUT_ONTO_THE_BATTLEFIELD_WITH_THIS: TargetSpec = target(creature_put_onto_the_battlefield_with_this);

/// The second slot of "up to two target cards from a single graveyard" (CR 115.1, 601.2c): a card of the graveyard the
/// first slot's card is in, and not that card itself. When the first slot chose nothing, any card in any graveyard: one
/// target is a legal choice of "up to two", and the two slots together allow exactly the choices of zero, one or two
/// cards that all lie in one graveyard. Cease // Desist and Unlicensed Hearse print it.
pub fn another_card_in_the_same_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    let Target::Object(id) = t else { return false };
    if !card_in_a_graveyard_filter(q, asker, t) {
        return false;
    }
    match q.chosen_targets().first() {
        Some(&Target::Object(first)) => first != id && q.obj(first).zone == q.obj(id).zone,
        _ => true,
    }
}

/// The second slot of "up to two target cards from a single graveyard": see `another_card_in_the_same_graveyard`.
pub const ANOTHER_CARD_IN_THE_SAME_GRAVEYARD: TargetSpec = target(another_card_in_the_same_graveyard);

/// The two slots of "up to two target cards from a single graveyard" (CR 115.1, 601.2c) as an ability's or mode's whole
/// target list: zero, one or two cards that all lie in one graveyard. Unlicensed Hearse and Qutrub Forayer print it (Cease //
/// Desist adds a third slot of its own).
pub const UP_TO_TWO_CARDS_FROM_A_SINGLE_GRAVEYARD: &[TargetSpec] = &[
    CARD_IN_A_GRAVEYARD.optional().labelled("First card to exile (up to two, from a single graveyard)"),
    ANOTHER_CARD_IN_THE_SAME_GRAVEYARD.optional().labelled("Second card to exile, from the same graveyard"),
];

/// "Target card from a graveyard". Emperor of Bones, Ghost Vacuum, Keen-Eyed Curator and Lion Sash print it.
pub const CARD_IN_A_GRAVEYARD: TargetSpec = target(card_in_a_graveyard_filter);
/// "Target card from an opponent's graveyard" (CR 115.1, 404.1): a card in the graveyard of a player other than the ability's
/// controller, still that card (CR 400.7). Gollum, the Abandoned and Lord Skitter, Sewer King ("up to one") print it.
pub fn card_in_an_opponents_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if {
        let o = q.obj(id);
        o.zone.is(ZoneKind::Graveyard) && o.zone.player != asker.controller && o.became.is_none()
    })
}

/// "Target card from an opponent's graveyard": see `card_in_an_opponents_graveyard`.
pub const CARD_IN_AN_OPPONENTS_GRAVEYARD: TargetSpec = target(card_in_an_opponents_graveyard);

/// "Target card from defending player's graveyard" (CR 115.1, 508.5): any card in the graveyard of the defending player of
/// the ability's source - the player it attacks, or, once it has left combat, the one it was attacking
/// (`Query::defending_player`) - still that card (CR 400.7). Hive of the Eye Tyrant and Graven Abomination print it.
pub fn card_in_defending_players_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if {
        let o = q.obj(id);
        o.zone.is(ZoneKind::Graveyard) && o.became.is_none() && q.defending_player(asker.source) == Some(o.zone.player)
    })
}

/// "Target card from defending player's graveyard": see `card_in_defending_players_graveyard`.
pub const CARD_IN_DEFENDING_PLAYERS_GRAVEYARD: TargetSpec = target(card_in_defending_players_graveyard);

/// The filter of `INSTANT_OR_SORCERY_SPELL`, for a card that narrows it further (Hydroelectric Specimen: with a single target).
pub fn instant_or_sorcery_spell_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    spell_filter(q, asker, t) && matches!(t, Target::Object(id) if { let c = q.chars(id); c.is(CardType::Instant) || c.is(CardType::Sorcery) })
}

fn instant_or_sorcery_spell_an_opponent_controls_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    instant_or_sorcery_spell_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) != asker.controller)
}

fn instant_or_sorcery_spell_you_control_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    instant_or_sorcery_spell_filter(q, asker, t) && matches!(t, Target::Object(id) if q.controller(id) == asker.controller)
}

/// "Target instant or sorcery spell" (CR 115.1, 304.1, 307.1): a spell on the stack, not a permanent spell, with the card
/// type instant or sorcery. Test of Talents prints it.
pub const INSTANT_OR_SORCERY_SPELL: TargetSpec = target(instant_or_sorcery_spell_filter);

/// "Target instant or sorcery spell an opponent controls" (CR 115.1, 109.5). Venser, Fervent Forger prints it.
pub const INSTANT_OR_SORCERY_SPELL_AN_OPPONENT_CONTROLS: TargetSpec = target(instant_or_sorcery_spell_an_opponent_controls_filter);

/// "Target instant or sorcery spell you control" (CR 115.1, 109.5). Lutri, the Spellchaser prints it.
pub const INSTANT_OR_SORCERY_SPELL_YOU_CONTROL: TargetSpec = target(instant_or_sorcery_spell_you_control_filter);

/// "Target noncreature spell". Spell Pierce, Stubborn Denial, Negate and Dovin's Veto print it.
pub const NONCREATURE_SPELL: TargetSpec = target(noncreature_spell_filter);

/// "Target [color A] or [color B] spell" (CR 115.1, 105.2): a spell on the stack that is either color, or both. The color
/// words are those of the targeting spell's own text (CR 612), so a text-changing effect on it changes them; `A` and `B`
/// are `Color`s as `u8`. Flashfreeze (red or green) and Precise Redaction (white or black) print it.
fn spell_of_either_color_filter<const A: u8, const B: u8>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    let words = q.words(asker.source);
    spell_filter(q, asker, t)
        && matches!(t, Target::Object(id) if {
            let colors = q.chars(id).colors;
            colors.has(words.color(Color::ALL[A as usize])) || colors.has(words.color(Color::ALL[B as usize]))
        })
}

/// "Target [color A] or [color B] spell": see `spell_of_either_color_filter`. Used as
/// `targets::spell_of_either_color::<{ Color::Red as u8 }, { Color::Green as u8 }>()`.
pub const fn spell_of_either_color<const A: u8, const B: u8>() -> TargetSpec {
    target(spell_of_either_color_filter::<A, B>)
}

/// "... that player controls" of "Whenever this creature deals combat damage to a player, ... target [permanent] that player
/// controls" (CR 603.3d): the permanent is on the battlefield under the control of the player the trigger's event is about (its
/// subject), the one the damage was dealt to - read from the trigger, so it holds whether or not the source is still in combat.
/// A target filter reads it beside the permanent's own type. Leatherhead, Swamp Stalker (artifact or enchantment), Dokuchi
/// Silencer (creature or planeswalker), Dreadmaw's Ire (artifact) and Questing Beast (planeswalker) print it.
pub fn controlled_by_that_player(q: &dyn Query, id: ObjectId) -> bool {
    matches!(q.event_subject(), Target::Player(p) if on_battlefield(q, id) && q.controller(id) == p)
}

/// "Target artifact or enchantment that player controls" of "Whenever ... deal combat damage to a player, ..." (CR 603.3d): an
/// artifact or enchantment under the control of the trigger's subject (`controlled_by_that_player`). Leatherhead, Swamp
/// Stalker and Feline Sovereign print it; a slot of up to one is `up_to_one(artifact_or_enchantment_that_player_controls)`.
pub fn artifact_or_enchantment_that_player_controls(q: &dyn Query, _: &Asker, t: Target) -> bool {
    let Target::Object(id) = t else { return false };
    if !controlled_by_that_player(q, id) {
        return false;
    }
    let c = q.chars(id);
    c.is(CardType::Artifact) || c.is(CardType::Enchantment)
}

/// "Target creature or planeswalker that's [color A] or [color B]" (CR 115.1, 105.2): a creature or planeswalker that is
/// either color, or both. The color words are those of the targeting spell's own text (CR 612); `A` and `B` are `Color`s as
/// `u8`. Devout Decree (black or red), Refute Destiny (green or blue), Terminal Criticism (blue or red) and, worded
/// "target black or green creature or planeswalker", Essence Burn print it.
fn creature_or_planeswalker_of_either_color_filter<const A: u8, const B: u8>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    if !(CREATURE_OR_PLANESWALKER.filter)(q, asker, t) {
        return false;
    }
    let Target::Object(id) = t else { return false };
    let words = q.words(asker.source);
    let colors = q.chars(id).colors;
    colors.has(words.color(Color::ALL[A as usize])) || colors.has(words.color(Color::ALL[B as usize]))
}

/// "Target creature or planeswalker that's [color A] or [color B]": see `creature_or_planeswalker_of_either_color_filter`.
/// Used as `targets::creature_or_planeswalker_of_either_color::<{ Color::Black as u8 }, { Color::Red as u8 }>()`.
pub const fn creature_or_planeswalker_of_either_color<const A: u8, const B: u8>() -> TargetSpec {
    target(creature_or_planeswalker_of_either_color_filter::<A, B>)
}

/// "Target [color] permanent" (CR 115.1, 105.2): a permanent on the battlefield that is that color, alone or among others. The
/// color word is that of the targeting spell's own text (CR 612); `C` is a `Color` as `u8`. Active Volcano and Red Elemental
/// Blast (blue) print it.
fn permanent_of_color_filter<const C: u8>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if on_battlefield(q, id)
        && q.chars(id).colors.has(q.words(asker.source).color(Color::ALL[C as usize])))
}

/// "Target [color] permanent": see `permanent_of_color_filter`. Used as `targets::permanent_of_color::<{ Color::Blue as u8 }>()`.
pub const fn permanent_of_color<const C: u8>() -> TargetSpec {
    target(permanent_of_color_filter::<C>)
}

/// "Target [color] creature" (CR 115.1, 105.2): a creature of that color, alone or among others. The color word is that of
/// the targeting spell's own text (CR 612); `C` is a `Color` as `u8`. Dark Betrayal prints it; Deathmark and Rending Volley
/// print two colors, built on it.
fn creature_of_color_filter<const C: u8>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    if !(CREATURE.filter)(q, asker, t) {
        return false;
    }
    let Target::Object(id) = t else { return false };
    q.chars(id).colors.has(q.words(asker.source).color(Color::ALL[C as usize]))
}

/// "Target [color] creature": see `creature_of_color_filter`. Used as
/// `targets::creature_of_color::<{ Color::Black as u8 }>()`.
pub const fn creature_of_color<const C: u8>() -> TargetSpec {
    target(creature_of_color_filter::<C>)
}

/// "Target [color A] or [color B] creature" (CR 115.1, 105.2): a creature that is either color, or both (two
/// `creature_of_color_filter`s). Deathmark (green or white) and Rending Volley (white or blue) print it.
fn creature_of_either_color_filter<const A: u8, const B: u8>(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_of_color_filter::<A>(q, asker, t) || creature_of_color_filter::<B>(q, asker, t)
}

/// "Target [color A] or [color B] creature": see `creature_of_either_color_filter`. Used as
/// `targets::creature_of_either_color::<{ Color::Green as u8 }, { Color::White as u8 }>()`.
pub const fn creature_of_either_color<const A: u8, const B: u8>() -> TargetSpec {
    target(creature_of_either_color_filter::<A, B>)
}

/// "This spell costs {N} less to cast if it targets a [color] [creature / spell]" (CR 601.2c, 601.2f): judged once the target is
/// announced, as the total cost is determined; generic mana only (CR 118.7a). The color word is that of the casting spell's own
/// text (CR 612); `C` is a `Color` as `u8` (a value past the five colors does not compile). It checks the target's color only: its
/// object type (creature, spell) comes from the card's own target spec. The target's color is its color as it is then (on the stack, for a spell). Mystical
/// Dispute (a blue spell) and Knockout Blow (a red creature) print it.
pub fn less_if_it_targets_color<const N: u8, const C: u8>(q: &dyn Query, source: ObjectId, _: PlayerId, _: Costed, targets: &[Target]) -> CostDelta {
    const { assert!(C < 5) };
    let color = q.words(source).color(Color::ALL[C as usize]);
    if targets.iter().filter_map(|t| t.object()).any(|object| q.chars(object).colors.has(color)) {
        CostDelta::less(N as u32)
    } else {
        CostDelta::NONE
    }
}

/// Whether a target is a card of one of these types in the asker's own graveyard ("target creature card in your
/// graveyard", CR 115.1). Eternal Witness takes any card (`types` empty); Recurring Nightmare and Metamorphosis Fanatic
/// take a creature card.
pub fn card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target, types: &[CardType]) -> bool {
    match t {
        Target::Object(id) => {
            let obj = q.obj(id);
            obj.zone == Zone::graveyard(asker.controller)
                && !obj.card_copy // A copy of a card is not a card (CR 108.2).
                && !obj.token // A token is not a card, even before state-based actions remove it (CR 111.6).
                && obj.became.is_none()
                && (types.is_empty() || types.iter().any(|&ty| q.types(id).has(ty)))
        }
        _ => false,
    }
}

/// "Another target [type] card from your graveyard" (CR 115.1, 109.5, 603.3a): `card_in_your_graveyard` ("your" is the controller
/// of the ability) other than the source and every card the source became when it left the battlefield (CR 400.7e): a merged
/// permanent becomes each of its component cards, and an effect that finds them finds all of them (CR 731.3c). Myr Retriever,
/// Junk Diver and Workshop Assistant print it with artifact cards, Cavalier of Thorns with any card, Morcant's Loyalist with
/// Elf cards, Jackdaw Savior with creature cards and Eden, Seat of the Sanctum with permanent cards.
pub fn another_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target, types: &[CardType]) -> bool {
    card_in_your_graveyard(q, asker, t, types)
        && t != Target::Object(asker.source)
        && matches!(t, Target::Object(id) if !q.found_all_after_move(asker.source).contains(&id))
}

/// "Another target artifact card from your graveyard" (CR 115.1, 400.7e, 731.3c): Myr Retriever, Junk Diver and Workshop Assistant
/// print it.
pub const ANOTHER_ARTIFACT_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(another_artifact_card_in_your_graveyard);

fn another_artifact_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    another_card_in_your_graveyard(q, asker, t, &[CardType::Artifact])
}

/// "Target artifact card from your graveyard" (CR 115.1, 404.1): Argivian Archaeologist,
/// Call Damage Control, Daretti, Scrap Savant, Does Machines, Emry and Brilliance Unleashed use the same restriction.
fn artifact_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[CardType::Artifact])
}

pub const ARTIFACT_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(artifact_card_in_your_graveyard);

fn enchantment_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[CardType::Enchantment])
}

/// "Target enchantment card from your graveyard" (CR 115.1, 404.1): Call Damage Control, Yuna, Hope of Spira and Skull of Orm print it.
pub const ENCHANTMENT_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(enchantment_card_in_your_graveyard);

fn creature_or_enchantment_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[CardType::Creature, CardType::Enchantment])
}

/// "Target creature or enchantment card from your graveyard" (CR 115.1, 404.1): a card there is the types it has in a graveyard.
/// Rescue Skiff and Neva, Stalked by Nightmares print it.
pub const CREATURE_OR_ENCHANTMENT_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(creature_or_enchantment_card_in_your_graveyard);

/// "Noncreature, nonland card from your graveyard" (CR 115.1, 404.1): a card there is the types it has in a graveyard. Used as
/// `target(..)` or `up_to_one(..)`; Monastery Messenger and Practiced Scrollsmith print it.
pub fn noncreature_nonland_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[]) && matches!(t, Target::Object(id) if !q.types(id).has(CardType::Creature) && !q.types(id).has(CardType::Land))
}

fn creature_card_in_your_graveyard_with_mana_value_x_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[CardType::Creature]) && matches!(t, Target::Object(id) if mana_value_is_x(q, id))
}

/// "Target creature card in your graveyard with mana value X" (CR 107.3a, 202.3, 115.1): the slot of an ability with {X} in
/// its cost, `.targets_after_x()` (CR 601.2b-c), judged again on resolution with its own announced X (`mana_value_is_x`). Likeness
/// Looter and Lazav, the Multifarious print it.
pub const CREATURE_CARD_IN_YOUR_GRAVEYARD_WITH_MANA_VALUE_X: TargetSpec = target(creature_card_in_your_graveyard_with_mana_value_x_filter);

/// `card_in_your_graveyard` with "mana value N or less" (CR 202.3, `Query::mana_value`; X is 0 in a graveyard,
/// CR 202.3e). Unearth, Carnage, Crimson Chaos, Sevinne's Reclamation and Helping Hand print it.
pub fn card_in_your_graveyard_with_mana_value_at_most(q: &dyn Query, asker: &Asker, t: Target, types: &[CardType], max: u32) -> bool {
    card_in_your_graveyard(q, asker, t, types) && matches!(t, Target::Object(id) if q.mana_value(id) <= max)
}

/// "Target creature card with mana value less than or equal to this creature's power from your graveyard" (CR 115.1, 202.3, 113.7a):
/// the power of the creature whose ability this is, as it is now or as it last was on the battlefield once it has left
/// (`power_or_last_known`). A power below 0 allows no card: no mana value is less than 0. Alesha, Who Laughs at Fate and
/// Fiendish Panda print it.
pub fn creature_card_in_your_graveyard_up_to_source_power(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    u32::try_from(power_or_last_known(q, asker.source)).is_ok_and(|power| card_in_your_graveyard_with_mana_value_at_most(q, asker, t, &[CardType::Creature], power))
}

/// "Target creature or [subtype] card from your graveyard" (CR 115.1, 205.3g): a card in the asker's own graveyard that is a creature card or has this
/// subtype. Seedship Broodtender prints it with Spacecraft, Broodheart Engine with Vehicle.
pub fn creature_card_or_subtype_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target, subtype: Subtype) -> bool {
    card_in_your_graveyard(q, asker, t, &[]) && matches!(t, Target::Object(id) if q.types(id).has(CardType::Creature) || q.chars(id).has_subtype(subtype))
}

/// "Target [subtype] card from your graveyard" (CR 115.1, 205.3): a card in the asker's own graveyard with any of these subtypes,
/// read through the words of the asker's own text (CR 612.2). One Last Job prints "Mount or Vehicle" and "Aura or Equipment",
/// Magnetic Snuffler "Equipment".
pub fn subtype_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target, subtypes: &[Subtype]) -> bool {
    let words = q.words(asker.source);
    card_in_your_graveyard(q, asker, t, &[])
        && matches!(t, Target::Object(id) if subtypes.iter().any(|&s| q.chars(id).has_subtype(words.subtype(s))))
}

fn creature_card_with_mana_value_3_or_less_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard_with_mana_value_at_most(q, asker, t, &[CardType::Creature], 3)
}

/// "Target creature card with mana value 3 or less from your graveyard". Unearth, Helping Hand, Carnage, Crimson Chaos,
/// Call a Surprise Witness and Leonardo's Technique print it.
pub const CREATURE_CARD_WITH_MANA_VALUE_3_OR_LESS_IN_YOUR_GRAVEYARD: TargetSpec = target(creature_card_with_mana_value_3_or_less_in_your_graveyard_filter);

fn creature_card_with_mana_value_2_or_less_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard_with_mana_value_at_most(q, asker, t, &[CardType::Creature], 2)
}

/// "Target creature card with mana value 2 or less from your graveyard" (CR 115.1, 202.3). Extraction Specialist, Driver of
/// the Dead, Timely Hordemate, Ojutai's Command and Silverquill Command print it.
pub const CREATURE_CARD_WITH_MANA_VALUE_2_OR_LESS_IN_YOUR_GRAVEYARD: TargetSpec = target(creature_card_with_mana_value_2_or_less_in_your_graveyard_filter);

fn instant_or_sorcery_card_with_mana_value_3_or_less_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard_with_mana_value_at_most(q, asker, t, &[CardType::Instant, CardType::Sorcery], 3)
}

/// "Target instant or sorcery card with mana value 3 or less from your graveyard" (CR 115.1, 202.3). Chandra, Acolyte of Flame,
/// Goblin Dark-Dwellers and Seifer Almasy print it.
pub const INSTANT_OR_SORCERY_CARD_WITH_MANA_VALUE_3_OR_LESS_IN_YOUR_GRAVEYARD: TargetSpec =
    target(instant_or_sorcery_card_with_mana_value_3_or_less_in_your_graveyard_filter);

/// The card types of a permanent card (CR 110.4a): those that can exist on the battlefield.
pub const PERMANENT_CARD_TYPES: [CardType; 6] =
    [CardType::Artifact, CardType::Battle, CardType::Creature, CardType::Enchantment, CardType::Land, CardType::Planeswalker];

/// Whether these are the characteristics of a permanent card (CR 110.4a). Malevolent Rumble, Moonshadow, Lion Sash,
/// Faith's Reward and The Aesir Escape Valhalla ask it.
pub fn is_permanent_card(c: &Chars) -> bool {
    PERMANENT_CARD_TYPES.iter().any(|&t| c.is(t))
}

/// Whether the object has no abilities (CR 113.1, 113.3): "a creature card with no abilities" (Fang-Druid Summoner, Rise from
/// the Wreck). A keyword, a static, replacement or characteristic-defining ability are abilities as much as activated and
/// triggered ones, and only the activated and triggered ones are in `Chars::abilities`, so the card's rules text is read too:
/// it prints none if its Oracle text is empty (flavor text is not rules text), unless it lost all
/// abilities (CR 613.1f), and then the printed ones are gone. What it has been given where it is counts: an ability, a keyword,
/// protection, "hexproof from", toxic, riot or an attack requirement - and a way to cast it a permanent gives it there (CR
/// 113.6, 604.1: escape from Underworld Breach, `Query::has_granted_way`), which a spell cast that way has too (CR 400.7g).
/// What turns a face-down spell or permanent face up is a special action the rules give (CR 116.2b), no ability of it (CR 708.2).
pub fn has_no_abilities(q: &dyn Query, id: ObjectId) -> bool {
    let chars = q.chars(id);
    (q.card(chars.card).text.is_empty() || q.lost_all_abilities(id))
        && chars.abilities().all(|a| q.card_table().turns_face_up(a))
        && chars.keywords == Keywords::NONE
        && !chars.has_protection()
        && chars.hexproof_from.0 == 0
        && chars.toxic == 0
        && chars.riot == 0
        && chars.must_attack == 0
        && !q.has_granted_way(id)
}

/// How many permanent cards (CR 110.4a) are in a player's graveyard, each judged as it is there: an artifact, battle, creature,
/// enchantment, land or planeswalker card; never a token. Diamond Weapon and Gran Pulse Ochu count them.
pub fn permanent_cards_in_graveyard(q: &dyn Query, player: PlayerId) -> usize {
    q.graveyard_of(player).iter().filter(|&&id| is_permanent_card(&q.chars(id))).count()
}

/// "If there are N or more permanent cards in your graveyard" (descend N, CR 207.2c; CR 110.4a) as an ability's condition: asked
/// of the ability's controller as it triggers or is offered, and again as a trigger resolves (CR 603.4). Council of Echoes (descend
/// 4) and Neo Exdeath's end step (six) print it.
pub fn you_have_permanent_cards_in_graveyard<const N: usize>(q: &dyn Query, asker: &Asker) -> bool {
    permanent_cards_in_graveyard(q, asker.controller) >= N
}

/// Whether these are the characteristics of a nonland permanent card (CR 110.4a): an artifact land is a land. Six,
/// Guardian Scalelord and Loamcrafter Faun ask it.
pub fn is_nonland_permanent_card(c: &Chars) -> bool {
    !c.is(CardType::Land) && is_permanent_card(c)
}

/// "Target permanent card in your graveyard" (CR 115.1, 110.4a). Shifting Woodland prints it; Night Nurse asks it of a
/// card put there this turn.
pub fn permanent_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &PERMANENT_CARD_TYPES)
}

/// "Target permanent card in your graveyard". Shifting Woodland prints it.
pub const PERMANENT_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(permanent_card_in_your_graveyard);

/// "A permanent card in your graveyard with mana value `max` or less" (CR 115.1, 202.3): a quality of the target alone, so
/// it is judged again as the spell or ability resolves (CR 608.2b), and a card in a graveyard with {X} in its cost has X of
/// 0 (CR 202.3e), which `Query::mana_value` reads. The mana-value-bounded selection Sun Titan prints; one bound of several
/// cards, `card_in_your_graveyard_with_mana_value_at_most` being its shared body.
pub fn permanent_card_in_your_graveyard_with_mana_value_at_most(q: &dyn Query, asker: &Asker, t: Target, max: u32) -> bool {
    card_in_your_graveyard_with_mana_value_at_most(q, asker, t, &PERMANENT_CARD_TYPES, max)
}

fn permanent_card_in_your_graveyard_with_mana_value_three_or_less(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    permanent_card_in_your_graveyard_with_mana_value_at_most(q, asker, t, 3)
}

/// "Target permanent card with mana value 3 or less from your graveyard" (CR 115.1, 202.3). Sun Titan prints it.
pub const PERMANENT_CARD_IN_YOUR_GRAVEYARD_WITH_MANA_VALUE_3_OR_LESS: TargetSpec =
    target(permanent_card_in_your_graveyard_with_mana_value_three_or_less);

/// "Target noncreature, nonland permanent card from your graveyard" (CR 115.1, 110.4a): an artifact, battle, enchantment or
/// planeswalker card there, as it is there. Builder's Talent and Astelli Reclaimer (with a mana value limit) print it.
pub fn noncreature_nonland_permanent_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    nonland_permanent_card_in_your_graveyard(q, asker, t) && matches!(t, Target::Object(id) if !q.types(id).has(CardType::Creature))
}

/// "Target nonland permanent card from your graveyard" (CR 115.1, 110.4a). Loamcrafter Faun prints it; Guardian
/// Scalelord asks it of a card with mana value up to its power.
pub fn nonland_permanent_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if card_in_your_graveyard(q, asker, t, &[]) && is_nonland_permanent_card(&q.chars(id)))
}

/// "Target nonland permanent card from your graveyard". Loamcrafter Faun prints it.
pub const NONLAND_PERMANENT_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(nonland_permanent_card_in_your_graveyard);

/// "Target nonland permanent card with mana value 2 or less from your graveyard" (CR 115.1, 202.3): a land card is not one, and X in
/// a graveyard is 0 (CR 202.3e). Wayspeaker Bodyguard (to your hand) and Sun-Blessed Healer (to the battlefield) print it.
pub fn nonland_permanent_card_with_mana_value_2_or_less_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if nonland_permanent_card_in_your_graveyard(q, asker, t) && q.mana_value(id) <= 2)
}

/// "Target nonland permanent card with mana value 2 or less from your graveyard". Wayspeaker Bodyguard and Sun-Blessed Healer print it.
pub const NONLAND_PERMANENT_CARD_WITH_MANA_VALUE_2_OR_LESS_IN_YOUR_GRAVEYARD: TargetSpec =
    target(nonland_permanent_card_with_mana_value_2_or_less_in_your_graveyard);

/// "Target nonland permanent card with mana value 3 or less from your graveyard" (CR 115.1, 202.3): a land card, an
/// Enchantment Land like Urza's Saga among them, is not one, and X in a graveyard is 0 (CR 202.3e). Zoraline, Cosmos Caller
/// and Primary Research print it.
pub fn nonland_permanent_card_with_mana_value_3_or_less_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    matches!(t, Target::Object(id) if nonland_permanent_card_in_your_graveyard(q, asker, t) && q.mana_value(id) <= 3)
}

/// "Target nonland permanent card with mana value 3 or less from your graveyard". Zoraline, Cosmos Caller and Primary Research
/// print it.
pub const NONLAND_PERMANENT_CARD_WITH_MANA_VALUE_3_OR_LESS_IN_YOUR_GRAVEYARD: TargetSpec =
    target(nonland_permanent_card_with_mana_value_3_or_less_in_your_graveyard);

/// "Target permanent card with mana value 3 or less from your graveyard" (CR 115.1, 202.3, 110.4a): a land card is one, and X in
/// a graveyard is 0 (CR 202.3e). Sevinne's Reclamation and Squall, SeeD Mercenary print it.
pub fn permanent_card_with_mana_value_3_or_less_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard_with_mana_value_at_most(q, asker, t, &PERMANENT_CARD_TYPES, 3)
}

/// "Target permanent card with mana value 3 or less from your graveyard". Sevinne's Reclamation and Squall, SeeD Mercenary print it.
pub const PERMANENT_CARD_WITH_MANA_VALUE_3_OR_LESS_IN_YOUR_GRAVEYARD: TargetSpec =
    target(permanent_card_with_mana_value_3_or_less_in_your_graveyard);

/// "Target land card from your graveyard" (CR 115.1, 400.7). Titania, Protector of Argoth, Wrenn and Six (up to one) and
/// Carnivorous Cultivator print it.
pub fn land_card_in_your_graveyard(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[CardType::Land])
}

/// "Target land card from your graveyard": see `land_card_in_your_graveyard`.
pub const LAND_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(land_card_in_your_graveyard);

fn creature_card_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    card_in_your_graveyard(q, asker, t, &[CardType::Creature])
}

/// "Target creature card in your graveyard". Recurring Nightmare and Metamorphosis Fanatic print it.
pub const CREATURE_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(creature_card_in_your_graveyard_filter);

fn another_creature_card_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    another_card_in_your_graveyard(q, asker, t, &[CardType::Creature])
}

/// "Another target creature card from your graveyard" (CR 115.1, 601.2c): a creature card in your graveyard other than the
/// source, which is still there as an ability it activates from the graveyard chooses its targets (exiling it is a cost, paid
/// after the targets are chosen, CR 601.2h). Theoretical Necromancer and Bonebind Orator print it.
pub const ANOTHER_CREATURE_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(another_creature_card_in_your_graveyard_filter);

fn zombie_creature_card_in_your_graveyard_filter(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    creature_card_in_your_graveyard_filter(q, asker, t)
        && matches!(t, Target::Object(id) if q.chars(id).has_subtype(q.words(asker.source).subtype(Subtype::Zombie)))
}

/// "Target Zombie creature card from your graveyard" (CR 115.1, 205.3m): a creature card in your graveyard that is a Zombie, the
/// type read through the words of the source's own text (CR 612.2). Deadly Plot and Zul Ashur, Lich Lord print it.
pub const ZOMBIE_CREATURE_CARD_IN_YOUR_GRAVEYARD: TargetSpec = target(zombie_creature_card_in_your_graveyard_filter);

/// "Target creature card from that player's graveyard": a creature card in the graveyard of the player the trigger is about (its
/// subject: the player combat damage was dealt to). Fire Lord Sozin's targets and Shark Shredder's one.
pub fn creature_card_in_that_players_graveyard(q: &dyn Query, _: &Asker, t: Target) -> bool {
    match (t, q.event_subject()) {
        (Target::Object(id), Target::Player(p)) => card_in_graveyard(q, t, &[CardType::Creature]) && q.obj(id).zone == Zone::graveyard(p),
        _ => false,
    }
}

/// "Up to one target creature card from that player's graveyard": see `creature_card_in_that_players_graveyard`.
pub const UP_TO_ONE_CREATURE_CARD_IN_THAT_PLAYERS_GRAVEYARD: TargetSpec = target(creature_card_in_that_players_graveyard).optional();

/// "A nontoken artifact" (CR 111.1): an artifact permanent that is a card, not a token. Thopter Foundry sacrifices one as a
/// cost (`filters::nontoken_artifact`) and Lorehold Charm makes each opponent sacrifice one.
pub fn is_nontoken_artifact(q: &dyn Query, id: ObjectId) -> bool {
    !q.obj(id).token && q.types(id).has(CardType::Artifact)
}

/// A card chosen to be sacrificed, discarded or tapped as a cost: the filter shapes `Cost::sacrifice` and
/// `Cost::discard` take. Each is named by what it accepts.
pub mod filters {
    use cantrip_api::*;

    /// "This permanent": the source of the cost alone, for counters removed "from this creature" (CR 118.3, 122.1). Loch Mare, Gwen
    /// Stacy and Gnarlbark Elm remove two counters from themselves.
    pub fn this_permanent(_: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
        id == asker.source
    }
    /// A creature. Bankrupt in Blood and Culling the Weak sacrifice one.
    pub fn creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        q.types(id).has(CardType::Creature)
    }
    /// An enchantment (CR 701.21a): a permanent with the enchantment type, as a cost's "Sacrifice an enchantment" takes it.
    /// Arenson's Aura sacrifices one and Dutiful Griffin two.
    pub fn enchantment(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        q.types(id).has(CardType::Enchantment)
    }
    /// "A creature or enchantment" (CR 118.8): a permanent that is a creature, an enchantment or both. Final Vengeance sacrifices one; Case of the Locked Hothouse casts them from the top of the library.
    pub fn creature_or_enchantment(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        q.types(id).has(CardType::Creature) || q.types(id).has(CardType::Enchantment)
    }
    /// "Another creature or enchantment" (CR 701.21a): a creature or enchantment other than the source of the cost. Popular
    /// Egotist and Diversion Specialist sacrifice one.
    pub fn another_creature_or_enchantment(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
        id != asker.source && creature_or_enchantment(q, asker, id)
    }
    /// Any permanent: Fear of Isolation returns one. Never a discard cost's filter: a filter there names a characteristic of the
    /// cards (CR 701.9c), and "discard a card" is `discard_cards`.
    pub fn any(_: &dyn Query, _: &Asker, _: ObjectId) -> bool {
        true
    }
    /// A land. Crop Rotation and Baloth Prime sacrifice one.
    pub fn land(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        q.types(id).has(CardType::Land)
    }
    /// "Another creature" (CR 109.1, 701.21a): a creature other than the source of the cost. Fiend Artisan and Blood Host sacrifice one.
    pub fn another_creature(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
        id != asker.source && creature(q, asker, id)
    }
    /// An object of a land type (a permanent, or for craft a card in the graveyard too), `TYPE` being `lands::sub(Subtype::Mountain)` and so on. The type is a word of the asking
    /// object's rules text, read through its words (CR 612.2), and a permanent has it when the layers made it that type (CR 305.6).
    /// Fireblast, Mine Collapse and Lava Dart's flashback sacrifice Mountains; Daze, Gush and Waterlogged Hulk's craft return or
    /// exile Islands; Quirion Ranger returns a Forest; Shefet Dunes, Ramunap Ruins and Ipnu Rivulet sacrifice a Desert.
    pub fn land_type<const TYPE: u16>(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
        q.chars(id).has_subtype(crate::lands::word(q, asker.source, TYPE))
    }
    /// An artifact. Crabomination (emerge) and Time Sieve sacrifice one.
    pub fn artifact(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        q.types(id).has(CardType::Artifact)
    }
    /// "Another artifact" (CR 109.1, 701.21a): an artifact other than the source of the cost. The permanents a cost can
    /// sacrifice are the paying player's own, so no controller check is needed. Hungering Puppetbeast, Legion Extruder and
    /// Repurposing Bay sacrifice one.
    pub fn another_artifact(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
        id != asker.source && artifact(q, asker, id)
    }
    /// A nontoken artifact. Thopter Foundry sacrifices one.
    pub fn nontoken_artifact(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        super::is_nontoken_artifact(q, id)
    }
    /// A Treasure (CR 111.10a): Magda, Brazen Outlaw's and Magda, the Hoardmaster's "Sacrifice five/three Treasures".
    pub fn treasure(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        q.chars(id).has_subtype(Subtype::Treasure)
    }
    /// A Food (CR 111.10b): Cauldron Familiar's "Sacrifice a Food" and Ygra, Eater of All's ward.
    pub fn food(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        q.chars(id).has_subtype(Subtype::Food)
    }
    /// "A [subtype] attached to this permanent" (CR 701.21a, 301.5c, 303.4): a permanent of the subtype, in the word the source's text has
    /// now (CR 612), attached to the source of the cost. Ronin, Shadow Stalker sacrifices an Equipment and Faunsbane Troll an Aura.
    pub fn subtype_attached_to_this<const SUBTYPE: u16>(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
        q.attached_to(id) == Some(asker.source) && q.chars(id).has_subtype(crate::lands::word(q, asker.source, SUBTYPE))
    }
    /// A nonland permanent. Bolas's Citadel sacrifices ten; Rottenmouth Viper any number.
    pub fn nonland(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        !q.types(id).has(CardType::Land)
    }
    /// An artifact or a land. Marwyn, the Clearcutter and Grabby Giant sacrifice one.
    pub fn artifact_or_land(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        let c = q.chars(id);
        c.is(CardType::Artifact) || c.is(CardType::Land)
    }
    /// An artifact or a creature. Deadly Dispute, Eviscerator's Insight and Fanatical Offering sacrifice one.
    pub fn artifact_or_creature(q: &dyn Query, _: &Asker, id: ObjectId) -> bool {
        let c = q.chars(id);
        c.is(CardType::Artifact) || c.is(CardType::Creature)
    }
    /// "Another creature or artifact": an artifact or a creature other than the source of the cost. Broadside Bombardiers and
    /// Umbral Collar Zealot sacrifice one.
    pub fn another_creature_or_artifact(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
        id != asker.source && artifact_or_creature(q, asker, id)
    }
    /// "Another creature or planeswalker" (CR 701.21a): Loot, the Anomaly and Edgar, Ancient Bloodlord sacrifice one.
    pub fn another_creature_or_planeswalker(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
        id != asker.source && {
            let c = q.chars(id);
            c.is(CardType::Creature) || c.is(CardType::Planeswalker)
        }
    }
}
