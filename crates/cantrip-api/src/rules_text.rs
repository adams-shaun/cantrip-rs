//! The words of rules text that a text-changing effect can change (CR 612.2): each color word, basic land type and
//! creature type the text uses as one, singular or plural, after "non" or "non-" and in a landwalk ability, outside every
//! name the card's text has (`names`) and parenthesized reminder text. One reading of the text for both of its uses: the
//! words a card's text has, which the dependency system orders an object's text changes on (`words_of`,
//! `CardTable::rules_words`, `Words::ordered`), and the text a player reads with the changed words in it (the engine's
//! `text::changed_text`, which writes each `Piece` back).

use crate::*;

/// A piece of rules text, as a text change reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    /// Text no text change touches: a name, reminder text, punctuation, or a word that is no color word or subtype.
    Kept(&'a str),
    /// A color word or a subtype used as one (CR 612.2), as `written`.
    Word(Written<'a>),
}

/// How a word a text change can change is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Written<'a> {
    /// The whole of it as the text has it: "Elves", "nonblack", "Non-Human", "islandwalk".
    pub text: &'a str,
    /// "non" or "non-" before the word ("nonblack creature", "non-Human creatures"), in its case; else empty.
    pub prefix: &'static str,
    /// The part that names the word: "black" of "nonblack", "island" of "islandwalk".
    pub core: &'a str,
    pub word: Word,
    pub form: Form,
}

/// The form a word is written in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A color word, or a subtype in the singular.
    Singular,
    /// A subtype in the plural: "Goblins", "Elves".
    Plural,
    /// The land type of a landwalk ability, "forestwalk" (CR 702.14a).
    Walk,
}

/// The word `token` is, if it is one a text change can change: a color word or a subtype, alone, in "non[color]" (Mind
/// Bend's "nonblack creature"), after "non-" ("non-Human creatures"), or the land type of a landwalk ability ("forestwalk",
/// CR 702.14a).
fn recognize(token: &str) -> Option<Written<'_>> {
    for prefix in ["non-", "Non-"] {
        if let Some(rest) = token.strip_prefix(prefix) {
            return recognize(rest).map(|w| Written { text: token, prefix, ..w });
        }
    }
    for prefix in ["non", "Non"] {
        if let Some(rest) = token.strip_prefix(prefix)
            && Color::ALL.into_iter().any(|c| c.name().eq_ignore_ascii_case(rest))
        {
            return recognize(rest).map(|w| Written { text: token, prefix, ..w });
        }
    }
    let lookup = lookup();
    if let Some(land) = token.strip_suffix("walk")
        && let Some(&s) = lookup.lower.get(land.to_ascii_lowercase().as_str())
    {
        return Some(Written { text: token, prefix: "", core: land, word: Word::Subtype(s), form: Form::Walk });
    }
    if let Some(color) = Color::ALL.into_iter().find(|c| c.name().eq_ignore_ascii_case(token)) {
        return Some(Written { text: token, prefix: "", core: token, word: Word::Color(color), form: Form::Singular });
    }
    if let Some(&s) = lookup.singular.get(token) {
        return Some(Written { text: token, prefix: "", core: token, word: Word::Subtype(s), form: Form::Singular });
    }
    lookup.plural.get(token).map(|&s| Written { text: token, prefix: "", core: token, word: Word::Subtype(s), form: Form::Plural })
}

/// Every subtype by its name, by its plural (`plural`), and by its name in lower case (a landwalk's land), made once.
struct Lookup {
    singular: std::collections::HashMap<&'static str, Subtype>,
    plural: std::collections::HashMap<String, Subtype>,
    lower: std::collections::HashMap<String, Subtype>,
}

fn lookup() -> &'static Lookup {
    static LOOKUP: std::sync::OnceLock<Lookup> = std::sync::OnceLock::new();
    LOOKUP.get_or_init(|| {
        let mut found = Lookup { singular: Default::default(), plural: Default::default(), lower: Default::default() };
        // The first subtype, in `Subtype` order, of each spelling.
        for s in Subtype::ALL {
            found.singular.entry(s.name()).or_insert(s);
            found.plural.entry(plural(s.name())).or_insert(s);
            found.lower.entry(s.name().to_ascii_lowercase()).or_insert(s);
        }
        found
    })
}

