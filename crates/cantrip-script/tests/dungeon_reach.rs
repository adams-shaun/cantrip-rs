//! Which implemented effects on objects that aren't on the battlefield reach a dungeon card, a card in the command zone (CR 309.1,
//! 309.2b): every static ability of the engine's cards that functions on objects everywhere (`StaticDef::everywhere`) is put into
//! a game, its source under the control of the dungeon's owner and having chosen red and Goblin, and the dungeon's
//! characteristics read. By their texts: Painter's Servant's "all cards that aren't on the battlefield" colors it; Mycosynth
//! Lattice's the same words make it colorless; "creature cards you own that aren't on the battlefield" (Arcane Adaptation, Conspiracy,
//! Leyline of Transformation, Maskwood Nexus) is not it, a card with the one card type dungeon (CR 309.1); and the rest are about
//! spells or cards in a graveyard.

use cantrip_engine::*;
use cantrip_state::{ChoiceRecord, Choices, Entered};

const OWNER: PlayerId = PlayerId(0);

fn put(game: &mut Game, card: CardId, zone: Zone) -> ObjectId {
    let mut obj = Obj::new(card, OWNER, zone);
    obj.timestamp = game.state.timestamp();
    let chose = Entered { color: Some(Color::Red), subtype: Some(Subtype::Goblin), ..Default::default() };
    obj.marks.choices = Choices::entered(game.cards.linked_card(card), chose);
    let id = game.state.push_obj(obj);
    game.state.zone_push(zone, id);
    game.state.see_statics();
    id
}

/// A new game with `object` - the dungeon, or an emblem - in the command zone, and then `cards`, in timestamp order, each where its abilities function: an
/// emblem in the command zone, one whose ability functions there in a graveyard, anything else on the battlefield.
fn command_object_under(table: &'static CardTable, object: CardId, cards: &[CardId]) -> Chars {
    let filler = table.find("Plains").unwrap();
    let mut game = Game::new(table, &Setup { decks: vec![vec![filler; 20], vec![filler; 20]], seed: 1, shuffle: false, ..Setup::default() });
    let object = put(&mut game, object, Zone::COMMAND);
    for &card in cards {
        let def = table.get(card);
        let zone = if def.types == TypeSet::NONE {
            Zone::COMMAND
        } else if def.statics.iter().any(|s| s.everywhere && s.from == ZoneKind::Graveyard) {
            Zone::graveyard(OWNER)
        } else {
            Zone::BATTLEFIELD
        };
        put(&mut game, card, zone);
    }
    Query::chars(&game, object)
}

fn dungeon_under(table: &'static CardTable, cards: &[CardId]) -> Chars {
    command_object_under(table, table.undercity.expect("the Undercity"), cards)
}

#[test]
fn painters_servant_alone_changes_a_dungeon_and_mycosynth_lattice_undoes_it() {
    let table: &'static CardTable = Box::leak(Box::new(CardTable::new(cantrip_cards::all())));
    let find = |name: &str| table.find(name).unwrap_or_else(|| panic!("{name}"));
    let (servant, lattice) = (find("Painter's Servant"), find("Mycosynth Lattice"));
    let plain = dungeon_under(table, &[]);
    assert!(plain.is(CardType::Dungeon) && plain.colors.is_empty());
    let painted = dungeon_under(table, &[servant]);
    assert_eq!(painted, Chars { colors: ColorSet::of(Color::Red), ..plain });

    let everywhere: Vec<CardId> =
        (0..table.cards.len() as u16).map(CardId).filter(|&c| table.get(c).statics.iter().any(|s| s.everywhere)).collect();
    for name in ["Arcane Adaptation", "Conspiracy", "Leyline of Transformation", "Maskwood Nexus", "Thrumming Stone", "Six"] {
        assert!(everywhere.contains(&find(name)), "{name}");
    }
    let changed = |before: Chars, first: &[CardId]| -> Vec<&'static str> {
        everywhere
            .iter()
            .filter(|&&card| dungeon_under(table, &[first, &[card]].concat()) != before)
            .map(|&card| table.get(card).name)
            .collect()
    };
    assert_eq!(changed(plain, &[]), ["Painter's Servant"], "a colorless dungeon");
    assert_eq!(changed(painted, &[servant]), ["Mycosynth Lattice"], "a red one");
    // In timestamp order (CR 613.7).
    assert_eq!(dungeon_under(table, &[servant, lattice]), plain);
    assert_eq!(dungeon_under(table, &[lattice, servant]), painted);
    // An emblem beside it is no card (CR 114.5), so neither touches one.
    let emblem = find("Chandra, Torch of Defiance emblem");
    let plain = command_object_under(table, emblem, &[]);
    assert!(plain.types == TypeSet::NONE && plain.colors.is_empty());
    assert_eq!([&[servant][..], &[lattice], &[servant, lattice]].map(|cards| command_object_under(table, emblem, cards)), [plain; 3]);
}
