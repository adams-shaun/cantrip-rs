//! The wire's answers as the engine's, resolving a seat's handles back to objects.
//!
//! | wire answer                                   | native `Answer`                                              |
//! |-----------------------------------------------|--------------------------------------------------------------|
//! | `PassAnswer`                                  | `Pass`                                                       |
//! | `CancelAnnouncementAnswer`                    | `Cancel`                                                     |
//! | `CardsChosenAnswer`                           | `Cards`                                                      |
//! | `TakeActionAnswer`                            | `Act` (a mana ability's `Sacrifice` becomes its target)      |
//! | `AttackersDeclaredAnswer`                     | `Attack` (a player or a battle)                              |
//! | `BlockersDeclaredAnswer`                      | `Block`                                                      |
//! | `CombatDamageAssignedAnswer`                  | `Shares`                                                     |
//! | `CardsDistributedAnswer`                      | `Placements`                                                 |
//! | `TargetsChosenAnswer`                         | `Targets`                                                    |
//! | `MayChosenAnswer`                             | `Yes` / `No` (yes to a mulligan prompt takes the mulligan)   |
//! | `ModesChosenAnswer`                           | `Modes`, or `Subtype` to a creature-type question            |
//! | `ReplacementChosenAnswer`                     | `Index`                                                      |
//! | `TriggersOrderedAnswer`                       | `Order`                                                      |
//! | `CardNamedAnswer`                             | `Name`                                                       |
//! | `PlayerChosenAnswer`                          | `Player`                                                     |
//! | `ColorsChosenAnswer`                          | `Colors`                                                     |
//! | `TargetsDividedAnswer`                        | `Divided`                                                    |
//! | `CountersRemovedAnswer`                       | `Counters`                                                   |
//! | `AnnounceAnswer`                              | `Announce`                                                   |

use cantrip_engine::*;

use crate::handles::HandleSpace;
use crate::protocol::*;
use crate::view::*;

/// Why an answer could not even be put to the engine.
pub enum Untranslatable {
    UnknownHandle(String),
    Illegal(String),
}

fn object(handles: &HandleSpace, game: &Game, h: ViewHandle) -> Result<ObjectId, Untranslatable> {
    match handles.object(h) {
        Some(id) if !is_ability_key(id) && id.index() < game.state.objects.len() => Ok(id),
        _ => Err(Untranslatable::UnknownHandle(format!("handle {} names nothing this seat can see", h.0))),
    }
}

fn target(handles: &HandleSpace, game: &Game, t: &TargetMessage) -> Result<Target, Untranslatable> {
    if t.is_player() {
        return player_at(t.player).map(Target::Player).ok_or_else(|| Untranslatable::Illegal("no such seat".into()));
    }
    match handles.object(t.object) {
        Some(id) if is_ability_key(id) => Ok(Target::Ability(id.0 & 0x7fff_ffff)),
        Some(id) if id.index() < game.state.objects.len() => Ok(Target::Object(id)),
        _ => Err(Untranslatable::UnknownHandle(format!("handle {} names nothing this seat can see", t.object.0))),
    }
}

/// The card an answer's mana limited to one card names (`ManaSpendFilterView::Card`, `spend_card`), as the object it was
/// when the mana was made: the card of the offered option whose restriction the viewer's handle names. The viewer is shown
/// the spell a card became as it is cast (CR 400.7, 601.2a: an exiled card cast to the stack), so the card is the one the
/// question offered, never the object the handle names now; `ObjectId::NONE` for none offered.
fn restriction_card_of(handles: &HandleSpace, game: &Game, request: &Request, card: ViewHandle) -> ObjectId {
    let (RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. } | RequestKind::Priority { options } | RequestKind::ActivateManaAbility { options, .. }) = &request.kind else {
        return ObjectId::NONE;
    };
    options
        .iter()
        .filter_map(|o| o.restriction)
        .find(|&r| r.names_card().is_some() && crate::view::restriction_card_held(handles, game, r) == card)
        .and_then(ManaRestriction::names_card)
        .unwrap_or(ObjectId::NONE)
}

fn cards(handles: &HandleSpace, game: &Game, list: &[ViewHandle]) -> Result<Vec<ObjectId>, Untranslatable> {
    list.iter().map(|&h| object(handles, game, h)).collect()
}

fn kind_of(kind: ActionKindView) -> Result<ActionKind, Untranslatable> {
    Ok(match kind {
        ActionKindView::PlayLand => ActionKind::PlayLand,
        ActionKindView::CastSpell => ActionKind::CastSpell,
        ActionKindView::ActivateAbility => ActionKind::ActivateAbility,
        ActionKindView::CancelCasting => ActionKind::CancelCasting,
        ActionKindView::PayCost => ActionKind::PayCost,
        ActionKindView::DeclineCost => ActionKind::DeclineCost,
        ActionKindView::AssignMana => ActionKind::AssignMana,
        ActionKindView::ConfirmCasting => ActionKind::ConfirmCasting,
        ActionKindView::IncreaseX => ActionKind::IncreaseX,
        ActionKindView::DecreaseX => ActionKind::DecreaseX,
        ActionKindView::TapToPay => ActionKind::TapToPay,
        ActionKindView::ExileToPay => ActionKind::ExileToPay,
        // Turning a face-down permanent face up is its one ability (CR 708.2a), offered as an activation.
        ActionKindView::TurnFaceUp => ActionKind::ActivateAbility,
        // Unlocking a Room's door is the intrinsic ability it was offered as (CR 709.5e).
        ActionKindView::UnlockDoor => ActionKind::ActivateAbility,
        // Taking a companion is a special action of its own (CR 116.2g).
        ActionKindView::TakeCompanion => ActionKind::TakeCompanion,
        other => return Err(Untranslatable::Illegal(format!("{other:?} is not something this engine offers"))),
    })
}

