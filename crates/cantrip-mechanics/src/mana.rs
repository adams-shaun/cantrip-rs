//! What lands and mana sources print beyond their mana abilities, which a card writes as
//! `mana_ability(TAP, add(Mana::G), "{T}: Add {G}.")` (`cantrip_api::ability`).

use cantrip_api::*;

/// "any color that a land an opponent controls could produce" (CR 106.7, 800.4a): capabilities through the current
/// layers and replacement effects, irrespective of costs or tapped state; only lands of opponents still in the game. Exotic Orchard and Fellwar Stone print it.
/// Colorless is deliberately absent from the colors returned by the rules query (CR 106.1b).
pub fn opponents_land_colors(q: &dyn Query, me: &Asker) -> ColorSet {
    let mut colors = ColorSet::NONE;
    for opponent in q.state().opponents(me.controller) {
        for land in q.permanents_of(opponent) {
            if q.chars(land).is(CardType::Land) {
                colors.0 |= q.producible_types(land).0.0;
            }
        }
    }
    colors
}

/// "Add one mana of any type that a land you control could produce" (CR 106.7, 106.1b): the type, chosen by the ability's
/// controller where there are more than one, among those the abilities of the lands they control could produce now -
/// through the layers and replacement effects, never minding their costs, whether they can be activated or whether the land
/// is tapped (Reflecting Pool's and Incubation Druid's rulings) - colorless among them. None (no land, or only lands that
/// could produce nothing) when no type can be defined: the ability then produces no mana (CR 106.5), whatever amount it
/// would add. The mana it adds is plain: no restriction or rider of a land's mana comes with it (the rulings). Reflecting
/// Pool, Incubation Druid, Naga Vitalist, Cactus Preserve and Horizon of Progress print it.
pub fn choose_a_type_a_land_you_control_could_produce(g: &mut dyn Game, asker: &Asker) -> Result<Option<Mana>, Suspend> {
    let (mut colors, mut colorless) = (ColorSet::NONE, false);
    for land in g.permanents_of(asker.controller) {
        if g.chars(land).is(CardType::Land) {
            let (c, n) = g.producible_types(land);
            colors = ColorSet(colors.0 | c.0);
            colorless |= n;
        }
    }
    let mut types: Vec<Mana> = colors.iter().map(Color::mana).collect();
    if colorless {
        types.push(Mana::C);
    }
    Ok(match types.as_slice() {
        [] => None,
        [m] => Some(*m),
        _ => Some(types[crate::choose::one_of(g, asker.controller, asker.source, types.iter().copied().map(Label::ManaType).collect())? as usize]),
    })
}

/// "{T}: Add one mana of any type that a land you control could produce." (CR 605.1a, 106.7): a mana ability's `add_by`, over
/// `choose_a_type_a_land_you_control_could_produce`; with no type it may still be activated and adds nothing (CR 106.5).
/// Reflecting Pool, Naga Vitalist and Cactus Preserve print it, and Horizon of Progress with "{T}, Pay 1 life" for its cost.
pub fn add_one_mana_of_any_type_a_land_you_control_could_produce(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    if let Some(mana) = choose_a_type_a_land_you_control_could_produce(g, asker)? {
        g.add_mana(asker.controller, mana, 1);
    }
    Ok(())
}

/// "If a land is tapped for mana, it ..." (CR 614.1a, 106.12b): the `applies` of a replacement that changes what any land
/// produces, whoever taps it. Ritual of Subdual and Infernal Darkness print it.
pub fn a_land_is_tapped(q: &dyn Query, _: &Asker, proposal: &Proposal) -> bool {
    matches!(proposal, Proposal::ManaProduction(production) if q.chars(production.permanent).is(CardType::Land))
}

