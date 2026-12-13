use cantrip_api::*;
use cantrip_mechanics::targets::{self, filters::land};
use cantrip_mechanics::{history, station, statics};
use cantrip_oracle as oracle;

/// The 3+ striation (CR 722.2a): while it has three or more charge counters it has the play rule.
const THREE_PLUS: &str = "3+ | You may play an additional land on each of your turns.";

/// The 8+ striation makes this a 4/4 artifact creature with flying and the graveyard permission while it has eight charge
/// counters (CR 722.2b).
const EIGHT_PLUS: &str = "8+ | Flying";

const PERMISSION: &str =
    "Once during each of your turns, you may cast a permanent spell from your graveyard by sacrificing a land in addition to paying its other costs.";

/// "Once during each of your turns, you may cast a permanent spell from your graveyard by sacrificing a land in addition to
/// paying its other costs" (CR 601.3, 604.1, 118.8): a permission (`GrantedWay::permission`), so the spell is cast for its
/// mana cost or an alternative cost, the land owed on top (`GrantedWay::additional`, CR 601.2b, 601.2h), and at the time its
/// own type allows (the ruling: a creature spell only in its caster's main phase with the stack empty). Only for the
/// Spacecraft's controller, on their own turn, from their own graveyard (`GrantedWay::from`), and used up by a cast by it this
/// turn, which the history records as made by this permanent (`Cast::by`). The face cast is judged as the spell it would
/// be (CR 709.3a, 716.3a): a permanent spell (CR 110.4b; a land is never a spell, CR 305.9).
fn cast_a_permanent_spell(q: &dyn Query, asker: &Asker, card: ObjectId, player: PlayerId) -> Option<Cost> {
    if player != asker.controller || q.state().turn.active != player {
        return None;
    }
    let c = q.chars(card);
    if !targets::is_permanent_card(&c) || history::permission_used_this_turn(q, asker.source) {
        return None;
    }
    Some(Cost::mana(q.card(c.card).cost))
}

/// The 8+ striation's layer 6 part (CR 722.2b, 613.6): flying and the permission, together, so that both continue the one
/// effect that began in layer 4 (an older "loses all abilities" takes neither, a newer one both, CR 613.7).
fn flying_and_the_permission(view: &dyn LayerQuery, source: ObjectId, chars: &mut Chars) {
    statics::have_flying(view, source, chars);
    station::has::<1>(view, source, chars);
}

pub static CARD: CardDef = CardDef {
    abilities: &[station::ability(
        "Station (Tap another creature you control: Put charge counters equal to its power on this Spacecraft. Station only as a sorcery. It's an artifact creature at 8+.)",
    )],
    statics: &[
        static_ability(Layer::Ability, station::charged::<3>, station::has::<0>, THREE_PLUS),
        static_ability(Layer::Type, station::charged::<8>, station::is_a_creature, EIGHT_PLUS),
        static_ability(Layer::Ability, station::charged::<8>, flying_and_the_permission, EIGHT_PLUS).continues(),
        static_ability(Layer::PtSet, station::charged::<8>, statics::base_pt::<4, 4>, EIGHT_PLUS).continues(),
    ],
    // The abilities of the striations (CR 722.2a): "You may play an additional land on each of your turns" (CR 305.2) at 3+,
    // and the graveyard permission at 8+.
    delayed: &[
        granted_play_rule(PlayRule::ExtraLandPlays(1), "You may play an additional land on each of your turns."),
        granted_way(GrantedWay { text: PERMISSION, cost: cast_a_permanent_spell, permission: true, additional: sacrifice(1, land), ..GrantedWay::CAST }),
    ],
    ..oracle::EXPLORATION_BROODSHIP
};
