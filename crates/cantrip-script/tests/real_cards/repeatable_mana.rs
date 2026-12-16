//! What looks payable counts a mana ability without {T} as many times as its cost can be paid (CR 602.2, 605): Ashnod's Altar
//! with four creatures makes {C}{C} four times, and Myr Battlesphere ({7}) looks payable; with three it does not. A creature
//! two altars could sacrifice is sacrificed to one of them only. Every play is offered whatever it costs
//! (docs/engine-design.md, "Payments as parts"); this is the naive guess a client lights it by (`looks_payable`).

use std::sync::OnceLock;

use cantrip_engine::*;

/// An instant costing {U}{U}{U}{U}.
static FOUR_BLUE: CardDef = CardDef {
    name: "Probe Four Blue",
    cost: ManaCost { symbols: [0, 4, 0, 0, 0, 0], ..ManaCost::ZERO },
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |_, _| Ok(())),
    ..CardDef::BLANK
};
/// An instant costing {3}{U}.
static THREE_AND_BLUE: CardDef = CardDef {
    name: "Probe Three And Blue",
    cost: ManaCost { generic: 3, symbols: [0, 1, 0, 0, 0, 0], ..ManaCost::ZERO },
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |_, _| Ok(())),
    ..CardDef::BLANK
};

/// An instant costing {W}.
static ONE_WHITE: CardDef = CardDef {
    name: "Probe One White",
    cost: ManaCost { symbols: [1, 0, 0, 0, 0, 0], ..ManaCost::ZERO },
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |_, _| Ok(())),
    ..CardDef::BLANK
};
/// An instant costing {G}{G}.
static TWO_GREEN: CardDef = CardDef {
    name: "Probe Two Green",
    cost: ManaCost { symbols: [0, 0, 0, 0, 2, 0], ..ManaCost::ZERO },
    types: TypeSet::of(&[CardType::Instant]),
    spell: spell(&[], |_, _| Ok(())),
    ..CardDef::BLANK
};

fn nothing(_: &mut dyn cantrip_api::Game, _: &StackItem) -> Result<(), Suspend> {
    Ok(())
}

/// An artifact with "{4}, {T}: Do nothing."
static TAPPER: CardDef = CardDef {
    name: "Probe Tapper",
    types: TypeSet::of(&[CardType::Artifact]),
    abilities: &[ability(cost("{4}, {T}"), nothing, "{4}, {T}: Do nothing.")],
    ..CardDef::BLANK
};

static BEAR: CardDef = CardDef { name: "Probe Bear", types: TypeSet::of(&[CardType::Creature]), power: Some(2), toughness: Some(2), ..CardDef::BLANK };

fn table() -> &'static CardTable {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    TABLE.get_or_init(|| CardTable::new(cantrip_cards::all().into_iter().chain([&BEAR, &FOUR_BLUE, &THREE_AND_BLUE, &ONE_WHITE, &TWO_GREEN, &TAPPER])))
}

/// Whether, with `permanents` on Bot1's battlefield and `card` in hand, `card` looks payable at Bot1's first main phase - it is
/// offered whatever it costs.
fn offered(permanents: &[&str], card: &str) -> bool {
    offered_as(permanents, card, ActionKind::CastSpell)
}

/// `offered`, for an option of `kind` whose source is named `card`, in hand or on the battlefield.
fn offered_as(permanents: &[&str], card: &str, kind: ActionKind) -> bool {
    let find = |name: &str| table().find(name).unwrap_or_else(|| panic!("no card {name}"));
    let mut deck = vec![find(card)];
    deck.extend(vec![find("Island"); 29]);
    let mut game = Game::new(table(), &Setup { decks: vec![deck, vec![find("Island"); 30]], seed: 1, shuffle: false, opening_chooser: None, ..Default::default() });
    for name in permanents {
        let id = game.state.push_obj(Obj::new(find(name), PlayerId(0), Zone::BATTLEFIELD));
        game.state.zone_push(Zone::BATTLEFIELD, id);
    }
    for _ in 0..50 {
        game.run();
        let request = game.pending().cloned().expect("a question");
        if let RequestKind::Priority { options } = &request.kind
            && request.player == PlayerId(0)
            && game.state.turn.step() == Step::PrecombatMain
        {
            let option = options.iter().find(|o| o.kind == kind && o.source.is_some_and(|c| game.name(c) == card)).expect("offered whatever it costs");
            return looks_payable(&Advice::new(&game), PlayerId(0), option);
        }
        game.answer(request.id, request.player, Answer::Pass).unwrap();
    }
    panic!("no main phase");
}

#[test]
fn ashnods_altar_with_four_creatures_offers_myr_battlesphere() {
    assert!(offered(&["Ashnod's Altar", "Probe Bear", "Probe Bear", "Probe Bear", "Probe Bear"], "Myr Battlesphere"));
    assert!(!offered(&["Ashnod's Altar", "Probe Bear", "Probe Bear", "Probe Bear"], "Myr Battlesphere"));
}

/// Two altars, three creatures: each creature is sacrificed once, to one altar ({C}{C} or one mana of any color), so at
/// most six mana - {7} is not offered, though counting each altar once per creature would make twelve.
#[test]
fn a_creature_two_altars_could_sacrifice_is_counted_once() {
    assert!(!offered(&["Ashnod's Altar", "Phyrexian Altar", "Probe Bear", "Probe Bear", "Probe Bear"], "Myr Battlesphere"));
    assert!(offered(&["Ashnod's Altar", "Phyrexian Altar", "Probe Bear", "Probe Bear", "Probe Bear", "Probe Bear"], "Myr Battlesphere"));
}

/// Urza, Lord High Artificer's "Tap an untapped artifact you control: Add {U}" is activated once for each untapped artifact,
/// which it taps as the artifact's own {T} would: four Moxen make {U}{U}{U}{U} through Urza, and three make three mana, not
/// four - each Mox tapped once, for its own color or for Urza's blue.
#[test]
fn urza_taps_each_untapped_artifact_once_for_blue() {
    let moxen = ["Mox Ruby", "Mox Jet", "Mox Pearl", "Mox Sapphire"];
    let board = |n: usize| std::iter::once("Urza, Lord High Artificer").chain(moxen.iter().copied().take(n)).collect::<Vec<_>>();
    assert!(offered(&board(4), "Probe Four Blue"));
    assert!(!offered(&board(3), "Probe Three And Blue"));
    assert!(offered(&board(4), "Probe Three And Blue"));
}

/// Squandered Resources adds a type the land it sacrifices could produce (CR 106.7), that land's own: with a Forest and an
/// Island, never {W}; and the Forest may be tapped for {G} and then sacrificed for {G}.
#[test]
fn squandered_resources_adds_what_each_land_could_produce() {
    assert!(!offered(&["Squandered Resources", "Forest", "Island"], "Probe One White"));
    assert!(offered(&["Squandered Resources", "Forest", "Island"], "Probe Two Green"));
}

/// An artifact whose own {T} is in the cost being paid is not sacrificed for mana to pay it (CR 602.2b, 605.3b): Krark-Clan
/// Ironworks and Probe Tapper make {C}{C} (the Ironworks itself), not {4}, for Probe Tapper's "{4}, {T}".
#[test]
fn a_permanent_tapped_for_the_cost_is_not_sacrificed_to_pay_it() {
    assert!(!offered_as(&["Krark-Clan Ironworks", "Probe Tapper"], "Probe Tapper", ActionKind::ActivateAbility));
    assert!(offered_as(&["Krark-Clan Ironworks", "Probe Tapper", "Mox Pearl"], "Probe Tapper", ActionKind::ActivateAbility));
}
