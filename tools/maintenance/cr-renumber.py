"""Moves the citations of the Comprehensive Rules (`CR 702.21a`) to the numbers of a new edition.

    python tools/maintenance/cr-renumber.py map OLD.txt NEW.txt
        starts the map of an update, cr-renumber-<date of NEW>.json beside this script. "moved" is each old rule with a new
        number and the same text; "read" is each old rule this can't place, with the new rules most like it. A person goes
        through "read": a rule that is now one other rule (or is still its own) is put in "moved"; one whose content is now
        in several rules, or in none, stays in "read" with the rules to choose from and what to choose by.
    python tools/maintenance/cr-renumber.py apply NEW.txt
        the update itself, on main: puts NEW.txt in docs/rules in place of the old rules and changes every citation in the
        repository. Refused when docs/rules holds another edition than the map starts from, so it can't be run twice.
    python tools/maintenance/cr-renumber.py branch --added-since origin/main
        a branch written under the old rules, after it was rebased onto (or merged) a main that has the new ones: changes the
        citations on the lines the branch adds over it, and commits that. Other lines have the new numbers already; so has a
        number that a line the branch changed had before, and a line it only moved, and those are left. Refused when the
        branch already has such a commit, when the rules are not the new ones, or when something is not committed.

712 can be 713 and 713 be 714, so a citation is changed once, by where its line comes from, never by what it says.

Only citations are changed. After "CR" or "rule": a number and the list it starts ("CR 400.7, 730.3c-d", "rule 702.140a and
730.2"), over a wrapped comment too. In a comment, a scenario's description or a document, also a rule number with its point
on its own ("puts the spell on the stack (724.1c)"), unless it is a measure ("715.2 us").

A citation of a rule in "read" is left as it is and listed with the rules it may be now, for a person to place; so is a range
whose rules are no longer next to each other. `apply` also lists what is quoted from the old rules and is not in the new.
"""

import bisect
import difflib
import glob
import json
import os
import re
import subprocess
import sys

import cr

HERE = os.path.dirname(os.path.abspath(__file__))
RULES = "docs/rules"
NAME = "MagicCompRules {}.txt"
TRAILER = "CR-Renumber: "
# The rules themselves, Scryfall's cards, and this tool, whose maps and examples are numbers of one edition.
SKIP = (RULES + "/", "content/", "tools/maintenance/cr-renumber", "tools/maintenance/test_cr_renumber")

# "-d" after 730.3c, "-5" after 732.4, "-718.3" after 718.1: the end of a range.
RANGE = r"(?:[-–](?:\d{3}\.\d{1,3}[a-z]{0,2}|\d{1,3}[a-z]{0,2}|[a-z]{1,2})(?![\w.]*\w))?"
TOKEN = re.compile(r"(?<![\w.])(?P<first>\d{3}(?:\.\d{1,3}[a-z]{0,2})?)(?!\w|\.\w)(?P<range>" + RANGE + ")")
LEAD = re.compile(r"\b(?:CR|[Rr]ules?)\b")
# What stands between "CR" and its number, and between the numbers of a list: a line end and the next line's comment mark too.
BETWEEN = re.compile(r"(?:[\s,;/&#*!>|()]|\band\b|\bor\b|\bto\b|\bCR\b)*")
COMMENT = re.compile(r"//|#|^\s*\*")
MEASURE = re.compile(r"\s*(?:[unµm]?s|[KMG]B|px|x|k|%|points?|games?|bytes)\b|%")


def git(*args):
    done = subprocess.run(["git", *args], cwd=cr.ROOT, capture_output=True)
    if done.returncode:
        sys.exit(done.stderr.decode("utf-8", "replace").strip())
    return done.stdout.decode("utf-8", "replace")


def edition(path):
    """The date in a rules file's name, "20261106", whatever else the name says."""
    found = re.search(r"\d{8}", os.path.basename(path))
    return found.group(0) if found else sys.exit(f"{path}: no date (YYYYMMDD) in the name of the rules file")


def current():
    """The one rules file in docs/rules."""
    files = glob.glob(os.path.join(cr.ROOT, RULES, NAME.format("*")))
    return files[0] if len(files) == 1 else sys.exit(f"{RULES} should hold one {NAME.format('<date>')}, not {len(files)}")


def words(text):
    """A rule's text with its own number, the numbers it refers to and the kind of its quotation marks left out."""
    text = re.sub(r"^\d{3}(?:\.\d+[a-z]{0,2})?\.? ", "", text)
    text = re.sub(r"\d{3}(?:\.\d+[a-z]{0,2})?", "N", text)
    return re.sub(r"\s+", " ", text.replace("’", "'").replace("“", '"').replace("”", '"')).strip()


def order(number):
    """A rule number as three numbers, to sort and to measure by: 704.5z is (704, 5, 26), just before 704.5aa."""
    section, rule, letters = re.fullmatch(r"(\d{3})(?:\.(\d+)([a-z]*))?", number).groups()
    letter = 0
    for one in letters or "":
        letter = letter * 26 + ord(one) - ord("a") + 1
    return int(section), int(rule or 0), letter


