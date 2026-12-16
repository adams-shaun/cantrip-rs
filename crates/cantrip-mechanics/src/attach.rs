//! Equipment and Auras (CR 301.5, 303.4): the equip ability and the "attached object" a static ability affects.

use cantrip_api::*;

use crate::{choose, select, targets};

/// "Attach this to target creature you control": the effect of equip, and of an attach ability at any speed.
pub fn attach_to_target(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if g.target_legal(item, 0)
        && let Target::Object(creature) = item.target(0)
    {
        g.attach(item.object, creature);
    }
    Ok(())
}

/// "Attach [first target] to [second target]" (CR 701.3a): both targets still legal as it resolves, the first is attached to
/// the second; it does nothing if either was not chosen (an "up to one") or has become illegal (CR 608.2b), and an
/// Equipment that cannot be attached to that creature stays where it is (CR 701.3b). Raubahn, Bull of Ala Mhigo and Iron Hills
/// Stalwart print it.
pub fn attach_first_target_to_second(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(attachment) = targets::object(g, item, 0)
        && let Some(host) = targets::object(g, item, 1)
    {
        g.attach(attachment, host);
    }
    Ok(())
}

/// "Return this card from your graveyard to the battlefield attached to target [creature]" (CR 303.4i, 400.7): an Aura card put onto
/// the battlefield under its owner's control attached to the ability's first target, which is not chosen by the Aura's controller
/// (CR 303.4f) but must be a legal object for it to enchant, or it stays in the graveyard. It does nothing if the target is no
/// longer legal (CR 608.2b) or the card has left the graveyard (CR 400.7). Eagle's Rescue and Gryff's Boon print it.
pub fn return_this_to_the_battlefield_attached_to_first_target(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(host) = targets::object(g, item, 0)
        && is_live(g, item.object)
    {
        g.put_onto_battlefield_attached(item.object, item.controller, host)?;
    }
    Ok(())
}

/// Equip [cost] (CR 702.6a): "[cost]: Attach this to target creature you control. Activate only as a sorcery."
/// `text` is the ability's text, which a scenario's `Ability:` matches. Umezawa's Jitte and Lavaspur Boots print it.
pub const fn equip(mana: ManaCost, text: &'static str) -> AbilityDef {
    equip_cost(Cost::mana(mana), text)
}

/// Equip with any cost (CR 702.6a): "Equip\u{2014}Pay 3 life" (Dark Knight's Greatsword) and "Equip\u{2014}Sacrifice a creature"
/// (Dissection Tools). Chain `.once_each_turn()` where the card limits it.
pub const fn equip_cost(cost: Cost, text: &'static str) -> AbilityDef {
    ability(cost, attach_to_target, text).sorcery_speed().targets(&[targets::CREATURE_YOU_CONTROL]).equip()
}

/// Equip whose cost is a choice between ways of paying it (CR 702.6a; 601.2b by way of 602.2b): "Equip—Pay {3} or discard a
/// card" (Bloodthorn Flail) is one equip ability whose [cost] is one of `ways`, chosen as it is activated
/// (`ActivatedDef::cost_choice`). A way may be mana (`cost("{3}")`), which is part of the total the cost changes meet.
pub const fn equip_one_of(ways: &'static [ExtraCost], text: &'static str) -> AbilityDef {
    equip_cost(Cost::NONE, text).pay_one_of(ways)
}

/// Equip [quality] [cost] (CR 702.6a): "[cost]: Attach this to target [quality] creature you control. Equip only as a sorcery."
/// `creature` is the one target slot: the creature, its quality and "you control" included. Wrecking Ball Arm's "Equip legendary creature {3}" and
/// Mjölnir's "Equip worthy {1}" print it.
pub const fn equip_quality(mana: ManaCost, creature: &'static [TargetSpec], text: &'static str) -> AbilityDef {
    ability(Cost::mana(mana), attach_to_target, text).sorcery_speed().targets(creature).equip()
}

