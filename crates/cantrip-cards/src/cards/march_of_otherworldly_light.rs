use cantrip_api::*;
use cantrip_mechanics::{effects, targets};
use cantrip_oracle as oracle;

/// "Any number of white cards from your hand": the color word read through this spell's words (CR 612).
fn white_card(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).colors.has(q.words(asker.source).color(Color::White))
}

/// "As an additional cost to cast this spell, you may exile any number of white cards from your hand. This spell costs {2} less
/// to cast for each card exiled this way" (CR 601.2b, 601.2f, 118.7a): the cards, other cards of the caster's hand that are white
/// (`white_card`, the part's filter), are chosen as the intention to pay is announced, before X, so the total is determined knowing
/// how many: {2} off for each, after any increase, never off colored mana. X is announced from the value that pays for. They are
/// exiled as the cost is paid (CR 601.2h); only how many was announced (`Less::fixed`), so where the mana abilities activated
/// while paying (CR 601.2g) changed which cards could pay, as many are chosen again from those that can then. How many is no X:
/// the spell's X is its {X}'s alone, and its mana value on the stack X plus {W} (CR 202.3e), whatever was paid.
static EXILE_FOR_LESS: pay::PayRule = pay::PayRule {
    does: pay::Does::new(pay::Act::Remove, pay::Zones::HAND, pay::Zones::EXILE),
    takes: |q, p| {
        let from = p.hand(q);
        let white: Vec<ObjectId> = from.iter().copied().filter(|&c| p.passes(q, c)).collect();
        pay::Take { rule: Selection::listed(Count::UpTo(count_u32(white.len())), &from, white).or_fewer(), from, slots: Vec::new() }
    },
    less: Some(pay::Less { by: |_, _, exiled| 2 * count_u32(exiled.len()), fixed: false }),
    pay: |g, p, chosen| {
        if !chosen.is_empty() {
            p.exile(g, chosen);
        }
        Ok(Some(chosen.to_vec()))
    },
    words: |_, _| "Exile any number of white cards from your hand".into(),
    ..pay::PayRule::NOTHING
};

/// "Target artifact, creature, or enchantment with mana value X or less" (CR 107.3a, 202.3): X is announced before the
/// target is chosen (`late_targets`) and judged again as the spell resolves (CR 608.2b). Before it is announced, every
/// artifact, creature and enchantment is allowed, since some X would allow it.
fn artifact_creature_or_enchantment_with_mana_value_x_or_less(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    targets::artifact_creature_or_enchantment_filter(q, asker, t)
        && t.object().is_some_and(|id| q.announced_x().is_none_or(|x| q.mana_value(id) <= x))
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[target(artifact_creature_or_enchantment_with_mana_value_x_or_less)], effects::exile_first_target),
    late_targets: true,
    additional_cost: Some(Cost { parts: pay::PayParts::one_filtered(&EXILE_FOR_LESS, 0, white_card), ..Cost::NONE }),
    ..oracle::MARCH_OF_OTHERWORLDLY_LIGHT
};