def start_map(old_path, new_path):
    (old_lines, old), (new_lines, new) = cr.read(old_path), cr.read(new_path)
    old = {n: words(old_lines[i]) for n, i in old.items()}
    new = {n: words(new_lines[i]) for n, i in new.items()}
    by_text = {}
    for number, text in new.items():
        by_text.setdefault(text, []).append(number)
    same, taken = {}, set()
    for number, text in old.items():  # A text two rules have: its own number if that still says it, else the first left.
        free = [n for n in by_text.get(text, []) if n not in taken]
        if free:
            same[number] = number if number in free else free[0]
            taken.add(same[number])
    left = [n for n in new if n not in taken]
    read = {}
    for number, text in old.items():
        if number in same:
            continue
        alike = sorted(((difflib.SequenceMatcher(None, text, new[n], autojunk=False).ratio(), n) for n in left), reverse=True)[:3]
        # Reworded where it stands.
        if alike and alike[0][1] == number and alike[0][0] > 0.75:
            continue
        read[number] = {"now": [n for ratio, n in alike if ratio > 0.4], "by": ""}
    moved = {a: b for a, b in same.items() if a != b}
    path = os.path.join(HERE, f"cr-renumber-{edition(new_path)}.json")
    write(path, json.dumps({"from": edition(old_path), "to": edition(new_path), "moved": moved, "read": read}, indent=1) + "\n")
    print(f"{path}: {len(moved)} moved, {len(read)} to read")


class Map:
    def __init__(self, key, date):
        for path in glob.glob(os.path.join(HERE, "cr-renumber-*.json")):
            with open(path, encoding="utf-8") as file:
                found = json.load(file)
            if found[key] == date:
                self.old, self.new, self.moved, self.read = found["from"], found["to"], found["moved"], found["read"]
                return
        sys.exit(f"no cr-renumber-*.json beside this script goes {key} the rules of {date}: `map OLD.txt NEW.txt` starts one")

    def range(self, first, end):
        """The new `first` and `end` (which is "", or "-" and the range's last rule), or None when a person has to say."""
        if not end:
            return None if first in self.read else (self.moved.get(first, first), "")
        dash, last = end[0], end[1:]
        section, rule = re.fullmatch(r"(\d{3})(?:\.(\d+)[a-z]*)?", first).groups()
        written = f"{section}.{rule}" if last.isalpha() else "" if "." in last else section + "."  # what `last` leaves out
        last = written + last
        new_first, new_last = self.moved.get(first, first), self.moved.get(last, last)
        shifts = [[y - x for x, y in zip(order(old), order(new))] for old, new in ((first, new_first), (last, new_last))]
        if any(order(first) <= order(n) <= order(last) for n in self.read) or shifts[0] != shifts[1]:
            return None
        same = order(new_first)
        written = "" if not written else f"{same[0]}.{same[1]}" if end[1:].isalpha() else f"{same[0]}."
        return new_first, dash + new_last[len(written):]


def citations(path, text):
    """Every citation of a rule in a file, as the matches of TOKEN."""
    cited = {}

    def follow(token, listed):
        # A section ("CR 715") further down a list could be any number, so something that ends a citation must follow it.
        while token and not (listed and "." not in token["first"] and not re.match(r"[),;:]|\.\s", text[token.end():])):
            cited[token.start()] = token
            listed = True
            token = TOKEN.match(text, BETWEEN.match(text, token.end()).end())

    for lead in LEAD.finditer(text):
        follow(TOKEN.match(text, BETWEEN.match(text, lead.end()).end()), False)
    prose = path.endswith(".md")
    for token in TOKEN.finditer(text):
        if token.start() in cited or "." not in token["first"]:
            continue
        line = text.rfind("\n", 0, token.start()) + 1
        if not prose and not COMMENT.search(text, line, token.start()):
            continue
        if not token["first"][-1].isalpha() and (MEASURE.match(text, token.end()) or re.search(r"[$~=<>+*\u2212-]\s?$", text[line:token.start()])):
            continue
        follow(token, True)
    return [cited[at] for at in sorted(cited)]


def renumber(path, rules, lines=None):
    """Changes the citations of one file, only those on `lines` ({line: the citations it already had}) when given. How many
    changed, and (line, citation, the rules it may be now, what to choose by, the line's text) of each left to read."""
    try:
        with open(os.path.join(cr.ROOT, path), encoding="utf-8", newline="") as file:
            text = file.read()
    except (UnicodeDecodeError, FileNotFoundError, IsADirectoryError):
        return 0, []
    starts = [0] + [m.end() for m in re.finditer("\n", text)]
    out, at, changed, read = [], 0, 0, []
    for token in citations(path, text):
        n = bisect.bisect_right(starts, token.start())
        if lines is not None and (n not in lines or token.group(0) in lines[n]):
            continue
        new = rules.range(token["first"], token["range"])
        if new is None:
            now = rules.read.get(token.group(0), {"now": ["no one range of rules"], "by": ""})
            read.append((n, token.group(0), now["now"], now["by"], text[starts[n - 1]:].split("\n", 1)[0].strip()))
        elif "".join(new) != token.group(0):
            out += [text[at:token.start()], *new]
            at = token.end()
            changed += 1
    if changed:
        write(os.path.join(cr.ROOT, path), "".join(out) + text[at:])
    return changed, read


