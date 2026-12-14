use cantrip_api::*;
use cantrip_oracle as oracle;
use cantrip_mechanics::copy;

const COPY_AS_ENTERS: Question = Question::new(
    "CopyAsEnters",
    "enter as a copy?",
    "You choose what it copies next. If you don't, it enters as itself",
    "Choose a copy",
    "Enter as itself",
);

fn artifact_or_creature(chars: &Chars) -> bool {
    chars.is(CardType::Artifact) || chars.is(CardType::Creature)
}

fn not_legendary(_: &dyn Query, values: Copiable) -> Copiable {
    values.nonlegendary()
}

/// "You may have this creature enter as a copy of any artifact or creature on the battlefield, except it isn't legendary. If you
/// do, it enters with additional counters on it equal to the same number and kinds of counters the copied permanent has on
/// it." (CR 614.1c, 614.12, 707.2, 707.9b). The counters are no exception to the copying and no triggered ability but a sentence
/// of their own about how this effect has it enter, so CR 707.9e and 707.9g don't take them from it: a copy effect applied next
/// (that of a Clone it copies that copied nothing) leaves them, as it leaves a land Vesuva has enter tapped tapped. They are
/// the ones on what this effect copied.
fn enter_as_copy_with_counters(g: &mut dyn Game, entry: &mut Entering) -> Result<(), Suspend> {
    let entering = entry.object;
    let candidates: Vec<ObjectId> = g
        .state()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| id != entering && artifact_or_creature(&g.chars(id)))
        .collect();
    let Some(chosen) = copy::enter_as_copy_and(g, entry, &candidates, not_legendary, CopyAlso::NONE, &COPY_AS_ENTERS)? else { return Ok(()) };
    for kind in CounterKind::ALL {
        let count = g.obj(chosen).counters(kind);
        if count > 0 {
            entry.counters[kind as usize] += count as i32;
        }
    }
    Ok(())
}

pub static CARD: CardDef = CardDef { enters_as_copy: Some(enter_as_copy_with_counters), ..oracle::DOMINION_SABOTEUR };
