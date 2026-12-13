//! The position as a flat map of keys to strings, as `src/Cantrip.Scripting/StateDump.cs` writes it, and the
//! comparison a scenario's expectations are checked by.

use std::collections::{BTreeMap, BTreeSet};

use cantrip_engine::*;

use crate::parse::Expectation;

#[derive(Debug, Clone, Default)]
pub struct StateDump {
    pub values: BTreeMap<String, String>,
    /// Keys whose lists compare as sets.
    unordered: BTreeSet<String>,
}

pub fn bot(p: PlayerId) -> String {
    format!("Bot{}", p.0 + 1)
}

pub fn step_short(step: Step) -> &'static str {
    match step {
        Step::Untap => "Untap",
        Step::Upkeep => "Upkeep",
        Step::Draw => "Draw",
        Step::PrecombatMain => "Main1",
        Step::BeginCombat => "BeginCombat",
        Step::DeclareAttackers => "Attackers",
        Step::DeclareBlockers => "Blockers",
        Step::CombatDamage => "Damage",
        Step::EndOfCombat => "EndCombat",
        Step::PostcombatMain => "Main2",
        Step::End => "End",
        Step::Cleanup => "Cleanup",
    }
}

/// The order a type line prints card types in, which is the order the C# engine lists them: "Kindred Creature",
/// "Artifact Creature", "Enchantment Creature", "Land Creature". A card's own types come first, in this order, and
/// the types effects added to it after them.
const TYPE_ORDER: [CardType; 10] = [
    CardType::Kindred,
    CardType::Artifact,
    CardType::Enchantment,
    CardType::Land,
    CardType::Planeswalker,
    CardType::Battle,
    CardType::Creature,
    CardType::Instant,
    CardType::Sorcery,
    CardType::Dungeon,
];

fn keyword_name(k: u8) -> &'static str {
    match k {
        0 => "Flying",
        1 => "Haste",
        2 => "Vigilance",
        3 => "Trample",
        4 => "FirstStrike",
        5 => "DoubleStrike",
        6 => "Deathtouch",
        7 => "Lifelink",
        8 => "Reach",
        9 => "Defender",
        10 => "Flash",
        11 => "Hexproof",
        12 => "Indestructible",
        13 => "Menace",
        14 => "Infect",
        15 => "Shadow",
        16 => "Shroud",
        17 => "CantBeCountered",
        18 => "CantBlock",
        19 => "CanBlockOnlyCreaturesWithFlying",
        20 => "DoesNotUntap",
        21 => "CrewsAsThoughPowerTwoGreater",
        22 => "CantBeBlocked",
        29 => "CantBeAttacked",
        30 => "CantBeBlockedByPowerTwoOrLess",
        31 => "CantBeBlockedExceptByThreeOrMore",
        23 => "CantSpendManaToCast",
        24 => "CastFromYourGraveyard",
        25 => "Retrace",
        26 => "Daybound",
        27 => "Nightbound",
        28 => "SplitSecond",
        32 => "Changeling",
        33 => "Decayed",
        34 => "CantBeBlockedByMoreThanOne",
        35 => "Islandwalk",
        36 => "Plainswalk",
        37 => "Swampwalk",
        38 => "Mountainwalk",
        39 => "Forestwalk",
        40 => "Banding",
        41 => "SaddlesAsThoughPowerTwoGreater",
        42 => "CantBeSacrificed",
        43 => "Morph",
        44 => "Disguise",
        45 => "Horsemanship",
        46 => "Fear",
        47 => "Intimidate",
        48 => "Skulk",
        49 => "NonbasicLandwalk",
        50 => "LegendaryLandwalk",
        51 => "Wither",
        56 => "Phasing",
        57 => "CantBeCopied",
        58 => "Mutate",
        59 => "ReadAhead",
        60 => "AssignsDamageByToughness",
        61 => "Suspend",
        62 => "SnowPlainswalk",
        63 => "SnowIslandwalk",
        64 => "SnowSwampwalk",
        65 => "SnowMountainwalk",
        66 => "SnowForestwalk",
        67 => "SnowLandwalk",
        68 => "Desertwalk",
        69 => "SnowCavewalk",
        70 => "SnowDesertwalk",
        71 => "SnowGatewalk",
        72 => "SnowLairwalk",
        73 => "SnowLocuswalk",
        74 => "SnowMinewalk",
        75 => "SnowPlanetwalk",
        76 => "SnowPowerPlantwalk",
        77 => "SnowSpherewalk",
        78 => "SnowTowerwalk",
        79 => "SnowTownwalk",
        80 => "SnowUrzaswalk",
        81 => "Cavewalk",
        82 => "Gatewalk",
        83 => "Lairwalk",
        84 => "Locuswalk",
        85 => "Minewalk",
        86 => "Planetwalk",
        87 => "PowerPlantwalk",
        88 => "Spherewalk",
        89 => "Towerwalk",
        90 => "Townwalk",
        91 => "Urzaswalk",
        92 => "CantAttack",
        93 => "Rebound",
        _ => "?",
    }
}

/// An object's subtypes as the dump lists them, sorted: every creature type (Changeling, CR 702.73a) is one entry,
/// `(every creature type)`, not three hundred.
fn subtype_names(c: &Chars) -> Vec<String> {
    let every = Subtype::CREATURE_TYPES.iter().all(|&t| c.subtypes.has(t));
    let mut subtypes: Vec<String> = c
        .subtypes
        .iter()
        .filter(|t| !(every && t.is_creature_type()))
        .map(|t| t.name().to_string())
        .chain(every.then(|| "(every creature type)".to_string()))
        .collect();
    subtypes.sort();
    subtypes
}

fn counter_token(kind: CounterKind) -> &'static str {
    kind.token()
}

pub fn mana_text(pool: &ManaPool) -> String {
    let mut s = String::new();
    for mana in Mana::ALL {
        for _ in 0..pool.get(mana) {
            s.push('{');
            s.push(mana.symbol());
            s.push('}');
        }
    }
    s
}

impl StateDump {
    fn set(&mut self, key: impl Into<String>, value: impl ToString) {
        self.values.insert(key.into(), value.to_string());
    }

    fn list(&mut self, key: &str, mut items: Vec<String>, ordered: bool) {
        if !ordered {
            items.sort();
            self.unordered.insert(key.to_string());
        }
        self.values.insert(format!("{key}.Count"), items.len().to_string());
        self.values.insert(key.to_string(), items.join("; "));
    }

