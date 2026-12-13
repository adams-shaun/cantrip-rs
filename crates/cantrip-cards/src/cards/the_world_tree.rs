use cantrip_api::*;
use cantrip_mechanics::lands::count_you_control;
use cantrip_mechanics::mana::enters_tapped;
use cantrip_mechanics::select::{self, ANY_NUMBER};
use cantrip_mechanics::{library, statics};
use cantrip_oracle as oracle;

/// "As long as you control six or more lands, lands you control" (CR 604.1, 611.3a, 613.1f) as the static's `affects`: each land
/// under the source's controller's control, while that controller controls six or more lands - The World Tree itself among
/// them - each judged as the earlier layers made it and by control, not ownership (`lands::count_you_control`). The layers ask
/// again whenever characteristics are computed, so the ability comes and goes with the sixth land.
fn your_lands_while_you_control_six_or_more_lands(q: &dyn LayerQuery, source: ObjectId, affected: ObjectId, so_far: &Chars) -> bool {
    statics::your_lands(q, source, affected, so_far) && count_you_control(q, source, &|c| c.is(CardType::Land)) >= 6
}

/// "Any number of God cards" (CR 205.3m, 701.23b).
const GOD_CARDS: select::Selection = select::Selection::of(ANY_NUMBER, &[select::subtype_card(Subtype::God)]).called("God");

/// "Search your library for any number of God cards, put them onto the battlefield, then shuffle." (CR 701.23, 701.24): a card
/// with the creature type God as it is in the library (CR 205.3m; a changeling card is every creature type, CR 702.73a; a
/// double-faced card has only its front face's characteristics there, CR 712.6a), the type read through The World Tree's words
/// (CR 612.2). None, some or all may be found (CR 701.23b); they enter untapped under its controller's control, all at once
/// (`library::find_to_battlefield`), and the library is shuffled either way.
fn search_for_gods(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    library::find_to_battlefield(g, item.controller, item.object, GOD_CARDS, false)?;
    Ok(())
}

pub static CARD: CardDef = CardDef {
    enters: Some(enters_tapped),
    abilities: &[
        mana_ability(TAP, add(Mana::G), "{T}: Add {G}."),
        ability(
            cost("{W}{W}{U}{U}{B}{B}{R}{R}{G}{G}").and(TAP).and(SACRIFICE_THIS),
            search_for_gods,
            "{W}{W}{U}{U}{B}{B}{R}{R}{G}{G}, {T}, Sacrifice this land: Search your library for any number of God cards, put them onto the battlefield, then shuffle.",
        ),
    ],
    // "{T}: Add one mana of any color.", the mana ability the lands are given: each land is its source (CR 113.7, 605.1a), so
    // it is that land's own to tap.
    delayed: &[mana_ability(TAP, add_any_color(1), "{T}: Add one mana of any color.")],
    // Layer 6 (CR 613.1f): an ability is added, nothing is taken away - the lands keep their land types and other abilities
    // (the 2021-02-05 ruling), and a land Blood Moon makes a Mountain keeps it too (CR 305.7).
    statics: &[static_ability(
        Layer::Ability,
        your_lands_while_you_control_six_or_more_lands,
        statics::grant_delayed_ability,
        "As long as you control six or more lands, lands you control have \"{T}: Add one mana of any color.\"",
    )],
    ..oracle::THE_WORLD_TREE
};
