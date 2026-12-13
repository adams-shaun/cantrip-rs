"""Which scenarios use a card: the runner's rule (`crates/cantrip-script/src/select.rs`, scenarios/README.md "One card's
scenarios"), for the tools that list, hash or build for a card's scenarios without running them (new-card.py,
card-check.py, card-mutate.py). What `corpus --card` runs, they name.

A scenario uses a card when a line of a section that gives a player cards - `[BotN Deck]`, `[BotN Sideboard]`,
`[BotN Companion]`, `[BotN Commander]`, `[Basic Lands Outside]` - deals it: by its whole name or, for a double-faced
card, either face's, or for a split card either half's, ignoring ASCII case. A comment, a line of the actions or
expectations, or another card's name that holds this one's is no use of it. A card no line deals, which only ever comes of other cards - a meld card's combined
back face (CR 713.1), the one kind in the content - is used where every card it is made of is dealt (`made_of`).

One difference, on purpose: a file whose text names the card but does not parse. `corpus --card` selects it and reports
it failing, so a broken scenario is seen; these tools have no parser to say it is broken, and read its sections as
they stand - it is named here only if a section deals the card. A file that does not parse fails the corpus run that
these tools' results stand on (card-check's scenarios check, card-mutate's runs), so no tool passes over it unseen.

Nothing here runs on import: it is loaded by tools that print and by their tests alike.
"""

import json
import os
import re
import subprocess
import unicodedata

_HEADER = re.compile(r"\[(?:ACTIONS|EXPECT|OPENING|DICE|SHUFFLES|LIFE|VARIANT|EVENT LIMIT|MINIMUM DECK SIZE|FORMAT"
                     r"|(BASIC LANDS OUTSIDE)|BOT(\d+) (DECK|SIDEBOARD|COMPANION|COMMANDER))\]")


def fold(name):
    """A name with its ASCII letters lowered, as the engine compares names (`eq_ignore_ascii_case`)."""
    return name.encode("utf-8").lower().decode("utf-8")


def deck_entry(line):
    """The card a section's line names, as the parser's `parse_deck_entry` reads it: `4 Island`, `Island x4`, `Island`."""
    first = re.match(r"([0-9]+)\s(.*)$", line)
    if first and first.group(2).strip():
        return first.group(2).strip()
    last = re.match(r"(.*)\s[xX]([0-9]+)$", line)
    if last and last.group(1).strip():
        return last.group(1).strip()
    return line


def scenario_cards(text):
    """The card names a scenario's sections that give a player cards hold, one entry a line, as the parser reads them."""
    names, dealing = [], False
    for raw in text.split("\n"):
        line = raw.strip()
        if not line or line.startswith("#") or line.startswith("//"):
            continue
        header = _HEADER.fullmatch(line.upper())
        if header and (header.group(2) is None or 1 <= int(header.group(2)) <= 4):
            dealing = bool(header.group(1) or header.group(2))
        elif dealing:
            names.append(deck_entry(line))
    return names


def _card(path):
    """A card's content file, read, or None."""
    try:
        with open(path, encoding="utf-8-sig") as f:
            text = f.read()
        card = json.loads("\n".join(line for line in text.split("\n") if not line.strip().startswith("//")))
    except (OSError, ValueError):
        return None
    return card if isinstance(card, dict) and card.get("name") else None


def _faces(card):
    """The names a card's content deals it by - its own, then its back face's (CR 711.1) or its halves' (a split card has
    both, CR 709.4a) - or none. An Adventure's, an Omen's, a prepare spell's or a meld card's combined back face's name
    deals nothing: none is a card (`cantrip_engine::decklist_card`)."""
    if not card:
        return []
    back = (card.get("backFace") or {}).get("name")
    halves = [h["name"] for h in card.get("halves") or [] if isinstance(h, dict) and h.get("name")]
    return [card["name"]] + ([back] if back else []) + halves


_BY_NAME = {}  # content folder -> {folded name of either face: the card's names}, read once a process
_MADE_OF = {}  # content folder -> {folded name of a meld card: the cards of its pair, sorted}, read with _BY_NAME