/// Each piece of `text`, a text of a card whose names are `names` (`names`), in order: what a text change could change in
/// it (`Piece::Word`) and the rest (`Piece::Kept`), which together are the whole text. A name is whole words (no letter
/// before or after it); a name that is one word a text change could change (Aurochs, Lizard) is the name only where the
/// text uses it as one (`used_as_type`). A word ends before an apostrophe-s ("Goblin's"), which goes on after it.
pub fn scan<'a>(text: &'a str, names: &[String], mut piece: impl FnMut(Piece<'a>)) {
    let labels = labels(text);
    let mut depth = 0usize;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        // An ability word, a flavor word or a mode's or a chapter's name is no rules text: kept as printed, and no word of
        // the text (CR 207.2c-d).
        if let Some(label) = labels.iter().find(|l| l.start == i) {
            piece(Piece::Kept(&text[label.clone()]));
            i = label.end;
            continue;
        }
        let starts_word = !text[..i].ends_with(char::is_alphanumeric);
        if depth == 0
            && starts_word
            && let Some(name) = names.iter().find(|name| {
                rest.starts_with(name.as_str())
                    && !rest[name.len()..].starts_with(char::is_alphanumeric)
                    && !(!name.contains(' ') && recognize(name).is_some() && used_as_type(text, i, name.len()))
            })
        {
            piece(Piece::Kept(&rest[..name.len()]));
            i += name.len();
            continue;
        }
        let Some(c) = rest.chars().next() else { break };
        if !c.is_alphabetic() {
            match c {
                '(' => depth += 1,
                ')' if depth > 0 => depth -= 1,
                _ => {}
            }
            piece(Piece::Kept(&rest[..c.len_utf8()]));
            i += c.len_utf8();
            continue;
        }
        let len = rest.find(|ch: char| !(ch.is_alphanumeric() || ch == '\'' || ch == '-')).unwrap_or(rest.len());
        let word = &rest[..len];
        // A word ends before an apostrophe-s ("Goblin's"), which goes on after it unchanged.
        let (word, len) = match word.find('\'') {
            Some(at) if !word.contains("'t") && at > 0 => (&word[..at], at),
            _ => (word, len),
        };
        match (depth == 0).then(|| recognize(word)).flatten() {
            Some(written) => piece(Piece::Word(written)),
            None => piece(Piece::Kept(word)),
        }
        i += len.max(1);
    }
}

/// The spaced dash between a label and the ability it leads: "Landfall — Whenever ...".
pub const LABEL_DASH: &str = " \u{2014} ";

