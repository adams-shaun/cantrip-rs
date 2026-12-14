//! Where the order of two objects' timestamps could matter (CR 613.7): what each card's static abilities write, and to what.
//!
//! Objects that would receive a timestamp at the same time get theirs in an order their controller chooses (CR 613.7m).
//! Nearly always no order can ever be told from another, and then nobody is asked (`cantrip_rules::timestamp_order`, which says
//! when and why). That is judged from the `Footprint` of each card: in which layers its static abilities write, whether they
//! write on others, on the permanent it is attached to or on itself alone, whether they add or take, and whether they read what their
//! own layer writes. It is read once, from the layer and the text of each static ability, as `read_zone_words` reads a
//! trigger's, so that no card states it and none can forget to. Each narrower answer - that it only adds, that it reads nothing,
//! that it acts on itself or on its host alone - is for the wordings listed here as saying so (`adds_abilities`,
//! `reads_no_ability`, `adds_power_and_toughness`, `scope`), and a text in other words is taken for the widest there is: a
//! question too many, never one too few. `CANTRIP_VERIFY` holds the layers to it (`layers::verify_reach`, `verify_reads`).

use crate::{AbilityDef, CardDef, Layer, PlayRule, StaticDef, Subtype, ZoneKind};

/// What a static ability's effect does in one layer, as far as timestamps order it: a set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Acts(pub u16);

impl Acts {
    pub const NONE: Acts = Acts(0);
    /// Layers 2, 3, 5, 7b and 7d: control, text, color, a power and toughness set or switched. The later of two wins.
    pub const CONTROL: Acts = Acts(1);
    pub const TEXT: Acts = Acts(1 << 1);
    pub const COLOR: Acts = Acts(1 << 2);
    pub const SET_PT: Acts = Acts(1 << 3);
    pub const SWITCH_PT: Acts = Acts(1 << 4);
    /// Layer 4, but `LAND_TYPES`.
    pub const TYPES: Acts = Acts(1 << 5);
    /// Layer 4: "lands ... are Swamps in addition to their other land types", which adds subtypes to lands and reads no subtype.
    pub const LAND_TYPES: Acts = Acts(1 << 6);
    /// Layer 6: adds an ability, or says what an object can or can't do.
    pub const GIVE: Acts = Acts(1 << 7);
    /// Layer 6: takes abilities away (CR 613.1f).
    pub const TAKE: Acts = Acts(1 << 8);
    /// Layer 7c: adds to power and toughness or takes from them.
    pub const CHANGE_PT: Acts = Acts(1 << 9);
    /// Sets a player's maximum hand size, the newest deciding (CR 613.11).
    pub const HAND_SIZE: Acts = Acts(1 << 10);
    /// A Role, the newest of a player's on one permanent staying (CR 704.5z).
    pub const ROLE: Acts = Acts(1 << 11);
    /// Layer 5: "... are the chosen color in addition to their other colors", which adds a color and reads none.
    pub const ADD_COLOR: Acts = Acts(1 << 12);
    /// Everything.
    pub const ALL: Acts = Acts((1 << 13) - 1);
    /// Of which the order of two is never sure not to matter.
    const ORDERED: Acts = Acts(
        Acts::CONTROL.0 | Acts::TEXT.0 | Acts::COLOR.0 | Acts::SET_PT.0 | Acts::SWITCH_PT.0 | Acts::TYPES.0 | Acts::TAKE.0 | Acts::HAND_SIZE.0 | Acts::ROLE.0,
    );

    pub fn has(self, other: Acts) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn meets(self, other: Acts) -> bool {
        self.0 & other.0 != 0
    }

    pub fn with(self, other: Acts) -> Acts {
        Acts(self.0 | other.0)
    }

    pub fn is_none(self) -> bool {
        self.0 == 0
    }

    /// Whether an effect that does `self` and one that does `other`, on one object, could come out another way the other way
    /// round, `read` being what some effect that could be older than both, or one of them, reads (`Footprint::reads`).
    fn against(self, other: Acts, read: Acts) -> bool {
        Acts(self.0 & other.0).meets(Acts::ORDERED)
            || self.meets(Acts::TAKE) && other.meets(Acts::GIVE)
            || self.meets(Acts::GIVE) && other.meets(Acts::TAKE)
            || self.meets(Acts::TYPES) && other.meets(Acts::LAND_TYPES)
            || self.meets(Acts::LAND_TYPES) && other.meets(Acts::TYPES)
            || self.meets(Acts::COLOR) && other.meets(Acts::ADD_COLOR)
            || self.meets(Acts::ADD_COLOR) && other.meets(Acts::COLOR)
            || Acts(self.0 & other.0).meets(read)
    }
}

