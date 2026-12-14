//! Copy effects many cards print (CR 707).

use cantrip_api::*;

/// What a permanent that may enter as a copy asks (CR 707.2): yes, and what it copies is chosen next. Spark Double asks it
/// through `enter_as_copy_of_one_of` too.
pub const COPY_AS_ENTERS: Question =
    Question::new("CopyAsEnters", "enter as a copy?", "You choose what it copies next. If you don't, it enters as itself", "Choose a copy", "Enter as itself");

/// "You may have this [permanent] enter as a copy of any [permanent that passes `eligible`] on the battlefield, except
/// [`exception`]" (CR 614.1c, 707.2, 707.9): a choice, not a target (CR 608.2d), so hexproof and protection narrow nothing
/// and an opponent's permanent is as available as your own. With nothing to copy nothing is asked, and with one candidate which to copy is not. The exception becomes part of the copy's own copiable values (CR 707.9b),
/// so a later copy of it has it too. Use it as `CardDef::enters_as_copy` (CR 616.1c). Phantasmal Image (a creature; an Illusion with a
/// sacrifice ability) and Phyrexian Metamorph (an artifact or a creature; an artifact too) print it.
pub fn enter_as_copy(
    g: &mut dyn Game,
    entry: &mut Entering,
    eligible: fn(&Chars) -> bool,
    exception: impl FnOnce(&dyn Query, Copiable) -> Copiable,
) -> Result<(), Suspend> {
    enter_as_copy_asking(g, entry, eligible, exception, &COPY_AS_ENTERS)
}

/// `enter_as_copy`, asked in the card's own words, for a card whose copy does something more as it enters that the question
/// must say. (Lands that "enter tapped as a copy" use `enter_tapped_as_copy_of_one_of`.)
pub fn enter_as_copy_asking(
    g: &mut dyn Game,
    entry: &mut Entering,
    eligible: fn(&Chars) -> bool,
    exception: impl FnOnce(&dyn Query, Copiable) -> Copiable,
    question: &'static Question,
) -> Result<(), Suspend> {
    let entering = entry.object;
    let candidates: Vec<ObjectId> = g
        .state()
        .battlefield()
        .iter()
        .copied()
        .filter(|&id| id != entering && eligible(&g.chars(id)))
        .collect();
    enter_as_copy_of_one_of(g, entry, &candidates, exception, question)
}

/// `enter_as_copy_asking` over the permanents the caller has already chosen: for a card whose "any creature on the
/// battlefield" is narrowed by something the entering permanent knows (Mockingbird's mana value no greater than the mana
/// spent to cast it), which a `fn(&Chars)` filter cannot see. `candidates` must not hold the entering permanent. It is the body of
/// `enter_as_copy_asking`, so every `enter_as_copy` card goes through it (Clone, Evil Twin, Phantasmal Image, Phyrexian Metamorph,
/// Omni-Changeling); Mockingbird and Voq call it directly.
pub fn enter_as_copy_of_one_of(
    g: &mut dyn Game,
    entry: &mut Entering,
    candidates: &[ObjectId],
    exception: impl FnOnce(&dyn Query, Copiable) -> Copiable,
    question: &'static Question,
) -> Result<(), Suspend> {
    enter_as_copy_and(g, entry, candidates, exception, CopyAlso::NONE, question).map(|_| ())
}

/// The body of every "you may have this enter as a copy of ..." here: `enter_as_copy_of_one_of`, with what the copy effect does
/// besides giving copiable values (`also`, CR 707.9e, 707.9g: Spark Double's additional counters, Superior Spider-Man's "When
/// you do"), which the engine does once no other copy effect is applied after it. The answer is what it enters as a copy of by this
/// effect, None where this effect made no copy - declined, or nothing to copy - whatever an earlier one made of it (a Clone
/// copying this card, CR 707.9a). A card whose effect says more in a sentence of its own ("enter tapped as a copy"; Dominion
/// Saboteur's "If you do, it enters with ...") does it on that answer, never on `Entering::copy`, which is an earlier copy
/// effect's as well.
pub fn enter_as_copy_and(
    g: &mut dyn Game,
    entry: &mut Entering,
    candidates: &[ObjectId],
    exception: impl FnOnce(&dyn Query, Copiable) -> Copiable,
    also: CopyAlso,
    question: &'static Question,
) -> Result<Option<ObjectId>, Suspend> {
    let Some(chosen) = choose_copy_of_one_of(g, entry, candidates, question)? else { return Ok(None) };
    // The copied object's copiable values, its own copy effect's exceptions included (CR 707.2, 707.9b), and this copy's
    // exception on top.
    let values = g.copiable_values(chosen);
    let values = exception(g, values);
    entry.enter_as_copy_of(chosen, values, also);
    Ok(Some(chosen))
}

