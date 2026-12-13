use cantrip_api::*;
use cantrip_mechanics::attach::attached_object;
use cantrip_mechanics::{discard_chosen, effects, statics, targets, triggers};
use cantrip_oracle as oracle;

/// "As long as enchanted creature is [color]" (CR 303.4b): the permanent the Aura is attached to, if it is the color `C` (a `Color` as
/// `u8`) as the earlier layers made it (CR 613.1e), the color read through the words of the Aura's text (CR 612.2).
fn enchanted_creature_that_is<const C: u8>(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, so_far: &Chars) -> bool {
    attached_object(q, source, affected, so_far) && so_far.colors.has(q.words(source).color(Color::ALL[C as usize]))
}

/// "Whenever this creature deals damage to an opponent, that player discards a card.": the player the damage was dealt to
/// chooses the card (CR 701.9b).
fn that_player_discards_a_card(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.subject.player() else { return Ok(()) };
    discard_chosen(g, player, item.object, 1)?;
    Ok(())
}

const BLUE: u8 = Color::Blue as u8;
const BLACK: u8 = Color::Black as u8;

pub static CARD: CardDef = CardDef {
    enchant: Some(targets::CREATURE),
    // The granted abilities are the creature's own (CR 613.1f, 603.3a, 109.5): "an opponent" is an opponent of its controller (the rulings),
    // and "draw a card" is its controller's.
    delayed: &[
        triggered(
            when_asked(EventMask::DAMAGE, triggers::this_deals_damage_to_opponent),
            |g, item| effects::draw(g, item, 1),
            "Whenever this creature deals damage to an opponent, draw a card.",
        ),
        triggered(
            when_asked(EventMask::DAMAGE, triggers::this_deals_damage_to_opponent),
            that_player_discards_a_card,
            "Whenever this creature deals damage to an opponent, that player discards a card.",
        ),
    ],
    statics: &[
        static_ability(
            Layer::Ability,
            enchanted_creature_that_is::<BLUE>,
            statics::has_delayed_ability::<0>,
            "As long as enchanted creature is blue, it gets +1/+1 and has \"Whenever this creature deals damage to an opponent, draw a card.\"",
        ),
        static_ability(
            Layer::PtModify,
            enchanted_creature_that_is::<BLUE>,
            statics::plus_pt::<1, 1>,
            "As long as enchanted creature is blue, it gets +1/+1 and has \"Whenever this creature deals damage to an opponent, draw a card.\"",
        )
        .continues(),
        static_ability(
            Layer::Ability,
            enchanted_creature_that_is::<BLACK>,
            statics::has_delayed_ability::<1>,
            "As long as enchanted creature is black, it gets +1/+1 and has \"Whenever this creature deals damage to an opponent, that player discards a card.\"",
        ),
        static_ability(
            Layer::PtModify,
            enchanted_creature_that_is::<BLACK>,
            statics::plus_pt::<1, 1>,
            "As long as enchanted creature is black, it gets +1/+1 and has \"Whenever this creature deals damage to an opponent, that player discards a card.\"",
        )
        .continues(),
    ],
    ..oracle::HELM_OF_THE_GHASTLORD
};