pub fn translate(
    payload: &AnswerPayload,
    request: &Request,
    handles: &HandleSpace,
    game: &Game,
) -> Result<Answer, Untranslatable> {
    Ok(match payload {
        AnswerPayload::CostPaymentChosenAnswer(a) => {
            let count = match &request.kind {
                RequestKind::ChooseCostPayment { choices, .. } => choices.len(),
                RequestKind::OrderReplacementOccurrences { occurrences } => occurrences.len(),
                _ => return Err(Untranslatable::Illegal("this request is not an indexed choice".into())),
            };
            let index = a.key.parse::<usize>().map_err(|_| Untranslatable::Illegal("invalid choice key".into()))?;
            if index >= count || a.key != index.to_string() { return Err(Untranslatable::Illegal("not an option offered".into())); }
            Answer::CostPayment(index)
        }
        AnswerPayload::PassAnswer(_) => Answer::Pass,
        AnswerPayload::CancelAnnouncementAnswer(_) => Answer::Cancel,
        AnswerPayload::AnnounceAnswer(a) => Answer::Announce(
            u32::try_from(a.value).map_err(|_| Untranslatable::Illegal(format!("{} cannot be announced (CR 107.1)", a.value)))?,
        ),
        AnswerPayload::NumberChosenAnswer(a) => {
            let RequestKind::ChooseNumber { least, most, .. } = &request.kind else {
                return Err(Untranslatable::Illegal("this request is not a number choice".into()));
            };
            if !(*least..=*most).contains(&a.value) { return Err(Untranslatable::Illegal("not a number offered".into())); }
            Answer::Announce(a.value)
        }
        AnswerPayload::CardsChosenAnswer(a) => Answer::Cards(cards(handles, game, &a.cards)?),
        AnswerPayload::TakeActionAnswer(a) => {
            let kind = kind_of(a.kind)?;
            // The restriction the wire names is the one that writes back exactly as it was given - filter, effect, subtypes and
            // mana value - and unrestricted mana is all four left empty. Anything else is no restriction the seat could have been
            // offered: a mana value no restriction holds, a subtype no restriction has, an effect or subtypes or a mana value
            // beside a filter that has none (Goblin mana that gives haste, unrestricted mana naming Dragons). It is refused, never
            // read as the restriction its other fields name. `restriction_view` has a word for everything `restriction_of`
            // returns (it builds no creature mana-value limit without X and no creature limit on permanents' abilities, and finds
            // the rest by `restriction_view` itself), so the write-back cannot fail on what a client sends.
            let restriction = restriction_of(a.filter, a.effect, &a.spend_subtypes, a.spend_mana_value, restriction_card_of(handles, game, request, a.spend_card));
            let named = (a.filter, a.effect, a.spend_subtypes.clone(), a.spend_mana_value);
            let reads_back = match restriction {
                Some(r) => restriction_view(r) == named,
                None => named == (ManaSpendFilterView::None, ManaSpendEffectView::None, Vec::new(), 0),
            };
            if !reads_back {
                return Err(Untranslatable::Illegal("that mana restriction is not one the engine has".into()));
            }
            let mut action = Action {
                kind,
                source: if a.source.is_none() { None } else { Some(object(handles, game, a.source)?) },
                index: u8::try_from(a.ability_index).map_err(|_| Untranslatable::Illegal(format!("{} is no ability index", a.ability_index)))?,
                granted_by: None,
                paid_by: None,
                targets: a.targets.iter().map(|t| target(handles, game, t)).collect::<Result<_, _>>()?,
                color: a.color.map(color_of),
                mana: a.mana.map(mana_of),
                restriction,
                snow: a.snow,
                pay_snow: a.pay_snow,
                rider: 0,
                kinds: SourceKinds::NONE,
                spend_as: None,
                // Said only with an action taken with priority, the one that may change it (`Player::manual_mana`).
                manual_mana: a.manual_mana.filter(|_| matches!(request.kind, RequestKind::Priority { .. })),
            };
            if let Some(s) = a.sacrifice {
                action.targets.push(Target::Object(object(handles, game, s)?));
            }
            // A handle names an object and every earlier one it was (`HandleSpace::rebind`): the source is the one the
            // offered option names - Channel's action, offered from the card that granted it, which has moved since.
            if let Some(source) = action.source
                && let RequestKind::PayCosts { options, .. } | RequestKind::Priority { options } | RequestKind::ActivateManaAbility { options, .. } = &request.kind
                && !options.iter().any(|o| o.kind == kind && o.index == action.index && o.source == Some(source))
                && let Some(o) = options
                    .iter()
                    .find(|o| o.kind == kind && o.index == action.index && o.source.is_some_and(|s| handles.existing(s) == a.source))
            {
                action.source = o.source;
            }
            // A player's own ability or action names no card (`prompt::option_message`): the option the player is offered under
            // that index is the one it takes, from whatever card gave it.
            if action.source.is_none()
                && kind == ActionKind::ActivateAbility
                && action.index >= PLAYER_SPECIAL_ACTION
                && let RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. } | RequestKind::Priority { options } | RequestKind::ActivateManaAbility { options, .. } = &request.kind
                && let Some(o) = options.iter().find(|o| o.kind == kind && o.index == action.index)
            {
                action.source = o.source;
            }
            // A cancel or a decline names no source, whatever the option it matches carries.
            if matches!(kind, ActionKind::CancelCasting | ActionKind::DeclineCost | ActionKind::PayCost | ActionKind::ConfirmCasting)
                && let RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. } | RequestKind::Priority { options } | RequestKind::ActivateManaAbility { options, .. } = &request.kind
                && let Some(o) = options.iter().find(|o| o.kind == kind)
            {
                action.source = o.source;
                action.index = o.index;
            }
            // What the option is made by (`granted_by`, `paid_by`) stays the engine's: the answer names the option it takes
            // by its place in the question (`option_id`), or, without one, by kind, source and index where only one option
            // has them.
            if let RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. } | RequestKind::Priority { options } | RequestKind::ActivateManaAbility { options, .. } =
                &request.kind
            {
                let alike = |o: &&ActionOption| o.kind == action.kind && o.source == action.source && o.index == action.index
                    && (action.kind != ActionKind::AssignMana || (o.mana, o.restriction, o.snow, o.pay_snow) == (action.mana, action.restriction, action.snow, action.pay_snow));
                let taken = if a.option_id != 0 {
                    a.option_id
                        .checked_sub(1)
                        .and_then(|i| usize::try_from(i).ok())
                        .and_then(|i| options.get(i))
                        .filter(alike)
                        .ok_or_else(|| Untranslatable::Illegal("that option is not one this question offers".into()))?
                } else {
                    let mut matching = options.iter().filter(alike);
                    match (matching.next(), matching.next()) {
                        (Some(first), Some(second)) if (first.granted_by, first.paid_by, first.rider, first.kinds, first.spend_as) != (second.granted_by, second.paid_by, second.rider, second.kinds, second.spend_as) => {
                            return Err(Untranslatable::Illegal("several options are alike: say which with its OptionId".into()));
                        }
                        (Some(first), _) => first,
                        (None, _) => return Ok(Answer::Act(action)),
                    }
                };
                action.granted_by = taken.granted_by;
                action.paid_by = taken.paid_by;
                // So are the delayed ability riding the mana it assigns (CR 603.7a) and what its source was as it made it (CR
                // 106.3), which an answer does not name, and the type a unit is spent as though it were (CR 609.4b), which the
                // option's description says.
                action.rider = taken.rider;
                action.kinds = taken.kinds;
                action.spend_as = taken.spend_as;
            }
            Answer::Act(action)
        }
        AnswerPayload::AttackersDeclaredAnswer(a) => {
            let mut out = Vec::new();
            for attack in &a.attacks {
                let at = if attack.target_permanent.is_none() {
                    Target::Player(player_at(attack.target_player).ok_or_else(|| Untranslatable::Illegal("no such seat".into()))?)
                } else {
                    Target::Object(object(handles, game, attack.target_permanent)?)
                };
                out.push((object(handles, game, attack.attacker)?, at));
            }
            Answer::Attack(out)
        }
        AnswerPayload::BlockersDeclaredAnswer(a) => Answer::Block(
            a.blocks
                .iter()
                .map(|b| Ok((object(handles, game, b.blocker)?, object(handles, game, b.attacker)?)))
                .collect::<Result<_, Untranslatable>>()?,
        ),
        AnswerPayload::CombatDamageAssignedAnswer(a) => Answer::Shares(
            a.shares
                .iter()
                .map(|s| {
                    Ok((
                        object(handles, game, s.source)?,
                        if s.creature.is_none() { None } else { Some(object(handles, game, s.creature)?) },
                        u32::try_from(s.amount).map_err(|_| Untranslatable::Illegal(format!("{} is not an amount of damage", s.amount)))?,
                    ))
                })
                .collect::<Result<_, Untranslatable>>()?,
        ),
        AnswerPayload::CardsDistributedAnswer(a) => Answer::Placements {
            placements: a.placements.iter().map(|p| cards(handles, game, p)).collect::<Result<_, _>>()?,
            shuffle: a.shuffle,
        },
        AnswerPayload::TargetsChosenAnswer(a) => {
            let targets = a.targets.iter().map(|t| target(handles, game, t)).collect::<Result<Vec<_>, _>>()?;
            if crate::prompt::pile_selection(&request.kind) {
                Answer::Cards(targets.into_iter().map(|t| match t {
                    Target::Object(id) => Ok(id),
                    _ => Err(Untranslatable::Illegal("a pile contains only the offered cards or permanents".into())),
                }).collect::<Result<_, _>>()?)
            } else {
                Answer::Targets(targets)
            }
        }
        AnswerPayload::MayChosenAnswer(a) => {
            if a.accept {
                Answer::Yes
            } else {
                Answer::No
            }
        }
        AnswerPayload::ModesChosenAnswer(a) => {
            if let RequestKind::ChooseSubtype { choices, .. } = &request.kind {
                let i = a.modes.first().copied().unwrap_or(-1);
                let subtype = usize::try_from(i).ok().and_then(|i| choices.get(i)).copied();
                Answer::Subtype(subtype.ok_or_else(|| Untranslatable::Illegal("not one of the types offered".into()))?)
            } else if let RequestKind::ChooseNumber { least, most, .. } = &request.kind {
                if a.modes.len() != 1 { return Err(Untranslatable::Illegal("choose exactly one number".into())); }
                let index = u32::try_from(a.modes[0]).map_err(|_| Untranslatable::Illegal("not a number offered".into()))?;
                let value = least.checked_add(index).ok_or_else(|| Untranslatable::Illegal("not a number offered".into()))?;
                if value > *most { return Err(Untranslatable::Illegal("not a number offered".into())); }
                Answer::Announce(value)
            } else {
                Answer::Modes(
                    a.modes
                        .iter()
                        .map(|&m| u8::try_from(m).map_err(|_| Untranslatable::Illegal(format!("{m} is no mode offered"))))
                        .collect::<Result<_, _>>()?,
                )
            }
        }
        AnswerPayload::ReplacementChosenAnswer(a) => {
            Answer::Index(u8::try_from(a.index).map_err(|_| Untranslatable::Illegal(format!("{} is no choice offered", a.index)))?)
        }
        AnswerPayload::TriggersOrderedAnswer(a) => Answer::Order(
            a.order
                .iter()
                .map(|&m| u32::try_from(m).map_err(|_| Untranslatable::Illegal(format!("{m} is no place in the order"))))
                .collect::<Result<_, _>>()?,
        ),
        // An empty name is no name, which no name question allows (CR 201.3): never the lookup of "", which a nameless
        // token matches.
        AnswerPayload::CardNamedAnswer(a) if a.name.is_empty() => {
            return Err(Untranslatable::Illegal("a card name must be chosen".into()));
        }
        AnswerPayload::CardNamedAnswer(a) => {
            Answer::Name(Some(card(&a.name).ok_or_else(|| Untranslatable::Illegal(format!("no card is named \"{}\"", a.name)))?))
        }
        AnswerPayload::PlayerChosenAnswer(a) => {
            Answer::Player(player_at(a.player).ok_or_else(|| Untranslatable::Illegal("no such seat".into()))?)
        }
        AnswerPayload::ColorsChosenAnswer(a) => Answer::Colors(a.colors.iter().map(|&c| color_of(c)).collect()),
        AnswerPayload::TargetsDividedAnswer(a) => Answer::Divided(
            a.shares
                .iter()
                .map(|s| {
                    let amount = u32::try_from(s.amount).map_err(|_| Untranslatable::Illegal(format!("{} is no share of an amount", s.amount)))?;
                    Ok((target(handles, game, &s.target)?, amount))
                })
                .collect::<Result<_, Untranslatable>>()?,
        ),
        AnswerPayload::CountersRemovedAnswer(a) => Answer::Counters(
            a.removals
                .iter()
                .map(|r| {
                    let kind = CounterKind::ALL
                        .into_iter()
                        .find(|k| k.name() == r.counter)
                        .ok_or_else(|| Untranslatable::Illegal(format!("no counter is called \"{}\"", r.counter)))?;
                    Ok((object(handles, game, r.object)?, kind, u32::try_from(r.count).map_err(|_| Untranslatable::Illegal(format!("{} is not a number of counters", r.count)))?))
                })
                .collect::<Result<_, Untranslatable>>()?,
        ),
    })
}