    pub fn of(game: &Game) -> StateDump {
        let s = &game.state;
        let mut d = StateDump::default();
        d.set("Turn", s.turn.number);
        d.set("Step", step_short(s.turn.step()));
        d.set("ActivePlayer", bot(s.turn.active));
        d.set("PriorityPlayer", bot(game.pending().map(|r| r.player).unwrap_or(s.turn.priority)));
        d.set(
            "Result",
            match s.outcome {
                Outcome::InProgress => "InProgress".to_string(),
                Outcome::Draw => "Draw".to_string(),
                Outcome::Won(p) => format!("{} won", bot(p)),
            },
        );
        // Why a drawn game is drawn (CR 104.4), from the history: absent for a game not drawn.
        if let Some(reason) = game.log.iter().find_map(|r| match r.event {
            Event::GameDrawn { reason } => Some(reason),
            _ => None,
        }) {
            d.set("DrawReason", format!("{reason:?}"));
        }

        let stack: Vec<String> = s.stack.iter().rev().map(|item| game.known_name(item.object).to_string()).collect();
        d.list("Stack", stack.clone(), true);
        // Each spell's mana value on the stack (CR 202.3e: X counted as announced) and the X it was cast with, absent where
        // there was none: `Stack.<Name>`, numbered top first as the names are. Every spell's and ability's controller
        // (CR 112.2, 113.8; a delayed triggered ability's, CR 603.7d-g).
        for (at, item) in s.stack.iter().rev().enumerate() {
            let name = &stack[at];
            let same = stack.iter().filter(|n| *n == name).count();
            let label = if same == 1 { name.clone() } else { format!("{name}#{}", stack[..=at].iter().filter(|n| *n == name).count()) };
            d.set(format!("Stack.{label}.Controller"), bot(item.controller));
            if item.kind != StackKind::Spell {
                continue;
            }
            d.set(format!("Stack.{label}.ManaValue"), game.mana_value(item.object));
            // A spell cast face down (CR 708.4) has no name, as a face-down permanent has none: the card it is (the dump sees
            // everything).
            if s.obj(item.object).face_down {
                d.set(format!("Stack.{label}.FaceDown"), true);
                d.set(format!("Stack.{label}.FaceDownName"), game.cards.get(s.obj(item.object).card).name);
            }
            if s.obj(item.object).x > 0 {
                d.set(format!("Stack.{label}.X"), s.obj(item.object).x);
            }
            // Cast prototyped, or a copy of a spell that was (CR 719.3b-c): its mana cost, power and toughness are the
            // prototype's.
            if game.cards.get(game.chars(item.object).card).prototyped {
                d.set(format!("Stack.{label}.Prototyped"), true);
            }
            // Its subtypes as the spell it is (CR 205.3): what an effect makes it on the stack too ("it is a Vampire in
            // addition to its other types" while on the stack, The Tomb of Aclazotz), absent where it has none.
            let subtypes = subtype_names(&game.chars(item.object));
            if !subtypes.is_empty() {
                d.list(&format!("Stack.{label}.Subtypes"), subtypes, true);
            }
        }

        // The delayed triggered abilities waiting for their moment (CR 603.7), each named for the object it came from.
        let delayed: Vec<String> = s.delayed.iter().map(|d| game.known_name(d.source).to_string()).collect();
        d.list("Delayed", delayed, false);

        let mut exiled: Vec<ObjectId> = s.seats().flat_map(|p| s.zone(Zone::exile(p)).to_vec()).collect();
        exiled.sort();
        // A card exiled face down has no name in exile (CR 406.3): `Exile` lists it as "(face down)", and `Exile.FaceDown`, the
        // dump's own omniscient view, lists what those cards are.
        let face_down = |id: &ObjectId| s.obj(*id).face_down;
        d.list("Exile", exiled.iter().map(|id| if face_down(id) { "(face down)".to_string() } else { game.known_name(*id).to_string() }).collect(), false);
        let hidden: Vec<String> = exiled.iter().filter(|id| face_down(id)).map(|&id| game.known_name(id).to_string()).collect();
        if !hidden.is_empty() {
            d.list("Exile.FaceDown", hidden, false);
        }

        // Every permanent that left the battlefield, in order, from the history, as it last was there (CR 608.2h): "(tapped)"
        // when it was tapped as it left. A tap the history records after the permanent had left is not one it left with
        // (CR 701.26a: only a permanent becomes tapped), so a cost that taps and moves its source must pay the tap first.
        let records = game.history().all();
        let left: Vec<String> = records
            .iter()
            .enumerate()
            .filter_map(|(at, r)| match r.event {
                Event::ZoneChange { old, from, .. } if from.is(ZoneKind::Battlefield) => {
                    let tapped_later = records[at + 1..].iter().any(|later| matches!(later.event, Event::Tapped { permanent, .. } if permanent == old));
                    let tapped = s.obj(old).tapped && !tapped_later;
                    Some(if tapped { format!("{} (tapped)", game.known_name(old)) } else { game.known_name(old).to_string() })
                }
                _ => None,
            })
            .collect();
        d.list("LeftBattlefield", left, true);

        // Every prevention of damage (CR 615.6), in order, from the history (`Event::DamagePrevented`): how much, from which
        // source, to whom, and whose prevention effect it was - "3 Lightning Bolt > Black Panther, Hope Enduring by Black
        // Panther, Hope Enduring". Absent until damage has been prevented.
        let prevented: Vec<String> = records
            .iter()
            .filter_map(|r| match r.event {
                Event::DamagePrevented { source, target, amount, by, .. } => {
                    let to = match target {
                        Target::Player(p) => bot(p),
                        Target::Object(id) => game.known_name(id).to_string(),
                        _ => String::new(),
                    };
                    Some(format!("{amount} {} > {to} by {}", game.known_name(source), game.known_name(by)))
                }
                _ => None,
            })
            .collect();
        if !prevented.is_empty() {
            d.list("Prevented", prevented, true);
        }

        // Every time an Aura, Equipment or Fortification became attached to something (CR 701.3a), in order, from the
        // history (`Event::Attached`): "Bonesplitter > Grizzly Bears", "Curse of Opulence > Bot2". Absent until one has.
        let attached: Vec<String> = records
            .iter()
            .filter_map(|r| match r.event {
                Event::Attached { attachment, to } => {
                    let to = match to {
                        Target::Player(p) => bot(p),
                        Target::Object(id) => game.name(id).to_string(),
                        _ => String::new(),
                    };
                    Some(format!("{} > {to}", game.name(attachment)))
                }
                _ => None,
            })
            .collect();
        if !attached.is_empty() {
            d.list("Attached", attached, true);
        }

        let attackers = s
            .attackers
            .iter()
            .map(|a| {
                let at = match a.target {
                    Target::Player(p) => bot(p),
                    Target::Object(id) => game.known_name(id).to_string(),
                    Target::None | Target::Ability(_) => "nothing".into(),
                };
                // An attacker in a band (CR 702.22c) says which: `Benalish Hero > Bot2 (band 1)`.
                let band = if a.band == 0 { String::new() } else { format!(" (band {})", a.band) };
                format!("{} > {}{band}", game.known_name(a.id), at)
            })
            .collect();
        d.list("Combat.Attackers", attackers, false);
        let blocks = s.blocks.iter().map(|b| format!("{} > {}", game.known_name(b.blocker), game.known_name(b.attacker))).collect();
        d.list("Combat.Blocks", blocks, false);
        d.list("Combat.Blockers", s.blockers.iter().map(|&id| game.known_name(id).to_string()).collect(), false);
        // While a declaration's cost to attack is being paid (CR 508.1h-j): the total, what is still owed, and the attackers
        // it is for. Absent at any other time.
        if let Some(Request { kind: RequestKind::PayCosts { total, remaining, attackers, .. }, .. }) = game.pending()
            && !attackers.is_empty()
        {
            d.set("Combat.AttackCost", total.to_string());
            d.set("Combat.AttackCost.Remaining", remaining.to_string());
            d.list("Combat.AttackCost.Attackers", attackers.iter().map(|&a| game.known_name(a).to_string()).collect(), true);
        }
        // While a declaration of attackers some attack costs something to make is asked (CR 508.1h-j): the advice on the most
        // mana that could pay its total, where it contains no {X} and where it does (`AttackMana`), as the mana is before anything
        // attacks. Absent at any other time.
        if let Some(Request { kind: RequestKind::DeclareAttackers { costs, can_pay_total, .. }, .. }) = game.pending()
            && !costs.is_empty()
        {
            let mana = |n: u32| if n == u32::MAX { "unknown".to_string() } else { n.to_string() };
            d.set("Combat.AttackMana", mana(can_pay_total.without_x));
            d.set("Combat.AttackMana.X", mana(can_pay_total.with_x));
        }
        // While a declaration's cost to block is being paid (CR 509.1d-f), the same, with the blockers it is for.
        if let Some(Request { kind: RequestKind::PayCosts { total, remaining, blockers: Some(blockers), .. }, .. }) = game.pending() {
            d.set("Combat.BlockCost", total.to_string());
            d.set("Combat.BlockCost.Remaining", remaining.to_string());
            d.list("Combat.BlockCost.Blockers", blockers.iter().map(|&b| game.known_name(b).to_string()).collect(), true);
        }

        // Only once there is one (CR 726.1, 727.1): most games never have a monarch or the initiative.
        if let Some(p) = s.seats().find(|&p| s.player(p).monarch) {
            d.set("Monarch", bot(p));
        }
        if let Some(p) = s.seats().find(|&p| s.player(p).initiative) {
            d.set("Initiative", bot(p));
        }
        // Day and night (CR 732.1), the game's own designation: absent while it is neither.
        match s.turn.day_night {
            DayNight::Neither => {}
            DayNight::Day => d.set("DayNight", "Day"),
            DayNight::Night => d.set("DayNight", "Night"),
        }
        for p in s.seats() {
            let b = bot(p);
            let player = s.player(p);
            // The cards the player has looked at, in order (`Event::Looked`), once they have looked at any.
            let looked: Vec<String> = game
                .history()
                .select(EventQuery::kind(EventMask::LOOKED).player(p))
                .filter_map(|r| match r.event {
                    Event::Looked { card, .. } => Some(game.known_name(card).to_string()),
                    _ => None,
                })
                .collect();
            if !looked.is_empty() {
                d.list(&format!("{b}.Looked"), looked, true);
            }
            // Every exertion by this player this turn, including repeated exertions of one object (CR 701.43b).
            let exerted = game.history().this_turn().iter().filter_map(|record| match record.event {
                Event::Exerted { permanent, player: by } if by == p => Some(game.known_name(permanent).to_string()),
                _ => None,
            }).collect();
            d.list(&format!("{b}.Exertions"), exerted, false);
            // Every untapped permanent this player tapped this turn (CR 701.26a), in the order the history recorded it: the player is
            // whoever's instruction, cost or declaration tapped it, not the permanent's controller (`Event::Tapped`).
            let tapped = game.history().this_turn().iter().filter_map(|record| match record.event {
                Event::Tapped { permanent, player: by } if by == p => Some(game.known_name(permanent).to_string()),
                _ => None,
            }).collect();
            d.list(&format!("{b}.Taps"), tapped, false);
            // A completed surveil (CR 701.25d): both the number instructed and how many cards were actually looked at.
            let surveilled: Vec<String> = game
                .history()
                .select(EventQuery::kind(EventMask::SURVEILLED).player(p))
                .filter_map(|r| match r.event {
                    Event::Surveilled { count, looked, .. } => Some(format!("{count} requested, {looked} looked")),
                    _ => None,
                })
                .collect();
            if !surveilled.is_empty() {
                d.list(&format!("{b}.Surveilled"), surveilled, false);
            }
            // Every die this player rolled, oldest first: its sides and its result, with the natural result beside a result a
            // modifier changed (CR 706.2) - "d20: 17", "d20: 19 (natural 17)". Absent until one has.
            let rolled: Vec<String> = game
                .history()
                .select(EventQuery::kind(EventMask::DIE_ROLLED).player(p))
                .filter_map(|r| match r.event {
                    Event::DieRolled { sides, natural, result, .. } if result == natural as i32 => Some(format!("d{sides}: {result}")),
                    Event::DieRolled { sides, natural, result, .. } => Some(format!("d{sides}: {result} (natural {natural})")),
                    _ => None,
                })
                .collect();
            if !rolled.is_empty() {
                d.list(&format!("{b}.DiceRolled"), rolled, false);
            }
            if player.room != 0
                && let Some(dungeon) = game.cards.undercity
            {
                let label = label_text(&Label::Card(dungeon, player.room - 1));
                d.set(format!("{b}.Dungeon"), format!("Undercity: {}", label.split(" \u{2014} ").next().unwrap_or(&label)));
            }
            let completed = game.history().select(EventQuery::kind(EventMask::DUNGEON_COMPLETED).player(p)).count();
            if completed > 0 {
                d.set(format!("{b}.DungeonsCompleted"), completed);
            }
            // How many times the Ring has tempted the player (CR 701.54c-d): how many abilities their Ring has.
            let tempted = game.history().times_ring_tempted(p);
            if tempted > 0 {
                d.set(format!("{b}.RingTempted"), tempted);
            }
            // The designations a keyword gives for the rest of the game (CR 702.131c, 702.195b): only once had.
            if player.citys_blessing {
                d.set(format!("{b}.CitysBlessing"), true);
            }
            if player.enduring_story {
                d.set(format!("{b}.EnduringStory"), true);
            }
            // Speed (CR 702.179): absent while the player has none (CR 702.179b).
            if let Some(speed) = player.speed {
                d.set(format!("{b}.Speed"), speed);
            }
            d.set(format!("{b}.Life"), player.life);
            d.set(format!("{b}.Poison"), player.poison());
            d.set(format!("{b}.Shuffles"), game.history().count(EventQuery::kind(EventMask::SHUFFLED).player(p)));
            d.set(format!("{b}.Searches"), game.history().count(EventQuery::kind(EventMask::SEARCHED).player(p)));
            if player.lost {
                d.set(format!("{b}.Status"), "Lost");
            }
            // An effect that says an opponent wins does nothing for them (CR 104.2b): Platinum Angel, Darksteel Angel.
            if game.cant_win(p) {
                d.set(format!("{b}.CantWin"), true);
            }
            // "You may look at the top card of your library any time" (CR 401.2): absent while nothing lets the player.
            if game.may_look_at_library_top(p) {
                d.set(format!("{b}.MayLookAtLibraryTop"), true);
            }
            // The engine's filtered visibility, for each opponent as well as the owner.
            let shown = visibility::observable(game, p, &Default::default());
            for owner in s.seats() {
                let owner_bot = bot(owner);
                let top = s.zone(Zone::library(owner)).first().copied();
                d.set(format!("{b}.Sees.{owner_bot}.LibraryTop"), top.filter(|id| shown.contains(id)).map_or("(hidden)".to_string(), |id| game.known_name(id).to_string()));
                d.set(format!("{b}.Sees.{owner_bot}.LibraryTopObject"), top.filter(|id| shown.contains(id)).map_or("(hidden)".to_string(), |id| id.0.to_string()));
                // The cards of another player's hand this player sees, by name (a reveal in effect, CR 701.20a; the hand of a
                // player they control, CR 724.4): empty while they see none of it.
                if owner != p {
                    let seen: Vec<String> = s.zone(Zone::hand(owner)).iter().filter(|id| shown.contains(id)).map(|&id| game.known_name(id).to_string()).collect();
                    d.list(&format!("{b}.Sees.{owner_bot}.Hand"), seen, false);
                    // The face-down permanents another player controls this player knows the faces of, by name (CR 708.5: a
                    // rule that lets them look, Found Footage; the permanents of a player they control, CR 724.4): empty
                    // while they know none.
                    let faces: Vec<String> = s
                        .battlefield()
                        .iter()
                        .filter(|&&id| s.obj(id).face_down && s.obj(id).controller == owner && visibility::knows_face(game, p, id))
                        .map(|&id| game.cards.get(s.obj(id).card).name.to_string())
                        .collect();
                    d.list(&format!("{b}.Sees.{owner_bot}.FaceDown"), faces, false);
                }
            }
            // How they lost (CR 104.3), from the history: absent for a player who has not, or who left another way.
            if let Some(reason) = game.log.iter().find_map(|r| match r.event {
                Event::GameLost { player, reason, .. } if player == p => Some(reason),
                _ => None,
            }) {
                d.set(format!("{b}.LostTo"), format!("{reason:?}"));
            }
            d.set(format!("{b}.Energy"), player.energy());
            if player.experience() > 0 {
                d.set(format!("{b}.Experience"), player.experience());
            }
            // Rad counters (CR 122.1i, 729): absent while the player has none.
            if player.rad() > 0 {
                d.set(format!("{b}.Rad"), player.rad());
            }
            d.set(format!("{b}.LandsPlayed"), player.lands_played);
            // "Skips their next N turns" (CR 500.11, 614.10): the turns still to skip, one effect each.
            let skips = s.effects.iter().filter(|e| e.kind == EffectKind::SkipNextTurn(p)).count();
            if skips > 0 {
                d.set(format!("{b}.TurnsToSkip"), skips);
            }
            // The control of a player (CR 724): who controls them now, and the effects waiting for their next turn, each
            // its controller, oldest first ("Bot1+extra" for one that gives an extra turn after it, "Bot1+combat" for one that
            // controls only the next combat phase, "Bot1+resolving" for one that waits for a spell on the stack to resolve).
            let controller = s.player_controller(p);
            if controller != p {
                d.set(format!("{b}.ControlledBy"), bot(controller));
            }
            let mut waiting: Vec<&ContinuousEffect> =
                s.effects.iter().filter(|e| matches!(e.kind, EffectKind::ControlNext { player, .. } if player == p)).collect();
            if !waiting.is_empty() {
                waiting.sort_by_key(|e| e.timestamp);
                let by: Vec<String> = waiting
                    .iter()
                    .map(|e| match e.kind {
                        EffectKind::ControlNext { window: ControlWindow::Turn { then_extra_turn: true }, .. } => format!("{}+extra", bot(e.controller)),
                        EffectKind::ControlNext { window: ControlWindow::CombatPhase, .. } => format!("{}+combat", bot(e.controller)),
                        EffectKind::ControlNext { window: ControlWindow::Resolution, .. } => format!("{}+resolving", bot(e.controller)),
                        _ => bot(e.controller),
                    })
                    .collect();
                d.set(format!("{b}.NextTurnControlledBy"), by.join(", "));
            }
            let lasting = player.lasting_mana();
            let mut mana = if lasting.is_empty() {
                mana_text(&player.pool)
            } else {
                format!("{} lasting {}", mana_text(&player.pool), mana_text(&lasting))
            };
            // Restricted mana apart, each kind with its restriction: "{R}{R} (GainsHaste)".
            // In `ManaRestriction::NAMED`'s order, those of subtypes after in the order they came.
            let mut restricted: Vec<(ManaRestriction, ManaPool)> = s.restricted_of(p).collect();
            restricted.sort_by_key(|(r, _)| ManaRestriction::NAMED.iter().position(|(n, _)| n == r).unwrap_or(usize::MAX));
            for &(restriction, pool) in &restricted {
                // What of it outlasts its step (CR 106.4, 500.5), as ordinary mana's "lasting" says.
                let lasting = s.mana_lasting_past(p, Some(restriction), ManaLasts::Step);
                for m in Mana::ALL {
                    let n = pool.get(m);
                    if n > 0 {
                        let mut one = ManaPool::default();
                        one.0[m as usize] = n;
                        // Mana for one card names it: "{R}{R} (Card Lightning Bolt)", "(Card none)" for a card that never was.
                        let mut name = match restriction.names_card() {
                            Some(card) if card == ObjectId::NONE => format!("{} none", restriction.name()),
                            Some(card) => format!("{} {}", restriction.name(), game.known_name(card)),
                            None => restriction.name(),
                        };
                        // "{G}{G}{G} (ArtifactSpells lasting {G}{G})".
                        if lasting.get(m) > 0 {
                            let mut lasts = ManaPool::default();
                            lasts.0[m as usize] = lasting.get(m);
                            name = format!("{name} lasting {}", mana_text(&lasts));
                        }
                        mana = format!("{mana} {} ({name})", mana_text(&one)).trim().to_string();
                    }
                }
            }
            d.set(format!("{b}.Mana"), mana);
            // The pool's mana by the source that produced it (CR 106.3), in the order it came: "{W} Barracks of the Thousand,
            // {W}{W} Plains" (restricted mana too, without its restriction).
            let from: Vec<String> = s
                .mana_from_of(p)
                .map(|e| format!("{} {}", format!("{}{}", mana_text(&e.pool), if e.snow() { " snow" } else { "" }), if e.source == ObjectId::NONE { "none".to_string() } else { game.known_name(e.source).to_string() }))
                .collect();
            if !from.is_empty() {
                d.list(&format!("{b}.ManaFrom"), from, false);
            }
            let names = |ids: &[ObjectId]| ids.iter().map(|&id| game.known_name(id).to_string()).collect::<Vec<_>>();
            d.list(&format!("{b}.Hand"), names(s.zone(Zone::hand(p))), false);
            // Cards this player revealed, sorted by name, one per reveal, from the history (`Event::Revealed`): a beheld card (CR
            // 701.4a), a spliced one, the card an ability was activated from in a hand or a library (CR 602.2a).
            // A face-down permanent or spell revealed where it is (CR 708.9, 701.40g) by the card it really is.
            let revealed: Vec<String> = game
                .history()
                .all()
                .iter()
                .filter_map(|r| match r.event {
                    Event::Revealed { player, card } if player == p => {
                        Some(if s.obj(card).face_down { game.cards.get(s.obj(card).card).name } else { game.known_name(card) }.to_string())
                    }
                    _ => None,
                })
                .collect();
            if !revealed.is_empty() {
                d.list(&format!("{b}.Revealed"), revealed, false);
            }
            // The crimes this player committed (CR 700.13), in order, from the history (`Event::CrimeCommitted`): each the
            // spell, or the source of the ability, that was one.
            let crimes: Vec<String> = game
                .history()
                .all()
                .iter()
                .filter_map(|r| match r.event {
                    Event::CrimeCommitted { player, by } if player == p => Some(game.known_name(by).to_string()),
                    _ => None,
                })
                .collect();
            if !crimes.is_empty() {
                d.list(&format!("{b}.Crimes"), crimes, true);
            }
            // The choices this player made as one of several players asked in turn, in order, as every player was told them as
            // they were made (CR 101.4b), from the history (`Event::Chose`): an object by name (a card chosen in a hidden zone too,
            // which the other seats were told only as a card, CR 101.4a), a player as `BotN`, an option by its text in the words
            // it was offered in (CR 612.1), a number,
            // a "you may" as `Yes` or `No`, a choice of nothing as `Nothing`, and a payment asked as `Paid` or `Declined`. A
            // check between two players' choices reads what the later one knows.
            let chose: Vec<String> = game
                .history()
                .all()
                .iter()
                .filter_map(|r| match r.event {
                    Event::Chose { player, choice, .. } if player == p => Some(match choice {
                        ChoiceMade::Object(object) => game.known_name(object).to_string(),
                        ChoiceMade::Player(chosen) => bot(chosen),
                        // In the words it was offered in, as the player chose it (CR 612.1).
                        ChoiceMade::Option(card, index, words) => label_text_in(game.cards, &Label::Card(card, index).with_words(words.words())).into_owned(),
                        ChoiceMade::Number(n) => n.to_string(),
                        ChoiceMade::Paid(true) => "Paid".to_string(),
                        ChoiceMade::Paid(false) => "Declined".to_string(),
                        ChoiceMade::May(true) => "Yes".to_string(),
                        ChoiceMade::May(false) => "No".to_string(),
                        ChoiceMade::Nothing => "Nothing".to_string(),
                    }),
                    _ => None,
                })
                .collect();
            // Written when empty too, so that a check can say nothing was told (`Bot1.Chose =`).
            d.list(&format!("{b}.Chose"), chose, true);
            d.list(&format!("{b}.Library"), names(s.zone(Zone::library(p))), true);
            // The card on top of the player's library, by name (CR 401.1): absent for an empty library.
            if let Some(&top) = s.zone(Zone::library(p)).first() {
                d.set(format!("{b}.Library.Top"), game.known_name(top));
            }
            // The companion the player revealed before the game (CR 103.2b), wherever it has gone since; empty for none.
            d.set(format!("{b}.Companion"), s.player(p).companion.map_or("", |companion| game.known_name(companion)));
            // The cards the player owns outside the game (CR 400.11a), in the order the sideboard lists them.
            d.list(&format!("{b}.Sideboard"), names(s.zone(Zone::sideboard(p))), true);
            let mut graveyard = names(s.zone(Zone::graveyard(p)));
            graveyard.reverse();
            d.list(&format!("{b}.Graveyard"), graveyard, true);
            // The power and toughness of a creature card in a hand, a graveyard or a library (CR 604.3: a characteristic-defining
            // ability works in every zone), `Bot1.Graveyard.Sandman, Shifting Scoundrel.Power`, and its subtypes (`.Subtypes`, absent
            // with none: what a static ability that works in every zone made it, Arcane Adaptation's chosen type); a name held twice
            // is `Name#1`, `Name#2` in zone order (a library's top first, a graveyard's bottom first). Every card there has
            // `.Colors` (empty when colorless): an effect may change a card's colors outside the battlefield (Mycosynth Lattice's
            // "all cards that aren't on the battlefield ... are colorless"), and outside the game (CR 400.11c) only its own
            // characteristic-defining abilities do. A card the player owns in exile has the same keys, `Bot1.Exile.<Name>`
            // (by what it is, face down or not: the `Exile` list is the one that hides it). Counters on a card in any of these
            // zones are `.Counters.<Kind>`, as on a permanent: a card in exile can have them (suspend's time counters, CR
            // 702.62a), and an effect must not put them on one it means for a permanent that never arrived.
            for (zone, label) in [(Zone::hand(p), "Hand"), (Zone::graveyard(p), "Graveyard"), (Zone::library(p), "Library"), (Zone::sideboard(p), "Sideboard"), (Zone::exile(p), "Exile")] {
                let ids = s.zone(zone).to_vec();
                for &id in &ids {
                    let c = game.chars(id);
                    let outside = zone.is(ZoneKind::Sideboard);
                    let name = game.known_name(id);
                    let same: Vec<ObjectId> = ids.iter().copied().filter(|&o| game.known_name(o) == name).collect();
                    let key = if same.len() == 1 {
                        format!("{b}.{label}.{name}")
                    } else {
                        format!("{b}.{label}.{name}#{}", same.iter().position(|&o| o == id).unwrap() + 1)
                    };
                    let mut colors: Vec<String> = c.colors.iter().map(|c| c.name().to_string()).collect();
                    colors.sort();
                    d.list(&format!("{key}.Colors"), colors, true);
                    for kind in CounterKind::ALL {
                        let n = s.obj(id).counters(kind);
                        if n != 0 {
                            d.set(format!("{key}.Counters.{}", counter_token(kind)), n);
                        }
                    }
                    if outside || !c.is(CardType::Creature) {
                        continue;
                    }
                    d.set(format!("{key}.Power"), c.power.unwrap_or(0));
                    d.set(format!("{key}.Toughness"), c.toughness.unwrap_or(0));
                    let subtypes = subtype_names(&c);
                    if !subtypes.is_empty() {
                        d.list(&format!("{key}.Subtypes"), subtypes, true);
                    }
                }
            }

            // CR 114: the emblems a player owns, from the one shared command zone.
            let emblems = s.zone(Zone::COMMAND).iter().filter(|&&id| s.obj(id).owner == p && game.cards.is_emblem(s.obj(id))).map(|&id| game.known_name(id).to_string()).collect();
            d.list(&format!("{b}.Emblems"), emblems, false);
            // What made each emblem whose text names its maker (`Query::made_by`), in the order of the list above, and the cards
            // in exile linked to it: absent with none. An entry is that object as it was, wherever it is now (CR 400.7).
            let makers: Vec<Linked> = s.zone(Zone::COMMAND).iter().filter(|&&id| s.obj(id).owner == p && game.cards.is_emblem(s.obj(id))).filter_map(|&id| s.made_by(id)).collect();
            if !makers.is_empty() {
                d.list(&format!("{b}.Emblems.MadeBy"), makers.iter().map(|by| game.known_name(by.object).to_string()).collect(), false);
                // Each emblem's cards sorted, the emblems' groups apart by a `|` item, in emblem order.
                let mut exiled: Vec<String> = Vec::new();
                for (i, &by) in makers.iter().enumerate() {
                    let mut group: Vec<String> = Query::exiled_with(game, by).into_iter().map(|id| game.known_name(id).to_string()).collect();
                    group.sort();
                    if i > 0 {
                        exiled.push("|".to_string());
                    }
                    exiled.extend(group);
                }
                let cards = exiled.iter().filter(|e| *e != "|").count();
                d.set(format!("{b}.Emblems.ExiledWithMakers.Count"), cards);
                d.set(format!("{b}.Emblems.ExiledWithMakers"), exiled.join("; "));
            }
            // Commanders in the shared command zone, by owner (CR 903.8).
            let commanders = s.zone(Zone::COMMAND).iter().filter(|&&id| s.obj(id).owner == p && s.obj(id).commander).map(|&id| game.known_name(id).to_string()).collect();
            d.list(&format!("{b}.Command"), commanders, false);
            // Every card the player owns that carries a commander designation, wherever it is (CR 903.3c): a merged
            // permanent is named as it currently is, and a commander keeps its designation outside the command zone.
            let mut designated: Vec<ObjectId> = s.zones.iter().flatten().copied()
                .filter(|&id| s.obj(id).commander && s.obj(id).owner == p).collect();
            designated.sort_by_key(|&id| s.obj(id).commander_id.unwrap_or(id).0);
            let designated: Vec<String> = designated.iter().map(|&id| game.known_name(id).to_string()).collect();
            d.list(&format!("{b}.Commanders"), designated, false);
            // The combined color identity of the player's designated commanders (CR 903.4a), in WUBRG order; `(none)`
            // for a seat with no commander.
            let identity = game.commander_color_identity(p).map_or_else(|| "(none)".to_string(),
                |set| set.iter().map(|c| c.name().to_string()).collect::<Vec<_>>().join("; "));
            d.set(format!("{b}.CommanderColorIdentity"), identity);
            // Per-identity Commander counters are derived from event history, not a mutable total (`Game::commander_*`).
            let mut commander_ids: Vec<ObjectId> = s.objects.iter().enumerate().filter_map(|(index, obj)| {
                (obj.commander && obj.owner == p && obj.commander_id == Some(ObjectId(index as u32))).then_some(ObjectId(index as u32))
            }).collect();
            commander_ids.sort_by_key(|&id| game.known_name(id).to_string());
            for &commander in &commander_ids {
                let name = game.known_name(commander);
                let same = commander_ids.iter().filter(|&&id| game.known_name(id) == name).count();
                let label = if same > 1 {
                    let rank = commander_ids.iter().take_while(|&&id| id != commander).filter(|&&id| game.known_name(id) == name).count() + 1;
                    format!("{name}#{rank}")
                } else { name.to_string() };
                let cast_count = game.commander_cast_count(commander);
                d.set(format!("{b}.Commander.{label}.CastCount"), cast_count);
                for recipient in s.seats() {
                    let damage = game.commander_damage(commander, recipient);
                    d.set(format!("{b}.Commander.{label}.DamageTo.{}", bot(recipient)), damage);
                }
            }

            // The battlefield, and its phased-out permanents (CR 702.26b) apart, as `BotN.PhasedOut` under the player who controlled
            // them as they phased out, with the same keys for each.
            for (row, zone) in [("Battlefield", Zone::BATTLEFIELD), ("PhasedOut", Zone::PHASED_OUT)] {
                let permanents: Vec<ObjectId> = s.zone(zone).iter().copied().filter(|&id| s.obj(id).controller == p).collect();
                d.list(&format!("{b}.{row}"), names(&permanents), false);
                for &id in &permanents {
                    let name = game.known_name(id);
                    let same: Vec<ObjectId> = permanents.iter().copied().filter(|&o| game.known_name(o) == name).collect();
                    let label = if same.len() == 1 {
                        name.to_string()
                    } else {
                        format!("{name}#{}", same.iter().position(|&o| o == id).unwrap() + 1)
                    };
                    let key = format!("{b}.{row}.{label}");
                    let obj = s.obj(id);
                    let c = game.chars(id);
                    d.set(format!("{key}.Tapped"), obj.tapped);
                    // Face down (CR 708): the card it is turned up as (the dump sees everything).
                    if obj.face_down {
                        d.set(format!("{key}.FaceDown"), true);
                        d.set(format!("{key}.FaceDownName"), game.cards.get(obj.card).name);
                    }
                    if obj.token {
                        d.set(format!("{key}.Token"), true);
                    }
                    // A prototyped permanent, or a copy of one (CR 719.3b-d).
                    if game.cards.get(c.card).prototyped {
                        d.set(format!("{key}.Prototyped"), true);
                    }
                    // Back face up (CR 701.27h), whatever a copy effect makes it look like (CR 707.2).
                    if obj.transformed {
                        d.set(format!("{key}.Transformed"), true);
                    }
                    // Its mana value (CR 202.3): a Room's unlocked doors' (CR 709.5), a transformed permanent's front face's
                    // (CR 202.3b), 0 for a copy of a back face or a face-down permanent.
                    d.set(format!("{key}.ManaValue"), game.mana_value(id));
                    // The X its spell was cast with (CR 107.3m), carried to the permanent: absent where there was none.
                    if obj.x > 0 {
                        d.set(format!("{key}.X"), obj.x);
                    }
                    // A Room (CR 709.5): its unlocked doors by name, whatever the doors are.
                    let room = game.cards.get(c.card);
                    if room.is_room() {
                        let doors: Vec<String> = room.unlocked_doors(obj.marks.doors).map(|half| half.name.to_string()).collect();
                        d.list(&format!("{key}.Doors"), doors, true);
                    }
                    if obj.prepared {
                        d.set(format!("{key}.Prepared"), true);
                    }
                    // What an Aura or Equipment is attached to (CR 301.5a, 303.4), by name, while it is attached to anything.
                    if let Some(host) = obj.attached_to
                        && s.obj(host).became.is_none()
                    {
                        d.set(format!("{key}.AttachedTo"), game.known_name(host));
                    }
                    // An Aura that enchants a player (CR 303.4, 702.5d) is attached to them, by seat.
                    if let Some(player) = obj.attached_player {
                        d.set(format!("{key}.AttachedTo"), bot(player));
                    }
                    if obj.marks.monstrous {
                        d.set(format!("{key}.Monstrous"), true);
                    }
                    if obj.marks.solved {
                        d.set(format!("{key}.Solved"), true);
                    }
                    if game.is_suspected(id) {
                        d.set(format!("{key}.Suspected"), true);
                    }
                    if game.is_ring_bearer(id) {
                        d.set(format!("{key}.RingBearer"), true);
                    }
                    // The creature it is paired with by soulbond (CR 702.95b), by name, while it is paired.
                    if let Some(partner) = game.paired_with(id) {
                        d.set(format!("{key}.PairedWith"), game.known_name(partner));
                    }
                    if game.is_saddled(id) {
                        d.set(format!("{key}.Saddled"), true);
                    }
                    if obj.marks.exerted_by != 0 {
                        d.set(format!("{key}.Exerted"), true);
                    }
                    // The players who goaded it (CR 701.15a), while any goad lasts.
                    let mut goaders: Vec<usize> = Query::goaders(game, id).iter().map(|p| p.0 as usize + 1).collect();
                    if !goaders.is_empty() {
                        goaders.sort_unstable();
                        goaders.dedup();
                        let names: Vec<String> = goaders.iter().map(|n| format!("Bot{n}")).collect();
                        d.set(format!("{key}.GoadedBy"), names.join("; "));
                    }
                    // The players and permanents it must attack if able (CR 508.1d), one for each such effect, whether or not
                    // it is yet the turn the effect applies in.
                    let mut must: Vec<String> = s
                        .effects
                        .iter()
                        .filter_map(|e| match e.kind {
                            EffectKind::MustAttackAt(Target::Player(p)) if e.affected == id => Some(format!("Bot{}", p.0 + 1)),
                            EffectKind::MustAttackAt(Target::Object(o)) if e.affected == id => Some(game.name(o).to_string()),
                            _ => None,
                        })
                        .collect();
                    if !must.is_empty() {
                        must.sort();
                        d.set(format!("{key}.MustAttack"), must.join("; "));
                    }
                    // A resolved "it can't be blocked this turn" (CR 509.1b, 611.2c), while it lasts: an effect, not a keyword.
                    if s.effects.iter().any(|e| e.affected == id && e.kind == EffectKind::CantBeBlocked) {
                        d.set(format!("{key}.CantBeBlocked"), true);
                    }
                    // Each resolved restriction on blocking it (CR 509.1b, 611.2c), while it lasts, in its card's words: an effect, not a
                    // keyword.
                    let mut restrictions: Vec<String> = s
                        .effects
                        .iter()
                        .filter_map(|e| match e.kind {
                            EffectKind::BlockRestriction { card, index } if e.affected == id => {
                                game.cards.get(card).lasting_block_rules.get(index as usize)
                                    .map(|r| cantrip_engine::text::changed_text(r.text, game.cards.get(card), game.cards, e.words))
                            }
                            _ => None,
                        })
                        .collect();
                    if !restrictions.is_empty() {
                        restrictions.sort_unstable();
                        d.set(format!("{key}.BlockRestriction"), restrictions.join("; "));
                    }
                    // A resolved "doesn't untap during its controller's next untap step" on it (CR 502.3, 611.2c), while it
                    // lasts: an effect, not a keyword.
                    if s.effects.iter().any(|e| e.affected == id && e.kind == EffectKind::DoesntUntap) {
                        d.set(format!("{key}.DoesntUntap"), true);
                    }
                    // Each resolved rule about an open set that takes it in now (CR 611.2c), in its card's words: an effect,
                    // not a keyword.
                    let mut rules: Vec<String> = s
                        .effects
                        .iter()
                        .filter_map(|e| match e.kind {
                            EffectKind::LastingRule { card, index, .. } => game
                                .cards
                                .get(card)
                                .lasting_rules
                                .get(index as usize)
                                .filter(|_| game.lasting_rule_applies(e, id))
                                .map(|r| cantrip_engine::text::changed_text(r.text, game.cards.get(card), game.cards, e.words)),
                            _ => None,
                        })
                        .collect();
                    if !rules.is_empty() {
                        rules.sort_unstable();
                        d.set(format!("{key}.LastingRules"), rules.join("; "));
                    }
                    // What was chosen for it, as an ability of the text it has now reads it (CR 607.2d, 607.5): a choice made by
                    // a text it no longer has as its own is no part of it.
                    let own = game.cards.linked_to(s, id);
                    if let Some(chosen) = s.chosen_player(own) {
                        d.set(format!("{key}.ChosenPlayer"), chosen.0 + 1);
                    }
                    // The word chosen as it entered (CR 607.2f): "Jeskai", "Odd".
                    if let Some(chosen) = s.chosen_option(own) {
                        let label = Label::Option(chosen.card, chosen.index).with_words(Query::words(game, id));
                        d.set(format!("{key}.ChosenOption"), label_text_in(game.cards, &label));
                    }
                    if let Some(chosen) = s.chosen_number(own) {
                        d.set(format!("{key}.ChosenNumber"), chosen);
                    }
                    // The permanent chosen as it entered (CR 614.12a, 607.2d) or as an ability of it resolved, while it is
                    // still that permanent on the battlefield: one that left, or came back as a new object (CR 400.7), is
                    // chosen no longer.
                    if let Some(chosen) = s.chosen_object(own)
                        && s.obj(chosen).became.is_none()
                        && s.obj(chosen).zone.is(ZoneKind::Battlefield)
                    {
                        d.set(format!("{key}.ChosenObject"), game.known_name(chosen));
                    }
                    // The modes its modal abilities have chosen, from the history (`Event::ModesChosen`), numbered from 1.
                    let chosen = game.history().all().iter().fold(0u32, |acc, r| match r.event {
                        Event::ModesChosen { source, modes, .. } if source == id => acc | modes,
                        _ => acc,
                    });
                    if chosen != 0 {
                        let taken: Vec<String> = (0..32).filter(|&m| chosen & (1 << m) != 0).map(|m| (m + 1).to_string()).collect();
                        d.set(format!("{key}.ChosenModes"), taken.join(", "));
                    }
                    if let Some(chosen) = s.chosen_card(own) {
                        d.set(format!("{key}.ChosenName"), game.cards.get(chosen).name);
                    }
                    if obj.class_level > 0 {
                        d.set(format!("{key}.ClassLevel"), obj.class_level);
                    }
                    // The C# engine lists a card's own types first and the types effects added after them, in the order
                    // they were added: "Creature; Artifact" for a Metamorph copying a creature, "Artifact; Creature" for a
                    // Sol Ring animated by an emblem.
                    let own = game.cards.get(c.card).types;
                    let types: Vec<String> = TYPE_ORDER
                        .iter()
                        .filter(|&&t| c.is(t) && own.has(t))
                        .chain(TYPE_ORDER.iter().filter(|&&t| c.is(t) && !own.has(t)))
                        .map(|t| t.name().to_string())
                        .collect();
                    d.list(&format!("{key}.Types"), types, true);
                    // Its computed supertypes (CR 205.4), absent when it has none: `Legendary`, `Basic; Snow`, `World`.
                    let supertypes: Vec<String> = [
                        (c.supertypes.basic, "Basic"),
                        (c.supertypes.legendary, "Legendary"),
                        (c.supertypes.snow, "Snow"),
                        (c.supertypes.world, "World"),
                    ]
                        .into_iter()
                        .filter(|&(has, _)| has)
                        .map(|(_, name)| name.to_string())
                        .collect();
                    if !supertypes.is_empty() {
                        d.list(&format!("{key}.Supertypes"), supertypes, true);
                    }
                    let subtypes = subtype_names(&c);
                    if !subtypes.is_empty() {
                        d.list(&format!("{key}.Subtypes"), subtypes, true);
                    }
                    let mut colors: Vec<String> = c.colors.iter().map(|c| c.name().to_string()).collect();
                    if !colors.is_empty() {
                        colors.sort();
                        d.list(&format!("{key}.Colors"), colors, true);
                    }
                    let mut keywords: Vec<String> =
                        (0..128u8).filter(|&k| c.keywords.0 & (1u128 << k) != 0).map(|k| keyword_name(k).to_string()).collect();
                    if !keywords.is_empty() {
                        keywords.sort();
                        d.list(&format!("{key}.Keywords"), keywords, true);
                    }
                    // Its total toxic value (CR 702.164b).
                    if c.toxic > 0 {
                        d.set(format!("{key}.Toxic"), c.toxic.to_string());
                    }
                    // Its instances of riot (CR 702.136b), printed and granted.
                    if c.riot > 0 {
                        d.set(format!("{key}.Riot"), c.riot.to_string());
                    }
                    // Its "hexproof from [quality]" abilities (CR 702.11d), as the qualities' words: `Black; White`, `Monocolored`.
                    if !c.hexproof_from.is_empty() {
                        let h = c.hexproof_from;
                        let mut qualities: Vec<String> = h.colors().iter().map(|c| c.name().to_string()).collect();
                        if h.has(HexproofFrom::MONOCOLORED) {
                            qualities.push("Monocolored".to_string());
                        }
                        if h.has(HexproofFrom::MULTICOLORED) {
                            qualities.push("Multicolored".to_string());
                        }
                        qualities.extend(h.types().iter().map(|t| t.name().to_string()));
                        qualities.sort();
                        d.list(&format!("{key}.HexproofFrom"), qualities, true);
                    }
                    // Its protection from colors (CR 702.16a), printed or granted, as the colors' words: `Black; Red`.
                    // Every instance's, whichever Auras it spares (CR 702.16n).
                    if !c.protection_colors().is_empty() {
                        let mut colors: Vec<String> = c.protection_colors().iter().map(|c| c.name().to_string()).collect();
                        colors.sort();
                        d.list(&format!("{key}.ProtectionFrom"), colors, true);
                    }
                    // Its protection from creature types (CR 702.16a), as the types' words: `Demon; Dragon`.
                    if !c.protection_subtypes.is_empty() {
                        let mut types: Vec<String> = c.protection_subtypes.iter().map(|s| s.name().to_string()).collect();
                        types.sort();
                        d.list(&format!("{key}.ProtectionFromSubtypes"), types, true);
                    }
                    // Its protection from a mana value, the least it covers (CR 702.16a).
                    if let Some(least) = c.protection_mana_value {
                        d.set(format!("{key}.ProtectionFromManaValue"), least);
                    }
                    // Its protection from spells that are one or more colors (CR 702.16a), printed or granted.
                    if c.protection_colored_spells {
                        d.set(format!("{key}.ProtectionFromColoredSpells"), true);
                    }
                    if c.is(CardType::Creature) {
                        d.set(format!("{key}.Power"), c.power.unwrap_or(0));
                        d.set(format!("{key}.Toughness"), c.toughness.unwrap_or(0));
                        d.set(format!("{key}.Damage"), obj.damage);
                        d.set(format!("{key}.SummoningSick"), summoning_sick(game.cards, s, &game.log, id));
                    }
                    // A colour chosen as it entered and kept on it (CR 614.12a).
                    let own = game.cards.linked_to(s, id);
                    if let Some(color) = s.chosen_color(own) {
                        d.set(format!("{key}.ChosenColor"), color.name());
                    }
                    // A creature type chosen as it entered and kept on it (CR 614.12a).
                    if let Some(subtype) = s.chosen_subtype(own) {
                        d.set(format!("{key}.ChosenSubtype"), subtype.name());
                    }
                    // A creature type chosen in secret (CR 607.2d): the dump is no player's view, so it holds it.
                    if let Some((subtype, chooser)) = s.secret_subtype(own) {
                        d.set(format!("{key}.SecretSubtype"), subtype.name());
                        d.set(format!("{key}.SecretSubtypeChooser"), bot(chooser));
                    }
                    if let Some([first, second]) = s.chosen_subtype_pair(own) {
                        d.set(format!("{key}.FirstChosenSubtype"), first.name());
                        d.set(format!("{key}.SecondChosenSubtype"), second.name());
                    }
                    for kind in CounterKind::ALL {
                        let n = obj.counters(kind);
                        if n != 0 {
                            d.set(format!("{key}.Counters.{}", counter_token(kind)), n);
                        }
                    }
                }
            }
        }
        d
    }

