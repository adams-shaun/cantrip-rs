use std::sync::OnceLock;
use cantrip_engine::*;

#[test]
fn eye_asks_for_exactly_one_source_of_damage() {
    static TABLE: OnceLock<CardTable> = OnceLock::new();
    let table = TABLE.get_or_init(|| CardTable::new(cantrip_cards::all()));
    let find = |name| table.find(name).unwrap();
    let mut deck = vec![find("Mox Pearl"), find("Mox Pearl"), find("Eye for an Eye")];
    deck.extend(std::iter::repeat_n(find("Island"), 20));
    let mut game = Game::new(table, &Setup { decks: vec![deck, vec![find("Island"); 24]], seed: 1, shuffle: false, opening_chooser: None, ..Default::default() });
    for _ in 0..100 {
        game.run();
        let req = game.pending().cloned().expect("choice reached before game ends");
        let answer = match &req.kind {
            RequestKind::ChooseCards { purpose, cards, rule, .. } => {
                assert_eq!(*purpose, Purpose::Choose);
                assert_eq!(rule.kind, "source of damage");
                assert!(matches!(rule.count, cantrip_api::select::Count::Exactly(1)));
                assert!(cards.iter().any(|&id| game.name(id) == "Mox Pearl"));
                return;
            }
            // Every play is offered whatever it costs (docs/engine-design.md, "Payments as parts"): Bot1 takes one that looks payable, as a client
            // lights up (`looks_payable`) - the Eye once both Moxen can pay its {W}{W}.
            RequestKind::Priority { options } if req.player == PlayerId(0) => {
                let advice = Advice::new(&game);
                let castable = |name: &str| options.iter().find(|o| o.kind == ActionKind::CastSpell && o.source.is_some_and(|id| game.name(id) == name) && looks_payable(&advice, req.player, o));
                let action = castable("Mox Pearl").or_else(|| castable("Eye for an Eye"));
                action.map_or(Answer::Pass, |a| Answer::Act(Action::of(a)))
            }
            RequestKind::Priority { .. } => Answer::Pass,
            RequestKind::PayCosts { options, .. } => {
                let option = options.iter().find(|o| o.kind == ActionKind::ActivateAbility && o.source.is_some_and(|id| game.name(id) == "Mox Pearl"))
                    .or_else(|| options.iter().find(|o| o.kind == ActionKind::ConfirmCasting)).expect("mana or confirmation");
                Answer::Act(Action::of(option))
            }
            other => panic!("unexpected request {other:?}"),
        };
        game.answer(req.id, req.player, answer).unwrap();
    }
    panic!("no source choice reached");
}