fn wire_target(handles: &mut HandleSpace, t: Target) -> TargetMessage {
    match t {
        Target::Player(p) => TargetMessage::player(seat(p)),
        Target::Ability(serial) => TargetMessage::object(handles.handle(ability_key(serial))),
        Target::Object(id) => TargetMessage::object(handles.handle(id)),
        Target::None => TargetMessage::player(0),
    }
}

/// An engine answer as the wire's, in a seat's handles: the inverse of [`translate`], for saying what a scripted seat
/// is meant to answer (`Session::scenario`). Objects the seat has no handle for are given one.
pub fn payload_of(answer: &Answer, request: &Request, handles: &mut HandleSpace, game: &Game) -> AnswerPayload {
    match answer {
        Answer::CostPayment(index) => AnswerPayload::CostPaymentChosenAnswer(CostPaymentChosenAnswer { key: index.to_string() }),
        Answer::Pass => AnswerPayload::PassAnswer(PassAnswer {}),
        Answer::Cancel => AnswerPayload::CancelAnnouncementAnswer(CancelAnnouncementAnswer {}),
        Answer::Announce(value) if matches!(request.kind, RequestKind::ChooseNumber { least, most, .. }
            if most >= least && (most - least > 255 || *value > i32::MAX as u32)) => {
            AnswerPayload::NumberChosenAnswer(NumberChosenAnswer { value: *value })
        }
        Answer::Announce(value) => AnswerPayload::AnnounceAnswer(AnnounceAnswer { value: crate::prompt::wire(*value) }),
        Answer::Cards(ids) if crate::prompt::pile_selection(&request.kind) => AnswerPayload::TargetsChosenAnswer(TargetsChosenAnswer {
            targets: ids.iter().map(|&id| wire_target(handles, Target::Object(id))).collect(),
        }),
        Answer::Cards(ids) => AnswerPayload::CardsChosenAnswer(CardsChosenAnswer { cards: ids.iter().map(|&id| crate::prompt::offered_handle(game, handles, id)).collect() }),
        Answer::Act(action) => {
            // A player's own ability or action names no card, as its option does not (`prompt::option_message`).
            let own = action.kind == ActionKind::ActivateAbility && action.index >= PLAYER_SPECIAL_ACTION;
            let source = action.source.filter(|_| !own).map_or(ViewHandle::NONE, |s| handles.handle(s));
            let mut a = TakeActionAnswer::new(crate::prompt::action_kind_view(action.kind), source);
            a.ability_index = i32::from(action.index);
            // The option it takes, by its place in the question (`ActionOptionMessage::option_id`).
            if let RequestKind::PayCosts { options, .. } | RequestKind::UnlessPays { options, .. } | RequestKind::Priority { options } | RequestKind::ActivateManaAbility { options, .. } =
                &request.kind
                && let Some(i) = options.iter().position(|o| {
                    o.kind == action.kind
                        && o.source == action.source
                        && o.index == action.index
                        && o.granted_by == action.granted_by
                        && o.paid_by == action.paid_by
                        && (action.kind != ActionKind::AssignMana || (o.mana, o.restriction, o.snow, o.pay_snow, o.rider, o.kinds, o.spend_as) == (action.mana, action.restriction, action.snow, action.pay_snow, action.rider, action.kinds, action.spend_as))
                })
            {
                a.option_id = i as i32 + 1;
            }
            a.color = action.color.map(color_view);
            a.mana = action.mana.map(mana_view);
            a.snow = action.snow;
            a.pay_snow = action.pay_snow;
            a.manual_mana = action.manual_mana;
            if let Some(restriction) = action.restriction {
                (a.filter, a.effect, a.spend_subtypes, a.spend_mana_value) = restriction_view(restriction);
                a.spend_card = crate::view::restriction_card(handles, game, restriction);
            }
            // A mana ability's sacrifice goes to the wire as `Sacrifice`, not a target (`prompt::option_message`).
            let sacrifices = action.kind == ActionKind::ActivateAbility
                && action.source.is_some_and(|s| {
                    matches!(
                        game.chars(s).abilities().nth(action.index as usize).map(|a| game.cards.ability(a)),
                        Some(AbilityDef::Activated(d)) if d.is_mana_ability() && d.cost.parts.chosen_permanents().is_some_and(|p| p.n == 1)
                    )
                });
            if sacrifices && let Some(Target::Object(id)) = action.targets.first() {
                a.sacrifice = Some(handles.handle(*id));
            } else {
                a.targets = action.targets.iter().map(|&t| wire_target(handles, t)).collect();
            }
            AnswerPayload::TakeActionAnswer(a)
        }
        Answer::Targets(ts) => AnswerPayload::TargetsChosenAnswer(TargetsChosenAnswer { targets: ts.iter().map(|&t| wire_target(handles, t)).collect() }),
        Answer::Modes(ms) => AnswerPayload::ModesChosenAnswer(ModesChosenAnswer { modes: ms.iter().map(|&m| i32::from(m)).collect() }),
        Answer::Subtype(st) => {
            let index = match &request.kind {
                RequestKind::ChooseSubtype { choices, .. } => choices.iter().position(|c| c == st).map_or(-1, |i| i as i32),
                _ => -1,
            };
            AnswerPayload::ModesChosenAnswer(ModesChosenAnswer { modes: vec![index] })
        }
        Answer::Colors(cs) => AnswerPayload::ColorsChosenAnswer(ColorsChosenAnswer { colors: cs.iter().map(|&c| color_view(c)).collect() }),
        Answer::Yes => AnswerPayload::MayChosenAnswer(MayChosenAnswer { accept: true }),
        Answer::No => AnswerPayload::MayChosenAnswer(MayChosenAnswer { accept: false }),
        Answer::Attack(attacks) => AnswerPayload::AttackersDeclaredAnswer(AttackersDeclaredAnswer {
            attacks: attacks
                .iter()
                .map(|&(attacker, at)| match at {
                    Target::Player(p) => AttackMessage { attacker: handles.handle(attacker), target_player: seat(p), target_permanent: ViewHandle::NONE },
                    other => {
                        let permanent = match other {
                            Target::Object(id) => handles.handle(id),
                            _ => ViewHandle::NONE,
                        };
                        AttackMessage { attacker: handles.handle(attacker), target_player: 0, target_permanent: permanent }
                    }
                })
                .collect(),
        }),
        Answer::Block(blocks) => AnswerPayload::BlockersDeclaredAnswer(BlockersDeclaredAnswer {
            blocks: blocks.iter().map(|&(b, a)| BlockMessage { blocker: handles.handle(b), attacker: handles.handle(a) }).collect(),
        }),
        Answer::Player(p) => AnswerPayload::PlayerChosenAnswer(PlayerChosenAnswer { player: seat(*p) }),
        Answer::Name(id) => AnswerPayload::CardNamedAnswer(CardNamedAnswer { name: id.map_or(String::new(), |c| game.cards.get(c).name.to_string()) }),
        Answer::Order(order) => AnswerPayload::TriggersOrderedAnswer(TriggersOrderedAnswer { order: order.iter().map(|&o| crate::prompt::wire(o)).collect() }),
        Answer::Index(i) => AnswerPayload::ReplacementChosenAnswer(ReplacementChosenAnswer { index: i32::from(*i) }),
        Answer::Shares(shares) => AnswerPayload::CombatDamageAssignedAnswer(CombatDamageAssignedAnswer {
            shares: shares
                .iter()
                .map(|&(source, creature, amount)| DamageShareMessage {
                    source: handles.handle(source),
                    creature: creature.map_or(ViewHandle::NONE, |c| handles.handle(c)),
                    amount: amount as i32,
                })
                .collect(),
        }),
        Answer::Placements { placements, shuffle } => AnswerPayload::CardsDistributedAnswer(CardsDistributedAnswer {
            placements: placements.iter().map(|p| p.iter().map(|&id| handles.handle(id)).collect()).collect(),
            shuffle: *shuffle,
        }),
        Answer::Divided(shares) => AnswerPayload::TargetsDividedAnswer(TargetsDividedAnswer {
            shares: shares.iter().map(|&(t, amount)| TargetShareMessage { target: wire_target(handles, t), amount: i32::try_from(amount).unwrap_or(i32::MAX) }).collect(),
        }),
        Answer::Counters(taken) => AnswerPayload::CountersRemovedAnswer(CountersRemovedAnswer {
            removals: taken
                .iter()
                .map(|&(object, kind, n)| CounterPoolMessage { object: handles.handle(object), counter: kind.name().to_string(), count: n as i32 })
                .collect(),
        }),
    }
}