    /// What does not hold, one line each. `object_name` says whether an object can have a name (`object_name`): what an
    /// `(absent)` on an object itself, `Bot1.Battlefield.Ornithopter = (absent)`, may name.
    pub fn mismatches(&self, expectations: &[Expectation], object_name: &dyn Fn(&str) -> bool) -> Vec<String> {
        let mut out = Vec::new();
        for e in expectations.iter().filter(|e| !e.is_client()) {
            if e.value == "(absent)" {
                if let Some(actual) = self.values.get(&e.key) {
                    out.push(format!("line {}: {} expected to be absent, was \"{actual}\"", e.line, e.key));
                } else if let Some(why) = self.cannot_be_absent(&e.key, object_name) {
                    out.push(format!("line {}: {}", e.line, why));
                }
                continue;
            }
            let Some(actual) = self.values.get(&e.key) else {
                let near: Vec<&String> = self.values.keys().filter(|k| close(k, &e.key)).take(6).collect();
                out.push(format!("line {}: {} is not a key the dump has (keys like it: {near:?})", e.line, e.key));
                continue;
            };
            if e.negated {
                if same(self.unordered.contains(&e.key), &e.value, actual) {
                    out.push(format!("line {}: {} expected not to be \"{}\", and it was", e.line, e.key, e.value));
                }
                continue;
            }
            if !same(self.unordered.contains(&e.key), &e.value, actual) {
                out.push(format!("line {}: {} expected \"{}\", was \"{actual}\"", e.line, e.key, e.value));
            }
        }
        out
    }