/// "It produces {`M`} instead of any other type" (CR 614.1a, 106.12b): the types of a proposed production are replaced by `M`,
/// retaining its total, recipient, restrictions and duration. Infernal Darkness ({B}) and Deep Water ({U}) print it, and
/// Ritual of Subdual and Chaos Moon ("colorless mana instead of any other type") with `M` {C}. The caller supplies the
/// land/source restriction and whether this is an ordinary or granted replacement.
pub fn produce_instead<const M: u8>(_: &dyn Query, _: &Asker, proposal: &mut Proposal) {
    const { assert!(M <= Mana::C as u8, "M is a kind of mana") };
    if let Proposal::ManaProduction(production) = proposal {
        let total = production.total();
        production.mana = ManaPool::default();
        production.mana.0[M as usize] = total;
    }
}

/// "{T}: Add an amount of {G} equal to this creature's power" (CR 106.1, 107.1b): its power as the ability resolves, which adds
/// nothing if it is 0 or less. A mana ability's `add_by`: Rainveil Rejuvenator and Topiary Lecturer.
pub fn add_green_equal_to_its_power(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let power = g.chars(asker.source).power.unwrap_or(0).max(0) as u32;
    g.add_mana(asker.controller, Mana::G, power);
    Ok(())
}

/// "Add {U} for each artifact you control" (CR 106.4): counted as the ability resolves, possibly none. A mana ability's
/// `add_by`: Tolarian Academy, and Uthros, Titanic Godcore's 12+ ability.
pub fn add_blue_for_each_artifact(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let artifacts = crate::artifacts_you_control(g, asker.controller);
    if artifacts > 0 {
        g.add_mana(asker.controller, Mana::U, artifacts as u32);
    }
    Ok(())
}

/// "{T}: Add [mana] for each [subtype] you control" (CR 605.1a, 106.4, 205.3): one mana of the kind `M` (`Mana::G as u8`) for each
/// permanent of the subtype `SUBTYPE` (`lands::sub(..)`) its controller controls, counted through the layers as the ability
/// resolves (the source among them if it has the subtype, a changeling for any creature type), possibly none; an opponent's do
/// not count. The subtype is read through the source's words (CR 612.2), so a text change that rewrites it changes what is
/// counted; a mana symbol is no word, so the mana stays the same. A mana ability's `add_by`: Elvish Archdruid ({G}, Elves),
/// Rofellos, Llanowar Emissary ({G}, Forests), Howlsquad Heavy ({R}, Goblins), The Notary Hobbits ({C}, Halflings) and Cabal
/// Coffers ({B}, Swamps, its cost {2}, {T}).
pub fn add_for_each_subtype_you_control<const M: u8, const SUBTYPE: u16>(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let subtype = crate::lands::word(g, asker.source, SUBTYPE);
    let count = crate::permanents_with_subtype_you_control(g, asker.controller, subtype);
    if count > 0 {
        g.add_mana(asker.controller, Mana::ALL[M as usize], count as u32);
    }
    Ok(())
}

/// "Add {G} for each creature you control" (CR 106.4): counted as the ability resolves, possibly none. A mana ability's
/// `add_by`: Gaea's Cradle, and Evendo, Waking Haven's 12+ ability.
pub fn add_green_for_each_creature(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let creatures = g.permanents_of(asker.controller).into_iter().filter(|&id| g.chars(id).is(CardType::Creature)).count();
    if creatures > 0 {
        g.add_mana(asker.controller, Mana::G, creatures as u32);
    }
    Ok(())
}

/// "For each color among permanents you control, add one mana of that color" (CR 106.4, 105.2): the colors counted as the ability
/// resolves, possibly none. A mana ability's `add_by`: Bloom Tender (Vivid) and Faeburrow Elder.
pub fn add_one_of_each_color_among_your_permanents(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    for color in crate::vivid::colors(g, asker.controller).iter() {
        g.add_mana(asker.controller, color.mana(), 1);
    }
    Ok(())
}