/// "You may have this [permanent] enter as a copy of a [permanent that passes `eligible`] you control, except [`exception`]"
/// (CR 614.1c, 707.2, 707.9): a choice, not a target (CR 608.2d). "You" is the player it enters under (CR 110.2, 614.12), not its
/// owner, and an opponent's permanent is not offered. With nothing to copy nothing is asked. It is the body of
/// `enter_as_copy_of_creature_you_control`; Spark Double (a creature or planeswalker) and Waxen Shapethief (an artifact or a
/// creature) print it with their own filters. `also` is what the copy effect does besides (`enter_as_copy_and`).
pub fn enter_as_copy_of_one_you_control(
    g: &mut dyn Game,
    entry: &mut Entering,
    eligible: fn(&Chars) -> bool,
    exception: impl FnOnce(&dyn Query, Copiable) -> Copiable,
    also: CopyAlso,
) -> Result<(), Suspend> {
    let candidates: Vec<ObjectId> =
        g.permanents_of(entry.controller).into_iter().filter(|&id| id != entry.object && eligible(&g.chars(id))).collect();
    enter_as_copy_and(g, entry, &candidates, exception, also, &COPY_AS_ENTERS).map(|_| ())
}

/// "You may have this creature enter as a copy of a creature you control, except [`exception`]" (CR 614.1c, 707.2, 707.9): a
/// choice, not a target (CR 608.2d). "You" is the player it enters under (CR 110.2, 614.12), not its owner, and an opponent's
/// creature is not offered. With nothing to copy nothing is asked. Glasspool Mimic (a Shapeshifter Rogue in addition) and
/// Chameleon, Master of Disguise (named for himself) print it.
pub fn enter_as_copy_of_creature_you_control(
    g: &mut dyn Game,
    entry: &mut Entering,
    exception: impl FnOnce(&dyn Query, Copiable) -> Copiable,
) -> Result<(), Suspend> {
    enter_as_copy_of_one_you_control(g, entry, |c| c.is(CardType::Creature), exception, CopyAlso::NONE)
}

/// "You may have this creature enter as a copy of a creature you control, except it's a Shapeshifter Rogue in addition to its
/// other types" (CR 614.1c, 707.2, 707.9): `enter_as_copy_of_creature_you_control` with the added types, which become part of the
/// copy's own copiable values, on top of the copied creature's own and any copy exceptions already in them (CR 707.9b). Use it as
/// `CardDef::enters_as_copy`. Glasspool Mimic and Visage Bandit print it.
pub fn enter_as_copy_of_creature_you_control_and_a_shapeshifter_rogue(g: &mut dyn Game, entry: &mut Entering) -> Result<(), Suspend> {
    enter_as_copy_of_creature_you_control(g, entry, |_, copy| copy.with_subtype(Subtype::Shapeshifter).with_subtype(Subtype::Rogue))
}

/// What a land that may "enter tapped as a copy" asks: entering as a copy is entering tapped, so the question says both.
const ENTER_TAPPED_AS_A_COPY: Question = Question::new(
    "CopyAsEnters",
    "enter tapped as a copy of a land?",
    "It enters tapped, as a copy of the land you choose next (the only land, if there is one). If you don't, it enters untapped as itself",
    "Choose a land",
    "Enter as itself",
);

/// "You may have this land enter tapped as a copy of [one of `candidates`], except [`exception`]" (CR 614.1c, 707.2, 707.9):
/// `enter_as_copy_and` asked in these words, and the land enters tapped only if this effect has it copy something; if it copies
/// nothing it enters untapped as itself (the rulings). "Tapped" is how the effect has it enter and no exception to the copying
/// (CR 707.9e), so it stays tapped whatever copy effect is applied next. Vesuva (lands on the battlefield) and Echoing Deeps (land cards in
/// graveyards) print it.
pub fn enter_tapped_as_copy_of_one_of(
    g: &mut dyn Game,
    entry: &mut Entering,
    candidates: &[ObjectId],
    exception: impl FnOnce(&dyn Query, Copiable) -> Copiable,
) -> Result<(), Suspend> {
    if enter_as_copy_and(g, entry, candidates, exception, CopyAlso::NONE, &ENTER_TAPPED_AS_A_COPY)?.is_some() {
        entry.tapped = true;
    }
    Ok(())
}