/// "Equip abilities you activate that target this creature cost {N} less to activate" (CR 601.2f, 602.2b): a static
/// ability of the creature, read with the targets announced for the equip ability (the total cost is determined after
/// them, CR 601.2c), taking off generic mana only (CR 118.7a: an equip cost of {G} is not reduced) and never below
/// {0}. Any equip ability, a variant with a restriction ("equip legendary creature") too; reconfigure is not one.
/// Dwarven Mauler and Helitrooper ({2}), Fervent Champion ({3}).
pub fn equip_targeting_this_costs_less<const N: u8>(q: &dyn Query, source: ObjectId, player: PlayerId, costed: Costed, targets: &[Target]) -> CostDelta {
    let Costed::Ability(_, ability, _) = costed else { return CostDelta::NONE };
    let equip = q.activated_ability(ability).is_some_and(|d| d.equip);
    if equip && player == q.controller(source) && targets.contains(&Target::Object(source)) {
        CostDelta::less(N as u32)
    } else {
        CostDelta::NONE
    }
}

/// "You may attach that Equipment to target creature you control" (CR 701.3a), for a trigger that fired about the Equipment
/// (`Fired::about`) and targets a creature: nothing if the Equipment has left the battlefield (a new object, CR 400.7); a creature that is no longer a legal
/// target leaves the ability to do nothing (CR 608.2b); the choice is made as the ability resolves. Hammer of Nazahn and
/// Sigarda's Aid print it.
pub fn may_attach_that_equipment(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Object(that) = item.subject else { return Ok(()) };
    if !targets::permanent(g, that) {
        return Ok(());
    }
    let Target::Object(creature) = item.target(0) else { return Ok(()) };
    if crate::effects::ask_may(g, item.controller, that, Purpose::Attach)? {
        g.attach(that, creature);
    }
    Ok(())
}

/// "You may attach this Equipment to it" (CR 701.3a) for an `equipment` and the `creature` the ability is about: the choice is
/// made as the ability resolves, and nothing is asked when the Equipment or the creature has left the battlefield (a new
/// object, CR 400.7) or the creature is no longer a creature, since it could not be attached (CR 301.5c, 701.3b). `purpose`
/// words the question. Doc Ock's Tentacles and Cori-Steel Cutter print it.
pub fn may_attach_to(g: &mut dyn Game, player: PlayerId, equipment: ObjectId, creature: ObjectId, purpose: Purpose) -> Result<(), Suspend> {
    if is_live(g, equipment)
        && g.is_on_battlefield(equipment)
        && is_live(g, creature)
        && g.is_on_battlefield(creature)
        && g.chars(creature).is(CardType::Creature)
        && crate::effects::ask_may(g, player, equipment, purpose)?
    {
        g.attach(equipment, creature);
    }
    Ok(())
}

/// "Whenever an Equipment you control enters" (CR 603.6a): the entering Equipment is what the trigger is about. Sigarda's Aid
/// prints it (Hammer of Nazahn's reads "this or another", so it has a matcher of its own).
pub fn equipment_you_control_enters(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match event {
        Event::ZoneChange { new, to, .. }
            if to.is(ZoneKind::Battlefield) && q.controller(*new) == q.controller(source) && q.chars(*new).has_subtype(Subtype::Equipment) =>
        {
            Fired::about(Target::Object(*new))
        }
        _ => None,
    }
}

/// The Equipment `player` controls (CR 301.5), through the layers. The Lonely Mountain counts them, Battlefield
/// Improvisation chooses among them and "target Equipment you control" (`targets::EQUIPMENT_YOU_CONTROL`) is judged by it. Dwalin Weaponmaster too.
pub fn equipment_controlled(q: &dyn Query, player: PlayerId) -> Vec<ObjectId> {
    q.permanents_of(player).into_iter().filter(|&id| q.chars(id).has_subtype(Subtype::Equipment)).collect()
}