#[cfg(test)]
mod option_id_tests {
    use super::*;

    /// A priority question offering one card twice, by two permissions.
    fn fixture() -> (Game, Request, HandleSpace, ViewHandle) {
        let island = cantrip_engine::card("Island").unwrap();
        let game = Game::new(cantrip_engine::cards(), &Setup { decks: vec![vec![island; 20]; 2], seed: 1, ..Setup::default() });
        let source = ObjectId(0);
        let mut handles = HandleSpace::new();
        let handle = handles.handle(source);
        let first = ActionOption::on(ActionKind::CastSpell, source, 0);
        let second = ActionOption { granted_by: Some(Grant { object: ObjectId(1), ability: AbilityRef::default() }), ..first.clone() };
        let request = Request { id: 1, player: PlayerId(0), may_cancel: false, words: None, kind: RequestKind::Priority { options: vec![first, second] } };
        (game, request, handles, handle)
    }

    #[test]
    fn cost_payment_keys_are_exact_and_unbounded_by_a_byte() {
        let (game, mut request, mut handles, _) = fixture();
        request.kind = RequestKind::ChooseCostPayment {
            source: ObjectId(0),
            choices: (0..300).map(|i| cantrip_engine::CostPaymentChoice { label: format!("Pay cost {i}"), objects: Vec::new(), kind: cantrip_engine::CostPaymentKind::Life }).collect(),
        };
        let given = AnswerPayload::CostPaymentChosenAnswer(CostPaymentChosenAnswer { key: "299".into() });
        let Ok(answer) = translate(&given, &request, &handles, &game) else { panic!("the offered operation is accepted") };
        assert!(matches!(answer, Answer::CostPayment(299)));
        let AnswerPayload::CostPaymentChosenAnswer(back) = payload_of(&answer, &request, &mut handles, &game) else { panic!("a cost payment") };
        assert_eq!(back.key, "299");
        for key in ["300", "-1", "01", "not-a-number", "999999999999999999999999999999999999"] {
            let answer = AnswerPayload::CostPaymentChosenAnswer(CostPaymentChosenAnswer { key: key.into() });
            assert!(matches!(translate(&answer, &request, &handles, &game), Err(Untranslatable::Illegal(_))));
        }
    }