/// What the static abilities of a card, or of several, do (the module's text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Footprint {
    /// On other objects, or on anything not known to be narrower.
    pub wide: Acts,
    /// On the one permanent it is attached to.
    pub host: Acts,
    /// On itself alone, whatever the other objects are.
    pub own: Acts,
    /// Of `LAND_TYPES`, `ADD_COLOR`, `GIVE` and `CHANGE_PT`, which two effects can add in either order: those an effect of it
    /// reads in the very layer that adds them - "creatures with flying have ...", "creatures with power 4 or greater get ...",
    /// and for land types and added colors every other effect of their layers. It can come to depend on one of two additions
    /// or on both (CR 613.8a), and then their order can tell when it applies.
    pub reads: Acts,
}

impl Footprint {
    pub const NONE: Footprint = Footprint { wide: Acts::NONE, host: Acts::NONE, own: Acts::NONE, reads: Acts::NONE };
    pub const ALL: Footprint = Footprint { wide: Acts::ALL, host: Acts::NONE, own: Acts::ALL, reads: Acts::ALL };

    pub fn is_none(&self) -> bool {
        *self == Footprint::NONE
    }

    pub fn union(self, other: Footprint) -> Footprint {
        Footprint { wide: self.wide.with(other.wide), host: self.host.with(other.host), own: self.own.with(other.own), reads: self.reads.with(other.reads) }
    }

    /// Whether the order of the timestamps of an object with `self` and one with `other` could ever matter: their effects
    /// meet on some object and don't commute there (`Acts::against`). `one_host`: both are attached to the same permanent.
    /// Two effects that each act on their own object alone, and look at nothing else, never meet.
    pub fn against(&self, other: &Footprint, one_host: bool, read: Acts) -> bool {
        let read = read.with(self.reads).with(other.reads);
        self.wide.against(other.wide.with(other.host).with(other.own), read)
            || self.host.with(self.own).against(other.wide, read)
            || one_host && self.host.against(other.host, read)
            // What an effect adds to its own object another can read of both.
            || Acts(self.own.0 & other.own.0).meets(read)
    }

    /// What one static ability does. The characteristic-defining ones of an object's own text do nothing here: they apply
    /// before every other effect of their layer, whatever their timestamps (CR 613.3).
    pub fn of_static(s: &StaticDef, card: &str) -> Footprint {
        let text = said(s.text);
        let acts = match s.layer {
            Layer::Control => Acts::CONTROL,
            Layer::Text => Acts::TEXT,
            Layer::Color if text.ends_with("in addition to their other colors.") => Acts::ADD_COLOR,
            Layer::Color => Acts::COLOR,
            Layer::Type if adds_land_types(&text) => Acts::LAND_TYPES,
            Layer::Type => Acts::TYPES,
            Layer::Ability if !s.loses_all && adds_abilities(&text) => Acts::GIVE,
            Layer::Ability => Acts::TAKE.with(Acts::GIVE),
            // A power and toughness an ability given to it defines.
            Layer::PtDefine | Layer::PtSet => Acts::SET_PT,
            Layer::PtModify => Acts::CHANGE_PT,
            Layer::PtSwitch => Acts::SWITCH_PT,
            Layer::End => return Footprint::NONE,
        };
        let reads = match s.layer {
            Layer::Type if acts == Acts::TYPES => Acts::LAND_TYPES,
            Layer::Color if acts == Acts::COLOR => Acts::ADD_COLOR,
            Layer::Ability if !reads_no_ability(&text) => Acts::GIVE,
            Layer::PtModify if !adds_power_and_toughness(&text) => Acts::CHANGE_PT,
            _ => Acts::NONE,
        };
        match scope(&text, card) {
            Scope::Wide => Footprint { wide: acts, reads, ..Footprint::NONE },
            Scope::Host => Footprint { host: acts, reads, ..Footprint::NONE },
            Scope::Own => Footprint { own: acts, reads, ..Footprint::NONE },
        }
    }