def write(path, text):
    with open(path, "w", encoding="utf-8", newline="") as file:
        file.write(text)


def report(done):
    total = sum(changed for _, changed, _ in done)
    print(f"{total} citations changed in {sum(1 for _, changed, _ in done if changed)} files")
    read = [(path, *one) for path, _, left in done for one in left]
    if read:
        print(f"\n{len(read)} to place by reading:")
    for path, n, old, now, by, line in read:
        print(f"{path}:{n}: {old} is now {' or '.join(now) or 'in no rule'}{f' ({by})' if by else ''}\n    {line[:200]}")


def tracked():
    return [f for f in git("-c", "core.quotepath=off", "ls-files", "-z").split("\0") if f and not f.startswith(SKIP)]


def quoted_from_old(old_path, new_path):
    """What files quote from the old rules, five words or more, that the new rules no longer say."""
    def plain(text):
        return re.sub(r"[^a-z0-9/+]+", " ", re.sub(r"[’']", "", text.lower())).strip()

    was, now = (" " + plain(words("\n".join(cr.read(p)[0]))) + " " for p in (old_path, new_path))
    for path in tracked():
        try:
            text = open(os.path.join(cr.ROOT, path), encoding="utf-8").read()
        except (UnicodeDecodeError, FileNotFoundError, IsADirectoryError):
            continue
        if "CR " not in text:
            continue
        for m in re.finditer(r"[\"“]([^\"“”]{20,600})[\"”]", text):
            said = plain(re.sub(r"\n\s*(?://[/!]?|#)?", " ", m.group(1)))
            if said.count(" ") >= 4 and f" {said} " in was and f" {said} " not in now:
                yield path, text.count("\n", 0, m.start()) + 1, " ".join(m.group(1).split())


def apply(new_path):
    was = current()
    rules = Map("from", edition(was))
    if edition(new_path) != rules.new:
        sys.exit(f"{new_path} is the edition of {edition(new_path)}; the map goes to that of {rules.new}")
    quotes = list(quoted_from_old(was, new_path))
    done = [(path, *renumber(path, rules)) for path in tracked()]
    text = open(new_path, "rb").read()
    git("mv", os.path.relpath(was, cr.ROOT), f"{RULES}/{NAME.format(rules.new)}")
    with open(os.path.join(cr.ROOT, RULES, NAME.format(rules.new)), "wb") as file:
        file.write(text)
    report(done)
    if quotes:
        print(f"\n{len(quotes)} quotations the new rules don't say:")
    for path, n, said in quotes:
        print(f"{path}:{n}: {said[:300]}")


def added(base):
    """{file: {line: the citations the lines it stands for had}} of the lines HEAD adds over where it left `base`."""
    patch = git("-c", "core.quotepath=off", "diff", "-U0", "--no-color", "--no-ext-diff", "--no-prefix", "-M", base + "...HEAD").splitlines()
    gone = {line[1:].strip() for line in patch if line.startswith("-")}
    out, path, n, had = {}, None, 0, set()
    header = True
    for line in patch:
        if line.startswith("diff --git "):
            header = True
        elif header and line.startswith("+++ "):
            path = line[4:].rstrip("\t")
        elif line.startswith("@@"):
            header, had = False, set()
            n = int(re.match(r"@@ -\S+ \+(\d+)", line).group(1))
        elif not header and line.startswith("-"):
            had |= {m.group(0) for m in TOKEN.finditer(line)}
        elif not header and line.startswith("+"):
            if line[1:].strip() not in gone and not path.startswith(SKIP):
                out.setdefault(path, {})[n] = had
            n += 1
    return out


def branch(base):
    rules = Map("to", edition(current()))
    if git("status", "--porcelain").strip():
        sys.exit("commit what is changed first: only committed lines are read")
    if any(line.strip() == TRAILER + rules.new for line in git("log", "--format=%B", base + "..HEAD").splitlines()):
        sys.exit(f"this branch has the citations of {rules.new} already (a commit with '{TRAILER}{rules.new}')")
    done = [(path, *renumber(path, rules, lines)) for path, lines in added(base).items()]
    paths = [path for path, changed, _ in done if changed]
    if paths:
        git("add", "--", *paths)
        day = f"{rules.new[:4]}-{rules.new[4:6]}-{rules.new[6:]}"
        git("commit", "-q", "-m", f"Rules: what this branch cites, by the numbers of the Comprehensive Rules of {day}", "-m", TRAILER + rules.new)
    report(done)


def main():
    sys.stdout.reconfigure(encoding="utf-8")
    args = sys.argv[1:]
    if len(args) == 3 and args[0] == "map":
        start_map(*args[1:])
    elif len(args) == 2 and args[0] == "apply":
        apply(args[1])
    elif len(args) == 3 and args[:2] == ["branch", "--added-since"]:
        branch(args[2])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