/// "You may attach any number of Equipment you control to `creature`." "Any number" is a choice of Equipment, none included
/// (CR 701.3a): made as the effect resolves, from the Equipment `player` controls then, and attached one after another. One
/// that cannot be attached to the creature stays where it is (CR 701.3b). Battlefield Improvisation and Beatrix, Loyal General
/// ask it.
pub fn attach_any_number_of_equipment_to(g: &mut dyn Game, player: PlayerId, source: ObjectId, creature: ObjectId) -> Result<(), Suspend> {
    let equipment = equipment_controlled(g, player);
    let chosen = choose::select(g, player, source, Purpose::Attach, equipment, select::cards(select::ANY_NUMBER))?;
    attach_together(g, &chosen, creature)?;
    Ok(())
}

/// "Attach [those Equipment] to `host`" as one instruction (CR 701.3a): they become attached at once, so the order of their new
/// timestamps is the rules' and their controllers' (CR 613.7m, `Game::timestamp_order`). One that cannot be attached to it stays
/// where it is (CR 701.3b). Returns whether any became attached ("when one or more Equipment become attached this way").
/// Super-Soldier Serum and Thorin, Mountain King print it of targets, Battlefield Improvisation of Equipment chosen.
pub fn attach_together(g: &mut dyn Game, attachments: &[ObjectId], host: ObjectId) -> Result<bool, Suspend> {
    let mut attached = false;
    for attachment in g.timestamp_order(attachments, NewTimestamp::Attached(host))? {
        attached |= g.attach(attachment, host);
    }
    Ok(attached)
}

/// The Equipment attached to `creature` (CR 301.5a, 301.5c), through the layers, whoever controls them: those permanents on the
/// battlefield that are Equipment and attached to it. Whiplash counts them; Cloud, Midgar Mercenary asks whether there are any.
pub fn equipment_attached_to(q: &dyn Query, creature: ObjectId) -> Vec<ObjectId> {
    q.state().battlefield().iter().copied().filter(|&id| q.attached_to(id) == Some(creature) && q.chars(id).has_subtype(Subtype::Equipment)).collect()
}

/// "The number of other creatures you control with a [subtype] attached to them" (CR 301.5, 205.3g): `controller`'s creatures
/// other than `except`, each with an Equipment of `subtype` attached to it, as the layers have them now. Combadge asks whether
/// there are any ("while you control another creature with a Communicator attached to it"), Starfleet Communicator how many.
pub fn other_creatures_with_equipment_of_subtype(q: &dyn Query, controller: PlayerId, except: ObjectId, subtype: Subtype) -> u32 {
    q.permanents_of(controller)
        .into_iter()
        .filter(|&id| {
            id != except
                && q.chars(id).is(CardType::Creature)
                && equipment_attached_to(q, id).into_iter().any(|equipment| q.chars(equipment).has_subtype(subtype))
        })
        .count() as u32
}

/// The Auras and Equipment attached to `host` (CR 301.5, 303.4), counted as the layers are worked out: every permanent on the battlefield
/// attached to it that is an Aura or an Equipment, judged on what the earlier layers made it (an animated Equipment still counts, one that
/// stopped being an Equipment does not), each once, whoever controls it. Kellan, the Fae-Blooded and With Great Power . . . count them.
pub fn auras_and_equipment_attached_to(view: &dyn LayerQuery, host: ObjectId) -> usize {
    view.state()
        .battlefield()
        .iter()
        .filter(|&&id| view.state().obj(id).attached_to == Some(host) && (view.chars(id).has_subtype(Subtype::Aura) || view.chars(id).has_subtype(Subtype::Equipment)))
        .count()
}

/// "Equipped" (CR 301.5a): an Equipment is attached to `creature`. Whiplash, Swordsman, Sharp Scoundrel and Cloud, Midgar Mercenary
/// ask it.
pub fn is_equipped(q: &dyn Query, creature: ObjectId) -> bool {
    q.state().battlefield().iter().any(|&id| q.attached_to(id) == Some(creature) && q.chars(id).has_subtype(Subtype::Equipment))
}