    /// What the static abilities of `card` that function in `zone` do (CR 113.6).
    pub fn of_card(card: &CardDef, zone: ZoneKind) -> Footprint {
        let mut all = Footprint::NONE;
        for s in card.statics.iter().filter(|s| !s.own && s.from == zone) {
            all = all.union(Footprint::of_static(s, card.name));
        }
        if zone == ZoneKind::Battlefield {
            if card.play_rules.iter().any(sets_hand_size) {
                all.wide = all.wide.with(Acts::HAND_SIZE);
            }
            // A static ability it gives has the later of its holder's timestamp and its own (CR 613.7a), and whatever the
            // ability acts on, two that give one to the same object meet there.
            let lent = Footprint::lent_by(card);
            all.wide = all.wide.with(lent.wide).with(lent.host).with(lent.own);
            all.reads = all.reads.with(lent.reads);
            if card.subtypes.has(Subtype::Role) {
                all.host = all.host.with(Acts::ROLE);
            }
        }
        all
    }

    /// What the static abilities and rules `card` lists to give do, by the object that is given them.
    pub fn lent_by(card: &CardDef) -> Footprint {
        let mut all = Footprint::NONE;
        for ability in card.delayed {
            match ability {
                AbilityDef::Static(s) => all = all.union(Footprint::of_static(s, card.name)),
                AbilityDef::PlayRule(given) if sets_hand_size(&given.rule) => all.wide = all.wide.with(Acts::HAND_SIZE),
                _ => {}
            }
        }
        all
    }
}

fn sets_hand_size(rule: &PlayRule) -> bool {
    match rule {
        PlayRule::MaximumHandSize(_) | PlayRule::MaximumHandSizeOf(..) => true,
        PlayRule::While(_, rules) => rules.iter().any(sets_hand_size),
        _ => false,
    }
}

/// How a card changes what a permanent is while the permanent keeps its timestamp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Becoming {
    /// "This land becomes a copy of ...": the permanent itself.
    pub itself: bool,
    /// "Target artifact you control becomes a copy of ...": others.
    pub others: bool,
    /// Mutate (CR 702.140): a permanent it merges with has its abilities as well.
    pub merges: bool,
    /// It creates a token with abilities its text quotes, which no card in the game shows.
    pub quotes: bool,
}

impl Becoming {
    pub fn union(self, other: Becoming) -> Becoming {
        Becoming { itself: self.itself || other.itself, others: self.others || other.others, merges: self.merges || other.merges, quotes: self.quotes || other.quotes }
    }

    pub fn of_card(card: &CardDef) -> Becoming {
        // Nearly every text says none of it, and is not read further.
        if !["ecome", "utate", "reate"].iter().any(|word| card.text.contains(word)) && !card.mutating {
            return Becoming::default();
        }
        let text = card.text.to_lowercase();
        let mut becoming = Becoming { merges: card.mutating || text.contains("mutate"), quotes: text.contains("create") && text.contains(['"', '\u{201c}']), ..Becoming::default() };
        for word in ["becomes", "become"] {
            for (at, _) in text.match_indices(word) {
                let rest = text[at + word.len()..].trim_start();
                if !(rest.starts_with("a copy") || rest.starts_with("copies") || rest.starts_with("copy")) {
                    continue;
                }
                let before = text[..at].trim_end();
                if this(card.name).iter().any(|name| before.ends_with(name.as_str())) {
                    becoming.itself = true;
                } else {
                    becoming.others = true;
                }
            }
        }
        becoming
    }
}

/// The ways a card's text names the object it is printed on: "this creature", its name, and its name's short form.
fn this(name: &str) -> Vec<String> {
    let name = name.to_lowercase();
    let mut names: Vec<String> =
        ["creature", "permanent", "land", "artifact", "enchantment", "vehicle", "token", "case", "class", "equipment", "aura", "spacecraft", "siege", "planeswalker", "room"]
            .iter()
            .map(|kind| format!("this {kind}"))
            .collect();
    for short in [", ", " the ", " of "] {
        if let Some((first, _)) = name.split_once(short) {
            names.push(first.to_owned());
        }
    }
    names.push(name);
    names
}

