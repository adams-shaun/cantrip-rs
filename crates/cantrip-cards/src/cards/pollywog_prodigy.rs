use cantrip_api::*;
use cantrip_mechanics::{effects, evolve, triggers};
use cantrip_oracle as oracle;

/// "Whenever an opponent casts a noncreature spell with mana value less than this creature's power" (CR 603.2, 601.2i, 202.3):
/// `an_opponent_casts_a_noncreature_spell` of a spell whose mana value on the stack (an {X} counting as chosen, CR 202.3e) is
/// less than this creature's power as the spell is cast. There is no intervening "if": the power is read only here, so
/// once triggered the ability resolves whatever becomes of the creature (the 2024-07-26 ruling).
fn noncreature_spell_cheaper_than_its_power(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    let fired = triggers::an_opponent_casts_a_noncreature_spell(q, me, event)?;
    let Event::SpellCast { spell, .. } = event else { return None };
    let power = q.chars(me.source).power?;
    ((q.mana_value(*spell) as i64) < power as i64).then_some(fired)
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        evolve::EVOLVE,
        triggered(
            when_asked(EventMask::SPELL_CAST, noncreature_spell_cheaper_than_its_power),
            |g, item| effects::draw(g, item, 1),
            "Whenever an opponent casts a noncreature spell with mana value less than this creature's power, draw a card.",
        ),
    ],
    ..oracle::POLLYWOG_PRODIGY
};