/// "When this Aura enters, enchanted creature gains [a keyword] until end of turn" (CR 611.2a). The enchanted creature is the one the Aura
/// is attached to as the ability resolves, or, if the Aura has left the battlefield by then, the one it was attached to as it left
/// (CR 608.2h); an effect on a creature that has left does nothing (CR 400.7). Super Speed (first strike) and Aquitect's Defenses
/// (hexproof) print it.
pub fn enchanted_creature_gains_until_end_of_turn(g: &mut dyn Game, item: &StackItem, keyword: Keyword) {
    if let Some(enchanted) = g.obj(item.object).attached_to {
        crate::effects::gain_until_end_of_turn(g, item.object, enchanted, keyword);
    }
}

/// A static ability's `affects` for "equipped creature" and "enchanted creature" (CR 301.5, 303.4): exactly the
/// permanent the source is attached to.
pub fn attached_object(view: &dyn LayerQuery, source: ObjectId, affected: ObjectId, _: &Chars) -> bool {
    view.state().obj(source).attached_to == Some(affected)
}

/// A static ability's `affects` for "During your turn, equipped creature ..." (CR 604.1, 613.1f): the creature the Equipment is
/// attached to, only while the Equipment's controller is the active player (CR 102.1), asked again whenever characteristics are
/// computed. Dragoon's Lance and Quick-Draw Katana print it.
pub fn attached_object_during_your_turn(view: &dyn LayerQuery, source: ObjectId, affected: ObjectId, so_far: &Chars) -> bool {
    view.state().turn.active == view.state().obj(source).controller && attached_object(view, source, affected, so_far)
}

/// "Equipped creature ... can't be blocked" (CR 509.1b) as a `CardDef::block_rules` entry: no "has", so a rule of the
/// Equipment's, not an ability the creature gains (CR 113.1a). A creature that loses all its abilities is still under it
/// (CR 613.1f), and it is no ability of the creature's for anything that asks ("creatures with no abilities"). Cryptic Coat
/// and My Precious print it. It reads only what the source is attached to, so an Aura's "Enchanted creature can't be
/// blocked" is the same rule (Aqueous Form).
pub fn equipped_creature_cant_be_blocked(q: &dyn Query, source: ObjectId, _: ObjectId, attacker: ObjectId) -> bool {
    q.obj(source).attached_to != Some(attacker)
}

/// "Enchanted creature can't block" (CR 509.1b) as a `CardDef::block_rules` entry: no "has", so a rule of the Aura's, not an
/// ability the creature gains (CR 113.1a). A creature that loses all its abilities is still under it (CR 613.1f). De-evolve,
/// Convulsing Licid, Sluggishness and Visions of Brutality print it.
pub fn enchanted_creature_cant_block(q: &dyn Query, source: ObjectId, blocker: ObjectId, _: ObjectId) -> bool {
    q.obj(source).attached_to != Some(blocker)
}

/// The permanent the rule's source is attached to: what a `TargetingRule` of "enchanted [permanent]" names.
fn attached_to_source(view: &dyn LayerQuery, source: ObjectId, subject: ObjectId) -> bool {
    view.state().obj(source).attached_to == Some(subject)
}

fn targeting_spell(_: &dyn LayerQuery, _: ObjectId, by: &Asker, _: &Chars) -> bool {
    by.is_spell()
}

/// "Enchanted creature can't be the target of spells" (CR 115.1a, 604.1), a rule of the Aura rather than shroud granted
/// to its host. Activated and triggered abilities remain legal; the restriction follows the Aura's current attachment.
/// Anti-Magic Aura and Spectral Shield print it. Losing the host's abilities does not remove the Aura's rule.
pub const ENCHANTED_CANT_BE_TARGET_OF_SPELLS: TargetingRule = TargetingRule {
    kind: TargetingRuleKind::Forbid(targeting_spell), applies: attached_to_source,
};

/// "Enchanted [permanent] can't be enchanted by other Auras" (CR 303.4) as a `CardDef::targeting_rules` entry
/// (`TargetingRuleKind::NoOtherAuras`): no "has", so a rule of the Aura's, not an ability the permanent gains (CR 113.1a) - a
/// permanent that loses all its abilities is still under it (CR 613.1f), and it ends as the Aura leaves or moves. Consecrate
/// Land and Anti-Magic Aura print it.
pub const ENCHANTED_NO_OTHER_AURAS: TargetingRule = TargetingRule { kind: TargetingRuleKind::NoOtherAuras, applies: attached_to_source };

