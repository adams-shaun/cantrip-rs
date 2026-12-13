use cantrip_api::*;
use cantrip_mechanics::{effects, lands, statics, targets, tokens};
use cantrip_oracle as oracle;

/// "target Elf" (CR 115.1, 205.3m): a permanent on the battlefield, any controller's, that is an Elf as the layers made it (Elf
/// read through the words of this card's text, CR 612.2). The text names no card type, so a noncreature Elf is legal too; Tyvar
/// himself, a Tyvar and no Elf, is not.
fn elf(q: &dyn Query, asker: &Asker, t: Target) -> bool {
    targets::permanent_of_any_subtype(q, asker, t, &[Subtype::Elf])
}

/// +1: "Put a +1/+1 counter on up to one target Elf. Untap it. It gains deathtouch until end of turn." (CR 122.1, 701.26b, 611.2a):
/// with no target chosen, or the one target illegal, nothing happens (CR 608.2b).
fn plus_one(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(elf) = targets::object(g, item, 0) else { return Ok(()) };
    g.add_counters(elf, CounterKind::PlusOne, 1);
    g.untap(elf);
    effects::gain_until_end_of_turn(g, item.object, elf, Keyword::Deathtouch);
    Ok(())
}

/// −6: "You get an emblem with ..." (CR 114.2).
fn emblem(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    tokens::create_emblem(g, item.controller, &EMBLEM);
    Ok(())
}

/// The emblem's "Whenever you cast an Elf spell, it gains haste until end of turn and you draw two cards." (CR 114.4: it functions
/// from the command zone; 611.2a, 400.7a: the haste is given to the spell on the stack and carries over to the permanent it becomes.)
fn haste_and_draw(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Target::Object(spell) = item.subject else { return Ok(()) };
    effects::gain_until_end_of_turn(g, item.object, spell, Keyword::Haste);
    g.draw(item.controller, 2);
    Ok(())
}

/// "Whenever you cast an Elf spell" (CR 603.2, 601.2i): a spell its controller casts that is an Elf as it is on the stack, Elf read
/// through the words of the emblem's text (CR 612.2). The spell rides along as the trigger's subject ("it").
fn elf_spell_you_cast(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { spell, player, .. } if *player == me.controller && q.chars(*spell).has_subtype(q.words(me.source).subtype(Subtype::Elf)) => {
            Fired::about(Target::Object(*spell))
        }
        _ => None,
    }
}

pub static EMBLEM: CardDef = CardDef {
    name: "Tyvar Kell emblem",
    has_cost: false,
    text: "Whenever you cast an Elf spell, it gains haste until end of turn and you draw two cards.",
    abilities: &[triggered(
        when_asked(EventMask::SPELL_CAST, elf_spell_you_cast),
        haste_and_draw,
        "Whenever you cast an Elf spell, it gains haste until end of turn and you draw two cards.",
    )],
    ..CardDef::BLANK
};

/// "Elves you control have '{T}: Add {B}.'" (CR 613.1f, layer 6): a mana ability each Elf is given, the Elf itself its source
/// (CR 113.7); a noncreature Elf is given it too, and Tyvar is no Elf.
pub static CARD: CardDef = CardDef {
    delayed: &[mana_ability(TAP, add(Mana::B), "{T}: Add {B}.")],
    statics: &[static_ability(
        Layer::Ability,
        statics::your_of_subtype::<{ lands::sub(Subtype::Elf) }>,
        statics::grant_delayed_ability,
        "Elves you control have \"{T}: Add {B}.\"",
    )],
    abilities: &[
        ability(loyalty(1), plus_one, "+1: Put a +1/+1 counter on up to one target Elf. Untap it. It gains deathtouch until end of turn.")
            .targets(&[target(elf).optional()]),
        ability(loyalty(0), tokens::create_an_elf_warrior, "0: Create a 1/1 green Elf Warrior creature token."),
        ability(
            loyalty(-6),
            emblem,
            "\u{2212}6: You get an emblem with \"Whenever you cast an Elf spell, it gains haste until end of turn and you draw two cards.\"",
        ),
    ],
    ..oracle::TYVAR_KELL
};

pub static EXTRA: &[&CardDef] = &[&tokens::ELF_WARRIOR, &EMBLEM];