    #[test]
    fn replacement_occurrence_order_keys_do_not_wrap_at_255() {
        let (game, mut request, mut handles, _) = fixture();
        request.kind = RequestKind::OrderReplacementOccurrences {
            occurrences: (0..300).map(|i| cantrip_engine::ReplacementOccurrence::Life { player: PlayerId(0), amount: -i, occurrence: i as usize }).collect(),
        };
        let given = AnswerPayload::CostPaymentChosenAnswer(CostPaymentChosenAnswer { key: "299".into() });
        let Ok(answer) = translate(&given, &request, &handles, &game) else { panic!("offered occurrence") };
        assert!(matches!(answer, Answer::CostPayment(299)));
        let AnswerPayload::CostPaymentChosenAnswer(back) = payload_of(&answer, &request, &mut handles, &game) else { panic!("indexed answer") };
        assert_eq!(back.key, "299");
        for key in ["300", "-1", "01"] {
            let answer = AnswerPayload::CostPaymentChosenAnswer(CostPaymentChosenAnswer { key: key.into() });
            assert!(matches!(translate(&answer, &request, &handles, &game), Err(Untranslatable::Illegal(_))));
        }
    }

    #[test]
    fn the_option_taken_is_the_one_its_id_names_and_round_trips() {
        let (game, request, mut handles, source) = fixture();
        let mut taken = TakeActionAnswer::new(ActionKindView::CastSpell, source);
        taken.option_id = 2;
        let Ok(answer) = translate(&AnswerPayload::TakeActionAnswer(taken), &request, &handles, &game) else { panic!("an offered option") };
        let Answer::Act(action) = &answer else { panic!("an action") };
        assert_eq!(action.granted_by, Some(Grant { object: ObjectId(1), ability: AbilityRef::default() }));
        let AnswerPayload::TakeActionAnswer(back) = payload_of(&answer, &request, &mut handles, &game) else { panic!("an action") };
        assert_eq!(back.option_id, 2);
    }

