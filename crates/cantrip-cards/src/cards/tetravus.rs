use cantrip_api::*;
use cantrip_mechanics::{effects, triggers};
use cantrip_oracle as oracle;

fn itself(_: &dyn LayerQuery, source: ObjectId, object: ObjectId) -> bool { source == object }

/// Its printed abilities belong to the Tetravite, so replacement tokens do not inherit them (CR 614.6).
pub static TETRAVITE: CardDef = CardDef {
    types: TypeSet::of(&[CardType::Artifact, CardType::Creature]),
    power: Some(1), toughness: Some(1),
    keywords: Keywords::of(&[Keyword::Flying]),
    text: "Flying\nThis token can't be enchanted.",
    targeting_rules: &[TargetingRule { kind: TargetingRuleKind::NoOtherAuras, applies: itself }],
    ..token!(Tetravite)
};

const REMOVE: Question = Question::new("RemoveCounters", "remove counters from {source}?", "", "Remove counters", "Decline");
const EXILE: Question = Question::new("ExileTokens", "exile tokens created with {source}?", "", "Exile tokens", "Decline");

/// The number removed is the cost paid, including zero (CR 118.11, 118.12).
fn make_tokens(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let cost = Cost { variable: Some(VariableCost::RemoveAnyNumberOfCounters(CounterKind::PlusOne)), ..Cost::NONE };
    if let Some(n) = g.may_pay_x(item.controller, item.object, item.object, cost, PayX::ANY, &REMOVE)? {
        g.end_sentence();
        let card = g.card_id(&TETRAVITE);
        // By count: the counters removed can be more than a creation makes (doubled counters), never a list that long.
        let words = g.words(item.object);
        g.create_tokens_with_counters(card, item.controller, n, false, &[], words)?;
    }
    Ok(())
}

fn linked_tokens(q: &dyn Query, asker: &Asker) -> Vec<ObjectId> {
    let by = q.linked_to(asker);
    let creator = AbilityRef { card: q.card_id(&CARD), index: 0 };
    q.history().tokens_created_by(by, creator).filter(|&id| q.state().battlefield().contains(&id)).collect()
}
/// "Exile any number of tokens created with this creature" (CR 118.12): the linked creation ability's original tokens still on
/// the battlefield, irrespective of their controller (CR 607.2c, 607.5), as many as the payer chooses, none included.
static EXILE_TOKENS: pay::PayRule = pay::PayRule {
    does: pay::Does::new(pay::Act::Remove, pay::Zones::BATTLEFIELD, pay::Zones::EXILE),
    takes: |q, p| {
        let from = p.others(linked_tokens(q, &p.asker));
        let rule = select::Selection::new(select::Count::UpTo(u32::try_from(from.len()).unwrap_or(u32::MAX)));
        pay::Take { from, rule, slots: Vec::new() }
    },
    pay: |g, _, chosen| {
        if !chosen.is_empty() {
            g.exile_all(chosen);
        }
        Ok(Some(chosen.to_vec()))
    },
    words: |_, _| "Exile any number of tokens created with this creature".into(),
    ..pay::PayRule::NOTHING
};

fn reclaim(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(n) = g.may_pay_counted(item.controller, item.object, item.object, part(&EXILE_TOKENS, 0), &EXILE)? {
        g.end_sentence();
        // Each eligible token has a zone-change record and a provenance record. Within the
        // native u32 history-serial domain their count fits the i32 counter-placement domain.
        g.add_counters(item.object, CounterKind::PlusOne, n as i32);
    }
    Ok(())
}

pub static CARD: CardDef = CardDef {
    enters: Some(effects::enters_with_plus_one_counters::<3>),
    abilities: &[
        triggered(triggers::YOUR_UPKEEP, make_tokens, "At the beginning of your upkeep, you may remove any number of +1/+1 counters from this creature. If you do, create that many 1/1 colorless Tetravite artifact creature tokens. They each have flying and \"This token can't be enchanted.\""),
        triggered(triggers::YOUR_UPKEEP, reclaim, "At the beginning of your upkeep, you may exile any number of tokens created with this creature. If you do, put that many +1/+1 counters on this creature."),
    ],
    ..oracle::TETRAVUS
};
pub static EXTRA: &[&CardDef] = &[&TETRAVITE];