/// Ask whether the entering permanent will copy one of `candidates`, and which one (CR 707.2). The player who will control
/// it as it enters chooses (CR 614.12), not its owner: a Clone reanimated from an opponent's graveyard is its reanimator's
/// choice. The question of `enter_as_copy_and`.
fn choose_copy_of_one_of(
    g: &mut dyn Game,
    entry: &Entering,
    candidates: &[ObjectId],
    question: &'static Question,
) -> Result<Option<ObjectId>, Suspend> {
    let entering = entry.object;
    if candidates.is_empty() {
        return Ok(None);
    }
    let controller = entry.controller;
    if g.ask(controller, RequestKind::May { source: entering, purpose: Purpose::Ask(question) })? != Answer::Yes {
        return Ok(None);
    }
    let chosen = if candidates.len() == 1 {
        candidates[0]
    } else {
        let ask = RequestKind::ChooseTarget { replacing: None, ability: None, label: "", slot_player: None, together: None,
            source: entering,
            purpose: Purpose::CopyWhich,
            candidates: candidates.iter().map(|&id| Target::Object(id)).collect(),
            optional: false,
            least: 1,
            count: 1,
            any_number: false,
        };
        match g.ask(controller, ask)? {
            Answer::Targets(t) => t.first().and_then(|t| t.object()).unwrap_or(candidates[0]),
            _ => candidates[0],
        }
    };
    Ok(Some(chosen))
}

/// The intervening "if it isn't a token" of "When this creature dies / enters, if it isn't a token, create [tokens that are]
/// copies of it" (CR 603.4, 111.7): of a dies ability, which looks back, judged on the creature as it last existed on the
/// battlefield (CR 603.10a); of an enters ability, on the permanent as it is, or as it last was if it has left. Use as
/// `TriggeredDef::condition`. Sphinx of False Conclusions and Vaultborn Tyrant (dies), Gruff Triplets and The Notary Hobbits
/// (enters) print it.
pub fn not_a_token(q: &dyn Query, asker: &Asker) -> bool {
    !q.obj(asker.source).token
}

/// "Create a token that's a copy of it" (CR 707.2, 111.1) for the ability's controller: `create_token_copies_of_it` once. Sphinx of
/// False Conclusions copies as is; Vaultborn Tyrant's copy is an artifact in addition to its other types.
pub fn create_token_copy_of_it(g: &mut dyn Game, item: &StackItem, exception: fn(&dyn Query, Copiable) -> Copiable) -> Result<(), Suspend> {
    create_token_copies_of_it(g, item, 1, exception)
}

/// "Create `count` tokens that are copies of it" (CR 707.2, 111.1) for the ability's controller, all at once: the copiable values of
/// the ability's object as it last existed (CR 608.2h), with `exception` applied for the copies' exceptions (CR 707.9b), as
/// `enter_as_copy` takes them. Gruff Triplets copies as is; The Notary Hobbits' copies aren't legendary.
pub fn create_token_copies_of_it(g: &mut dyn Game, item: &StackItem, count: u32, exception: fn(&dyn Query, Copiable) -> Copiable) -> Result<(), Suspend> {
    let values = g.copiable_values(item.object);
    let values = exception(g, values);
    g.create_token_copies_of(values, item.controller, count)?;
    Ok(())
}

/// "Create a token that's a copy of [something], [with its exceptions]. Exile that token at the beginning of the next end step"
/// (CR 707.2, 111.1, 603.7, 603.7c): a token with the copiable `values` (the card applies its copy exceptions to them, CR 707.9b)
/// for the ability's controller, and the delayed ability number `ability` of its card (`delayed::exile_subject`) about the token
/// this resolution made, so it exiles that token and not a later permanent (CR 400.7). Reg Barclay, Fidgety Fantasist and Stormsplitter
/// print it.
pub fn create_token_copy_exiled_at_next_end_step(g: &mut dyn Game, item: &StackItem, values: Copiable, ability: u8) -> Result<(), Suspend> {
    let tokens = g.create_token_copies_of(values, item.controller, 1)?;
    crate::delayed::at_next_end_step_about(g, item, ability, &tokens);
    Ok(())
}

