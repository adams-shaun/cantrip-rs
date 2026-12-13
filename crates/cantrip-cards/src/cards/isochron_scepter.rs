use cantrip_api::select::part;
use cantrip_api::*;
use cantrip_mechanics::select::{self, Part, Selection};
use cantrip_mechanics::{choose, effects, hand, triggers::THIS_ENTERS};
use cantrip_oracle as oracle;

/// "An instant card with mana value 2 or less" (CR 205.2a, 202.3): a card with the instant type as it is in the hand, its mana
/// value read there.
fn instant_with_mana_value_2_or_less(q: &dyn Query, choice: &Choice, _: u32) -> Verdict {
    Verdict::each(choice, |card| q.chars(card).is(CardType::Instant) && q.mana_value(card) <= 2)
}

const INSTANT_MV_2_OR_LESS: Part = part(&(instant_with_mana_value_2_or_less as SelectFn), 0, "");

/// "You may exile an instant card": up to one.
const EXILE_UP_TO_ONE: Selection = Selection::of(select::up_to(1), &[INSTANT_MV_2_OR_LESS]).called("instant with mana value 2 or less");

/// Imprint (CR 607.2a): "you may exile an instant card with mana value 2 or less from your hand", exiled with this artifact.
fn imprint(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    hand::exile_from_your_hand_with(g, item, EXILE_UP_TO_ONE)?;
    Ok(())
}

const COPY_IT: Question = Question::new("Copy", "copy the exiled card?", "If you do, you may then cast the copy without paying its mana cost", "Copy it", "Don't copy");

/// "You may copy the exiled card. If you do, you may cast the copy without paying its mana cost" (CR 707.12, 608.2g): the cards
/// exiled with this artifact (CR 607.2a), still there as the ability resolves, whether or not the artifact is (the rulings). With
/// no such card (it has left exile, CR 400.7) nothing is copied. The imprint triggering more than once (Panharmonicon, CR 603.2d)
/// exiles a card with each instance, and "the exiled card" is then each of them (CR 607.3): one "you may" copies them all, and
/// "you create copies of both cards and can cast none, one, or both of the copies in any order" (Panharmonicon's ruling), each
/// cast without paying its mana cost as this resolves (CR 707.12a); a copy not cast ceases to exist (CR 707.10a, 704.5e).
fn copy_the_exiled_card(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let exiled = g.exiled_with(g.linked(item));
    if exiled.is_empty() || !effects::ask_may(g, item.controller, item.object, Purpose::Ask(&COPY_IT))? {
        return Ok(());
    }
    let copies: Vec<ObjectId> = exiled.into_iter().filter_map(|card| g.create_copy_in_exile(card, item.controller)).collect();
    choose::cast_any_number_free(g, item.controller, item.object, &copies)
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(THIS_ENTERS, imprint, "Imprint \u{2014} When this artifact enters, you may exile an instant card with mana value 2 or less from your hand."),
        ability(cost("{2}, {T}"), copy_the_exiled_card, "{2}, {T}: You may copy the exiled card. If you do, you may cast the copy without paying its mana cost."),
    ],
    ..oracle::ISOCHRON_SCEPTER
};