/// "Add one mana of any of the exiled cards' colors" (CR 106.5, 607.2a): the colors the cards exiled with the source have now, for a
/// mana ability's `colors_from`. With no exiled card, or only colorless ones, there is no color to choose: the ability is still
/// offered and adds no mana (CR 106.5). Chrome Mox ("the exiled card") and Pit of Offerings read it.
pub fn colors_of_cards_exiled_with_this(q: &dyn Query, asker: &Asker) -> ColorSet {
    let mut colors = ColorSet::NONE;
    for card in q.exiled_with(q.linked_to(asker)) {
        colors = ColorSet(colors.0 | q.chars(card).colors.0);
    }
    colors
}

/// "This land enters tapped" (CR 614.1d): the modal double-faced lands' (Bala Ged Sanctuary, Haven of the Harvest).
pub fn enters_tapped(_: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.tapped = true;
    Ok(())
}

/// "This creature enters tapped with `N` stun counters on it" (CR 614.1c-d, 122.1d): the counters are on it as it enters, and
/// keep it tapped through `N` untaps. Baloth Prime (six) and Tonberry (one) print it.
pub fn enters_tapped_with_stun_counters<const N: i32>(_: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.tapped = true;
    entering.counters[CounterKind::Stun as usize] += N;
    Ok(())
}

/// "This creature enters tapped unless it's your turn" / "enters tapped if it's not your turn" (CR 614.1d): it only ever sets
/// tapped, so a permanent an instruction puts onto the battlefield tapped stays tapped. It is its controller's turn when the
/// active player is the one it enters under. Eddymurk Crab and Horned Loch-Whale print it.
pub fn enters_tapped_unless_your_turn(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    if g.state().turn.active != entering.controller {
        entering.tapped = true;
    }
    Ok(())
}

/// "As this land enters, you may pay 2 life. If you don't, it enters tapped" (CR 614.12a): the shocklands'. Only a
/// player with the life to pay is asked (CR 119.4, `Game::may_pay`). Blood Crypt and Breeding Pool print it.
pub fn enters_tapped_unless_pay_two_life(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    if !g.may_pay(g.enters_asker(entering, entering.controller), entering.object, life(2), &PAY_TWO_LIFE_OR_TAPPED)? {
        entering.tapped = true;
    }
    Ok(())
}

/// "As this land enters, you may pay 3 life. If you don't, it enters tapped" (CR 614.12a): the modal double-faced
/// pain lands'. Soporific Springs and Shatterskull, the Hammer Pass print it.
pub fn enters_tapped_unless_pay_three_life(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    if !g.may_pay(g.enters_asker(entering, entering.controller), entering.object, life(3), &PAY_THREE_LIFE_OR_TAPPED)? {
        entering.tapped = true;
    }
    Ok(())
}

/// Adds one mana of the color chosen as the ability was activated (CR 106.1a), then the source deals 1 damage to its
/// controller, all at once (a mana ability: no stack). The Talismans print it, every one of the five enemy-color pairs:
/// `mana_ability(TAP, add_one_of(&[a, b]).by(mana::add_chosen_and_hurt), text)`.
pub fn add_chosen_and_hurt(g: &mut dyn Game, asker: &Asker, color: Option<Color>) -> Result<(), Suspend> {
    if let Some(c) = color {
        g.add_mana(asker.controller, c.mana(), 1);
    }
    g.damage(asker.source, Target::Player(asker.controller), 1);
    Ok(())
}

