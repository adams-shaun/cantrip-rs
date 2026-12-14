use cantrip_api::pay::{Act, Does, PayRule, Take, Zones};
use cantrip_api::*;
use cantrip_mechanics::{boast, cast_from_your_hand, choose, effects};
use cantrip_oracle as oracle;

/// "Whenever you cast a black spell from your hand" (CR 601.2a, 603.2, 109.5): the spell is its controller's, black as it is on the
/// stack (CR 601.2i), and cast from their own hand (`cast_from_your_hand`), not another player's (CR 400.3). A copy was not cast.
fn you_cast_a_black_spell_from_your_hand(q: &dyn Query, me: &Asker, event: &Event) -> Option<Fired> {
    match event {
        Event::SpellCast { spell, player, .. }
            if *player == me.controller && cast_from_your_hand(q, *spell, me.controller) && q.chars(*spell).colors.has(q.words(me.source).color(Color::Black)) =>
        {
            Fired::PLAIN
        }
        _ => None,
    }
}

/// "Exile any number of black cards from your graveyard with fifteen or more black mana symbols among their mana costs" (CR 601.2h
/// by way of 602.2b), the symbols counted as devotion counts them (CR 700.5). Both color words are words of Zemo's text, which a
/// text-changing effect changes (CR 612.2).
static BLACK_SYMBOLS: PayRule = PayRule {
    does: Does::new(Act::Remove, Zones::GRAVEYARD, Zones::EXILE),
    takes: |q, p| {
        let black = q.words(p.asker.source).color(Color::Black);
        let mut cards = p.graveyard(q);
        cards.retain(|&c| q.chars(c).colors.has(black));
        Take::adding_up(cards, SYMBOLS[black as usize], p.n, |c| q.mana_symbols(c, black) as i32)
    },
    pay: |g, p, chosen| Ok(Some(p.exile(g, chosen))),
    words: |q, p| format!("Exile cards with {} or more {}", p.n, SYMBOLS[q.words(p.asker.source).color(Color::Black) as usize]),
    ..PayRule::NOTHING
};

const SYMBOLS: [&str; 5] = ["white mana symbols", "blue mana symbols", "black mana symbols", "red mana symbols", "green mana symbols"];

/// "Copy those exiled cards. You may cast up to three of the copies without paying their mana costs" (CR 707.12, 608.2g): the
/// cards this activation's cost exiled (`Query::cost_objects`, CR 602.2b), those still in exile as it resolves, each cast as a copy
/// of the exiled card, which a permanent spell resolves into as a token (CR 707.10f) and which ceases to exist if it is not cast
/// (CR 704.5e). Chosen one at a time, and a copy is cast once: the card is left in exile, but its copy is spent.
fn copy_the_exiled_cards_and_cast_up_to_three(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let mut found: Vec<ObjectId> = g.cost_objects(item).iter().copied().filter(|&c| is_live(g, c)).collect();
    let mut cast = 0;
    while cast < 3 {
        let mut castable: Vec<ObjectId> = Vec::new();
        for &c in &found {
            if !g.cast_ways_during_resolution(c).is_empty() {
                castable.push(c);
            }
        }
        let rule = Selection::listed(Count::UpTo(1), &found, castable);
        let chosen = choose::select(g, you, item.object, Purpose::CastCopyFree, found.clone(), rule)?;
        let Some(&card) = chosen.first() else { return Ok(()) };
        // The face is chosen before the spell is put onto the stack (CR 709.3), asked only when there is a choice.
        let ways = g.cast_ways_during_resolution(card);
        let Some(way) = choose::cast_way(g, you, card, ways)? else { return Ok(()) };
        let terms = CastTerms { instead: Some(ManaCost::ZERO), copy: true, way: Some(way.way), ..CastTerms::default() };
        // A cast the player gives up is undone (CR 734.1): the copy is not cast and counts for nothing, and they may choose again.
        if g.cast_during_resolution_as(card, terms)? {
            found.retain(|&c| c != card);
            cast += 1;
        }
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    abilities: &[
        triggered(
            when_asked(EventMask::SPELL_CAST, you_cast_a_black_spell_from_your_hand),
            effects::this_connives,
            "Whenever you cast a black spell from your hand, Baron Helmut Zemo connives. (Draw a card, then discard a card. If you discarded a nonland card, put a +1/+1 counter on this creature.)",
        ),
        boast::ability(
            "Boast \u{2014} Exile any number of black cards from your graveyard with fifteen or more black mana symbols among their mana costs: Copy those exiled cards. You may cast up to three of the copies without paying their mana costs. (Activate only if this creature attacked this turn and only once each turn.)",
            part(&BLACK_SYMBOLS, 15),
            &[],
            copy_the_exiled_cards_and_cast_up_to_three,
        ),
    ],
    ..oracle::BARON_HELMUT_ZEMO
};