/// "Create a token that's a copy of [a card], except it's a [subtype] in addition to its other types" (CR 707.2, 707.9b, 111.1) for
/// `controller`: the copiable values of `card` (an exiled card is copied as it was printed), with the creature type `subtype` as a
/// word of `source`'s text (CR 612) added, and with "it isn't legendary" too when `nonlegendary`. A copy of the token has the
/// exceptions too. The new tokens. The Cloning of Shredder (Mutant, not legendary) and Abyssal Harvester (Nightmare) print it.
pub fn create_token_copy_with_subtype(
    g: &mut dyn Game,
    source: ObjectId,
    controller: PlayerId,
    card: ObjectId,
    subtype: Subtype,
    nonlegendary: bool,
) -> Result<Vec<ObjectId>, Suspend> {
    let word = g.words(source).subtype(subtype);
    let mut values = g.copiable_values(card);
    if nonlegendary {
        values = values.nonlegendary();
    }
    g.create_token_copies_of(values.with_subtype(word), controller, 1)
}

/// "A copy of that card, except it's a [power]/[toughness] [color] [creature type]" (CR 707.2, 707.9b): the copiable values of
/// `card`, as it is or as it last existed (CR 608.2h), with the exception's. It names no card type, so its creature type is
/// `subtype` instead of the card's, and its card types and other subtypes are the card's still (CR 205.1a, `Copiable::creature_typed`);
/// it is `colors` (Grist, the Plague Swarm's tokens are black and green) instead of its colors, with base power and toughness
/// `power`/`toughness`, and keeps its name, mana cost, supertypes (a legendary card gives a legendary token) and abilities.
/// The creature type and the colors are words of the text of the ability of `source` that resolves (CR 612). A copy of the copy has
/// the exception too. The Scarab God and Hashaton, Scarab's Fist ("a 4/4 black Zombie") print it.
pub fn copy_except_its_a(
    q: &dyn Query,
    source: ObjectId,
    card: ObjectId,
    subtype: Subtype,
    colors: ColorSet,
    power: i32,
    toughness: i32,
) -> Copiable {
    let words = q.words(source);
    q.copiable_values(card).creature_typed(SubtypeSet::of(&[words.subtype(subtype)])).colored(words.colors(colors)).sized(power, toughness)
}

/// "Exile [`card`]. [If you exiled it this way,] create a token that's a copy of it, except ..." (CR 701.13, 707.2, 111.1): `values`
/// are the copiable values of the card where it was, the exception's included, read before this exiles it, and the token is the
/// controller's of `item`. If the card did not reach exile (a replacement effect, CR 608.2c), nothing is copied. Ardyn, the
/// Usurper, and The Scarab God through `exile_first_target_creature_card_and_create_token_copy_except_its_a`, print it.
pub fn exile_and_create_token_copy(g: &mut dyn Game, item: &StackItem, card: ObjectId, values: Copiable) -> Result<(), Suspend> {
    let exiled = g.exile_all(&[card]);
    g.create_token_copies_of(values, item.controller, exiled.len() as u32)?;
    Ok(())
}

/// "Exile [the first target creature card]. Create a token that's a copy of it, except it's a [power]/[toughness] [color]
/// [creature type]": `copy_except_its_a` of the card as it was printed in the graveyard, through `exile_and_create_token_copy`.
/// With no legal target left nothing happens (CR 608.2b). The Scarab God and Lazotep Quarry (both a 4/4 black Zombie) print it.
pub fn exile_first_target_creature_card_and_create_token_copy_except_its_a(
    g: &mut dyn Game,
    item: &StackItem,
    subtype: Subtype,
    colors: ColorSet,
    power: i32,
    toughness: i32,
) -> Result<(), Suspend> {
    let Some(card) = crate::targets::object(g, item, 0) else { return Ok(()) };
    let values = copy_except_its_a(g, item.object, card, subtype, colors, power, toughness);
    exile_and_create_token_copy(g, item, card, values)
}