/// Where `text` has a label leading an ability or a mode, which is no rules text, so a text-changing effect changes no word
/// in it (CR 612.1, which changes words used as color words, basic land types or creature types) and none of its words is
/// a word of the object's text the dependency system judges text changes on (`scan`, `words_of`): an ability word (CR
/// 207.2c: "Landfall", "Descend 4"), a flavor word (CR 207.2d: "Rat Tail", "Blue Magic"), a mode's name ("• Hire a
/// Mercenary") and a chapter's name ("I, II — Rising Flames"). The content marks none of them, so they are told by their
/// place, as Oracle text writes them: a label is a name ending at the spaced dash after it (" — ") - no sentence (no period,
/// colon or semicolon), on one line and outside any quotation - where an ability or a mode starts: at a paragraph's start,
/// in quotation marks (a granted ability), after an inline bullet or "; or " (a mode, as a card's own ability text runs its
/// modes together), after a Saga's chapter numerals ("I, II — ", themselves a label: the chapter's name), or after a modal
/// instruction (the first mode's name, "choose one — Repair — ..."). An instruction, where an ability starts and ends at such
/// a dash, is rules text: it says "choose" (a modal spell's or ability's, CR 700.2: "Whenever a Swamp you control enters,
/// choose one —", after an ability word too: "Trick Arrows — Whenever ..., choose up to that many — Net — ..."), or it holds a
/// colon (an activated ability's cost and effect, CR 602.1: "{2}: Choose one —"). Whatever follows a label's dash is rules
/// text, a mode's cost too ("• Fire — {0} — ..."). A keyword whose cost is written after a dash has no space around it
/// ("Cycling—Pay 2 life", "Morph—Discard a Zombie card"): that cost is rules text and no label. Where a keyword ability is
/// written before a spaced dash ("Companion — Each creature card in your starting deck is a Cat ..."), the keyword is the
/// label and what follows the dash is rules text.
///
/// Of every card the engine has, each place its text or an ability's has such a dash where an ability or a mode starts, what
/// this decides there is listed in `every_label_that_names_a_changeable_word` (the engine's `text`) where it names a word a
/// text change changes, and wherever it is rules text.
pub fn labels(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut out = Vec::new();
    if !text.contains(LABEL_DASH) {
        return out;
    }
    /// What the segment before the one read was, from where an ability or a mode starts.
    #[derive(PartialEq)]
    enum Before {
        Start,
        Numerals,
        Instruction,
        Label,
    }
    let after = |pattern: &'static str| text.match_indices(pattern).map(|(at, p)| at + p.len());
    let starts = std::iter::once(0)
        .chain(text.match_indices(['\n', '"']).map(|(at, c)| at + c.len()))
        .chain(after(" \u{2022} "))
        .chain(after("; ").map(|at| if text[at..].starts_with("or ") { at + 3 } else { at }));
    for start in starts {
        let (mut at, mut before) = (start, Before::Start);
        while let Some(end) = text[at..].find(LABEL_DASH) {
            let segment = &text[at..at + end];
            if segment.is_empty() || segment.contains(['\n', '"']) {
                break;
            }
            if segment.split(|c: char| !c.is_alphabetic()).any(|w| w.eq_ignore_ascii_case("choose")) {
                // A modal instruction, where an ability starts or after its label: its first mode's name may follow.
                if before == Before::Instruction {
                    break;
                }
                before = Before::Instruction;
            } else if segment.contains(['.', ':', ';']) || before == Before::Label {
                // A sentence, or what follows a label's dash: rules text.
                break;
            } else {
                out.push(at..at + end);
                before = if before == Before::Start && chapter_numerals(segment) { Before::Numerals } else { Before::Label };
            }
            at += end + LABEL_DASH.len();
        }
    }
    out.sort_by_key(|l| l.start);
    out.dedup();
    out
}

/// Whether `label` is a Saga's chapter numerals (CR 715.2b): Roman numerals, or "∞", separated by commas ("I, II, III").
fn chapter_numerals(label: &str) -> bool {
    label.split(", ").all(|n| n == "\u{221e}" || (!n.is_empty() && n.chars().all(|c| matches!(c, 'I' | 'V' | 'X'))))
}

/// The words `text` has that a text change can change (`scan`): what the dependency system judges a text change against
/// (CR 613.8a).
pub fn words_of(text: &str, names: &[String]) -> WordSet {
    let mut found = WordSet::NONE;
    scan(text, names, |piece| {
        if let Piece::Word(w) = piece {
            found = found.with(w.word);
        }
    });
    found
}

/// The words of `card`'s rules text that a text change can change (CR 612.1, 612.2): those of its Oracle text (`scan`); of
/// its abilities' texts, where it has no Oracle text (a token's, CR 612.4); and those its printed keywords and protections
/// name - the land type of a landwalk, the color of "protection from [color]" and "hexproof from [color]" - which are words
/// of its text however its definition holds them. Not its type line, which an object has as its copiable values say
/// (`copiable_subtypes`).
pub fn rules_words(card: &CardDef, cards: &CardTable) -> WordSet {
    let names = names(card, cards);
    let mut found = words_of(card.text, &names);
    if card.text.is_empty() {
        for ability in card.abilities {
            found = found.union(words_of(ability.text(), &names));
        }
    }
    let keywords = card.printed_keywords();
    for &(walk, land) in &Keyword::LAND_TYPE_LANDWALKS {
        if keywords.has(walk) || Keyword::snow_landwalk_of(land).is_some_and(|snow| keywords.has(snow)) {
            found = found.with(Word::Subtype(land));
        }
    }
    for color in card.protection.iter().chain(card.hexproof_from.colors().iter()) {
        found = found.with(Word::Color(color));
    }
    found
}