/// The Urza's lands (CR 605.1a, 205.3i): "Add {C}. If you control an Urza's [A] and an Urza's [B], add `ALL` {C} instead", the
/// two other lands named by `lands::sub(..)` and read through the words of the source's text (CR 612.2), held under any
/// layer (CR 613). A mana ability's `add_by`: Urza's Mine (Power-Plant and Tower, 2), Urza's Power Plant (Mine and Tower, 2) and
/// Urza's Tower (Mine and Power-Plant, 3).
pub fn add_colorless_if_you_control_the_other_urzas_lands<const A: u16, const B: u16, const ALL: u32>(
    g: &mut dyn Game,
    asker: &Asker,
    _: Option<Color>,
) -> Result<(), Suspend> {
    let q: &dyn Query = g;
    let urzas = q.words(asker.source).subtype(Subtype::Urzas);
    let controls = |n: u16| {
        let land = crate::lands::word(q, asker.source, n);
        q.state().battlefield().iter().any(|&id| {
            q.controller(id) == asker.controller && q.chars(id).has_subtype(urzas) && q.chars(id).has_subtype(land)
        })
    };
    let amount = if controls(A) && controls(B) { ALL } else { 1 };
    g.add_mana(asker.controller, Mana::C, amount);
    Ok(())
}

/// How many other lands the entering land's controller controls, read on the battlefield as it is while the land enters,
/// so the land itself is not counted (CR 614.1d).
pub fn other_lands_you_control(g: &mut dyn Game, entering: &Entering) -> usize {
    g.permanents_of(entering.controller)
        .into_iter()
        .filter(|&id| g.obj(id).became.is_none() && g.chars(id).is(CardType::Land))
        .count()
}