/// "Create a copy of [an object] in exile. You may cast the copy without paying its mana cost" (CR 707.12, 118.9, 608.2g): the
/// copy is of `of` as it last existed, wherever it is now, owned by `player`. It is cast while the effect resolves, whatever its
/// timing (CR 608.2g), if it has a legal target and `player` says yes; one that is not cast, because it could not be or was not
/// wanted, stays in exile, where it ceases to exist (CR 707.10a, 704.5e). Paradigm's recurring copy and Shiko, Paragon of the Way
/// print it.
pub fn may_cast_a_copy_without_paying(g: &mut dyn Game, player: PlayerId, of: ObjectId) -> Result<(), Suspend> {
    let Some(copy) = g.create_copy_in_exile(of, player) else { return Ok(()) };
    if g.could_cast_during_resolution_by(copy, player) && g.ask(player, RequestKind::May { source: copy, purpose: Purpose::CastCopyFree })? == Answer::Yes {
        g.cast_during_resolution_as(copy, CastTerms { instead: Some(ManaCost::ZERO), caster: Some(player), ..CastTerms::default() })?;
    }
    Ok(())
}

/// "Exile target [card]. Copy it. You may cast the copy without paying its mana cost" (CR 400.7, 707.12, 608.2g): the first target is
/// exiled (a new object) and "it" is the card in exile, copied there and cast as `may_cast_a_copy_without_paying` says. With the
/// target gone, or none chosen ("up to one"), nothing is exiled or copied (CR 608.2b). Shiko, Paragon of the Way, Roving Actuator and
/// Reenact the Crime print it.
pub fn exile_first_target_and_may_cast_a_copy_without_paying(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(card) = crate::targets::object(g, item, 0) else { return Ok(()) };
    let exiled = g.exile(card);
    may_cast_a_copy_without_paying(g, item.controller, exiled)
}

/// "Copy it. You may cast the copy" (CR 707.12, 608.2g): `may_cast_a_copy_without_paying` with every cost paid (CR 601.2f-h), its mana
/// cost or an alternative cost it has, and an {X} chosen as it is cast. It is cast as the effect resolves or not at all; a copy not
/// cast ceases to exist in exile (CR 707.10a, 704.5e). Whether the copy was cast comes back, for an "if you do" (CR 608.2c): false
/// when it could not be cast, was declined or the player gave the cast up (CR 734.1). Founding the Third Path's chapter III, Q,
/// Stacking the Deck and Kaervek, the Punisher print it.
pub fn may_cast_a_copy_paying_costs(g: &mut dyn Game, player: PlayerId, of: ObjectId) -> Result<bool, Suspend> {
    let Some(copy) = g.create_copy_in_exile(of, player) else { return Ok(false) };
    // Its costs paid, X announced: a ban some X lifts lets it be begun (CR 601.3a).
    let terms = CastTerms { instead: None, caster: Some(player), ..CastTerms::default() };
    if !g.cast_ways_during_resolution_as(copy, terms).is_empty() && g.ask(player, RequestKind::May { source: copy, purpose: Purpose::Cast })? == Answer::Yes {
        let ways = g.cast_ways_during_resolution_as(copy, terms);
        let way = crate::choose::cast_way(g, player, copy, ways)?.map(|w| w.way);
        return g.cast_during_resolution_as(copy, CastTerms { way, ..terms });
    }
    Ok(false)
}

/// "Create a token that's a copy of target [permanent]" (CR 707.2, 111.1): the copiable values of the first target, for
/// the ability's or spell's controller. Nothing happens if that target is no longer legal (CR 608.2b). Esika's Chariot,
/// Octomancer, Three Steps Ahead and Caretaker's Talent print it.
pub fn create_token_copy_of_target(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    if let Some(target) = crate::targets::object(g, item, 0) {
        g.create_token_copies(target, item.controller, 1)?;
    }
    Ok(())
}

/// "Create a token that's a copy of [the target], except it has haste. Sacrifice it at the beginning of the next end step"
/// (CR 707.2, 707.9a, 111.1, 603.7): the first target's copiable values as the ability resolves, with haste as the
/// exception (so a copy of the token has haste too, and is not sacrificed: the rulings), for the ability's controller. The
/// delayed ability is the `delayed` list's ability number `ability` of `card` (the face that prints the ability: Reflection
/// of Kiki-Jiki is a back face), about every token the resolution made (CR 603.7c: a replacement that makes more makes each
/// of them sacrificed). Nothing if the target is no longer legal (CR 608.2b). Kiki-Jiki, Mirror Breaker and Reflection of
/// Kiki-Jiki print it.
pub fn create_hasty_token_copy_sacrificed_at_end_step(g: &mut dyn Game, item: &StackItem, card: CardId, ability: u8) -> Result<(), Suspend> {
    let Some(creature) = crate::targets::object(g, item, 0) else { return Ok(()) };
    let values = g.copiable_values(creature).with_keyword(Keyword::Haste);
    let tokens = g.create_token_copies_of(values, item.controller, 1)?;
    g.delayed_trigger_about(
        DelayedWhen::Step { step: Step::End, on_turn_of: None },
        item.object,
        item.controller,
        AbilityRef::delayed(card, ability),
        &tokens,
    );
    Ok(())
}