/// "Enchanted creature can't attack" (CR 508.1c, 303.4) as a `CardDef::attack_rules` entry, asked of each creature that could be
/// declared an attacker: false for the one the Aura is attached to. It is a rule of the Aura's, no ability of the creature
/// (CR 113.1a), so a creature that loses all its abilities is still under it (CR 613.1f). Path to Redemption, Retro-Mutation,
/// Spiral into Solitude and Uneasy Alliance print it.
pub fn enchanted_creature_cant_attack(q: &dyn Query, asker: &Asker, attacker: ObjectId, _: Target) -> bool {
    q.obj(asker.source).attached_to != Some(attacker)
}

/// "Exile enchanted creature" (CR 701.13): the creature the Aura is attached to as the ability resolves, or, if the Aura has left
/// the battlefield by then (sacrificed for the cost), the one it was attached to as it left (CR 608.2h), exiled only if it is
/// still on the battlefield (CR 400.7). De-evolve, Path to Redemption, Spiral into Solitude and Uneasy Alliance print it.
pub fn exile_enchanted_creature(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(creature) = g.obj(item.object).attached_to
        && targets::permanent(g, creature)
    {
        g.exile(creature);
    }
    Ok(())
}

/// "Enchanted creature" / "equipped creature" as a rule of the source's own that is no ability of the creature (CR 113.1a,
/// 301.5, 303.4): the `CardDef::untap_bans`, `cant_become_untapped`, `sacrifice_bans`, `face_up_bans`, `suspect_bans` and
/// `attacks_despite_defender` of an Aura or Equipment, true of exactly the permanent the source is attached to. It is no
/// ability of that permanent, so the permanent
/// losing all its abilities leaves the rule in force (CR 613.1f). Infinite Coursework's and Enchanted River's Grasp's
/// "doesn't untap" (CR 502.3), Frozen in Ice's "can't become untapped" and Unable to Scream's "can't be turned face up"
/// (CR 708.7), Animate Wall's "enchanted Wall can attack as though it didn't have defender" (CR 702.3b), and Airtight Alibi's
/// "can't become suspected" (CR 701.60), print it.
pub fn attached_to_it(q: &dyn Query, asker: &Asker, affected: ObjectId) -> bool {
    q.obj(asker.source).attached_to == Some(affected)
}

/// "Enchanted permanent's activated abilities can't be activated" (CR 602.5, 605.1a) as a `CardDef::activation_rules` entry: every
/// activated ability of the permanent this Aura is attached to - mana abilities too - whoever would activate it. The Aura's rule, not an
/// ability of the permanent (CR 113.1a), so the permanent losing its abilities leaves it in force (CR 613.1f). Stuck in Summoner's
/// Sanctum and Petrify print it.
pub fn enchanted_permanent_cant_activate(q: &dyn Query, asker: &Asker, _: PlayerId, source: ObjectId, _: &ActivatedDef) -> bool {
    !attached_to_it(q, asker, source)
}

/// "For as long as [this Equipment / that Aura] remains attached to it" (CR 611.2b) as a `Lasting` condition: the attachment is
/// the object recorded as the effect's source (the handle the duration follows), still the same object on the battlefield and attached to the permanent the effect affects; one that has
/// moved to another permanent, become unattached, or left (a new object, CR 400.7) ends it for good. Assimilation Aegis (its own
/// Equipment) and Eriette the Beguiler (the Aura that set off its trigger) print it.
pub fn source_remains_attached_to_it(q: &dyn Query, e: &ContinuousEffect) -> bool {
    q.attached_to(e.source) == Some(e.affected)
}

/// "Activate only if enchanted land is untapped" (CR 602.5): a restriction on activating an Aura's ability, true while the
/// permanent the source is attached to is untapped, and false while the source is attached to nothing. Earthlore and
/// Tourach's Gate print it.
pub fn enchanted_permanent_untapped(q: &dyn Query, asker: &Asker) -> bool {
    q.attached_to(asker.source).is_some_and(|id| !q.obj(id).tapped)
}

