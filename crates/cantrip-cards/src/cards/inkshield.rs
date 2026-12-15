use cantrip_api::*;
use cantrip_mechanics::{prevention, tokens};
use cantrip_oracle as oracle;

/// "Prevent all combat damage that would be dealt to you this turn" (CR 615.1, 611.2): a prevention effect until end of turn,
/// of combat damage dealt to the spell's controller - not to their creatures or planeswalkers. It exists only once Inkshield
/// resolves (CR 615.4).
fn prevent_combat_damage_to_you(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    prevention::this_turn(g, item, Target::Player(item.controller), 0, Shield::All);
    Ok(())
}

/// "For each 1 damage prevented this way, create a 2/1 white and black Inkling creature token with flying" (CR 615.5): done
/// immediately after each damage event the effect prevented some of, by the effect's controller (CR 609.1), one token for
/// each 1 damage it prevented of that event, all together (CR 111.1). Nothing where it prevented nothing, as of damage that
/// can't be prevented (CR 615.12).
fn inklings(_: &mut dyn Game, asker: &Asker, _: ObjectId, prevented: &[Prevented]) -> Vec<Together> {
    vec![Together::CreateTokens { token: &tokens::INKLING_2_1, player: asker.controller, count: Prevented::total(prevented) }]
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[], prevent_combat_damage_to_you),
    granted_preventions: &[GrantedPreventionDef {
        then: Some(inklings),
        ..prevention::COMBAT_DAMAGE.text(
            "Prevent all combat damage that would be dealt to you this turn. For each 1 damage prevented this way, create a 2/1 white and black Inkling creature token with flying.",
        )
    }],
    ..oracle::INKSHIELD
};

pub static EXTRA: &[&CardDef] = &[&tokens::INKLING_2_1];