/// A static ability's text in lower case without its reminder text, and with a quotation mark alone for each ability it quotes:
/// those are what it gives and not what it reads.
fn said(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut reminder, mut quoted) = (0u32, false);
    for c in text.chars() {
        match c {
            '(' => reminder += 1,
            ')' => reminder = reminder.saturating_sub(1),
            '\u{201c}' | '"' if !quoted => {
                quoted = true;
                if reminder == 0 {
                    out.push('"');
                }
            }
            '\u{201d}' | '"' => quoted = false,
            _ if reminder > 0 || quoted => {}
            _ => out.extend(c.to_lowercase()),
        }
    }
    out.trim().to_owned()
}

/// "Each land is a Swamp in addition to its other land types", "Lands you control are every basic land type in addition to their
/// other types": subtypes added to lands, by being lands alone.
fn adds_land_types(text: &str) -> bool {
    ["each land is ", "lands you control are every basic land type"].iter().any(|start| text.starts_with(start)) && text.contains("in addition to")
}

/// Whether the text only adds abilities, or says what its objects can or can't do: one that takes any away (CR 613.1f) says so -
/// "creatures lose all abilities", "equipped creature loses flying", "creatures can't have flying" - and one that says
/// neither is not known to add alone.
fn adds_abilities(text: &str) -> bool {
    const TAKES: [&str; 6] = [" lose", "can't have", "can't gain", "no longer", "no abilities", "without"];
    const ADDS: [&str; 25] = [
        " has ", " have ", " gain", " creature with ", "and \"", "protection from", "can't be ", "can't block", "can't attack", "doesn't untap", "attacks each combat", "must be blocked", "can attack this", "| ", "max speed \u{2014} ",
        "threshold \u{2014} ", "descend ", "delirium \u{2014} ", "\u{221e} \u{2014} ", "can only attack", "no more than one creature can attack", "you may play", "you may cast", "they're goaded", "are goaded",
    ];
    !TAKES.iter().any(|word| text.contains(word)) && ADDS.iter().any(|word| text.contains(word))
}

/// Whether neither what a static ability of layer 6 applies to nor what it gives is told by the abilities objects have. What it says
/// it takes ("loses all abilities") is not read.
fn reads_no_ability(text: &str) -> bool {
    if gives_what_it_prints(text) {
        return true;
    }
    let kept = text.split(" lose").next().unwrap_or(text).replace("planeswalker", "").replace("exiled with ", "exiled by ").replace("paired with ", "paired to ").replace("that creature", "it");
    if text.is_empty() || kept.contains("abilit") {
        return false;
    }
    let names_one = |part: &str| ABILITY_WORDS.iter().any(|word| part.contains(word));
    // "Flying creatures have ...": the words before what it gives say which objects.
    let subject = [" has ", " have ", " gain"].iter().filter_map(|verb| kept.split_once(verb)).map(|(before, _)| before).min_by_key(|before| before.len());
    if subject.is_some_and(|subject| names_one(subject.rsplit([',', '.', '\u{2014}']).next().unwrap_or(subject))) {
        return false;
    }
    // A clause that says which objects or when: up to the next comma or the end of the sentence.
    const OPENS: [&str; 11] = [" with ", "without ", "as long as ", "if ", "while ", "unless ", "until ", "when ", "where ", " that ", " who"];
    OPENS.iter().all(|opens| {
        kept.match_indices(opens).all(|(at, _)| {
            let clause = kept[at + opens.len()..].split([',', '.', ';']).next().unwrap_or("");
            // "With a +1/+1 counter on it": a counter is no ability.
            clause.contains("counter") || clause.starts_with('"') || clause == "able" || !names_one(clause) && TOLD_OTHERWISE.iter().any(|word| clause.contains(word))
        })
    })
}

/// "3+ | At the beginning of combat ...", "Max speed \u{2014} {T}: ...": a triggered or an activated ability printed after the count or the
/// speed at which the permanent has it, its words what it does and nothing the static ability reads.
fn gives_what_it_prints(text: &str) -> bool {
    let Some((at, printed)) = text.split_once(" | ").or_else(|| text.split_once(" \u{2014} ")) else { return false };
    let counted = at == "max speed" || at == "\u{221e}" || at.strip_suffix('+').is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()));
    counted && (["whenever ", "when ", "at the beginning "].iter().any(|opens| printed.starts_with(opens)) || printed.split_once(": ").is_some_and(|(cost, _)| !cost.contains('.')))
}