    /// Why `key`, which the dump does not have, proves nothing by being absent: `None` when its absence says something. It
    /// does for a key the dump could write - a property it writes on an object, a player or the game, or a counter kind it
    /// knows (`writable`) - of an object, player or zone the dump has, and for an object itself that is not there under a
    /// name an object can have. Anything else would be absent whatever the game did: a misspelt property or counter kind
    /// (`Counters.PlusOne`, where the dump writes `Counters.PlusOnePlusOne`), a parent such as `.Counters`, a property of an
    /// object that is not there, or an object name no card or token has.
    fn cannot_be_absent(&self, key: &str, object_name: &dyn Fn(&str) -> bool) -> Option<String> {
        let Some((zone, rest)) = object_zone(key) else {
            if !writable(key) {
                let near: Vec<&String> = self.values.keys().filter(|k| close(k, key)).take(6).collect();
                return Some(format!("{key} is not a key the dump has, so it is always absent (keys like it: {near:?})"));
            }
            if let Some(owner) = owner(key)
                && !self.has_prefix(&owner)
            {
                return Some(format!("{key} cannot be absent: the dump has no {owner} to look on"));
            }
            return None;
        };
        // The object the key is a property of: the longest name before a `.` that the dump has an object of (a name may hold
        // a `.` itself: `Dr. Madison Li`, `S.H.I.E.L.D. Helicarrier`; a face-down permanent's is empty, `Bot1.Battlefield..Tapped`).
        let present = rest.match_indices('.').map(|(i, _)| i).rev().find(|&i| self.object_there(zone, &rest[..i]));
        if let Some(i) = present {
            let (object, property) = (format!("{zone}.{}", &rest[..i]), &rest[i + 1..]);
            // One property of it (`Tapped`, `Keywords.Count`, `Counters.Stun`), not a property of a longer name.
            let one = match property.split_once('.') {
                None => true,
                Some(("Counters", kind)) => !kind.contains('.'),
                Some((p, "Count")) => !p.contains('.'),
                Some(_) => false,
            };
            if one && writable(key) {
                return None;
            }
            let keys: Vec<&str> = self.values.keys().filter_map(|k| k.strip_prefix(&format!("{object}."))).collect();
            if let Some(kind) = property.strip_prefix("Counters.") {
                return Some(format!("{key}: {kind} is not a counter kind the dump knows, so it is always absent (kinds like it: {:?}; {object} has {keys:?})", counter_kinds_like(kind)));
            }
            let properties = if CARD_ZONES.iter().any(|z| zone.ends_with(&format!(".{z}"))) { CARD_KEYS } else { PERMANENT_KEYS };
            return Some(format!("{key}: {property} is not a key the dump writes of {object}, so it is always absent ({object} has {keys:?}; the dump writes {properties:?} and Counters.<Kind>)"));
        }
        // No object the key could be a property of is there: a property of an object that is not there proves nothing.
        let counters = rest.find(".Counters.").map(|i| (&rest[..i], &rest[i + ".Counters.".len()..]));
        if let Some((name, kind)) = counters
            && !CounterKind::ALL.iter().any(|k| k.token() == kind)
        {
            return Some(format!("{key}: {kind} is not a counter kind the dump knows (kinds like it: {:?}), and the dump has no {zone}.{name} to look on", counter_kinds_like(kind)));
        }
        if counters.is_some() || writable(key) || rest.ends_with(".Counters") {
            return Some(format!("{key} cannot be absent: the dump has no {} to look on", owner(key).unwrap_or_default()));
        }
        // An object itself, `Bot1.Battlefield.Ornithopter = (absent)`: no object of that name is there - none of its keys, nor
        // those of `Ornithopter#1`, `#2` - and an object can have that name, so that a misspelt one is not absent for nothing.
        if let Some(there) = [rest.to_string(), format!("{rest}#1")].into_iter().find(|name| self.object_there(zone, name)) {
            return Some(format!("{key} expected to be absent, but the dump has {zone}.{there}"));
        }
        let name = without_ordinal(rest);
        if !object_name(name) {
            let there: Vec<&String> = self.values.keys().filter(|k| k.starts_with(&format!("{zone}."))).take(6).collect();
            return Some(format!("{key}: no card or token is named \"{name}\", nor is it an object's key the dump writes, so it is always absent (keys there: {there:?})"));
        }
        None
    }

