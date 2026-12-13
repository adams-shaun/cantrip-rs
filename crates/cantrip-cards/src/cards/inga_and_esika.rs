use cantrip_api::*;
use cantrip_mechanics::statics::{grant_delayed_ability, your_creatures};
use cantrip_mechanics::{effects, spent};
use cantrip_oracle as oracle;

/// "... have vigilance and "{T}: Add one mana of any color. Spend this mana only to cast a creature spell."" (CR 702.20, 611.3a,
/// 613.1f): the keyword and the mana ability this card lists as its delayed ability, one sentence and so one continuous effect,
/// applied at any moment to whatever the text then describes. Inga and Esika is one of her controller's creatures herself.
fn have_vigilance_and_the_mana_ability(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    chars.keywords = chars.keywords.with(Keyword::Vigilance);
    grant_delayed_ability(view, source, chars);
}

/// "Whenever you cast a creature spell, if three or more mana from creatures was spent to cast it" (CR 603.2, 603.4, 106.3,
/// 601.2h): a spell this ability's controller cast, a creature spell as it is on the stack, with at least three of the mana paid
/// for it made by permanents that were creatures as they made it (CR 109.2; Myr Superion's ruling), by any ability of theirs. Which
/// mana is spent is the payer's choice (`mana_told_apart`). The payment is over before the trigger and nothing changes it
/// afterwards, so the "if" asked as it triggers is the one asked as it resolves.
fn you_cast_a_creature_spell_paid_with_three_mana_from_creatures(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { spell, player, .. }
            if *player == me.controller && q.chars(*spell).is(CardType::Creature) && q.history().mana_from_spent_to_cast(*spell, SourceKind::Creature) >= 3 =>
        {
            Fired::PLAIN
        }
        _ => None,
    }
}

pub static CARD: CardDef = CardDef {
    delayed: &[mana_ability(
        TAP,
        add_any_color(1).only_for(ManaRestriction::CREATURE_SPELLS),
        "{T}: Add one mana of any color. Spend this mana only to cast a creature spell.",
    )],
    statics: &[static_ability(
        Layer::Ability,
        your_creatures,
        have_vigilance_and_the_mana_ability,
        "Creatures you control have vigilance and \"{T}: Add one mana of any color. Spend this mana only to cast a creature spell.\"",
    )],
    abilities: &[triggered(
        when_asked(EventMask::SPELL_CAST, you_cast_a_creature_spell_paid_with_three_mana_from_creatures),
        |g, item| effects::draw(g, item, 1),
        "Whenever you cast a creature spell, if three or more mana from creatures was spent to cast it, draw a card.",
    )],
    // The mana a creature produces is told apart from other mana (CR 106.3): its payer chooses whether the spell is paid with it.
    mana_told_apart: &[spent::mana_from_is_told_apart::<{ SourceKind::Creature as u8 }>],
    ..oracle::INGA_AND_ESIKA
};