/// "Tap enchanted creature" / "tap equipped creature" (CR 701.26a, 303.4m): the permanent the source is attached to when
/// the ability resolves. The creature, if there is one, for what the rest of the text does to it. Frozen in Ice and
/// Infinite Coursework print it.
pub fn tap_attached(g: &mut dyn Game, item: &StackItem) -> Option<ObjectId> {
    let creature = g.obj(item.object).attached_to?;
    g.tap(creature);
    Some(creature)
}

/// "At the beginning of the upkeep of enchanted creature's controller, put a [kind] counter on that creature" (CR 122.6), for
/// `ENCHANTED_PERMANENTS_CONTROLLERS_UPKEEP_HOST`: the creature the Aura enchanted as the upkeep began, the trigger's subject,
/// wherever the Aura has gone since; one that has left the battlefield gets nothing (CR 400.7). Essence Flare and Takklemaggot
/// put a -0/-1 counter, Unstable Mutation a -1/-1 counter.
pub fn put_counter_on_that_creature(g: &mut dyn Game, item: &StackItem, kind: CounterKind) -> Result<(), Suspend> {
    if let Some(creature) = item.subject.object() {
        g.add_counters(creature, kind, 1);
    }
    Ok(())
}

/// "Shuffle enchanted creature/permanent into its owner's library" as an effect of the Aura (CR 701.24, 303.4m, 608.2h): the permanent
/// the Aura is attached to as the ability resolves goes into its owner's library, which is shuffled even if the permanent can't get
/// there (CR 701.24c). If the Aura has left the battlefield by then, it is the permanent it was attached to as it left (CR 608.2h).
/// Stay Hidden, Stay Silent and Dramatic Accusation print it.
pub fn shuffle_enchanted_into_library(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(permanent) = g.obj(item.object).attached_to {
        g.put_into_library(&[permanent], LibraryPlace::ShuffledIn);
    }
    Ok(())
}

/// "Tap enchanted creature/permanent" as a triggered or activated ability's effect: taps the permanent the Aura is attached to as
/// the ability resolves (CR 303.4m, 701.26a, 608.2h). Frozen in Ice, Paralyze, Sleep Magic, Tractor Beam and others print it as a
/// trigger, Freed from the Real as an activated ability.
pub fn tap_enchanted(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    tap_attached(g, item);
    Ok(())
}

/// "Untap enchanted creature/permanent" (CR 701.26b, 303.4m): the permanent the source is attached to when the ability
/// resolves, or, if the Aura has left the battlefield by then, the one it was attached to as it left (CR 608.2h, 113.7a: the
/// ability exists independently of its source and uses the source's last known information). That is the object's own
/// `attached_to`, read raw: `Query::attached_to` answers None once the Aura is gone. The creature, if there is one, for what
/// the rest of the text does to it. Airtight Alibi and Paralyze print it.
pub fn untap_attached(g: &mut dyn Game, item: &StackItem) -> Option<ObjectId> {
    let creature = g.obj(item.object).attached_to?;
    g.untap(creature);
    Some(creature)
}

/// "Untap enchanted creature/permanent" as a triggered or activated ability's effect, read as `untap_attached` does. Instill
/// Energy, Silken Strength and Freed from the Real print it.
pub fn untap_enchanted(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    untap_attached(g, item);
    Ok(())
}

/// "It loses "enchant creature card in a graveyard" and gains "enchant creature put onto the battlefield with this Aura."
/// Return enchanted creature card to the battlefield under your control and attach this Aura to it" - "put ... onto the
/// battlefield tapped" when `TAPPED` (CR 110.5b). The enchant abilities change in layer 6 (CR 613.1f) for as long as the
/// Aura is this object; the card enters under the ability's controller with the Aura attached to it, the creature put onto
/// the battlefield with it (`Game::put_onto_battlefield_with_aura`). A card that can't enter leaves the Aura on a card it may
/// no longer enchant, and the state-based actions put it into its owner's graveyard (CR 303.4c, 704.5m). Animate Dead returns
/// the card untapped, Dance of the Dead puts it onto the battlefield tapped.
pub fn put_enchanted_creature_card_onto_the_battlefield<const TAPPED: bool>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    instruction(g, |g| {
        g.add_effect(item.object, item.object, EffectKind::LoseEnchant(item.ability.card), Duration::Indefinite);
        g.add_effect(item.object, item.object, EffectKind::Enchant(item.ability.card), Duration::Indefinite);
    });
    let Some(card) = g.obj(item.object).attached_to else { return Ok(()) };
    g.put_onto_battlefield_with_aura(card, item.controller, item.object, TAPPED)?;
    Ok(())
}

