use cantrip_api::*;
use cantrip_mechanics::triggers::THIS_ATTACKS;
use cantrip_oracle as oracle;

/// "Whenever Klauth attacks, add X mana in any combination of colors, where X is the total power of attacking creatures.
/// Spend this mana only to cast spells. Until end of turn, you don't lose this mana as steps and phases end." (CR 106.4,
/// 106.6, 500.5, 608.2h): X is read as the ability resolves, over every attacking creature (whoever controls it, Klauth
/// included), each power as it is now, their sum no less than 0 (CR 107.1b); each unit's colour is chosen on its own.
/// Flying and haste are the core keywords of its JSON.
fn add_mana(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let total: i32 = g
        .state()
        .battlefield()
        .iter()
        .filter(|&&id| g.is_attacking(id) && g.chars(id).is(CardType::Creature))
        .map(|&id| g.chars(id).power.unwrap_or(0))
        .sum();
    g.add_mana_in_any_combination_with(&g.item_asker(item, item.controller), ColorSet(0b11111), total.max(0) as u32, Some(ManaRestriction::SPELLS), ManaLasts::Turn)
}

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        THIS_ATTACKS,
        add_mana,
        "Whenever Klauth attacks, add X mana in any combination of colors, where X is the total power of attacking creatures. Spend this mana only to cast spells. Until end of turn, you don't lose this mana as steps and phases end.",
    )],
    ..oracle::KLAUTH_UNRIVALED_ANCIENT
};