    /// Whether the dump has an object named `name` (with its `#2`) in `zone` (`BotN.<zone>`): by the key it writes of every
    /// object there, a permanent's `.Tapped` and a card's `.Colors`, so that a name is not taken for the start of a longer
    /// one (`Dr.` of `Dr. Madison Li`).
    fn object_there(&self, zone: &str, name: &str) -> bool {
        let anchor = if CARD_ZONES.iter().any(|z| zone.ends_with(&format!(".{z}"))) { "Colors" } else { "Tapped" };
        self.values.contains_key(&format!("{zone}.{name}.{anchor}"))
    }

    /// Whether the dump has a key that starts with `prefix`.
    fn has_prefix(&self, prefix: &str) -> bool {
        use std::ops::Bound;
        self.values.range::<str, _>((Bound::Included(prefix), Bound::Unbounded)).next().is_some_and(|(k, _)| k.starts_with(prefix))
    }

    pub fn render(&self) -> String {
        self.values.iter().map(|(k, v)| format!("  {k} = {v}\n")).collect()
    }

    /// The keys whose values differ from `before`'s, as expectation lines of this state: `(absent)` for a key gone, the
    /// value it had after `#` for one changed (`corpus --diff`). Which keys moved, for choosing what to expect; never the
    /// values to expect, which are the rules' to say.
    pub fn diff(&self, before: &StateDump) -> Vec<String> {
        // An object only one side has (`BotN.<zone>.<name>`) is one line: gone, or new with its properties.
        let object = |key: &str| -> Option<String> {
            let p: Vec<&str> = key.splitn(4, '.').collect();
            (p.len() == 4).then(|| p[..3].join(".")).filter(|o| object_key_shape(o))
        };
        let has = |dump: &StateDump, o: &str| dump.values.keys().any(|k| k.starts_with(&format!("{o}.")));
        let mut out = Vec::new();
        let mut objects = BTreeSet::new();
        let keys: BTreeSet<&String> = self.values.keys().chain(before.values.keys()).collect();
        for k in keys {
            if let Some(o) = object(k)
                && has(self, &o) != has(before, &o)
            {
                if objects.insert(o.clone()) {
                    out.push(if has(self, &o) {
                        let properties: Vec<String> = self
                            .values
                            .iter()
                            .filter_map(|(k, v)| k.strip_prefix(&format!("{o}.")).map(|p| format!("{p} {v}")))
                            .collect();
                        format!("{o}    # new: {}", properties.join(", "))
                    } else {
                        format!("{o} = (absent)    # gone")
                    });
                }
                continue;
            }
            match (before.values.get(k), self.values.get(k)) {
                (Some(old), Some(new)) if old != new => out.push(format!("{k} = {new}    # was {old}")),
                (None, Some(new)) => out.push(format!("{k} = {new}    # new")),
                (Some(old), None) => out.push(format!("{k} = (absent)    # was {old}")),
                _ => {}
            }
        }
        out
    }
}

