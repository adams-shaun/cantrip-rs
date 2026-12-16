use cantrip_api::select::{Choice, SelectFn, Verdict};
use cantrip_api::*;
use cantrip_mechanics::{choose, select, triggers};
use cantrip_oracle as oracle;

/// Blue creatures don't untap during their controllers' untap steps (CR 502.3).
fn blue_creatures_dont_untap(q: &dyn Query, asker: &Asker, id: ObjectId) -> bool {
    q.chars(id).colors.has(q.words(asker.source).color(Color::Blue))
        && q.chars(id).is(CardType::Creature)
}

fn tapped_blue_creature(q: &dyn Query, choice: &Choice, _: u32) -> Verdict {
    Verdict::each(choice, |id| {
        q.obj(id).tapped
            && q.chars(id).is(CardType::Creature)
            && q.chars(id).colors.has(q.words(choice.source).color(Color::Blue))
    })
}

/// Choose creatures and pay for them; if paid, untap them (CR 608.2d, 118.12).
fn upkeep(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(player) = item.subject.player() else { return Ok(()) };
    let among = g.permanents_of(player);
    // Its "blue" is read through this permanent's words where it is shown (`Request::words`, CR 612).
    let rule = select::cards(select::up_to(among.len() as u32))
        .with(select::part(&(tapped_blue_creature as SelectFn), 0, ""))
        .called("tapped blue creature");
    let chosen = choose::select(g, player, item.object, Purpose::Choose, among, rule)?;
    let paid = !chosen.is_empty()
        && g.may_pay(g.item_asker(item, player), item.object, Cost::mana(generic(4 * chosen.len() as u32)), &PAY_QUESTION)?;
    g.end_sentence();
    if paid {
        g.untap_together(&chosen);
    }
    Ok(())
}

static PAY_QUESTION: Question = Question::new("Pay", "pay {cost}?", "", "Pay {cost}", "Decline");

pub static CARD: CardDef = CardDef {
    abilities: &[triggered(
        triggers::EACH_PLAYERS_UPKEEP,
        upkeep,
        "At the beginning of each player's upkeep, that player may choose any number of tapped blue creatures they control and pay {4} for each creature chosen this way. If the player does, untap those creatures.",
    )],
    untap_bans: &[blue_creatures_dont_untap],
    ..oracle::MAGNETIC_MOUNTAIN
};
