//! Baron Helmut Zemo's boast cost (`PayRule`), asked as the engine asks it: the black cards of the payer's graveyard, each worth
//! its black mana symbols, and fifteen of them paying it.
use cantrip_api::pay::Payment;
use cantrip_api::*;
use cantrip_engine::{Game, Setup};

#[test]
fn it_takes_the_black_cards_of_the_graveyard_each_worth_its_black_symbols() {
    let table = Box::leak(Box::new(CardTable::new(cantrip_cards::all())));
    let mut game = Game::new(table, &Setup { decks: vec![vec![], vec![]], ..Default::default() });
    let (you, zemo) = (PlayerId(0), table.find("Baron Helmut Zemo").unwrap());
    let mut put = |name: &str, zone: Zone| {
        let id = game.state.push_obj(Obj::new(table.find(name).unwrap(), you, zone));
        game.state.zone_push(zone, id);
        id
    };
    let source = put("Baron Helmut Zemo", Zone::BATTLEFIELD);
    let graveyard = Zone::graveyard(you);
    let black: Vec<ObjectId> = ["Griselbrand", "Doomsday Excruciator", "Pox Plague"].map(|name| put(name, graveyard)).into();
    put("Lightning Bolt", graveyard);

    let (index, boast) = table.get(zemo).abilities.iter().enumerate()
        .find_map(|(i, a)| if let AbilityDef::Activated(a) = a { Some((i as u8, a)) } else { None }).unwrap();
    let parts: Vec<_> = boast.cost.parts.iter().collect();
    let [part] = parts[..] else { panic!("one part") };
    let asker = Asker::ability(source, you, AbilityInstance::new(AbilityRef { card: zemo, index }, Acquired::OWN), None);
    let judged = |n: u32, taken: &[ObjectId]| {
        let payment = Payment::new(asker, None, n, taken);
        let take = (part.rule.takes)(&game, &payment);
        // Payable: able, and what it may take can meet its rule (no ban reaches an exile from a graveyard).
        let payable = (part.rule.able)(&game, &payment) && cantrip_api::select::reachable(&game, &take.rule, you, source, &take.from);
        (take.from, take.rule.goal.unwrap().worth, payable)
    };
    assert_eq!(part.n, 15);
    assert_eq!(judged(15, &[]), (black.clone(), vec![4, 6, 5], true), "four, six and five, and no red card");
    assert_eq!(judged(16, &[]), (black.clone(), vec![4, 6, 5], false));
    assert_eq!(judged(15, &black[..1]), (black[1..].to_vec(), vec![6, 5], false), "a card another part took is not here to take");
    assert_eq!((part.rule.words)(&game, &Payment::new(asker, None, 15, &[])), "Exile cards with 15 or more black mana symbols");
}