    #[test]
    fn an_answer_without_an_id_is_refused_where_two_options_are_alike() {
        let (game, request, handles, source) = fixture();
        let taken = TakeActionAnswer::new(ActionKindView::CastSpell, source);
        assert!(matches!(translate(&AnswerPayload::TakeActionAnswer(taken), &request, &handles, &game), Err(Untranslatable::Illegal(_))));
    }

    #[test]
    fn an_id_the_question_has_not_or_of_another_option_is_refused() {
        let (game, request, handles, source) = fixture();
        for id in [i32::MIN, -1, 3, i32::MAX] {
            let mut taken = TakeActionAnswer::new(ActionKindView::CastSpell, source);
            taken.option_id = id;
            assert!(matches!(translate(&AnswerPayload::TakeActionAnswer(taken), &request, &handles, &game), Err(Untranslatable::Illegal(_))));
        }
        let mut taken = TakeActionAnswer::new(ActionKindView::CastSpell, source);
        taken.option_id = 1;
        taken.ability_index = 1;
        assert!(matches!(translate(&AnswerPayload::TakeActionAnswer(taken), &request, &handles, &game), Err(Untranslatable::Illegal(_))));
    }

    fn refused(payload: AnswerPayload, request: &Request, handles: &HandleSpace, game: &Game) -> bool {
        matches!(translate(&payload, request, handles, game), Err(Untranslatable::Illegal(_)))
    }

