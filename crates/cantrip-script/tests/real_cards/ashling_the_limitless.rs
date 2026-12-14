//! Ashling, the Limitless, where no key of a scenario's dump shows it: which spells gain the triggered ability of evoke as they are
//! cast (CR 610.5) - a spell that gains it by mistake is never sacrificed, its given evoke cost unpaid, but has an ability its face
//! shows and Muraganda Petroglyphs would count - and what the question of her delayed ability says.

use cantrip_engine::*;
use cantrip_script::{GameScript, run};

fn play(script: &str) -> Game {
    let script = GameScript::parse(script, "Ashling, the Limitless").unwrap();
    let result = run(&script).unwrap_or_else(|f| panic!("{}", f.report));
    assert!(result.handed_over);
    result.game
}

/// "Elemental permanent spells you cast from your hand gain evoke {4} as you cast them" (CR 702.74a, 610.5): not one that is no
/// Elemental, nor one from the command zone, nor an Elemental an opponent casts.
#[test]
fn only_elemental_spells_her_controller_casts_from_their_hand_gain_evoke() {
    let game = play(
        r#"[Format]
Commander

[Bot1 Deck]
Ashling, the Limitless
Black Lotus x5
Mulldrifter
Memnite
Island x20

[Bot1 Commander]
Air Elemental

[Bot2 Deck]
Black Lotus x2
Mulldrifter
Island x20

[Actions]
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Black Lotus.Cast
Bot1.Battlefield.Black Lotus.Activate(Color: Red)
Bot1.Hand.Ashling, the Limitless.Cast
Bot1.Pass
Bot2.Pass
Bot1.Battlefield.Black Lotus.Activate(Color: Blue)
Bot1.Battlefield.Black Lotus.Activate(Color: Blue)
Bot1.Command.Air Elemental.Cast
Bot1.Pass
Bot2.Pass
Bot1.Battlefield.Black Lotus.Activate(Color: Blue)
Bot1.Battlefield.Black Lotus.Activate(Color: Blue)
Bot1.Hand.Mulldrifter.Cast
Bot1.Pass
Bot2.Pass
Bot1.Pass
Bot2.Pass
Bot1.Hand.Memnite.Cast
[T2 Bot2.Main1]
Bot2.Hand.Black Lotus.Cast
Bot2.Hand.Black Lotus.Cast
Bot2.Battlefield.Black Lotus.Activate(Color: Blue)
Bot2.Battlefield.Black Lotus.Activate(Color: Blue)
Bot2.Hand.Mulldrifter.Cast
Bot2.Pass
Bot1.Pass
Bot2.Pass
Bot1.Pass
? Bot1.Battlefield = Air Elemental; Ashling, the Limitless; Memnite; Mulldrifter
? Bot2.Battlefield = Mulldrifter
[T3 Bot1.Main1]
[Handover]
"#,
    );
    let gained: Vec<(&str, PlayerId)> = game
        .state
        .effects
        .iter()
        .filter(|e| matches!(e.kind, EffectKind::AddAbility(_)) && game.state.obj(e.affected).zone == Zone::BATTLEFIELD)
        .map(|e| (game.name(e.affected), game.state.obj(e.affected).controller))
        .collect();
    assert_eq!(gained, [("Mulldrifter", PlayerId(0))]);
}

/// Bot1's Mulldrifter is evoked under Ashling, `with` cast before it; the line under the payment of her delayed ability, and how many
/// tokens wait on it.
fn payment(with: &str) -> (&'static str, usize) {
    let game = play(&format!(
        r#"[Bot1 Deck]
Ashling, the Limitless
Black Lotus x5
Mulldrifter
{with}
Island x20

[Bot2 Deck]
Island x20

[Actions]
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Black Lotus.Cast
Bot1.Hand.Black Lotus.Cast
Bot1.Battlefield.Black Lotus.Activate(Color: Red)
Bot1.Hand.Ashling, the Limitless.Cast
Bot1.Pass
Bot2.Pass
[T3 Bot1.Main1]
Bot1.Battlefield.Black Lotus.Activate(Color: White)
Bot1.Battlefield.Black Lotus.Activate(Color: White)
Bot1.Hand.{with}.Cast
Bot1.Pass
Bot2.Pass
Bot1.Battlefield.Black Lotus.Activate(Color: Blue)
Bot1.Battlefield.Black Lotus.Activate(Color: Blue)
Bot1.Hand.Mulldrifter.Cast(Ability: Evoke {{4}})
[T3 Bot1.End]
[Handover Bot1.Decline]
"#
    ));
    let Some(RequestKind::UnlessPays { subject, question, .. }) = game.pending().map(|r| &r.kind) else { panic!("expected the payment") };
    assert_eq!(game.name(*subject), "Mulldrifter");
    let tokens = game.state.battlefield().iter().filter(|&&id| game.state.obj(id).token).count();
    (question.detail, tokens)
}

/// One payment is for every token created (the rulings of Kiki-Jiki, Mirror Breaker and Feldon of the Third Path), and its question
/// says what declining does to them.
#[test]
fn the_payment_says_it_is_for_each_token_where_there_is_more_than_one() {
    assert_eq!(payment("Glorious Anthem"), ("If you don't, sacrifice {subject} if you control it", 1));
    assert_eq!(payment("Anointed Procession"), ("If you don't, sacrifice each {subject} token created with it that you control", 2));
}
