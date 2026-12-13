use cantrip_api::*;
use cantrip_oracle as oracle;

/// "Spells you control" (CR 611.2c): the set of the lasting rule, asked of a spell each time it would be countered, so it takes
/// in a spell cast after Veil of Summer resolved too, judged on who controls the spell then.
fn spells_you_control(q: &dyn Query, asker: &Asker, _: Target, id: ObjectId) -> bool {
    q.obj(id).controller == asker.controller
}

/// "If an opponent has cast a blue or black spell this turn": a spell a player who is `you`'s opponent cast this turn, of one
/// of `colors` as it became cast (CR 601.2i), wherever it is now.
fn an_opponent_cast_one_of(q: &dyn Query, you: PlayerId, colors: ColorSet) -> bool {
    q.state().opponents_ever(you).any(|opponent| q.history().casts_by(opponent).any(|c| c.chars(q).colors.intersects(colors)))
}

/// "Draw a card if an opponent has cast a blue or black spell this turn. Spells you control can't be countered this turn. You
/// and permanents you control gain hexproof from blue and from black until end of turn."
///
/// The draw asks the turn's casts (CR 601.2i): a spell an opponent cast this turn that was blue or black as it became cast,
/// whether it has resolved, been countered or is still on the stack; one card however many there were (the ruling). Every
/// color word is read through the Veil's words (CR 612.2).
///
/// "Can't be countered this turn" is a rule about spells (CR 101.2, 611.2c), so it reaches a spell cast later this turn; a
/// spell or ability that would counter one still resolves and does the rest (the ruling).
///
/// The last sentence is one instruction: the player's hexproof is about the player and lasts the turn (CR 702.11c-d, 702.11f),
/// while the permanents' is an ability given to the permanents there as it began (CR 611.2c, 613.1f), so a permanent that
/// comes under the controller's control later doesn't have it.
fn veil(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let you = item.controller;
    let words = g.words(item.object);
    let named = ColorSet::of(words.color(Color::Blue)).with(words.color(Color::Black));
    if an_opponent_cast_one_of(g, you, named) {
        g.draw(you, 1);
    }
    g.add_lasting_rule(item, 0, Target::None, Duration::EndOfTurn);
    g.end_sentence();
    let from = HexproofFrom::color(Color::Blue).and(HexproofFrom::color(Color::Black));
    let permanents = g.permanents_of(you);
    instruction(g, |g| {
        g.add_player_effect(you, item.object, EffectKind::PlayerHexproofFrom(from).worded(words), Duration::EndOfTurn);
        for permanent in permanents {
            g.add_effect(item.object, permanent, EffectKind::HexproofFrom(from).worded(words), Duration::EndOfTurn);
        }
    });
    Ok(())
}

pub static CARD: CardDef = CardDef {
    spell: spell(&[], veil),
    lasting_rules: &[LastingRule { text: "Spells you control can't be countered this turn.", rule: LastingRuleKind::CantBeCountered, applies: spells_you_control }],
    ..oracle::VEIL_OF_SUMMER
};