/// "When this Aura leaves the battlefield, that creature's controller sacrifices it" (CR 701.21a): the creature put onto the
/// battlefield with this Aura (`Game::put_onto_battlefield_with_aura`), if it is still that object (CR 400.7), sacrificed by
/// whoever controls it as the ability resolves. Animate Dead, Necromancy and Dance of the Dead print it.
pub fn sacrifice_creature_put_onto_the_battlefield_with_this(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let entered: Vec<ObjectId> =
        g.state().battlefield().iter().copied().filter(|&id| g.obj(id).entered_with == Some(item.object)).collect();
    let each: Vec<(PlayerId, ObjectId)> = entered.into_iter().map(|id| (g.controller(id), id)).collect();
    g.sacrifice_each(&each);
    Ok(())
}

const PAY_TO_UNTAP: Question = Question::new(
    "Pay", "pay {cost} to untap the enchanted creature?", "", "Pay {cost}", "Don't pay",
);

/// "At the beginning of the upkeep of enchanted creature's controller, that player may pay [mana]. If the player does, untap
/// that creature" (CR 118.12, 701.26b), for `ENCHANTED_PERMANENTS_CONTROLLERS_UPKEEP_HOST`: the upkeep player may pay even if
/// control or attachment has since changed. The Aura's current attachment, or its last attachment if it left, identifies the
/// creature to untap (CR 303.4m, 608.2h). Paralyze ({4}) and Dance of the Dead ({1}{B}) print it.
pub fn upkeep_player_may_pay_to_untap_enchanted(g: &mut dyn Game, item: &StackItem, mana: Cost) -> Result<(), Suspend> {
    let player = PlayerId(item.data[0] as u8);
    if g.state().in_game(player) && g.may_pay(g.item_asker(item, player), item.object, mana, &PAY_TO_UNTAP)? {
        g.end_sentence();
        untap_attached(g, item);
    }
    Ok(())
}

/// Living weapon (CR 702.92a): create a 0/0 black Phyrexian Germ creature token, then attach this Equipment to it.
/// The Equipment attaches only if it is still on the battlefield and the token was made (CR 701.3b). Nettlecyst and
/// Kaldra Compleat print it.
pub fn living_weapon(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let germ = g.card_id(&crate::tokens::GERM);
    // The Germ is the keyword's (CR 702.92a), whatever the card's text says now.
    let made = g.create_tokens_worded(&[(germ, item.controller)], false, None, Words::NONE)?;
    if let Some(&token) = made.first()
        && is_live(g, token)
        && g.is_on_battlefield(token)
        && is_live(g, item.object)
        && g.is_on_battlefield(item.object)
    {
        g.attach(item.object, token);
    }
    Ok(())
}

/// "Create [a token], then attach this Equipment to it" (CR 701.3a, 701.3b, 608.2c): the token is made first, then the Equipment
/// attaches to it if it is still on the battlefield as this resolves and the token is still there. Dwarven Shortsword (a 2/2 red
/// Dwarf) and Kyoshi Battle Fan (a 1/1 white Ally) print it.
pub fn create_a_token_then_attach_this(g: &mut dyn Game, item: &StackItem, token: &'static CardDef) -> Result<(), Suspend> {
    let made = crate::tokens::create(g, item.controller, token, 1)?;
    g.end_sentence();
    if let Some(&made) = made.first() {
        g.attach(item.object, made);
    }
    Ok(())
}
