use cantrip_api::*;
use cantrip_mechanics::{effects, triggers::THIS_TAKES_DAMAGE};
use cantrip_oracle as oracle;

fn draw_a_card(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    effects::draw(g, item, 1)
}

/// Enrage is an ability word (CR 207.2c): "is dealt damage" triggers once for the damage dealt to it at once, however many
/// sources dealt it (CR 510.2, 603.2c), and lethal damage still triggers it (CR 603.10, 704.3). The player who draws is the one
/// who controlled this creature as the ability triggered (CR 113.8, 603.3a).
pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        THIS_TAKES_DAMAGE,
        draw_a_card,
        "Enrage \u{2014} Whenever this creature is dealt damage, draw a card.",
    )],
    ..oracle::RIPJAW_RAPTOR
};
