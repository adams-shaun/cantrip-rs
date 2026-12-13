use cantrip_api::*;
use cantrip_mechanics::{meld, triggers};
use cantrip_oracle as oracle;

const BRUNA: &str = "Bruna, the Fading Light";

/// "If you both own and control Gisela and a creature named Bruna, the Fading Light" (CR 603.4): asked as the ability
/// triggers and again as it resolves.
fn own_and_control_both(q: &dyn Query, asker: &Asker) -> bool {
    meld::own_and_control_both(q, asker, BRUNA)
}

/// "Exile them, then meld them into Brisela, Voice of Nightmares." (CR 701.42a, 713.1a, 608.2c)
fn exile_then_meld(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    meld::exile_then_meld(g, item, BRUNA)
}

/// "Your opponents can't cast spells with mana value 3 or less." (CR 101.2, 601.3, 202.3): a player other than the
/// permanent's controller may not cast a spell whose mana value is 3 or less, judged on the spell as it would be cast (a
/// spell with {X} may be begun if some X it could be announced with lifts the ban, CR 601.3a) and again once its proposal
/// is complete (CR 601.6), its {X} as announced (CR 202.3e).
fn opponents_cant_cast_mana_value_3_or_less(q: &dyn Query, asker: &Asker, caster: PlayerId, spell: ObjectId) -> bool {
    caster == asker.controller || q.mana_value(spell) > 3
}

/// The meld card of Bruna, the Fading Light and Gisela, the Broken Blade (CR 713.1a): a combined back face, which has no
/// characteristics outside the melded permanent (CR 713.1b). Flying, first strike, vigilance and lifelink are core keywords.
pub static BRISELA: CardDef = CardDef { spell_rules: &[opponents_cant_cast_mana_value_3_or_less], ..oracle::BRISELA_VOICE_OF_NIGHTMARES };

/// Flying, first strike and lifelink are core keywords.
pub static CARD: CardDef = CardDef {
    abilities: &[triggered(triggers::YOUR_END_STEP, exile_then_meld, "At the beginning of your end step, if you both own and control Gisela and a creature named Bruna, the Fading Light, exile them, then meld them into Brisela, Voice of Nightmares.")
        .condition(own_and_control_both)],
    meld: Some(Meld { with: BRUNA, into: &BRISELA }),
    ..oracle::GISELA_THE_BROKEN_BLADE
};
