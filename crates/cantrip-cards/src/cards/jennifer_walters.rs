use cantrip_api::*;
use cantrip_mechanics::targets;
use cantrip_mechanics::statics;
use cantrip_mechanics::history::done_this_turn;
use cantrip_oracle as oracle;

const ASK: Question = Question::new("DealDamage", "deal that much damage to the target?", "Only once each turn", "Deal the damage", "Don't");

// --- The Sensational She-Hulk -----------------------------------------------------------------------------------

/// "Whenever a creature you control is dealt damage" (CR 120.2, 603.2c): once for each creature dealt some, however many
/// sources dealt it at once (`when_dealt_damage`), carrying that much. Not at all once her controller has done the
/// "do this only once each turn" (CR 603.2h).
fn to_a_creature_you_control(q: &dyn Query, me: &Asker, dealt: &DamageDealt) -> bool {
    matches!(dealt.target, Target::Object(id) if q.controller(id) == me.controller && q.chars(id).is(CardType::Creature))
        && !done_this_turn(q, me)
}

/// "You may have The Sensational She-Hulk deal that much damage to any target. Do this only once each turn." The
/// limit is spent by the doing, not by the triggering: a "no" leaves the turn unspent, and a triggering that waited
/// while another was done finds it spent.
fn retaliate(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if g.history().done_by(item) || !g.target_legal(item, 0) {
        return Ok(());
    }
    let amount = item.matched_damage_amount();
    if amount == 0 {
        return Ok(());
    }
    if !cantrip_mechanics::effects::ask_may(g, item.controller, item.object, Purpose::Ask(&ASK))? {
        return Ok(());
    }
    g.note_done(item);
    g.damage(item.object, item.target(0),(amount) as u32);
    Ok(())
}

pub static BACK: CardDef = CardDef {
    abilities: &[triggered(when_dealt_damage(to_a_creature_you_control), retaliate, "Whenever a creature you control is dealt damage, you may have The Sensational She-Hulk deal that much damage to any target. Do this only once each turn.").damage_amount()
        .targets(&[targets::ANY])],
    cast_rules: &[statics::opponents_cant_cast_spells_during_your_turn],
    ..oracle::THE_SENSATIONAL_SHE_HULK
};

pub static CARD: CardDef = CardDef {
    abilities: &[ability(cost("{3}{W}{W}{G}"), cantrip_mechanics::effects::transform_self, "{3}{G}{W}{W}: Transform Jennifer Walters. Activate only as a sorcery.")
        .sorcery_speed()],
    cast_rules: &[statics::opponents_cant_cast_spells_during_your_turn],
    back: Some(&BACK),
    ..oracle::JENNIFER_WALTERS
};
