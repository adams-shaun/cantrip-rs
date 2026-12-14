use cantrip_api::*;
use cantrip_mechanics::{copy, graveyards};
use cantrip_oracle as oracle;

const ASK: Question = Question::new(
    "CopyAsEnters",
    "enter as a copy of a creature card in a graveyard?",
    "When you do, that card is exiled. If you don't, it enters as itself",
    "Choose a card",
    "Enter as itself",
);

/// Every creature card in every graveyard (CR 608.2d): chosen rather than targeted, so an opponent's graveyard is as available
/// as your own.
fn copyable(g: &dyn Game) -> Vec<ObjectId> {
    graveyards::creature_cards_in_graveyards(g).collect()
}

/// Mind Swap: "You may have Superior Spider-Man enter as a copy of any creature card in a graveyard, except his name is Superior
/// Spider-Man and he's a 4/4 Spider Human Hero in addition to his other types. When you do, exile that card." A copy as he
/// enters (CR 614.1c, 707.1); the exceptions are part of the copy's own copiable values (CR 707.9b), and the stated power and
/// toughness mean a defining ability of the copied card is not copied (CR 707.9d). Nothing is asked when no graveyard has a
/// creature card. "When you do" is a linked reflexive trigger (CR 603.11, 603.12) that exiles that card; it doesn't trigger if another
/// copy effect is applied to him next (a Clone card's, CR 707.9g).
fn mind_swap(g: &mut dyn Game, entry: &mut Entering) -> Result<(), Suspend> {
    let entering = entry.object;
    let cards = copyable(g);
    let exception = |q: &dyn Query, copy: Copiable| {
        let words = q.words(entering);
        copy.named("Superior Spider-Man")
            .sized(4, 4)
            .with_subtype(words.subtype(Subtype::Spider))
            .with_subtype(words.subtype(Subtype::Human))
            .with_subtype(words.subtype(Subtype::Hero))
    };
    let when_you_do = CopyAlso { when_you_do: Some(AbilityRef::delayed(g.card_id(&CARD), 0)), ..CopyAlso::NONE };
    copy::enter_as_copy_and(g, entry, &cards, exception, when_you_do, &ASK).map(|_| ())
}

/// When you do, exile that card: nothing if it has left the graveyard by now, being a new object (CR 400.7).
fn exile_that_card(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Target::Object(card) = item.subject
        && is_live(g, card)
        && g.obj(card).zone.is(ZoneKind::Graveyard)
    {
        g.exile(card);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    enters_as_copy: Some(mind_swap),
    delayed: &[delayed_trigger(exile_that_card, "When you do, exile that card.")],
    ..oracle::SUPERIOR_SPIDER_MAN
};
