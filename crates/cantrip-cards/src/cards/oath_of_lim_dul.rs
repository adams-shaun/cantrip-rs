use cantrip_api::*;
use cantrip_mechanics::{choose, effects, select, triggers};
use cantrip_oracle as oracle;

static DISCARD: Question = Question::new(
    "DiscardOrSacrifice", "discard a card?",
    "For each life lost, sacrifice another permanent unless you discard a card",
    "Discard a card", "Don't discard",
);

/// Pay the optional discard for each life, then sacrifice the remaining number together (CR 118.12a, 701.21a).
fn life_lost(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let mut remaining = item.data[0];
    while remaining > 0 && !g.state().zone(Zone::hand(you)).is_empty()
        && g.may_pay(g.item_asker(item, you), item.object, discard_cards(1), &DISCARD)?
    {
        remaining -= 1;
    }
    g.end_sentence();
    let eligible: Vec<ObjectId> = g.permanents_of(you).into_iter()
        .filter(|&id| id != item.object && g.can_sacrifice(you, id)).collect();
    let chosen = if eligible.len() <= remaining as usize {
        eligible
    } else {
        let permanents = g.permanents_of(you);
        choose::select(g, you, item.object, Purpose::Sacrifice, permanents, select::another_permanents(select::as_many_as_can(remaining)))?
    };
    g.sacrifice(you, &chosen);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(triggers::YOU_LOSE_LIFE, life_lost,
            "Whenever you lose life, for each 1 life you lost, sacrifice a permanent other than this enchantment unless you discard a card."),
        ability(cost("{B}{B}"), |g, item| effects::draw(g, item, 1), "{B}{B}: Draw a card."),
    ],
    ..oracle::OATH_OF_LIM_D_L
};