/// "If you control two or more other lands, this land enters tapped" (CR 614.1d): read on the battlefield as it is while the
/// land enters, so the land itself (and lands entering with it) is not counted. Den of the Bugbear, Lair of the Hydra and
/// Hall of Storm Giants print it.
pub fn enters_tapped_if_two_or_more_other_lands(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    if other_lands_you_control(g, entering) >= 2 {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless you control two or fewer other lands" (CR 614.1d): read on the battlefield as it is
/// while the land enters, so the land itself is not counted. Concealed Courtyard, Copperline Gorge and Darkslick
/// Shores print it.
pub fn enters_tapped_unless_two_or_fewer_other_lands(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let others = other_lands_you_control(g, entering);
    if others > 2 {
        entering.tapped = true;
    }
    Ok(())
}

/// "This land enters tapped unless you control two or more other lands" (CR 614.1d): read on the battlefield as it is
/// while the land enters, so the land itself is not counted. The slow lands: Shattered Sanctum, Stormcarved Coast and
/// Sundown Pass print it.
pub fn enters_tapped_unless_two_or_more_other_lands(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    let others = other_lands_you_control(g, entering);
    if others < 2 {
        entering.tapped = true;
    }
    Ok(())
}

/// What a land that may be paid for with 2 life asks as it enters: "Pay 2 life" or "Enters tapped".
pub const PAY_TWO_LIFE_OR_TAPPED: Question =
    Question::new("EnterUntapped", "pay {cost}?", "If you don't, it enters tapped", "Pay {cost}", "Enters tapped").no_default();

/// What a land that may be paid for with 3 life asks as it enters: "Pay 3 life" or "Enters tapped".
pub const PAY_THREE_LIFE_OR_TAPPED: Question =
    Question::new("EnterUntapped", "pay {cost}?", "If you don't, it enters tapped", "Pay {cost}", "Enters tapped").no_default();

/// "Whenever [a player / you] tap[s] a land for mana" (CR 106.12, 106.12a, 605.1b): the land, the player who tapped it and
/// the mana its ability produced, for a triggered mana ability's matcher to narrow ("a basic land", "you") and hand to
/// `that_land_produced`. Only a land as it is once tapped: a land creature counts, a creature that isn't a land doesn't.
/// Lavaleaper, Mana Flare, Heartbeat of Spring, Dictate of Karametra, Zendikar Resurgent and Mirari's Wake trigger on it.
pub fn land_tapped_for_mana(q: &dyn Query, event: &Event) -> Option<(ObjectId, PlayerId, ManaTally)> {
    match *event {
        Event::TappedForMana { permanent, player, produced } if q.chars(permanent).is(CardType::Land) => Some((permanent, player, produced)),
        _ => None,
    }
}

/// The trigger of "that player adds one mana of any type that land produced": about the land, with the player who tapped
/// it (`data[0]`) and the types of mana it produced (`data[1]`, a bit for each `Mana` it produced), which the ability
/// resolving reads (`add_one_mana_of_any_type_that_land_produced`). None when it produced nothing, which triggers nothing
/// (CR 106.12a). Nothing in it is about lands: the matcher decides which permanents count, and Roxanne, Starfall Savant
/// ("that artifact token") and Kinnan, Bonder Prodigy ("that permanent", a nonland one) hand it theirs.
pub fn that_land_produced(land: ObjectId, player: PlayerId, produced: ManaTally) -> Option<Fired> {
    if produced.is_empty() {
        return None;
    }
    let types = Mana::ALL.iter().filter(|&&m| produced.get(m) > 0).fold(0u32, |types, &m| types | 1 << m as u32);
    Some(Fired { subject: Target::Object(land), data: [player.0 as u32, types] })
}

/// "That player adds one mana of any type that land produced" (CR 106.12a, 605.1b, 605.4a): a triggered mana ability's
/// effect, so it resolves at once as the land's mana ability does. The type is one of the land's own ability produced -
/// the mana a triggered mana ability added for it is not the land's (Zendikar Resurgent's ruling: the land's mana ability)
/// - and colorless is a type (CR 106.1b). With more than one, the player who adds it chooses (Mana Flare's, Vorinclex's
/// rulings). The mana is plain: no restriction or rider of the land's mana comes with it (Mana Flare's, Mirari's Wake's
/// rulings). Lavaleaper, Mana Flare, Heartbeat of Spring, Dictate of Karametra, Zendikar Resurgent, Mirari's Wake and
/// Vorinclex, Voice of Hunger print it; nothing in it is about lands, and Roxanne, Starfall Savant ("that artifact token")
/// and Kinnan, Bonder Prodigy ("that permanent", a nonland one, whose ruling also says its mana has no restriction or
/// rider) print it for other permanents.
pub fn add_one_mana_of_any_type_that_land_produced(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let player = PlayerId(item.data[0] as u8);
    let types: Vec<Mana> = Mana::ALL.into_iter().filter(|&m| item.data[1] & 1 << m as u32 != 0).collect();
    let mana = match types.as_slice() {
        [one] => *one,
        _ => {
            let source = item.object;
            types[crate::choose::one_of(g, player, source, types.iter().map(|&m| Label::ManaType(m)).collect())? as usize]
        }
    };
    g.add_mana(player, mana, 1);
    Ok(())
}

/// "Whenever a player taps a land for mana, that player adds one mana of any type that land produced" (CR 106.12a, 605.1b):
/// any player's land, as the triggered mana ability's matcher with `add_one_mana_of_any_type_that_land_produced`. Mana
/// Flare, Heartbeat of Spring, Dictate of Karametra and Zhur-Taa Ancient print it.
pub fn a_player_taps_a_land_for_mana(q: &dyn Query, _: ObjectId, event: &Event) -> Option<Fired> {
    let (land, player, produced) = land_tapped_for_mana(q, event)?;
    that_land_produced(land, player, produced)
}

/// "Whenever you tap a [land type] for mana" (CR 106.12, 605.1b): a permanent of that land type (`TYPE`, `lands::sub(..)`),
/// read through the words of the ability's source (CR 612.2) and through the layers - a nonbasic land with the type counts,
/// a land named for it without the type doesn't - tapped for mana by the ability's controller. A delayed ability's
/// controller is the player who controlled the spell or ability that created it (CR 603.7d-e). About the permanent, the
/// player who tapped it in `data[0]` for `that_player_adds_an_additional`. Nissa, Who Shakes the World (Forest) and Pyre
/// Rhymer's Molten Tide (Mountain) print it.
pub fn you_tap_a_land_type_for_mana<const TYPE: u16>(q: &dyn Query, asker: &Asker, event: &Event) -> Option<Fired> {
    match *event {
        Event::TappedForMana { player, .. } if player == asker.controller => a_player_taps_a_land_type_for_mana::<TYPE>(q, asker, event),
        _ => None,
    }
}

/// "Whenever a player taps a [land type] for mana" (CR 106.12, 605.1b): `you_tap_a_land_type_for_mana` for any player's
/// tap, the one who tapped it in `data[0]`. High Tide (Island) and Bubbling Muck (Swamp) print it.
pub fn a_player_taps_a_land_type_for_mana<const TYPE: u16>(q: &dyn Query, asker: &Asker, event: &Event) -> Option<Fired> {
    match *event {
        Event::TappedForMana { permanent, player, .. } if q.chars(permanent).has_subtype(crate::lands::word(q, asker.source, TYPE)) => {
            Some(Fired { subject: Target::Object(permanent), data: [player.0 as u32, 0] })
        }
        _ => None,
    }
}

/// "[That player] add[s] an additional [mana]" (CR 605.1b, 605.4a): one mana of the kind `M` (`Mana::R as u8`), added by the
/// player who tapped the permanent (`data[0]`, from `you_tap_a_land_type_for_mana` or `a_player_taps_a_land_type_for_mana`),
/// whoever controls the ability - "that player" (High Tide), or "you" when only your tap triggers it (Nissa, Who Shakes the
/// World; Molten Tide). A triggered mana ability's effect, it resolves as the mana ability that triggered it does. A mana
/// symbol is no word (CR 612.2), so a text change leaves it.
pub fn that_player_adds_an_additional<const M: u8>(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_mana(PlayerId(item.data[0] as u8), Mana::ALL[M as usize], 1);
    Ok(())
}

/// "Whenever you tap a `kind` for mana" (CR 605.1b): the trigger's event, about the permanent tapped.
fn you_tap_for_mana(q: &dyn Query, source: ObjectId, event: &Event, kind: CardType) -> Option<Fired> {
    match event {
        Event::TappedForMana { permanent, player, .. } if *player == q.controller(source) && q.chars(*permanent).is(kind) => {
            Some(Fired { subject: Target::Object(*permanent), data: [player.0 as u32, 0] })
        }
        _ => None,
    }
}

/// "As this Aura enters, choose a color" (CR 614.12a), kept on the permanent (CR 607.2d). Shimmerwilds Growth and Utopia Sprawl
/// print it.
pub fn aura_enters_choosing_a_color(g: &mut dyn Game, entering: &mut Entering) -> Result<(), Suspend> {
    entering.chosen_color = Some(crate::choose_color_for(g, entering.controller, entering.object, ColorUse::Benefit)?);
    Ok(())
}

/// "Whenever enchanted [permanent] is tapped for mana" (CR 106.12, 106.12a: a mana ability of it with {T} in its cost resolved
/// and produced mana, which `Event::TappedForMana` is only then followed by triggers for), about that permanent. The
/// trigger's `when(EventMask::TAPPED, ..)` for Shimmerwilds Growth and Utopia Sprawl.
pub fn enchanted_permanent_tapped_for_mana(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    match *event {
        Event::TappedForMana { permanent, .. } if q.obj(source).attached_to == Some(permanent) => Fired::about(Target::Object(permanent)),
        _ => None,
    }
}

/// "Whenever you tap a creature for mana" (CR 605.1b), the player in `data[0]` for `that_player_adds_an_additional`. Badgermole
/// Cub prints it.
pub fn you_tap_a_creature_for_mana(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    you_tap_for_mana(q, source, event, CardType::Creature)
}

/// "Whenever you tap a land for mana" (CR 605.1b), as `you_tap_a_creature_for_mana`. Groundchuck & Dirtbag prints it.
pub fn you_tap_a_land_for_mana(q: &dyn Query, source: ObjectId, event: &Event) -> Option<Fired> {
    you_tap_for_mana(q, source, event, CardType::Land)
}

/// "{T}: Choose a color. Add one mana of that color for each charge counter on this [permanent]" (CR 605.1a, 106.3, 122.6):
/// the mana ability's effect, for the color the player chose. Astral Cornucopia and Queen's Diamond print it.
pub fn one_of_the_chosen_color_per_charge_counter(g: &mut dyn Game, asker: &Asker, chosen: Option<Color>) -> Result<(), Suspend> {
    let Some(chosen) = chosen else { return Ok(()) };
    let n = {
        let q: &dyn Query = g;
        i64::from(q.state().obj(asker.source).counters(CounterKind::Charge)) as u32
    };
    g.add_mana(asker.controller, chosen.mana(), n);
    Ok(())
}

/// "{T}: Choose a color. Add one mana of that color for each different power among creatures you control" (CR 605.1a, 106.3, 208.1):
/// the mana ability's effect, for the color the player chose. The powers are those the creatures have as it resolves, through the
/// layers, counted once each (`coven::different_powers`). Loot the Nexus and Selvala, Eager Trailblazer print it.
pub fn one_of_the_chosen_color_per_different_power(g: &mut dyn Game, asker: &Asker, chosen: Option<Color>) -> Result<(), Suspend> {
    let Some(chosen) = chosen else { return Ok(()) };
    let different = crate::coven::different_powers(g, asker.controller) as u32;
    g.add_mana(asker.controller, chosen.mana(), different);
    Ok(())
}

/// "... its controller adds an additional one mana of the chosen color." A triggered mana ability (CR 605.1b), resolving at
/// once (CR 605.4a): the enchanted permanent's controller adds it, whoever controls the Aura. The color was chosen as the Aura
/// entered; "the chosen color" is no color word (CR 612.2). An Aura that entered without choosing (none does) adds nothing.
/// The effect of Shimmerwilds Growth and Utopia Sprawl, with `TriggeredMana::ChosenColor`.
pub fn enchanted_permanents_controller_adds_the_chosen_color(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    let (Some(color), Target::Object(permanent)) = (g.state().chosen_color(g.linked(item)), item.subject) else { return Ok(()) };
    let controller = g.controller(permanent);
    g.add_mana(controller, color.mana(), 1);
    Ok(())
}

fn put_charge_counter(g: &mut dyn Game, item: &StackItem) -> Result<(), Suspend> {
    g.add_counters(item.object, CounterKind::Charge, 1);
    Ok(())
}

fn add_one_then_one_for_each_charge_counter_removed<const M: u8>(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let mana = Mana::ALL[M as usize];
    g.add_mana(asker.controller, mana, 1);
    g.add_mana(asker.controller, mana, g.mana_ability_x().unwrap_or(0));
    Ok(())
}

/// A mana battery's two abilities (CR 122.1, 605.1a, 106.3): "{2}, {T}: Put a charge counter on this artifact." and "{T}, Remove
/// any number of charge counters from this artifact: Add [`M`], then add an additional [`M`] for each charge counter removed
/// this way." (`text` is the mana ability's full text; `M` is `Mana::X as u8`). White Mana Battery and Red Mana Battery print
/// it.
pub const fn mana_battery<const M: u8>(text: &'static str) -> [AbilityDef; 2] {
    [
        ability(cost("{2}").and(TAP), put_charge_counter, "{2}, {T}: Put a charge counter on this artifact."),
        mana_ability(
            TAP.and(remove_any_number_of_counters(CounterKind::Charge)),
            add(Mana::ALL[M as usize]).by(add_one_then_one_for_each_charge_counter_removed::<M>),
            text,
        )
        .x_is_mana_amount(),
    ]
}

/// Adds `count` mana in any combination of the given colors (CR 106.1b, 106.4). Wizard's Rockets,
/// Vivi Ornitier and Desolation of Smaug print this procedure with different counts or colors.
/// Each request fits the existing wire count; successive requests preserve every ordered answer and
/// every mana unit, including counts above 255. No first chunk is mistaken for the entire production.
pub fn add_in_any_combination(g: &mut dyn Game, asker: &Asker, colors: ColorSet, count: u32) -> Result<(), Suspend> {
    g.add_mana_in_any_combination(asker, colors, count)
}

fn add_announced_x<const COLORS: u8>(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    // X announced with the activation is local to it (CR 107.3a, 605.3a) and never replaces the source's own X;
    // only an ability with no announced X of its own falls back to the quantity its source carries.
    let count = g.mana_ability_x().unwrap_or(g.obj(asker.source).x);
    add_in_any_combination(g, asker, ColorSet(COLORS), count)
}

fn add_current_power<const COLORS: u8>(g: &mut dyn Game, asker: &Asker, _: Option<Color>) -> Result<(), Suspend> {
    let count = g.chars(asker.source).power.unwrap_or(0).max(0) as u32;
    add_in_any_combination(g, asker, ColorSet(COLORS), count)
}

/// Wizard's Rockets' freely announced X in any combination of colors (CR 106.7, 107.3a, 605.3a).
/// The same quantity/choice contract applies to any printed X producer using this exact recipe.
pub const fn announced_x_in_any_combination<const COLORS: u8>() -> Adds {
    assert!(COLORS > 0 && COLORS & !0b11111 == 0, "a combination needs at least one color");
    Adds { capability: Some(ManaCapability::AnnouncedXCombination(ColorSet(COLORS))),
        ..add_by(add_announced_x::<COLORS>) }
}

fn add_current_power_of_one_color(g: &mut dyn Game, asker: &Asker, color: Option<Color>) -> Result<(), Suspend> {
    let count = g.chars(asker.source).power.unwrap_or(0).max(0) as u32;
    if let Some(color) = color { g.add_mana(asker.controller, color.mana(), count); }
    Ok(())
}

/// "Add X mana of any one color, where X is this creature's power." (CR 106.4, 605.3b, 107.1b): the power as the ability
/// resolves, through layers (CR 208.2); none for a power of 0 or less. The activation names the color, any of the five. An
/// `only_for` restriction on it holds its mana as the ability's own (CR 106.6), and what the player has to pay with counts
/// it (`ManaCapability::CurrentPowerOneColor`). Redshift, Rocketeer Chief, Woodland Weavemaster and Helga, Skittish Seer
/// print it.
pub const fn current_power_of_one_color() -> Adds {
    Adds { capability: Some(ManaCapability::CurrentPowerOneColor), ..add_by(add_current_power_of_one_color).choose_color() }
}

/// Vivi Ornitier's current-power variant of the same color-combination procedure used by
/// Wizard's Rockets. A negative or undetermined amount adds none (CR 107.1b, 107.2).
pub const fn current_power_in_any_combination<const COLORS: u8>() -> Adds {
    assert!(COLORS > 0 && COLORS & !0b11111 == 0, "a combination needs at least one color");
    Adds { capability: Some(ManaCapability::CurrentPowerCombination(ColorSet(COLORS))),
        ..add_by(add_current_power::<COLORS>) }
}

/// "{1}: Add one mana of any color. Activate only once each turn." (CR 605.1a, 602.5b): a mana ability paid from the pool that
/// counts its activations each turn. Gravestone Strider, Scarecrow Guide, Three Tree Mascot and Barrels of Blasting Jelly print it.
pub const ONE_FOR_ANY_COLOR_ONCE_EACH_TURN: AbilityDef =
    mana_ability(cost("{1}"), add_any_color(1), "{1}: Add one mana of any color. Activate only once each turn.").once_each_turn();