/// The keys the dump writes outside any player (each list with `.Count` beside it).
const GAME_KEYS: &[&str] = &[
    "Turn", "Step", "ActivePlayer", "PriorityPlayer", "Result", "DrawReason", "Monarch", "Initiative", "DayNight", "Stack", "Exile",
    "Exile.FaceDown", "Combat.Attackers", "Combat.Blockers", "Combat.Blocks", "Combat.AttackCost", "Combat.AttackCost.Remaining",
    "Combat.AttackCost.Attackers", "Combat.AttackMana", "Combat.AttackMana.X", "Combat.BlockCost", "Combat.BlockCost.Remaining", "Combat.BlockCost.Blockers", "Delayed",
    "LeftBattlefield", "Prevented", "Attached",
];

/// The keys the dump writes of a player, after `BotN.`.
const PLAYER_KEYS: &[&str] = &[
    "Life", "Poison", "Energy", "Experience", "Rad", "Status", "CantWin", "MayLookAtLibraryTop", "LostTo", "Mana", "ManaFrom", "LandsPlayed", "CitysBlessing",
    "Exertions", "Taps", "EnduringStory", "Speed", "Dungeon", "DungeonsCompleted", "RingTempted", "TurnsToSkip", "ControlledBy", "NextTurnControlledBy", "Looked", "Surveilled", "DiceRolled", "Shuffles", "Searches",
    "Sees", "Hand", "Revealed", "Crimes", "Chose", "Library", "Library.Top", "Companion", "Sideboard", "Graveyard", "Emblems", "Emblems.MadeBy", "Emblems.ExiledWithMakers", "Command", "Commanders", "CommanderColorIdentity", "Battlefield", "PhasedOut",
];