    /// An ability index that does not fit is refused, never clamped into another ability: -1 is not ability 0 (the option
    /// offered here), nor 300 the player's own (`AbilityRef::OWN`, 255), with or without the option's id.
    #[test]
    fn an_ability_index_that_does_not_fit_is_refused_never_clamped() {
        let (game, request, handles, source) = fixture();
        for index in [-1, 256, 300, i32::MIN, i32::MAX] {
            for option_id in [0, 1] {
                let mut taken = TakeActionAnswer::new(ActionKindView::CastSpell, source);
                taken.option_id = option_id;
                taken.ability_index = index;
                assert!(refused(AnswerPayload::TakeActionAnswer(taken), &request, &handles, &game), "ability index {index}, option {option_id}");
            }
        }
        let mut taken = TakeActionAnswer::new(ActionKindView::CastSpell, source);
        taken.option_id = 1;
        let Ok(Answer::Act(action)) = translate(&AnswerPayload::TakeActionAnswer(taken), &request, &handles, &game) else { panic!("the offered option") };
        assert_eq!(action.index, 0);
        let mut taken = TakeActionAnswer::new(ActionKindView::ActivateAbility, source);
        taken.ability_index = 255;
        let Ok(Answer::Act(action)) = translate(&AnswerPayload::TakeActionAnswer(taken), &request, &handles, &game) else { panic!("an index that fits") };
        assert_eq!(action.index, 255);
    }

    /// A mana value a restriction cannot hold is refused, never read as unrestricted mana; one that fits is the restriction.
    #[test]
    fn a_restriction_mana_value_that_does_not_fit_is_refused_never_unrestricted() {
        let (game, request, handles, _) = fixture();
        let assign = |mana_value: i32| {
            let mut taken = TakeActionAnswer::new(ActionKindView::AssignMana, ViewHandle::NONE);
            taken.mana = Some(ManaTypeView::Green);
            taken.filter = ManaSpendFilterView::ManaValueSpells;
            taken.spend_mana_value = mana_value;
            AnswerPayload::TakeActionAnswer(taken)
        };
        for mana_value in [-1, 256, i32::MAX] {
            assert!(refused(assign(mana_value), &request, &handles, &game), "mana value {mana_value}");
        }
        let Ok(Answer::Act(action)) = translate(&assign(4), &request, &handles, &game) else { panic!("a mana value that fits") };
        assert_eq!(action.restriction, Some(ManaRestriction::ManaValue(ManaValueSpells { at_least: 4, or_x: false, creature: false })));
    }

