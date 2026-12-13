use cantrip_api::*;
use cantrip_mechanics::{commander, effects, tokens};
use cantrip_oracle as oracle;

/// "Create a 1/1 colorless Borg artifact creature token for each attacking creature." (CR 111.1, 506.3, 608.2c): every
/// creature attacking any player, planeswalker or battle, counted as the mode resolves.
fn create_borg_for_each_attacker(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let attackers = g.state().attackers.len() as u32;
    tokens::create(g, item.controller, &tokens::BORG, attackers)?;
    Ok(())
}

/// "Draw a card for each attacking creature." (CR 121.1, 506.3, 608.2c): counted as the mode resolves.
fn draw_for_each_attacker(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let attackers = g.state().attackers.len() as u32;
    effects::draw(g, item, attackers)
}

/// "Choose one. If you control a commander as you cast this spell, you may choose both instead." (CR 601.2b, 700.2):
/// one mode normally, either or both while the condition holds as the modes are chosen. The modes run in printed order
/// (CR 608.2c).
static MODAL: ModalDef = modes(&[
    mode(create_borg_for_each_attacker, "Create a 1/1 colorless Borg artifact creature token for each attacking creature."),
    mode(draw_for_each_attacker, "Draw a card for each attacking creature."),
])
.up_to_if(commander::you_control_a_commander, 2);

pub static CARD: CardDef = CardDef {
    spell: Some(SpellDef::MODAL),
    modal: Some(&MODAL),
    ..oracle::COLLECTIVE_OVERRIDE
};

pub static EXTRA: &[&CardDef] = &[&tokens::BORG];
