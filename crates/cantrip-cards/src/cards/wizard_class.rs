use cantrip_api::*;
use cantrip_mechanics::{class, effects, targets, triggers};
use cantrip_oracle as oracle;

/// "Whenever you draw a card", once the Class is level 3 (CR 717.2a): the level abilities stay once gained, and a trigger
/// ability a level has not yet given does not exist, so nothing triggers below it.
fn you_draw_at_level_three(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    if class::level(q, me.source) >= 3 { triggers::you_draw_a_card(q, me, event) } else { None }
}

/// "You have no maximum hand size" (CR 402.2, 514.1): a static ability of the Class at level 1, so it holds for its
/// controller alone, from the moment it is on the battlefield and for as long as it stays there.
/// "When this Class becomes level 2, draw two cards" (CR 717.2a, 603.2).
/// "Whenever you draw a card, put a +1/+1 counter on target creature you control" (CR 121.2, 122.1a), from level 3: each
/// card drawn triggers it once, each choosing its own target.
pub static CARD: CardDef = CardDef {
    abilities: &[
        class::level_two("{2}{U}", "{2}{U}: Level 2"),
        triggered(class::BECOMES_LEVEL_TWO, |g, item| effects::draw(g, item, 2), "When this Class becomes level 2, draw two cards."),
        class::level_three("{4}{U}", "{4}{U}: Level 3"),
        triggered(
            when_asked(EventMask::DREW, you_draw_at_level_three),
            effects::plus_one_counter_on_target,
            "Whenever you draw a card, put a +1/+1 counter on target creature you control.",
        )
        .targets(&[targets::CREATURE_YOU_CONTROL]),
    ],
    play_rules: &[PlayRule::MaximumHandSize(None)],
    ..oracle::WIZARD_CLASS
};