    /// A restriction is taken only as it writes back (CR 106.6): a field its filter has no place for - an effect beside subtypes
    /// or a mana value that never carry it, subtypes or a mana value beside a filter with none, subtypes on unrestricted mana - is
    /// refused, never read as the restriction the other fields name. Every restriction the host can offer is taken as itself.
    #[test]
    fn a_restriction_that_does_not_write_back_as_given_is_refused() {
        let (game, request, handles, _) = fixture();
        let assign = |filter, effect, subtypes: &[&str], mana_value| {
            let mut taken = TakeActionAnswer::new(ActionKindView::AssignMana, ViewHandle::NONE);
            taken.mana = Some(ManaTypeView::Green);
            (taken.filter, taken.effect, taken.spend_mana_value) = (filter, effect, mana_value);
            taken.spend_subtypes = subtypes.iter().map(|s| s.to_string()).collect();
            AnswerPayload::TakeActionAnswer(taken)
        };
        use ManaSpendEffectView as E;
        use ManaSpendFilterView as F;
        for (filter, effect, subtypes, mana_value) in [
            // Goblin mana that gives haste: read as plain Goblin mana before.
            (F::SubtypeSpells, E::GainsHaste, &["Goblin"][..], 0),
            // Unrestricted mana naming Dragons: read as unrestricted mana before.
            (F::None, E::None, &["Dragon"][..], 0),
            (F::None, E::None, &[][..], 3),
            // A mana value that makes its spell uncounterable: read as the mana value alone before.
            (F::ManaValueSpells, E::CantBeCountered, &[][..], 4),
            // Artifact-spell mana naming a subtype and a mana value, or a mana value none holds: read as artifact-spell mana before.
            (F::ArtifactSpells, E::None, &["Goblin"][..], 7),
            (F::ArtifactSpells, E::None, &[][..], -1),
            // A subtype twice, or one no card has.
            (F::SubtypeSpells, E::None, &["Goblin", "Goblin"][..], 0),
            (F::SubtypeSpells, E::None, &["Gobbo"][..], 0),
        ] {
            assert!(refused(assign(filter, effect, subtypes, mana_value), &request, &handles, &game), "{filter:?} {effect:?} {subtypes:?} {mana_value}");
        }
        let offered = ManaRestriction::NAMED.into_iter().map(|(r, _)| r).chain(ManaRestriction::ANY_OF.into_iter().map(ManaRestriction::AnyOf)).chain([
            ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Equipment).or_equip_abilities()),
            ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Room).or_unlocking_doors()),
            ManaRestriction::SubtypeGainsHaste(SubtypeSet::of(&[Subtype::Dragon])),
            ManaRestriction::Subtypes(SubtypeSpells { subtypes: SubtypeSet::of(&[Subtype::Elf]), chosen: false, creature: true, colorless: false, uncounterable: true, equip: false, unlock: false, abilities: None }),
            ManaRestriction::Subtypes(SubtypeSpells { subtypes: SubtypeSet::of(&[Subtype::Elemental]), chosen: false, creature: true, colorless: false, uncounterable: false, equip: false, unlock: false, abilities: Some(AbilitiesOf::Sources) }),
            ManaRestriction::Subtypes(SubtypeSpells::of(Subtype::Eldrazi).colorless().or_abilities_of_permanents()),
            ManaRestriction::mana_value_at_least(4),
            ManaRestriction::mana_value_at_least_or_x(4),
            ManaRestriction::ManaValue(ManaValueSpells { at_least: 4, or_x: true, creature: true }),
            ManaRestriction::Card(ObjectId::NONE),
        ]);
        for restriction in offered {
            let (filter, effect, subtypes, mana_value) = restriction_view(restriction);
            let subtypes: Vec<&str> = subtypes.iter().map(String::as_str).collect();
            let Ok(Answer::Act(action)) = translate(&assign(filter, effect, &subtypes, mana_value), &request, &handles, &game) else {
                panic!("{} is taken", restriction.name())
            };
            assert_eq!(action.restriction, Some(restriction), "{}", restriction.name());
        }
        let Ok(Answer::Act(action)) = translate(&assign(F::None, E::None, &[], 0), &request, &handles, &game) else { panic!("unrestricted mana is taken") };
        assert_eq!(action.restriction, None);
    }

    #[test]
    fn modes_that_do_not_fit_are_refused_never_clamped() {
        let (game, request, handles, _) = fixture();
        for modes in [vec![-1], vec![0, 256], vec![i32::MIN], vec![i32::MAX]] {
            assert!(refused(AnswerPayload::ModesChosenAnswer(ModesChosenAnswer { modes: modes.clone() }), &request, &handles, &game), "{modes:?}");
        }
        let Ok(Answer::Modes(modes)) = translate(&AnswerPayload::ModesChosenAnswer(ModesChosenAnswer { modes: vec![0, 2, 255] }), &request, &handles, &game) else {
            panic!("modes that fit")
        };
        assert_eq!(modes, [0, 2, 255]);
    }

    #[test]
    fn a_replacement_index_that_does_not_fit_is_refused_never_clamped() {
        let (game, request, handles, _) = fixture();
        for index in [-1, 256, i32::MIN, i32::MAX] {
            assert!(refused(AnswerPayload::ReplacementChosenAnswer(ReplacementChosenAnswer { index }), &request, &handles, &game), "{index}");
        }
        let Ok(Answer::Index(3)) = translate(&AnswerPayload::ReplacementChosenAnswer(ReplacementChosenAnswer { index: 3 }), &request, &handles, &game) else {
            panic!("an index that fits")
        };
    }

    /// A trigger order and a divided share are unsigned, and every `i32` too large for them fits: only a negative one does not.
    #[test]
    fn a_negative_trigger_place_or_divided_share_is_refused() {
        let (game, request, handles, _) = fixture();
        for order in [vec![-1], vec![1, -1], vec![i32::MIN]] {
            assert!(refused(AnswerPayload::TriggersOrderedAnswer(TriggersOrderedAnswer { order: order.clone() }), &request, &handles, &game), "{order:?}");
        }
        let Ok(Answer::Order(order)) = translate(&AnswerPayload::TriggersOrderedAnswer(TriggersOrderedAnswer { order: vec![1, 0, i32::MAX] }), &request, &handles, &game) else {
            panic!("an order that fits")
        };
        assert_eq!(order, [1, 0, i32::MAX as u32]);
        let divided = |amount: i32| AnswerPayload::TargetsDividedAnswer(TargetsDividedAnswer { shares: vec![TargetShareMessage { target: TargetMessage::player(1), amount }] });
        for amount in [-1, i32::MIN] {
            assert!(refused(divided(amount), &request, &handles, &game), "{amount}");
        }
        let Ok(Answer::Divided(shares)) = translate(&divided(2), &request, &handles, &game) else { panic!("a share that fits") };
        assert_eq!(shares, [(Target::Player(PlayerId(0)), 2)]);
    }

    /// A seat past the last a player can have is no seat: 257 is not seat 1, nor 256 the public.
    #[test]
    fn a_seat_that_does_not_fit_is_refused_never_wrapped() {
        let (game, request, handles, source) = fixture();
        assert_eq!(player_at(1), Some(PlayerId(0)));
        assert_eq!(player_at(255), Some(PlayerId(254)));
        for seat in [0, -1, 256, 257, 512, i32::MIN, i32::MAX] {
            assert_eq!(player_at(seat), None, "seat {seat}");
            assert!(refused(AnswerPayload::PlayerChosenAnswer(PlayerChosenAnswer { player: seat }), &request, &handles, &game), "seat {seat}");
            if seat != 0 {
                let targets = vec![TargetMessage::player(seat)];
                assert!(refused(AnswerPayload::TargetsChosenAnswer(TargetsChosenAnswer { targets }), &request, &handles, &game), "seat {seat}");
            }
            let attacks = vec![AttackMessage { attacker: source, target_player: seat, target_permanent: ViewHandle::NONE }];
            assert!(refused(AnswerPayload::AttackersDeclaredAnswer(AttackersDeclaredAnswer { attacks }), &request, &handles, &game), "seat {seat}");
        }
        let Ok(Answer::Player(PlayerId(1))) = translate(&AnswerPayload::PlayerChosenAnswer(PlayerChosenAnswer { player: 2 }), &request, &handles, &game) else {
            panic!("a seat that fits")
        };
    }
}