/// The words for abilities a condition can ask for (CR 702), and those every other one is asked by.
const ABILITY_WORDS: [&str; 33] = [
    "flying", "first strike", "double strike", "deathtouch", "haste", "hexproof", "indestructible", "lifelink", "menace", "protection", "reach", "trample", "vigilance", "defender",
    "flash", "shroud", "infect", "toxic", "walk", "ward", "prowess", "changeling", "shadow", "horsemanship", "fear", "intimidate", "skulk", "banding", "wither", "keyword", "cycling", "equip ", "crew",
];

/// The words by which a condition is known to ask for something else than abilities: what is controlled, what it is, where the
/// cards are, what has happened, what is chosen.
const TOLD_OTHERWISE: [&str; 36] = [
    "control", "graveyard", "library", "in hand", "in your hand", "exile", "this turn", "your turn", "life", "chosen", "mana value", "name", "legendary", "attacking", "blocking", "tapped", "equipped",
    "attached", "paired", "enchanted", "modified", "encoded", "story", "cost was paid", "spent mana", "unspent", "damage", "opponent was dealt", "is blue", "is black", "is a creature", "isn't a creature", "each of", "color",
    "an adventure", "base power",
];

/// Whether a text of layer 7c adds to power and toughness, or takes from them, as much whatever they are by then.
fn adds_power_and_toughness(text: &str) -> bool {
    (text.contains(" gets ") || text.contains(" get ")) && !["power", "toughness", "double", "twice"].iter().any(|word| text.contains(word))
}

enum Scope {
    Wide,
    Host,
    Own,
}

/// What a static ability acts on, as its text says it: the permanent it is attached to, itself, or - anything else - others.
/// Both narrower answers are only for a text that names no other object at all, not even in a condition, and every sentence of
/// which is about that one permanent (`about`).
fn scope(text: &str, card: &str) -> Scope {
    const OTHERS: [&str; 24] = [
        "other ", "each ", "all ", "every ", "creatures", "permanents", "lands", "artifacts", "enchantments", "planeswalkers", "equipment you", "auras", "spells", "tokens", "cards", "players",
        "opponent", "control", "those", "they", "their", "any ", "target", "vehicles",
    ];
    // Its own name is no other object.
    let mut rest = text.to_owned();
    let mut names = this(card);
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    for name in &names {
        rest = rest.replace(name.as_str(), "~");
    }
    // What it says is itself in addition to ("in addition to its other types") is no other object either.
    let rest = rest.replace("its other ", "").replace("their other ", "").replace("his other ", "").replace("her other ", "");
    let rest = rest.replace("all other card types", "").replace("loses all abilities", "loses").replace("loses all other abilities", "loses");
    if OTHERS.iter().any(|word| rest.contains(word)) {
        return Scope::Wide;
    }
    // "8+ | Flying" (CR 702.184a): a station ability's striation is the Spacecraft's own.
    if let Some((n, gives)) = rest.split_once("+ | ")
        && n.chars().all(|c| c.is_ascii_digit())
        && gives.split([',', '\n']).all(|keyword| ABILITY_WORDS.contains(&keyword.trim()))
    {
        return Scope::Own;
    }
    let hosts = ["enchanted ", "equipped ", "fortified "];
    let hosted = hosts.iter().any(|word| rest.contains(word));
    let sentences = || rest.split('.').map(str::trim).filter(|s| !s.is_empty());
    match (hosted, rest.contains('~')) {
        (true, false) if sentences().all(|s| about(s, |subject| hosts.iter().find_map(|word| subject.strip_prefix(word)).and_then(|kind| kind.split_once(' ')).map(|(_, rest)| rest))) => Scope::Host,
        (false, true) if sentences().all(|s| about(s, |subject| subject.strip_prefix("~ "))) => Scope::Own,
        _ => Scope::Wide,
    }
}