/// The keys the dump writes of a permanent, after `BotN.Battlefield.<name>.` (or `.PhasedOut.`), beside `Counters.<Kind>`.
const PERMANENT_KEYS: &[&str] = &[
    "Tapped", "Toxic", "Riot", "FaceDown", "FaceDownName", "Token", "Prototyped", "Transformed", "ManaValue", "X", "Doors", "Prepared", "AttachedTo", "Monstrous",
    "Solved", "Suspected", "RingBearer", "PairedWith", "Saddled", "Exerted", "GoadedBy", "MustAttack", "CantBeBlocked", "BlockRestriction", "DoesntUntap", "LastingRules", "ChosenPlayer", "ChosenOption", "ChosenNumber", "ChosenObject",
    "ChosenModes", "ChosenName", "ClassLevel", "Types", "Supertypes", "Subtypes", "Colors", "Keywords", "HexproofFrom",
    "ProtectionFrom", "ProtectionFromSubtypes", "ProtectionFromManaValue", "ProtectionFromColoredSpells", "Power", "Toughness", "Damage", "SummoningSick", "ChosenColor", "ChosenSubtype", "FirstChosenSubtype", "SecondChosenSubtype", "SecretSubtype", "SecretSubtypeChooser",
];

/// The keys the dump writes of a card in a hand, a graveyard, a library, a sideboard or exile, after `BotN.<zone>.<name>.`,
/// beside `Counters.<Kind>`.
const CARD_KEYS: &[&str] = &["Colors", "Power", "Toughness", "Subtypes"];

/// The zones a player's cards are written in, `BotN.<zone>.<name>.<property>`.
const CARD_ZONES: [&str; 5] = ["Hand", "Graveyard", "Library", "Sideboard", "Exile"];

/// The zones whose objects the dump writes keys of, `BotN.<zone>.<name>.<property>`.
const OBJECT_ZONES: [&str; 7] = ["Battlefield", "PhasedOut", "Hand", "Graveyard", "Library", "Sideboard", "Exile"];

/// A key under a zone the dump writes objects of, `BotN.<zone>.<rest>`, split as (`BotN.<zone>`, `<rest>`): `<rest>` is an
/// object's name, then its property. A key the dump writes of the player (`Bot1.Library.Top`, `Bot1.Hand.Count`) is not one.
fn object_zone(key: &str) -> Option<(&str, &str)> {
    let (bot, after) = key.split_once('.')?;
    let (zone, rest) = after.split_once('.')?;
    let player_key = PLAYER_KEYS.contains(&after) || after.strip_suffix(".Count").is_some_and(|k| PLAYER_KEYS.contains(&k));
    (object_key_shape(key) && !player_key).then(|| (&key[..bot.len() + 1 + zone.len()], rest))
}

/// An object's name without the `#2` the dump numbers a name held twice by.
fn without_ordinal(name: &str) -> &str {
    name.rsplit_once('#').filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).map_or(name, |(base, _)| base)
}

/// The counter kinds whose dump names look like `kind`: they start with its first letters, or hold it.
fn counter_kinds_like(kind: &str) -> Vec<&'static str> {
    let kind = kind.to_ascii_lowercase();
    let head: String = kind.chars().take(4).collect();
    CounterKind::ALL.iter().map(|k| k.token()).filter(|t| { let t = t.to_ascii_lowercase(); t.starts_with(&head) || t.contains(&kind) }).take(12).collect()
}

/// Whether an object in the dump can be named `name` (without its `#2`): a card's or a token's name in `cards` - a face's,
/// a door's, a Room's unlocked doors joined by ` // ` - or none at all (a face-down permanent, a Room with no door unlocked).
/// Exactly as written, as the dump's keys are compared.
pub fn object_name(cards: &CardTable) -> impl Fn(&str) -> bool + '_ {
    move |name: &str| {
        name.is_empty()
            || name.split(" // ").all(|part| cards.cards.iter().any(|c| c.name == part || c.split.is_some_and(|(left, right)| left.name == part || right.name == part)))
    }
}

/// Whether `key` is `BotN.<zone>.<name>` for a zone the dump writes objects of.
fn object_key_shape(key: &str) -> bool {
    let Some((bot, rest)) = key.split_once('.') else { return false };
    bot.strip_prefix("Bot").is_some_and(|n| n.parse::<u8>().is_ok())
        && rest.split_once('.').is_some_and(|(zone, name)| OBJECT_ZONES.contains(&zone) && !name.is_empty())
}

/// Whether the dump ever writes `key` (in some position): what an `(absent)` expectation may name. A parent such as
/// `Bot1.Battlefield.X.Counters` or a misspelt property is never written, so it is always absent and proves nothing.
fn writable(key: &str) -> bool {
    let key = key.strip_suffix(".Count").unwrap_or(key);
    if GAME_KEYS.contains(&key) {
        return true;
    }
    if let Some(rest) = key.strip_prefix("Stack.") {
        return rest.ends_with(".Controller") || rest.ends_with(".ManaValue") || rest.ends_with(".X") || rest.ends_with(".FaceDown") || rest.ends_with(".FaceDownName") || rest.ends_with(".Prototyped") || rest.ends_with(".Subtypes");
    }
    let Some(rest) = key.strip_prefix("Bot").and_then(|r| r.split_once('.')).filter(|(n, _)| n.parse::<u8>().is_ok()).map(|(_, r)| r) else {
        return false;
    };
    if PLAYER_KEYS.contains(&rest) {
        return true;
    }
    if let Some((owner, property)) = rest.strip_prefix("Sees.Bot").and_then(|r| r.split_once('.')) {
        return owner.parse::<u8>().is_ok() && matches!(property, "LibraryTop" | "LibraryTopObject" | "Hand" | "Hand.Count" | "FaceDown" | "FaceDown.Count");
    }
    if let Some(commander) = rest.strip_prefix("Commander.") {
        if let Some(name) = commander.strip_suffix(".CastCount") {
            return !name.is_empty();
        }
        if let Some((name, player)) = commander.rsplit_once(".DamageTo.Bot") {
            return !name.is_empty() && player.parse::<u8>().is_ok_and(|n| (1..=4).contains(&n));
        }
        return false;
    }
    let property = |zone: &str| rest.strip_prefix(zone).and_then(|r| r.strip_prefix('.')).and_then(|r| r.rsplit_once('.')).map(|(_, p)| p);
    for zone in ["Battlefield", "PhasedOut"].into_iter().chain(CARD_ZONES) {
        if let Some(object) = rest.strip_prefix(zone).and_then(|r| r.strip_prefix('.'))
            && let Some((_, kind)) = object.rsplit_once(".Counters.")
        {
            return CounterKind::ALL.iter().any(|k| k.token() == kind);
        }
    }
    for zone in ["Battlefield", "PhasedOut"] {
        if let Some(p) = property(zone) {
            return PERMANENT_KEYS.contains(&p);
        }
    }
    CARD_ZONES.iter().any(|zone| property(zone).is_some_and(|p| CARD_KEYS.contains(&p)))
}

fn owner(key: &str) -> Option<String> {
    let dot = key.rfind('.')?;
    let mut parent = &key[..dot];
    if let Some(stripped) = parent.strip_suffix(".Counters") {
        parent = stripped;
    }
    Some(format!("{parent}."))
}

fn close(candidate: &str, key: &str) -> bool {
    let head = key.split('.').take(2).collect::<Vec<_>>().join(".");
    candidate.starts_with(&head)
}

fn items(value: &str) -> Vec<String> {
    value.split(';').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()).collect()
}