/// The names in `card`'s text that a text-changing effect never changes (CR 612.2, which changes words used as color words,
/// basic land types or creature types, and the 2004-10-04 Sleight of Mind ruling: "You can't Sleight proper nouns"): the
/// name of the card and of each of its faces (a back face, an adventure, an omen, a prepare spell, split halves), each
/// with its short form before a comma ("Hades" for Hades, Sorcerer of Eld), and every name its faces' text gives - a card
/// or token "named [name]", a token made by name ("create Scion of the Deep, a legendary 8/8 ... token"), and a Role
/// token by its Role (CR 111.10j-r: "a Young Hero Role token", "a Sorcerer Role token", where "Sorcerer" is the Role's
/// name and not the creature type). The names of other cards and tokens are those `cards` knows: what a card's text
/// names is a card or a token the game has. Read only where a text change is in effect, never on a printed text.
pub fn names(card: &CardDef, cards: &CardTable) -> Vec<String> {
    let mut faces = vec![card];
    faces.extend(card.back.into_iter().chain(card.adventure).chain(card.omen).chain(card.prepare));
    if let Some((left, right)) = card.split {
        faces.extend([left, right]);
    }
    let mut names: Vec<String> = faces.iter().map(|f| f.name.to_string()).collect();
    for text in faces.iter().map(|f| f.text) {
        // "named [name]" and "create [name], a ... token": the longest name the game has that the text goes on with there;
        // "named [name] or [name]" names each (Dragonstorm Forecaster's "a card named Dragonstorm Globe or Boulderborn Dragon").
        for (at, prefix) in text.match_indices("named ").chain(text.match_indices("create ")).chain(text.match_indices("Create ")) {
            let mut rest = &text[at + prefix.len()..];
            let created = prefix != "named ";
            loop {
                if !rest.starts_with(char::is_uppercase) {
                    break;
                }
                let found = cards
                    .cards
                    .iter()
                    .map(|def| def.name)
                    .filter(|name| !name.is_empty() && rest.starts_with(name))
                    .filter(|name| {
                        let after = &rest[name.len()..];
                        if created { after.starts_with(',') } else { !after.starts_with(char::is_alphanumeric) }
                    })
                    .max_by_key(|name| name.len());
                let Some(found) = found else { break };
                names.push(found.to_string());
                match rest[found.len()..].strip_prefix(" or ").filter(|_| !created) {
                    Some(next) => rest = next,
                    None => break,
                }
            }
        }
        // "a [Role] Role token": the Role's name, with the word Role after it, as the text says it.
        for (at, _) in text.match_indices(" Role token") {
            let before = &text[..at];
            let role = cards.cards.iter().filter(|def| def.subtypes.has(Subtype::Role)).map(|def| def.name).filter(|name| {
                !name.is_empty()
                    && before.ends_with(name)
                    && !before[..before.len() - name.len()].ends_with(char::is_alphanumeric)
            });
            names.extend(role.max_by_key(|name| name.len()).map(|name| format!("{name} Role")));
        }
    }
    let shorts: Vec<String> =
        names.iter().filter_map(|name| name.split_once(", ").map(|(short, _)| short.to_string())).collect();
    names.extend(shorts);
    names.retain(|name| !name.is_empty());
    names.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    names.dedup();
    names
}