/// "Create a token that's a copy of [it][, except ...]. That token gains haste[ until end of turn]. Sacrifice it at the beginning of
/// the next end step." (CR 707.2, 707.9b, 613.1f, 603.7c): the token has the copiable `values` (what it copies as it is now, with any
/// exception the text states), and its haste is a separate effect on the token lasting `haste` (CR 611.2a), not a copiable value, so a
/// copy of the token doesn't have it (unlike `create_hasty_token_copy_sacrificed_at_end_step`'s exception). Each sentence ends where
/// the text's does (CR 608.2c). The delayed ability is the `delayed` list's ability number `ability` of the resolving ability's card,
/// `SACRIFICE_IT_AT_END_STEP`, about every token made (CR 603.7c). Chrome Dome and Blastoneuron (haste with no duration), Gray and
/// Adira, Forever Joined (except it isn't legendary) and Molten Duplication (except it's an artifact in addition to its other types;
/// both until end of turn) print it.
pub fn create_token_copy_with_haste_sacrificed_at_end_step(g: &mut dyn Game, item: &StackItem, values: Copiable, haste: Duration, ability: u8) -> Result<(), Suspend> {
    let tokens = create_token_copy_with_haste(g, item, values, haste)?;
    crate::delayed::at_next_end_step_about(g, item, ability, &tokens);
    Ok(())
}

/// "Create a token that's a copy of [it][, except ...]. It gains haste[ until end of turn]." (CR 707.2, 707.9b, 613.1f, 611.2a): the
/// token has the copiable `values`, and its haste is a separate effect on the token lasting `haste`, not a copiable value. Each
/// sentence ends where the text's does (CR 608.2c). The tokens made (a replacement may make more), for what the rest of the text does
/// to them. Chrome Dome, Blastoneuron, Esper Terra, Gray and Adira, Forever Joined, Helm of the Host and Molten Duplication print it.
pub fn create_token_copy_with_haste(g: &mut dyn Game, item: &StackItem, values: Copiable, haste: Duration) -> Result<Vec<ObjectId>, Suspend> {
    let tokens = g.create_token_copies_of(values, item.controller, 1)?;
    g.end_sentence();
    // "That token gains haste" is one instruction, applying to every token made (CR 608.2c).
    g.one_instruction(&mut |g| {
        for &token in &tokens {
            g.add_effect(item.object, token, EffectKind::AddKeywords(Keywords::of(&[Keyword::Haste])), haste);
        }
        Ok(())
    })?;
    g.end_sentence();
    Ok(tokens)
}

/// The delayed ability of `create_hasty_token_copy_sacrificed_at_end_step`, for the card's `delayed` list: "Sacrifice it",
/// each token it carries that is still on the battlefield under its controller (`delayed::sacrifice_created`).
pub const SACRIFICE_IT_AT_END_STEP: AbilityDef =
    delayed_trigger(crate::delayed::sacrifice_created, "Sacrifice it at the beginning of the next end step.");

/// The ability a token copy has by the copy's exception (CR 707.9a): "At the beginning of the end step, sacrifice this token." Not
/// a card anyone plays: a definition for the exception's ability to be referred to by. It is part of the copy's copiable values
/// (CR 707.9a), so a copy of the token has it too. The card file listing it in its `EXTRA` is the one that uses
/// `create_token_copy_with_haste_and_sacrifice`.
pub static SACRIFICE_THIS_TOKEN_EXCEPTION: CardDef = CardDef {
    name: "Token copy exception (sacrifice this token)",
    abilities: &[triggered(
        crate::triggers::EACH_END_STEP,
        crate::effects::sacrifice_self,
        "At the beginning of the end step, sacrifice this token.",
    )],
    ..CardDef::BLANK
};