def _every_face(content):
    """Every card of `content` by either face's name, and the meld cards with the cards they are made of (`_MADE_OF`):
    read only for a name whose own file there is none of (a back face, a meld card, a name whose file is called
    otherwise), and then once."""
    if content not in _BY_NAME:
        by_name, made_of = {}, {}
        for dataset in sorted(os.listdir(content)) if os.path.isdir(content) else []:
            folder = os.path.join(content, dataset, "cards")
            for file in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
                if file.endswith(".json"):
                    card = _card(os.path.join(folder, file))
                    names = _faces(card)
                    for face in names:
                        by_name.setdefault(fold(face), names)
                    into = ((card or {}).get("meld") or {}).get("into") or {}
                    if into.get("name"):
                        made_of.setdefault(fold(into["name"]), set()).add(card["name"])
        _BY_NAME[content] = by_name
        _MADE_OF[content] = {name: sorted(parts) for name, parts in made_of.items()}
    return _BY_NAME[content]


def names_reaching(name, content):
    """Every name a decklist may give the card by, as the runner's `names_reaching` does: the card's own and its back
    face's (CR 711.1) or halves' (CR 709.4a), asked by any of them, from its file in `content` (the repository's content/ folder). A card
    content/ does not hold is its name alone."""
    return _own_file(name, content) or _every_face(content).get(fold(name), [name])


def _own_file(name, content):
    """The names of the card whose content file is named for `name` (its slug), when that card is it; else none."""
    slug = re.sub(r"-+", "-", re.sub(r"[^a-z0-9]+", "-", unicodedata.normalize("NFKD", name)
                                     .encode("ascii", "ignore").decode().lower().replace("'", ""))).strip("-")
    for dataset in sorted(os.listdir(content)) if os.path.isdir(content) else []:
        names = _faces(_card(os.path.join(content, dataset, "cards", slug + ".json")))
        if names and fold(names[0]) == fold(name):
            return names
    return []


def made_of(name, content):
    """The cards a card only ever comes of, as the runner's `made_of` says: for a meld card's combined back face (CR
    713.1a), the two cards of its pair, sorted, which each name it as the card they meld into in `content`. None for any
    other card, which a line deals by its own name. A card with a file of its own is no meld card, and reads nothing
    more."""
    if _own_file(name, content) or fold(name) in _every_face(content):
        return []
    return list(_MADE_OF[content].get(fold(name), []))


def scenarios_using(name, scripts, content):
    """The scenario files of `scripts` that use the card - deal it, or every card it is made of (`made_of`) - sorted. One
    `git grep` names the few files whose text holds one of those names (`-z`: a file name that is not ASCII comes back as
    it is, never quoted as `core.quotepath` writes it on a line); with no git to ask, every file is read for them."""
    parts = [names_reaching(part, content) for part in made_of(name, content)]
    names = names_reaching(name, content) + [n for part in parts for n in part]

    def read(file):
        with open(os.path.join(scripts, file), encoding="utf-8-sig") as f:
            return f.read()

    grep = ["git", "grep", "-l", "-z", "-i", "-F", "--untracked"] + [x for n in names for x in ("-e", n)] + ["--", "*.cantrip"]
    try:
        found = subprocess.run(grep, cwd=scripts, capture_output=True, text=True, encoding="utf-8", errors="replace")
    except OSError:  # no git on the PATH
        found = None
    if found and (found.returncode == 0 or (found.returncode == 1 and not found.stderr)):
        files = [f for f in found.stdout.split("\0") if f]
    else:
        folded = [fold(n) for n in names]
        files = [f for f in os.listdir(scripts) if f.endswith(".cantrip") and any(n in fold(read(f)) for n in folded)]
    own = {fold(n) for n in names_reaching(name, content)}
    parts = [{fold(n) for n in part} for part in parts]

    def uses(dealt):
        return bool(own & dealt) or (bool(parts) and all(part & dealt for part in parts))
    return sorted(os.path.normpath(os.path.join(scripts, f)) for f in files
                  if uses({fold(card) for card in scenario_cards(read(f))}))