/// The words before a type word that make it one in Oracle text: an article, a determiner or a quantifier, a number, and
/// the modifiers a type takes there ("each other attacking Aurochs", "a green Lizard creature", "two tapped Goblins").
const TYPE_MODIFIERS: [&str; 41] = [
    "a", "an", "another", "other", "each", "every", "all", "any", "no", "that", "those", "these", "the", "this", "attacking",
    "blocking", "tapped", "untapped", "legendary", "nonlegendary", "token", "nontoken", "chosen", "enchanted", "equipped",
    "basic", "snow", "colorless", "multicolored", "monocolored", "one", "two", "three", "four", "five", "six", "seven",
    "eight", "nine", "ten", "x",
];

/// The nouns a type word before them modifies: "a Lizard creature", "an Elf card", "a Goblin token".
const MODIFIED_NOUNS: [&str; 20] = [
    "creature", "creatures", "card", "cards", "token", "tokens", "spell", "spells", "permanent", "permanents", "source", "sources",
    "artifact", "artifacts", "enchantment", "enchantments", "land", "lands", "planeswalker", "planeswalkers",
];

/// Whether the word at `at` of `text`, `len` bytes long - a name of the card's that is a single word a text change can
/// change, its own (Aurochs) or its short form (Lizard for Lizard, Connors's Curse) - is used there as that word, a type
/// or a color word, and not as the name (#3837). CR 612.2 changes a word used as a type, never a name, and the content
/// marks no self-reference, so it is told by its place in the sentence. Oracle text names a card as a proper noun: a noun
/// phrase by itself, with nothing before it that it needs and no noun after it ("Whenever Rhino attacks", "on Jackal",
/// "Nightmare's power", "Lizard Formula", a flavor word). A type word is a common noun or a modifier, and in Oracle text it
/// always has one of these, which is where it is a type:
/// - the word just before it is an article, a determiner, a quantifier, a number or a modifier of a type
///   (`TYPE_MODIFIERS`), a numeral or a power and toughness ("4/4"), a color word, or a type ("Elf Lizard"); "target"
///   too, but not the verb after "that" or "which" ("abilities that target Cloud");
/// - it is written "non-" ("non-Lizard");
/// - it goes on a list of types after "or", "and", "and/or" or a comma ("a Cat, Elemental, or Beast");
/// - the word after it is a noun it modifies (`MODIFIED_NOUNS`) or a type ("Lizard creature", "Lizard Warrior").
///
/// Wherever any card the engine has says one of its own one-word names, it finds a type in two places, the two the engine
/// reads as one: Aurochs's "each other attacking Aurochs" and Lizard, Connors's Curse's "a green Lizard creature"
/// (`a_cards_own_name_is_kept_only_where_its_text_uses_it_as_the_name`, in the engine's `text`).
pub fn used_as_type(text: &str, at: usize, len: usize) -> bool {
    let is_type = |w: &str| Subtype::ALL.iter().any(|s| s.name() == w);
    let is_color = |w: &str| w.eq_ignore_ascii_case("colorless") || Color::ALL.iter().any(|c| c.name().eq_ignore_ascii_case(w));
    let before = &text[..at];
    if before.ends_with("non-") || before.ends_with("Non-") {
        return true;
    }
    // The words just before it, nearest first, each with what comes after it up to the next ("Cat," then "or").
    let mut previous = before.strip_suffix(' ').unwrap_or("").rsplit(' ');
    if let Some(prev) = previous.next().filter(|p| !p.is_empty()) {
        let bare = prev.trim_end_matches(',');
        let lower = bare.to_ascii_lowercase();
        if lower == "target" {
            if !previous.next().is_some_and(|w| w.eq_ignore_ascii_case("that") || w.eq_ignore_ascii_case("which")) {
                return true;
            }
        } else if bare == prev && (TYPE_MODIFIERS.contains(&lower.as_str()) || is_color(bare) || is_type(bare) || number(bare)) {
            return true;
        }
        // A list of types: the item before the conjunction or the comma is one.
        let item = if bare != prev { Some(bare) } else if ["or", "and", "and/or"].contains(&prev) { previous.next().map(|w| w.trim_end_matches(',')) } else { None };
        if item.is_some_and(is_type) {
            return true;
        }
    }
    let after = &text[at + len..];
    let next = after.strip_prefix(' ').map(|a| a.split(|c: char| !c.is_alphanumeric()).next().unwrap_or(""));
    next.is_some_and(|n| MODIFIED_NOUNS.contains(&n) || is_type(n))
}