/// "Create a token that's a copy of [the first target], except it has haste and 'At the beginning of the end step, sacrifice this
/// token'" (CR 707.2, 707.9a, 111.1): the target as it is as the spell or ability resolves, under the resolving object's
/// controller, with both exceptions part of its copiable values. Nothing if the target is no longer legal (CR 608.2b). Kindle the
/// Inner Flame, Electroduplicate and Chandra, Flameshaper print it.
pub fn create_token_copy_with_haste_and_sacrifice(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(creature) = crate::targets::object(g, item, 0) else { return Ok(()) };
    let exception = AbilityRef { card: g.card_id(&SACRIFICE_THIS_TOKEN_EXCEPTION), index: 0 };
    let copy = g.copiable_values(creature).with_keyword(Keyword::Haste).with_ability(exception);
    g.create_token_copies_together(&[(copy, item.controller)])?;
    Ok(())
}

/// "Copy that spell. You may choose new targets for the copy" (CR 707.10, 707.10c) for a trigger about the spell that was cast
/// (`Fired::about` the spell): the copy is not cast, and is made from its last-known information if the spell has left the stack
/// (CR 608.2h). Leyline of Resonance, Loki Laufeyson and Jace Reawakened print it.
pub fn copy_the_cast_spell(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let spell = item.subject.object().expect("the cast spell");
    g.copy_spell(spell, item.controller, true)?;
    Ok(())
}

/// `copy_the_cast_spell` made `times` times, "copy it twice" or "copy it for each [...]" (CR 707.10, 707.10c): every copy is its own
/// copy of the spell, not cast, with its own choice of new targets, and none is made when `times` is zero. Summon: G.F. Cerberus's
/// chapter III (twice) and Thousand-Year Storm (once for each other instant and sorcery cast before it) print it.
pub fn copy_the_cast_spell_times(g: &mut dyn Game, item: &StackItem, times: u32) -> Result<(), Suspend> {
    for _ in 0..times {
        copy_the_cast_spell(g, item)?;
    }
    Ok(())
}

/// "Copy target [...] spell [you control]. You may choose new targets for the copy" (CR 707.10, 707.10c) for a spell or ability whose
/// target 0 is the spell: the copy is created on the stack above it and is not cast; a permanent spell's copy becomes a token as
/// it resolves (CR 707.10a, 111.1). With the target gone it does nothing (CR 608.2b). Choreographed Sparks, Lutri, the
/// Spellchaser and Slick Imitator print it.
pub fn copy_target_spell(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let Some(spell) = crate::targets::object(g, item, 0) else { return Ok(()) };
    g.copy_spell(spell, item.controller, true)?;
    Ok(())
}

/// The delayed ability of "When you next cast an instant or sorcery spell this turn, copy that spell. You may choose new targets
/// for the copy" (CR 603.7b, 707.10), for the card's `delayed` list: set up by `delayed::next_this_turn`, it triggers once on the next
/// instant or sorcery spell its controller casts this turn (the copy is not cast, CR 707.10) and ends with the turn if none is.
/// Way of the Cryomancer and Striking Palette print it.
pub const COPY_THE_NEXT_INSTANT_OR_SORCERY_YOU_CAST: AbilityDef = triggered(
    when_asked(EventMask::SPELL_CAST, crate::triggers::you_cast_instant_or_sorcery),
    copy_the_cast_spell,
    "When you next cast an instant or sorcery spell this turn, copy that spell. You may choose new targets for the copy.",
);

/// `COPY_THE_NEXT_INSTANT_OR_SORCERY_YOU_CAST` as printed "copy it": Rimefire Torque and Summon: G.F. Cerberus's chapter II.
pub const COPY_IT_THE_NEXT_INSTANT_OR_SORCERY_YOU_CAST: AbilityDef = triggered(
    when_asked(EventMask::SPELL_CAST, crate::triggers::you_cast_instant_or_sorcery),
    copy_the_cast_spell,
    "When you next cast an instant or sorcery spell this turn, copy it. You may choose new targets for the copy.",
);

/// "[These permanents] become copies of it [for `duration`]" (CR 707.2, 611.2c): every one of `permanents` becomes a copy of
/// `values`, the copiable values of the object they copy, as one instruction. `source` is the spell or ability doing it. The set is
/// fixed as the effect begins (CR 611.2c), each keeps its own counters and effects that are no copiable value (CR 613.1). Naga
/// Fleshcrafter's other creatures and Niko, Light of Hope's Shards print it.
pub fn become_copies(g: &mut dyn Game, source: ObjectId, permanents: &[ObjectId], values: Copiable, duration: Duration) {
    instruction(g, |g| {
        for &permanent in permanents {
            g.become_copy(source, permanent, values, duration);
        }
    });
}