fn same(unordered: bool, expected: &str, actual: &str) -> bool {
    let mut e = items(expected);
    let mut a = items(actual);
    if unordered {
        e.sort();
        a.sort();
    }
    e == a
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every key `StateDump::of` writes is one `writable` knows, so that an `(absent)` expectation on it is judged: the
    /// properties named in the writes of this file are all in the lists.
    #[test]
    fn the_writable_lists_name_every_key_the_dump_writes() {
        let source = include_str!("dump.rs");
        let body = &source[source.find("pub fn of(game: &Game)").unwrap()..source.find("pub fn mismatches").unwrap()];
        let (mut missing, mut checked) = (Vec::new(), 0);
        for (open, close) in [("\"", "\""), ("&format!(\"", "\""), ("format!(\"", "\"")] {
            // A write split over lines has its key on the next line: whitespace after the parenthesis is skipped.
            for piece in body.split("d.set(").skip(1).chain(body.split("d.list(").skip(1)) {
                let Some(piece) = piece.trim_start().strip_prefix(open) else { continue };
                let key = &piece[..piece.find(close).unwrap()];
                checked += 1;
                let sample = key.replace("{b}", "Bot1").replace("{owner_bot}", "Bot2").replace("{key}", "Bot1.Battlefield.Card").replace("{row}", "Battlefield").replace("{label}", "Card");
                let sample = if key.contains(".DamageTo.") { sample.replace("{}", "Bot2") } else { sample.replace("{}", CounterKind::ALL[0].token()) };
                if !writable(&sample) && !writable(&key.replace("{b}", "Bot1").replace("{key}", "Bot1.Graveyard.Card")) {
                    missing.push(key.to_string());
                }
            }
        }
        assert!(checked > 80, "only {checked} writes found: the test no longer reads the dump");
        assert!(missing.is_empty(), "keys the dump writes that `writable` refuses: {missing:?}");
    }

    #[test]
    fn high_landwalk_bits_and_carrion_counters_have_named_dump_expectations() {
        fn enters(_: &mut dyn cantrip_api::Game, entering: &mut Entering) -> Result<(), Suspend> {
            entering.counters[CounterKind::Carrion as usize] = 2;
            Ok(())
        }
        static PROBE: CardDef = CardDef { name: "Data probe", oracle: true, types: TypeSet::of(&[CardType::Creature]),
            power: Some(2), toughness: Some(2), enters: Some(enters),
            keywords: Keywords::of(&[Keyword::SnowForestwalk, Keyword::Desertwalk]), ..CardDef::BLANK };
        let table = Box::leak(Box::new(CardTable::new(cantrip_cards::all().into_iter().chain([&PROBE]))));
        let script = crate::GameScript::parse("
[Bot1 Deck]
Data probe
Island x19

[Bot2 Deck]
Island x20

[Actions]
Bot1.Hand.Data probe.Cast
[T1 Bot1.Main2]

[Expect]
Bot1.Battlefield.Data probe.Keywords = Desertwalk; SnowForestwalk
Bot1.Battlefield.Data probe.Counters.Carrion = 2
Bot1.Battlefield.Data probe.Counters.Corpse = (absent)
", "landwalk-and-carrion-data").unwrap();
        if let Err(failure) = crate::run_on(&script, table) { panic!("{}", failure.report); }
    }

    /// #3853: `BotN.Chose` names an option chosen in turn (CR 101.4b) in the words the player was asked it in (CR 612.1): a
    /// probe's "Sacrifice an Elf" whose Elf Artificial Evolution made Goblin is "Sacrifice a Goblin"; its "Discard a green
    /// card" is as printed. No card the engine has offers an option in turn with a word a text change changes, so a probe.
    #[test]
    fn an_option_chosen_in_turn_is_dumped_in_the_words_it_was_offered_in() {
        fn each_player_chooses(g: &mut dyn cantrip_api::Game, item: &StackItem) -> Result<(), Suspend> {
            let players: Vec<PlayerId> = g.state().apnap().collect();
            let card = item.ability.card;
            cantrip_mechanics::players::each_in_turn(g, &players, |g, player| {
                cantrip_mechanics::choose::one_of(g, player, item.object, vec![Label::Card(card, 0), Label::Card(card, 1)]).map(drop)
            })
        }
        const TEXT: &str = "{0}: Each player chooses in turn: sacrifice an Elf, or discard a green card.";
        static PROBE: CardDef = CardDef { name: "Option probe", oracle: true, types: TypeSet::of(&[CardType::Artifact]), text: TEXT,
            abilities: &[ability(Cost::NONE, each_player_chooses, TEXT)], labels: &["Sacrifice an Elf", "Discard a green card"],
            ..CardDef::BLANK };
        let table = Box::leak(Box::new(CardTable::new(cantrip_cards::all().into_iter().chain([&PROBE]))));
        let script = crate::GameScript::parse("
[Bot1 Deck]
Island
Option probe
Artificial Evolution
Island x17

[Bot2 Deck]
Island x20

[Actions]
Bot1.Hand.Island.Play
Bot1.Hand.Option probe.Cast
Bot1.Battlefield.Island.Activate
Bot1.Hand.Artificial Evolution.Cast(Option probe)
Bot1.Pass
Bot2.Pass
Bot1.Modes(Elf)
Bot1.Modes(Goblin)
Bot1.Battlefield.Option probe.Activate
Bot1.Pass
Bot2.Pass
Bot1.Modes(Sacrifice)
Bot2.Modes(Discard)
[T1 Bot1.Main2]

[Expect]
Bot1.Chose = Sacrifice a Goblin
Bot2.Chose = Discard a green card
", "option-chosen-in-turn-in-changed-words").unwrap();
        if let Err(failure) = crate::run_on(&script, table) { panic!("{}", failure.report); }
    }

    #[test]
    fn a_parent_or_a_misspelt_key_is_not_writable() {
        assert!(writable("Bot1.Battlefield.Grizzly Bears.Counters.PlusOnePlusOne"));
        assert!(writable("Bot1.Battlefield.Osai Vultures.Counters.Carrion"));
        assert!(writable("Bot1.Battlefield.Grizzly Bears#2.Tapped"));
        assert!(writable("Bot2.Graveyard.Sandman, Shifting Scoundrel.Power"));
        assert!(writable("Bot1.Exile.Llanowar Elves.Counters.PlusOnePlusOne"));
        assert!(writable("Bot1.Exile.Llanowar Elves.Colors"));
        assert!(writable("Bot1.Command"));
        assert!(writable("Bot1.Command.Count"));
        assert!(writable("Bot1.Commander.Hakoda, Selfless Commander.CastCount"));
        assert!(writable("Bot1.Commander.Hakoda, Selfless Commander#2.DamageTo.Bot4"));
        assert!(writable("Bot1.Battlefield.Grizzly Bears.Keywords.Count"));
        assert!(writable("Monarch"));
        assert!(writable("Bot1.Sees.Bot2.LibraryTop"));
        assert!(writable("Bot2.Sees.Bot1.LibraryTopObject"));
        assert!(writable("Bot2.Sees.Bot1.Hand"));
        assert!(writable("Bot2.Sees.Bot1.Hand.Count"));
        assert!(writable("Bot2.Sees.Bot1.FaceDown"));
        assert!(writable("Bot2.Sees.Bot1.FaceDown.Count"));
        assert!(!writable("Bot2.Sees.Bot1.Hands"));
        assert!(!writable("Bot1.Sees.Bot2"));
        assert!(!writable("Bot1.Sees.BotX.LibraryTopObject"));
        assert!(!writable("Bot1.Sees.Bot2.LibraryTopObjct"));
        assert!(!writable("Bot1.Battlefield.Grizzly Bears.Counters"));
        assert!(!writable("Bot1.Battlefield.Grizzly Bears.Counters.MinusOne"));
        assert!(!writable("Bot1.Battlefield.Grizzly Bears.Taped"));
        assert!(!writable("Bot1.Hand.Lightning Bolt.Tapped"));
        assert!(!writable("Bot1.Exile.Llanowar Elves.Counters"));
        assert!(writable("Bot1.Commanders"));
        assert!(writable("Bot1.CommanderColorIdentity"));
        assert!(writable("Bot1.Library.Top"));
        assert!(!writable("Bot1.CommanderColourIdentity"));
        assert!(!writable("Bot1.Commander.CastCount"));
        assert!(!writable("Bot1.Commander.Hakoda.CastCounts"));
        assert!(!writable("Bot1.Commander.Hakoda.DamageTo.Bot0"));
        assert!(!writable("Bot1.Commander.Hakoda.DamageTo.Bot5"));
        assert!(!writable("Bot1.Commander.Hakoda.DamageBy.Bot2"));
        assert!(!writable("Bot1.Lfie"));
        assert!(!writable("Monarchy"));
    }

    fn dump(keys: &[&str]) -> StateDump {
        StateDump { values: keys.iter().map(|k| (k.to_string(), "x".to_string())).collect(), unordered: BTreeSet::new() }
    }

    fn absent(d: &StateDump, key: &str) -> Vec<String> {
        let names = |name: &str| ["Ornithopter", "Llanowar Elves", "Wall of Vines", "Dr. Madison Li", "Dr. Beverly Crusher", "All Good Things...", ""].contains(&name);
        d.mismatches(&[Expectation { line: 1, key: key.to_string(), value: "(absent)".to_string(), negated: false }], &names)
    }

    #[test]
    fn absent_is_refused_on_a_key_the_dump_never_writes_and_judged_on_an_object() {
        let d = dump(&["Bot1.Battlefield", "Bot1.Battlefield.Ornithopter#1.Tapped", "Bot1.Battlefield.Ornithopter#2.Tapped", "Bot1.Battlefield.Ornithopter#1.Counters.Stun"]);
        assert!(absent(&d, "Bot1.Battlefield.Ornithopter#2.Counters.Stun").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield.Ornithopter#1.Counters.Stun").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield.Ornithopter#2.Counters").is_empty(), "a parent is never written");
        assert!(!absent(&d, "Bot1.Battlefield.Ornithopter#2.Taped").is_empty(), "a misspelt property is never written");
        assert!(!absent(&d, "Bot1.Battlefield.Ornithopter").is_empty(), "two Ornithopters are there");
        assert!(absent(&d, "Bot1.Battlefield.Llanowar Elves").is_empty());
    }

    /// Issue #3420: `(absent)` holds only for a key the dump could write - a counter kind it knows on an object it has, a
    /// property it writes, an object under a name an object can have - and a misspelt one fails, with what is there.
    #[test]
    fn absent_is_refused_on_a_misspelt_counter_kind_property_or_name() {
        let d = dump(&["Bot1.Battlefield", "Bot1.Battlefield.Wall of Vines.Tapped", "Bot1.Battlefield.Dr. Madison Li.Tapped", "Bot1.Battlefield..Tapped",
            "Bot1.Library.Top", "Bot1.Graveyard.Llanowar Elves.Colors"]);
        // A counter kind the object does not have, or a property the dump omits, is absent; a misspelt kind is not a kind.
        assert!(absent(&d, "Bot1.Battlefield.Wall of Vines.Counters.PlusOnePlusOne").is_empty());
        assert!(absent(&d, "Bot1.Battlefield.Wall of Vines.Keywords").is_empty());
        let wrong = absent(&d, "Bot1.Battlefield.Wall of Vines.Counters.PlusOne");
        assert!(wrong.len() == 1 && wrong[0].contains("PlusOnePlusOne"), "{wrong:?}");
        assert!(!absent(&d, "Bot1.Battlefield.Wall of Vines.Counterz.PlusOnePlusOne").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield.Wall of Vines.Keywordz.Tapped").is_empty());
        // On an object that is not there, a counter kind or a property proves nothing, and a misspelt one is no name.
        assert!(!absent(&d, "Bot1.Battlefield.Grizzly Bears.Counters.PlusOnePlusOne").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield.Llanowar Elves.Counters.PlusOne").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield.Llanowar Elves.Taped").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield.Llanowar Elves.Counters").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield.Ornithoptr").is_empty(), "no card is named Ornithoptr");
        assert!(!absent(&d, "Bot1.Battlefield.wall of vines").is_empty(), "names are compared as written");
        // Names with a `.` in them, and none at all.
        assert!(absent(&d, "Bot1.Battlefield.Dr. Madison Li.Counters.Stun").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield.Dr. Madison Li").is_empty());
        assert!(absent(&d, "Bot1.Battlefield.Dr. Beverly Crusher").is_empty(), "Dr. is not an object there");
        assert!(absent(&d, "Bot1.Battlefield.All Good Things...").is_empty());
        assert!(absent(&d, "Bot1.Battlefield..Counters.Stun").is_empty());
        assert!(!absent(&d, "Bot1.Battlefield..Counters.Stunned").is_empty());
        assert!(absent(&d, "Bot1.Battlefield.Ornithopter#3").is_empty());
        // A card zone's keys are its own; the player's keys under a zone's name are the player's.
        assert!(absent(&d, "Bot1.Graveyard.Llanowar Elves.Subtypes").is_empty());
        assert!(!absent(&d, "Bot1.Graveyard.Llanowar Elves.Tapped").is_empty());
        assert!(absent(&d, "Bot2.Library.Top").len() == 1, "the dump has no Bot2 to look on");
        assert!(!absent(&d, "Bot1.Library.Top").is_empty(), "Bot1's library has a top");
    }
}
