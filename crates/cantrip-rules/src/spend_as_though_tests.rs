//! "You may spend white mana as though it were red mana" (CR 609.4b, `CardDef::spend_as_though`) over test cards: what the
//! advice of what can be cast reads (`Available::as_though`), which one type of mana stood for another reaches only its own
//! controller, and two such rules where one satisfies the other (CR 609.4a). Sunglasses of Urza's scenarios hold the
//! payments themselves, unit by unit.

use crate::actions::payable_options;
use crate::{Cx, Game, Setup};
use cantrip_api::*;

const YOU: PlayerId = PlayerId(0);
const THEY: PlayerId = PlayerId(1);

/// A spell of {R}.
static RED: CardDef = CardDef {
    name: "As Though Test Shock",
    types: TypeSet::of(&[CardType::Sorcery]),
    cost: ManaCost { symbols: [0, 0, 0, 1, 0, 0], ..ManaCost::ZERO },
    ..CardDef::BLANK
};
/// A spell of {W}{R}.
static WHITE_RED: CardDef = CardDef {
    name: "As Though Test Lightning Helix",
    types: TypeSet::of(&[CardType::Sorcery]),
    cost: ManaCost { symbols: [1, 0, 0, 1, 0, 0], ..ManaCost::ZERO },
    ..CardDef::BLANK
};
/// A spell of {G}.
static GREEN: CardDef = CardDef {
    name: "As Though Test Giant Growth",
    types: TypeSet::of(&[CardType::Sorcery]),
    cost: ManaCost { symbols: [0, 0, 0, 0, 1, 0], ..ManaCost::ZERO },
    ..CardDef::BLANK
};

/// "You may spend white mana as though it were red mana."
fn white_as_red(_: &dyn Query, asker: &Asker, player: PlayerId, mana: Mana, other: Mana) -> bool {
    player == asker.controller && mana == Mana::W && other == Mana::R
}
static SUNGLASSES: CardDef = CardDef { name: "As Though Test Sunglasses", types: TypeSet::of(&[CardType::Artifact]), spend_as_though: &[white_as_red], ..CardDef::BLANK };

/// "You may spend red mana as though it were green mana."
fn red_as_green(_: &dyn Query, asker: &Asker, player: PlayerId, mana: Mana, other: Mana) -> bool {
    player == asker.controller && mana == Mana::R && other == Mana::G
}
static GOGGLES: CardDef = CardDef { name: "As Though Test Goggles", types: TypeSet::of(&[CardType::Artifact]), spend_as_though: &[red_as_green], ..CardDef::BLANK };

fn cx(game: &mut Game) -> Cx<'_> {
    Cx { g: game, frame: usize::MAX, cursor: 0, mana_source: None, entering: None, lineage: Vec::new(), damage: None, asked_at: None, doer: None, producing: None, reached: None }
}

/// Whether `spell` is offered to you from your hand with `pool` in your pool, the permanents `yours` yours and `theirs`
/// the other player's.
fn offered(spell: &'static CardDef, yours: &[&'static CardDef], theirs: &[&'static CardDef], pool: [u32; 6]) -> bool {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new([&RED, &WHITE_RED, &GREEN, &SUNGLASSES, &GOGGLES])));
    let mut game = Game::new(table, &Setup { decks: vec![Vec::new(), Vec::new()], ..Default::default() });
    let card = game.state.push_obj(Obj::new(table.id_of(spell), YOU, Zone::hand(YOU)));
    game.state.zone_push(Zone::hand(YOU), card);
    for (player, defs) in [(YOU, yours), (THEY, theirs)] {
        for def in defs {
            let id = game.state.push_obj(Obj::new(table.id_of(def), player, Zone::BATTLEFIELD));
            game.state.zone_push(Zone::BATTLEFIELD, id);
        }
    }
    game.state.update_player(YOU, |p| p.pool = ManaPool(pool));
    game.state.update_turn(|t| {
        t.active = YOU;
        t.priority = YOU;
        t.set_step(Step::PrecombatMain);
    });
    payable_options(&mut cx(&mut game), YOU).iter().any(|o| o.kind == ActionKind::CastSpell && o.source == Some(card))
}

const W: [u32; 6] = [1, 0, 0, 0, 0, 0];
const U: [u32; 6] = [0, 1, 0, 0, 0, 0];
const WW: [u32; 6] = [2, 0, 0, 0, 0, 0];

/// CR 609.4b: white mana pays {R} for the rule's controller only, and only white mana - blue pays nothing it would not.
#[test]
fn white_mana_spent_as_though_it_were_red_pays_a_red_symbol_for_its_controller() {
    assert!(!offered(&RED, &[], &[], W), "white mana paid {{R}} with no rule");
    assert!(offered(&RED, &[&SUNGLASSES], &[], W), "white mana did not pay {{R}} as though it were red");
    assert!(!offered(&RED, &[&SUNGLASSES], &[], U), "blue mana paid {{R}}");
    assert!(!offered(&RED, &[], &[&SUNGLASSES], W), "an opponent's rule let you spend white as red");
}

/// CR 609.4b: one unit pays one symbol - a single white mana can't pay both {W} and {R}; two can.
#[test]
fn one_white_mana_does_not_pay_both_a_white_and_a_red_symbol() {
    assert!(!offered(&WHITE_RED, &[&SUNGLASSES], &[], W), "one white mana paid {{W}}{{R}}");
    assert!(offered(&WHITE_RED, &[&SUNGLASSES], &[], WW), "two white mana did not pay {{W}}{{R}}");
}

/// CR 609.4a: white as though red, and red as though green, let white be spent as though it were green; neither alone does.
#[test]
fn a_rule_that_satisfies_another_applies_with_it() {
    assert!(!offered(&GREEN, &[&SUNGLASSES], &[], W), "white paid {{G}} as though red alone");
    assert!(!offered(&GREEN, &[&GOGGLES], &[], W), "white paid {{G}} as though red with only red as green");
    assert!(offered(&GREEN, &[&SUNGLASSES, &GOGGLES], &[], W), "white as red as green did not pay {{G}}");
}
