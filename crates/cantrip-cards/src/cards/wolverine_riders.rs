use cantrip_api::*;
use cantrip_mechanics::triggers::{self, EACH_UPKEEP};
use cantrip_mechanics::{effects, lands, tokens};
use cantrip_oracle as oracle;

/// "At the beginning of each upkeep, create a 1/1 green Elf Warrior creature token." (CR 503.1, 111.1, 701.7a): every player's upkeep,
/// the token created under the control of the ability's controller. "Whenever another Elf you control enters, you gain life equal to
/// its toughness." (CR 603.2, 119.3, 608.2h): the token is an Elf itself, so each one it makes gains 1 life; the toughness is read as
/// the ability resolves, or as the Elf last was on the battlefield if it has left (the 2021-02-05 ruling).
pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(EACH_UPKEEP, tokens::create_an_elf_warrior, "At the beginning of each upkeep, create a 1/1 green Elf Warrior creature token."),
        triggered(
            when_asked(EventMask::ZONE_CHANGE, triggers::another_of_subtype_you_control_enters::<{ lands::sub(Subtype::Elf) }>),
            effects::gain_life_equal_to_subject_toughness,
            "Whenever another Elf you control enters, you gain life equal to its toughness.",
        ),
    ],
    ..oracle::WOLVERINE_RIDERS
};

pub static EXTRA: &[&CardDef] = &[&tokens::ELF_WARRIOR];