/// Whether `word` is a numeral ("2") or a power and toughness ("4/4", "X/X", "*/*").
fn number(word: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit() || matches!(c, 'X' | '*' | '+' | '-'));
    (!word.is_empty() && word.chars().all(|c| c.is_ascii_digit())) || word.split_once('/').is_some_and(|(p, t)| part(p) && part(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(words: &[Word]) -> WordSet {
        words.iter().fold(WordSet::NONE, |s, &w| s.with(w))
    }

    /// CR 612.2: the words of a text a text change can change - a color word, a land type or a creature type, singular or
    /// plural, after "non" or "non-", in a landwalk - and none in a name or in reminder text: what the dependency system
    /// orders an object's text changes on (`Words::ordered`).
    #[test]
    fn the_words_of_a_text_are_its_color_words_land_types_and_creature_types() {
        let names = vec!["Lys Alana Huntmaster".to_string(), "Elf Lord".to_string()];
        let (elf, warrior, green) = (Word::Subtype(Subtype::Elf), Word::Subtype(Subtype::Warrior), Word::Color(Color::Green));
        assert_eq!(
            words_of("Whenever you cast an Elf spell, you may create a 1/1 green Elf Warrior creature token.", &names),
            set(&[elf, warrior, green])
        );
        assert_eq!(
            words_of("Other Elves get +1/+1 and have forestwalk. Elf Lord's power. (Goblins aren't Islands.)", &names),
            set(&[elf, Word::Subtype(Subtype::Forest)])
        );
        assert_eq!(
            words_of("Destroy target nonblack creature. Non-Human creatures can't block. {W}{U}", &names),
            set(&[Word::Color(Color::Black), Word::Subtype(Subtype::Human)])
        );
        assert_eq!(words_of("Draw a card.", &names), WordSet::NONE);
    }

    /// CR 207.2c-d: an ability word, a flavor word or a mode's name is no rules text, so its words are no words of the text
    /// a text change is judged on (`labels`); the rules text after its dash is.
    #[test]
    fn a_label_has_no_words_of_the_text() {
        let names = Vec::new();
        assert_eq!(
            words_of("Rat Tail \u{2014} When this creature dies, target Goblin gets +1/+1.", &names),
            set(&[Word::Subtype(Subtype::Goblin)])
        );
        assert_eq!(words_of("Blue Magic \u{2014} Draw a card.", &names), WordSet::NONE);
        assert_eq!(
            words_of("Choose one \u{2014}\n\u{2022} Hire a Mercenary \u{2014} Create a red Elf token.", &names),
            set(&[Word::Color(Color::Red), Word::Subtype(Subtype::Elf)])
        );
    }
}

/// How a subtype is written in the plural: "Goblins", "Elves", "Plains".
pub fn plural(name: &str) -> String {
    match name {
        "Elf" => "Elves".into(),
        "Dwarf" => "Dwarves".into(),
        "Wolf" => "Wolves".into(),
        "Werewolf" => "Werewolves".into(),
        "Fungus" => "Fungi".into(),
        "Ox" => "Oxen".into(),
        "Mouse" => "Mice".into(),
        "Cyclops" => "Cyclopes".into(),
        "Plains" | "Sheep" | "Fish" | "Merfolk" | "Kithkin" | "Moonfolk" | "Samurai" | "Kor"
        | "Aetherborn" => name.into(),
        _ if name.ends_with('s')
            || name.ends_with('x')
            || name.ends_with("ch")
            || name.ends_with("sh") =>
        {
            format!("{name}es")
        }
        _ if name.ends_with('y')
            && !name.ends_with("ey")
            && !name.ends_with("ay")
            && !name.ends_with("oy") =>
        {
            format!("{}ies", &name[..name.len() - 1])
        }
        _ => format!("{name}s"),
    }
}
