use cantrip_api::*;
use cantrip_mechanics::{effects, statics, station, targets, triggers};
use cantrip_oracle as oracle;

const EIGHT_PLUS: &str = "8+ | Flying, vigilance, haste\nWhenever you sacrifice a land, each opponent loses 2 life.";

/// "Flying, vigilance, haste" and the sacrifice trigger are granted by the 8+ striation, not printed (CR 722.2a): in one layer 6 part that continues
/// the layer 4 type change (CR 613.6).
fn have_flying_vigilance_haste_and_the_sacrifice_trigger(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    chars.keywords = chars.keywords.with(Keyword::Flying).with(Keyword::Vigilance).with(Keyword::Haste);
    station::has::<1>(view, source, chars);
}

/// "Draw two cards. You may play an additional land this turn." (CR 121.1, 305.2): the draw is done before the permission
/// begins (CR 608.2c); the permission lasts until end of turn, adds to every other effect that does the same, and lets nothing
/// be played on another player's turn (CR 305.3).
fn draw_two_and_play_an_additional_land(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::draw(g, item, 2)?;
    g.end_sentence();
    g.additional_land_plays(item, 1);
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        station::ability(
            "Station (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery. It's an artifact creature at 8+.)",
        ),
    ],
    // The abilities of the striations (CR 722.2a), in order: the 2+ activated ability, and the trigger printed after the 8+ line
    // with no station symbol of its own: it is printed within that striation, so it is part of its static ability (CR 722.2).
    delayed: &[
        ability(
            cost("{1}").and(TAP).and(sacrifice(1, targets::filters::land)),
            draw_two_and_play_an_additional_land,
            "{1}, {T}, Sacrifice a land: Draw two cards. You may play an additional land this turn.",
        ),
        triggered(
            triggers::YOU_SACRIFICE_A_LAND,
            effects::each_opponent_loses_2_life,
            "Whenever you sacrifice a land, each opponent loses 2 life.",
        ),
    ],
    statics: &[
        static_ability(
            Layer::Ability,
            station::charged::<2>,
            station::has::<0>,
            "2+ | {1}, {T}, Sacrifice a land: Draw two cards. You may play an additional land this turn.",
        ),
        static_ability(Layer::Type, station::charged::<8>, station::is_a_creature, EIGHT_PLUS),
        // The other two parts continue the type change (CR 613.6): they apply to what it applied to, so the eight counters are
        // read once, in the first.
        static_ability(Layer::Ability, statics::itself, have_flying_vigilance_haste_and_the_sacrifice_trigger, EIGHT_PLUS).continues(),
        static_ability(Layer::PtSet, statics::itself, statics::base_pt::<6, 7>, EIGHT_PLUS).continues(),
    ],
    ..oracle::HEARTHHULL_THE_WORLDSEED
};
