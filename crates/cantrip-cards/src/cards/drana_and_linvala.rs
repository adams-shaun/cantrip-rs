use cantrip_api::*;
use cantrip_mechanics::statics::{grant_activated_abilities_of_permanents, itself};
use cantrip_oracle as oracle;

/// "Activated abilities of creatures your opponents control can't be activated." Judged on the source as it is now, a creature
/// permanent on the battlefield an opponent of this permanent's controller controls (CR 602.5, 109.2, 109.5): a mana ability is an
/// activated ability too (CR 605.1a), so it is barred as well. The abilities this permanent has from the next sentence are its
/// own, its controller's creature's, so they are not barred; the opposing Drana and Linvala bars them on its side the same way.
fn opposing_creatures_cant_activate(q: &dyn Query, asker: &Asker, _: PlayerId, source: ObjectId, _: &ActivatedDef) -> bool {
    !(q.is_on_battlefield(source) && q.chars(source).is(CardType::Creature) && q.controller(source) != asker.controller)
}

/// "[This] has all activated abilities of all creatures your opponents control." A static ability of itself (CR 604.1, 613.1f,
/// layer 6): every activated ability - mana abilities and activated keywords among them, no triggered or static ability, nor a
/// special action (CR 116.2) - that each creature a player other than its controller controls has now, however it has it (printed,
/// or given by an effect before this one), in battlefield order. Each is its own as written, so it is the source and "this
/// creature" means it (the rulings); the same ability from two creatures is two abilities (CR 113.2c).
fn activated_abilities_of_opposing_creatures(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    let s = view.state();
    let controller = s.obj(source).controller;
    grant_activated_abilities_of_permanents(view, chars, |id| s.obj(id).controller != controller, |donor| donor.is(CardType::Creature));
}

/// "You may spend mana as though it were mana of any color to activate those abilities" (CR 609.4b): the abilities this
/// permanent's own static ability gave it - not one another effect gave it, nor another creature's.
fn those_abilities(_: &dyn Query, asker: &Asker, spending: &SpendingAsked) -> AnyMana {
    match spending.purpose {
        SpendingFor::Activating(_, ability) if spending.player == asker.controller && ability.acquisition.lent_by(asker.source) => AnyMana::Color,
        _ => AnyMana::No,
    }
}

pub static CARD: CardDef = CardDef {
    statics: &[static_ability(
        Layer::Ability,
        itself,
        activated_abilities_of_opposing_creatures,
        "This creature has all activated abilities of all creatures your opponents control.",
    )],
    activation_rules: &[opposing_creatures_cant_activate],
    spend_any_mana: &[those_abilities],
    ..oracle::DRANA_AND_LINVALA
};