/// Whether `sentence` is about the one permanent whose name `named` takes off its start, or "it", and nothing else: after an ability
/// word and the conditions it begins with ("during your turn, as long as ...,"), that permanent and what it does.
fn about(sentence: &str, named: impl Fn(&str) -> Option<&str>) -> bool {
    let mut main = sentence.split_once(" \u{2014} ").map_or(sentence, |(_, rest)| rest);
    while ["as long as ", "during ", "if ", "otherwise"].iter().any(|opens| main.starts_with(opens)) {
        let Some((_, rest)) = main.split_once(", ") else { return false };
        main = rest;
    }
    if ["it's ", "he's ", "she's "].iter().any(|is| main.starts_with(is)) {
        return true;
    }
    let Some(does) = named(main).or_else(|| ["it ", "he ", "she "].iter().find_map(|it| main.strip_prefix(it))) else { return false };
    ["gets ", "has ", "is ", "isn't ", "can't ", "can ", "doesn't ", "loses", "gains ", "attacks "].iter().any(|verb| does.starts_with(verb))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{static_ability, Chars, LayerQuery};
    use cantrip_state::ObjectId;

    fn read(layer: Layer, text: &'static str) -> Footprint {
        fn affects(_: &dyn LayerQuery, _: ObjectId, _: ObjectId, _: &Chars) -> bool {
            true
        }
        fn apply(_: &dyn LayerQuery, _: ObjectId, _: &mut Chars) {}
        Footprint::of_static(&static_ability(layer, affects, apply, text), "Test Bear, the Reader")
    }

    fn wide(acts: Acts) -> Footprint {
        Footprint { wide: acts, ..Footprint::NONE }
    }

    /// What a text says its ability acts on, and what it adds, takes and reads there.
    #[test]
    fn what_a_static_ability_is_read_as() {
        assert_eq!(read(Layer::PtModify, "Creatures you control get +1/+1."), wide(Acts::CHANGE_PT));
        assert_eq!(read(Layer::PtModify, "Equipped creature gets +10/+10."), Footprint { host: Acts::CHANGE_PT, ..Footprint::NONE });
        assert_eq!(read(Layer::PtModify, "Test Bear gets +2/+0 as long as it's attacking."), Footprint { own: Acts::CHANGE_PT, ..Footprint::NONE });
        // A count of others is no reach, but is not told from one: the widest is taken.
        assert_eq!(read(Layer::PtModify, "This creature gets +1/+1 for each creature you control."), wide(Acts::CHANGE_PT));
        assert_eq!(read(Layer::PtModify, "Creatures with power 4 or greater get +1/+1."), Footprint { reads: Acts::CHANGE_PT, ..wide(Acts::CHANGE_PT) });
        assert_eq!(read(Layer::Ability, "Creatures with flying have haste."), Footprint { reads: Acts::GIVE, ..wide(Acts::GIVE) });
        // What the quoted ability says is what it gives, and its reminder text says nothing.
        assert_eq!(read(Layer::Ability, "Creatures have \"As long as you control a creature with flying, ...\" (If it has flying, ...)"), wide(Acts::GIVE));
        assert_eq!(read(Layer::Ability, "Creatures lose flying."), wide(Acts::TAKE.with(Acts::GIVE)));
        assert_eq!(read(Layer::Type, "Nonbasic lands are Mountains."), Footprint { reads: Acts::LAND_TYPES, ..wide(Acts::TYPES) });
        assert_eq!(read(Layer::Type, "Each land is a Swamp in addition to its other land types."), wide(Acts::LAND_TYPES));
        // Words that are not among those known to say it only adds, reads nothing or acts on one permanent: the widest.
        assert_eq!(read(Layer::Ability, "Creatures are struck from the sky."), wide(Acts::TAKE.with(Acts::GIVE)));
        assert_eq!(read(Layer::Ability, "Creatures without flying have reach."), Footprint { reads: Acts::GIVE, ..wide(Acts::TAKE.with(Acts::GIVE)) });
        assert_eq!(read(Layer::Ability, "Flying creatures have haste."), Footprint { reads: Acts::GIVE, ..wide(Acts::GIVE) });
        assert_eq!(read(Layer::Ability, "As long as you control a creature that can't be blocked, creatures have haste."), Footprint { reads: Acts::GIVE, ..wide(Acts::GIVE) });
        assert_eq!(read(Layer::PtModify, "The strongest creature grows by +1/+1."), Footprint { reads: Acts::CHANGE_PT, ..wide(Acts::CHANGE_PT) });
        assert_eq!(read(Layer::PtModify, "Test Bear and Goblins get +1/+1."), wide(Acts::CHANGE_PT));
        assert_eq!(read(Layer::PtModify, "Enchanted creature and Goblins get +1/+1."), wide(Acts::CHANGE_PT));
        assert_eq!(read(Layer::PtModify, "Test Bear gets +1/+1. Goblins get +1/+1."), wide(Acts::CHANGE_PT));
        let own = |acts| Footprint { own: acts, ..Footprint::NONE };
        assert_eq!(read(Layer::PtSet, "During your turn, as long as Test Bear is equipped, it has base power and toughness 4/4."), own(Acts::SET_PT));
        assert_eq!(read(Layer::Ability, "8+ | Flying, trample"), own(Acts::GIVE));
        assert_eq!(read(Layer::Ability, "8+ | Goblins have flying"), wide(Acts::GIVE));
        assert_eq!(read(Layer::Ability, "3+ | Whenever a creature with flying attacks, draw a card."), wide(Acts::GIVE));
        assert_eq!(read(Layer::Ability, "Enchanted creature loses all abilities and has \"{T}: Draw a card.\""), Footprint { host: Acts::TAKE.with(Acts::GIVE), ..Footprint::NONE });
        // A text that says nothing is taken for the widest there is.
        assert_eq!(read(Layer::Ability, ""), Footprint { reads: Acts::GIVE, ..wide(Acts::TAKE.with(Acts::GIVE)) });
    }

    /// Which two meet, and which of those commute.
    #[test]
    fn which_two_can_be_told_apart() {
        let on = |acts| Footprint { host: acts, ..Footprint::NONE };
        let own = |acts| Footprint { own: acts, ..Footprint::NONE };
        let apart = |a: Footprint, b: Footprint, one_host, read| {
            assert_eq!(a.against(&b, one_host, read), b.against(&a, one_host, read), "{a:?} {b:?}");
            a.against(&b, one_host, read)
        };
        for later in [Acts::CONTROL, Acts::TEXT, Acts::COLOR, Acts::SET_PT, Acts::SWITCH_PT, Acts::TYPES, Acts::TAKE, Acts::HAND_SIZE, Acts::ROLE] {
            assert!(apart(wide(later), wide(later), false, Acts::NONE), "{later:?}");
            assert!(apart(wide(later), own(later), false, Acts::NONE), "{later:?}");
            assert!(!apart(own(later), own(later), false, Acts::NONE), "{later:?}");
            assert!(apart(on(later), on(later), true, Acts::NONE), "{later:?}");
            assert!(!apart(on(later), on(later), false, Acts::NONE), "{later:?}");
        }
        for added in [Acts::GIVE, Acts::CHANGE_PT, Acts::LAND_TYPES, Acts::ADD_COLOR] {
            assert!(!apart(wide(added), wide(added), false, Acts::NONE), "{added:?}");
            assert!(apart(wide(added), wide(added), false, added), "{added:?}");
            assert!(apart(own(added), own(added), false, added), "{added:?}");
        }
        for (a, b) in [(Acts::TAKE, Acts::GIVE), (Acts::TYPES, Acts::LAND_TYPES), (Acts::COLOR, Acts::ADD_COLOR)] {
            assert!(apart(wide(a), wide(b), false, Acts::NONE));
        }
        assert!(!apart(wide(Acts::SET_PT), wide(Acts::CHANGE_PT), false, Acts::ALL), "two layers never meet");
    }

    /// How a text makes a permanent that keeps its timestamp something else.
    #[test]
    fn what_becomes_something_else() {
        let of = |text| Becoming::of_card(&CardDef { name: "Test Stage", text, ..CardDef::BLANK });
        assert_eq!(of("{2}, {T}: This land becomes a copy of target land."), Becoming { itself: true, ..Becoming::default() });
        assert_eq!(of("Each other creature you control becomes a copy of target creature."), Becoming { others: true, ..Becoming::default() });
        assert_eq!(of("Create a 1/1 token with \"This token can't block.\""), Becoming { quotes: true, ..Becoming::default() });
        assert_eq!(of("This creature becomes a 4/4 Dragon until end of turn."), Becoming::default());
    }
}
