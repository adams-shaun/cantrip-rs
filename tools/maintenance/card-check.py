"""A card's checklist: what has been checked, on which files, and what an edit since has made stale.

    python tools/maintenance/card-check.py status "Card Name"
    python tools/maintenance/card-check.py run "Card Name" scenarios lint citations dupes coverage mutate   (or: all)
    python tools/maintenance/card-check.py break "Card Name" --in <file> --old "<text>" --new "<text>" --what "<the decision broken>"
    python tools/maintenance/card-check.py note "Card Name" "<what was checked by reading, and the answer>"
    python tools/maintenance/card-check.py settle "Card Name" --mutant "<words of a survivor>" --why "<why it means the same>" --by reviewer

The ledger is `.git/cantrip-card-checks/<card>.json` - local, shared by every worktree, never committed - so it outlives
the agent that wrote it: the author fills it, the reviewer starts from it, the coordinator reads it at landing. Nothing
in it is a claim: `run` runs the tool and records its result, `break` makes the edit itself, runs the card's scenarios,
records which went red (or that the break SURVIVED) and restores the file.

A break's restore is certain or loud. The file's text from before the break is kept in the ledger folder
(`.git/cantrip-card-checks/unrestored/`) before the break is written; the restore is retried and read back; and if the
file still cannot be put back the call stops with RESTORE FAILED, the file and the kept text named, records nothing and
exits 4. A run killed between break and restore leaves that record, and the next call in the worktree - any command -
restores the file from it, or refuses to go on (exit 4) while it cannot; `restore` does only that, and
`restore --keep <file>` drops the record of a file put right by hand. A file that changed while its break was played
is never written over: the break is void and the call stops the same way. A call that builds, plays, writes or hashes
the worktree's files (`run`, `break`, `breaks`, `rebreak`, `note`, `settle`) holds the worktree from start to end - an
OS lock, freed when the call ends however it ends - and another refuses beside it (exit 5), naming the way out: wait
for it, or end it if it hangs; the next call then puts back what it left.

Every entry is tied to the files it was made on - the card's implementation (its content JSON and card file), its
scenarios, and for results that play the game the engine's crates - by hash. Edit the implementation and every entry
goes DIRTY; edit a scenario and the ones that read scenarios do (lint and dupes stay clean). `status` shows each entry
as CLEAN, DIRTY (and what changed) or MISSING. A CLEAN entry is not done again by anyone; a DIRTY one is run again.

A mutant card-mutate made that SURVIVED and means the same as the code (an `end_sentence` left out between two events,
a token's base size the card always overwrites) is settled by name with the reason: `mutate` is CLEAN when a reviewer
has settled every survivor of the recorded run. A settlement is tied to the card's files and scenarios as a SURVIVED
break is - any change, and the mutant may be observable now - and to the survivor's whole text (file, line, mutation,
the line before and after), so a re-run on the same files keeps it and another survivor never inherits it. An author's
settlement (`--by author`) is a proposal: shown, not counted.
"""
import argparse
import collections
import contextlib
import datetime
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import time

sys.stdout.reconfigure(encoding="utf-8")
sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))


def git(*args, cwd=None):
    return subprocess.run(["git", *args], cwd=cwd or HERE, capture_output=True, text=True, encoding="utf-8",
                          errors="replace").stdout.strip()


ROOT = os.path.normpath(git("rev-parse", "--show-toplevel"))
COMMON = os.path.normpath(os.path.join(ROOT, git("rev-parse", "--git-common-dir", cwd=ROOT)))
ENGINE = ["crates/cantrip-state", "crates/cantrip-rules", "crates/cantrip-api", "crates/cantrip-mechanics",
          "crates/cantrip-script"]
# What each check reads. `impl` is the card's content JSON and card file, `scen` its scenarios, `engine` the crates.
DEPS = {
    "lint": ("impl",),
    "dupes": ("impl",),
    "citations": ("impl", "scen"),
    "scenarios": ("impl", "scen", "engine"),
    "coverage": ("impl", "scen", "engine"),
    "mutate": ("impl", "scen"),
    "layers": ("impl", "engine"),
}
BREAK_DEPS = ("impl", "scen")
ORDER = ["scenarios", "lint", "citations", "dupes", "coverage", "mutate", "layers"]


def stem(name):
    return re.sub(r"[^a-z0-9]+", "_", name.replace("'", "").lower()).strip("_")


def impl_files(name):
    files = []
    rs = os.path.join(ROOT, "crates", "cantrip-cards", "src", "cards", stem(name) + ".rs")
    if os.path.exists(rs):
        files.append(rs)
    content = os.path.join(ROOT, "content")
    slug = stem(name).replace("_", "-") + ".json"
    for dataset in sorted(os.listdir(content)) if os.path.isdir(content) else []:
        path = os.path.join(content, dataset, "cards", slug)
        if os.path.exists(path):
            files.append(path)
    return files


_FILES, _ENGINE = {}, []  # found once a call: on a busy machine each lookup is seconds, and a batch asks it per break


def scenario_files(name):
    """The scenario files that use the card, as `corpus --card` selects them. Which files they are is settled once a call; what is in them
    is read each time it is hashed."""
    if name not in _FILES:
        _FILES[name] = find_scenario_files(name)
    return [f for f in _FILES[name] if os.path.exists(f)]


def find_scenario_files(name):
    """The scenarios `corpus --card` runs, by the runner's rule (card_scenarios.py)."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("card_scenarios", os.path.join(HERE, "card_scenarios.py"))
    card_scenarios = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(card_scenarios)
    return card_scenarios.scenarios_using(name, os.path.join(ROOT, "scenarios"), os.path.join(ROOT, "content"))


def digest(parts):
    h = hashlib.sha256()
    for part in parts:
        h.update(part if isinstance(part, bytes) else part.encode("utf-8"))
        h.update(b"\0")
    return h.hexdigest()[:16]


def inputs(name):
    def of(files):
        return digest(x for f in files for x in (os.path.relpath(f, ROOT).replace("\\", "/"), open(f, "rb").read()))
    return {"impl": of(impl_files(name)), "scen": of(scenario_files(name)), "engine": engine_trees()}


def engine_trees():
    """The engine's hash, worked out once a call (see `engine_trees_now`): a break made in a shared file while the
    call runs is put back before anything else reads it."""
    if not _ENGINE:
        _ENGINE.append(engine_trees_now())
    return _ENGINE[0]


def engine_trees_now():
    """The engine crates as they are on disk, committed or not: their tree ids from a throwaway index holding the
    working files. Committing an edit therefore changes nothing here - only the files' contents do."""
    index = os.path.join(COMMON, f"cantrip-card-check-index-{os.getpid()}")
    env = dict(os.environ, GIT_INDEX_FILE=index)
    def run(*args):
        return subprocess.run(["git", *args], cwd=ROOT, env=env, capture_output=True, text=True, encoding="utf-8",
                              errors="replace").stdout.strip()
    try:
        shutil.copyfile(os.path.join(ROOT, git("rev-parse", "--git-path", "index", cwd=ROOT)), index)
        run("add", "-A", "--", *ENGINE)
        tree = run("write-tree")
        return digest([git("rev-parse", *[f"{tree}:{p}" for p in ENGINE], cwd=ROOT)])
    finally:
        if os.path.exists(index):
            os.remove(index)


def ledger_path(name):
    return os.path.join(COMMON, "cantrip-card-checks", stem(name) + ".json")


def load(name):
    """The card's ledger as it is on disk. A reader outside the lock (`status`, `wait` polling) can meet the moment a
    writer moves the new ledger over it, which Windows refuses an open in: that is waited out."""
    deadline = time.time() + 5
    while True:
        try:
            with open(ledger_path(name), encoding="utf-8") as f:
                return json.load(f)
        except FileNotFoundError:
            return {"card": name, "checks": {}, "breaks": [], "notes": []}
        except PermissionError:
            if time.time() > deadline:
                raise
            time.sleep(0.02)


def save(name, ledger):
    """Only inside `changing`, which holds the ledger's lock; the scratch copy is this writer's own all the same."""
    os.makedirs(os.path.dirname(ledger_path(name)), exist_ok=True)
    tmp = unique_tmp(ledger_path(name))
    with open(tmp, "w", encoding="utf-8", newline="\n") as f:
        json.dump(ledger, f, indent=1)
    replace_retrying(tmp, ledger_path(name))


CALL = {}  # what this process was called for (`main` fills it in), for a ledger lock's holder details
LEDGER_WAIT = 60  # seconds a call waits for a card's ledger before it stops and names the call holding it


@contextlib.contextmanager
def changing(name):
    """The card's ledger, read and written back under its lock (`<ledger>.lock`, an OS lock - `try_lock` - freed when
    its process ends, however it ends): a change another call makes between this one's read and its write - a `note`
    written while a batch of breaks runs - is never lost. Every change to a ledger goes through here, and nothing holds
    the lock longer than a read and a write; a call that cannot have it in a minute stops and names the call that has
    it (`mark_lock`)."""
    lock = ledger_path(name) + ".lock"
    deadline = time.time() + LEDGER_WAIT
    fd = try_lock(lock)
    while fd is None:
        if time.time() > deadline:
            raise SystemExit(f"the ledger of {name} has been locked for a minute by another call - {lock_mark(lock)} "
                             f"({lock}): run this again; if it keeps happening, that call is hung - end it")
        time.sleep(0.02)
        fd = try_lock(lock)
    try:
        mark_lock(fd)
        ledger = load(name)
        yield ledger
        save(name, ledger)
    finally:
        unlock(fd)


def mark_lock(fd):
    """Writes who holds a ledger lock into the lock file itself, past the byte the lock covers: one small write on a
    file already open - a ledger is changed often - and the details a call waiting a minute names (`lock_mark`). A
    failed write costs only that naming."""
    mark = json.dumps({"pid": os.getpid(), "command": CALL.get("command"), "at": now()}).encode("utf-8")
    try:
        os.lseek(fd, 1, os.SEEK_SET)
        os.write(fd, mark)
        os.ftruncate(fd, 1 + len(mark))
    except OSError:
        pass


def lock_mark(lock):
    """The call holding a ledger lock, as `mark_lock` wrote it: read past the locked byte, which Windows refuses a
    read of while the lock is held."""
    try:
        with open(lock, "rb") as f:
            f.seek(1)
            mark = json.loads(f.read().decode("utf-8"))
    except (OSError, ValueError):
        return "it names none"
    command = f"`card-check.py {mark['command']}`" if mark.get("command") else "a card-check call"
    return (f"{command} (pid {mark.get('pid', '?')}, since {mark.get('at', '?')}; to end it, `taskkill /F /PID "
            f"{mark.get('pid', '?')}` or `kill -9 {mark.get('pid', '?')}`)")


def now():
    return datetime.datetime.now().isoformat(timespec="seconds")


def stale(entry, current, deps):
    """The names of the inputs an entry was made on that have changed since."""
    return [d for d in deps if entry["inputs"].get(d) != current[d]]


def scenario_digest(name, raw=False):
    """The hash of what one scenario plays, by its name, or None when it is gone: its lines without the blank ones and
    the comments, so a citation corrected in a comment after the breaks were made leaves every break it caught clean
    (thirteen were replayed for one such fix). The comments that change how it is run - `# Browser`, `# Known bug` -
    count. `raw` is the hash of the whole file, which older ledgers hold."""
    path = os.path.join(ROOT, "scenarios", name + ".cantrip")
    if not os.path.exists(path):
        return None
    data = open(path, "rb").read()
    if raw:
        return digest([data])
    kept = []
    for line in data.decode("utf-8", "replace").splitlines():
        text = line.strip()
        if not text or (text.startswith("#") and not text.startswith(("# Browser", "# Known bug"))):
            continue
        kept.append(text)
    return digest([chr(10).join(kept).encode("utf-8")])


def file_digest(rel):
    """The hash of one file of the tree by its path from the top, or None when it is gone."""
    path = os.path.join(ROOT, rel)
    return digest([open(path, "rb").read()]) if os.path.exists(path) else None


def break_stale(entry, current):
    """What changed under a recorded break. A break a scenario caught stays caught while the card's files and that
    scenario are as they were: a scenario added or edited elsewhere cannot un-catch it, so it does not make the break
    DIRTY (a reviewer who adds one scenario no longer replays every break). A break that SURVIVED is stale as soon as
    any scenario changes - the new one may be what catches it - and so is an entry made before this was recorded."""
    if entry["inputs"].get("impl") != current["impl"]:
        return ["impl"]
    # A break made in a shared file (a mechanic the card leaves a decision to) is about that file as it was: once
    # the file changes, the text broken may be gone or mean something else, whatever the card's own files say.
    if entry.get("target") and file_digest(entry["file"]) != entry["target"]:
        return ["impl"]
    caught = entry.get("caught")
    if entry.get("result") == "caught" and caught:
        return [] if any(h in (scenario_digest(n), scenario_digest(n, raw=True)) for n, h in caught.items()) else ["scen"]
    return stale(entry, current, ("scen",))


WORDS = {"impl": "the card's file or JSON changed", "scen": "its scenarios changed", "engine": "the engine changed"}


def run_tool(command):
    done = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace",
                          env={**os.environ, "CANTRIP_VERIFY": "1"})
    return done.returncode, (done.stdout or "") + (done.stderr or "")


def play(name):
    """The card's own scenarios: (passes, fails, the failing names, the summary line), or None when it did not build."""
    code, out = run_tool(["cargo", "run", "--profile", "cards", "-q", "-p", "cantrip-script", "--bin", "corpus", "--",
                          "--card", name, "--brief"])
    summary = re.search(r"(\d+) pass, (\d+) fail[^\n]*", out)
    if not summary:
        return None, out
    red = sorted({r.rstrip(":") for r in re.findall(r"^\s*FAIL\s+(\S+)", out, re.M)})
    return (int(summary.group(1)), int(summary.group(2)), red, summary.group(0)), out


def play_few(name):
    """The card's own scenarios on a build of only the cards they play - card-mutate's fast build (its `mutate`
    profile and CANTRIP_CARDS_ONLY): a break rebuilds a handful of cards, not the whole card crate, so it is seconds
    where the full build is most of a minute. Falls back to the full build when the few-card build lacks a card."""
    import importlib.util
    spec = importlib.util.spec_from_file_location("card_mutate", os.path.join(HERE, "card-mutate.py"))
    mutate = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mutate)
    mutate.name_few_cards(name)
    verdict, out = mutate.run_scenarios(name, few=True)
    if verdict in ("cards missing", "no scenarios"):
        return play(name)
    summary = re.search(r"(\d+) pass, (\d+) fail[^\n]*", out)
    if verdict == "caught" and "(did-not-finish)" in out:  # the broken card loops: that is the break caught
        return (0, 1, ["(did-not-finish)"], f"the scenarios did not finish in {mutate.RUN_LIMIT} s: the card loops"), out
    if verdict == "no build" or not summary:
        return None, out
    red = sorted({r.rstrip(":") for r in re.findall(r"^\s*FAIL\s+(\S+)", out, re.M)})
    return (int(summary.group(1)), int(summary.group(2)), red, summary.group(0)), out


def has_code(name):
    """Whether the card's file has any function body: a file of declarations alone (a land of a cycle, a Signet) has no
    line for coverage to measure and nothing card-mutate can change, and each costs minutes to find that out."""
    return any(re.search(r"^\s*(?:pub\s+)?fn\s", open(f, encoding="utf-8").read(), re.M)
               for f in impl_files(name) if f.endswith(".rs"))


def has_statics(name):
    """Whether the card's file declares a static ability: the layer contract check is owed by a card that adds or
    grants one (SKILL.md, the loop's step 5), and says nothing about any other card."""
    return any(re.search(r"\bstatics\s*:", open(f, encoding="utf-8").read())
               for f in impl_files(name) if f.endswith(".rs"))


def run_check(name, check):
    if check == "layers":
        if not has_statics(name):
            return True, "not run: the card's file declares no static ability"
        code, out = run_tool(["cargo", "test", "--profile", "checked", "-p", "cantrip-script", "--test",
                              "layer_pass_cases"])
        tally = re.search(r"test result: [^\n]*", out)
        return code == 0, tally.group(0) if tally else out.strip()[-1500:]
    if check in ("coverage", "mutate") and not has_code(name):
        return True, ("not run: the card's file is declarations alone - no line to measure and nothing to mutate; "
                      "every decision it makes is a break made with `break`")
    if check == "scenarios":
        result, out = play(name)
        if result is None:
            return False, "did not build:\n" + out[-1500:]
        passed, failed, red, line = result
        if failed:  # the runner's own report of why, so nobody runs the scenarios a second time to read it
            print(out[-6000:], flush=True)
        return failed == 0 and passed > 0, line + ("".join(f"\n  FAIL {r}" for r in red))
    if check == "lint":
        code, out = run_tool([sys.executable, os.path.join(HERE, "card-lint.py"), name])
        return code == 0, out.strip()[-1500:]
    if check == "dupes":
        code, out = run_tool([sys.executable, os.path.join(HERE, "card-dupes.py"), name])
        return code == 0, out.strip()[-1500:]
    if check == "citations":
        files = [f for f in impl_files(name) if f.endswith(".rs")] + scenario_files(name)
        code, out = run_tool([sys.executable, os.path.join(HERE, "cr.py"), "check", *files])
        said = out.strip()[-1500:] or "every cited rule exists"
        if code == 0:
            # A rule that exists is not a rule that says what the comment claims: three reviews in one night fixed a
            # real rule cited for the wrong thing, each passed by this check.
            said += " (that is all this checks: read each beside its rule with `cr.py check --show <files>`)"
        return code == 0, said
    if check == "coverage":
        code, out = run_tool([sys.executable, os.path.join(HERE, "card-coverage.py"), name])
        return code == 0, "\n".join(out.strip().splitlines()[-4:])
    if check == "mutate":
        code, out = run_tool([sys.executable, os.path.join(HERE, "card-mutate.py"), name])
        # A card-mutate killed with a mutant in the file (its own child killed, say) is put back now, not at the next
        # call: its record names a process that has ended. One that cannot be put back fails the check, said.
        if check_held("restore"):
            return False, "card-mutate left a mutant in the file that could not be put back: see above\n" + out[-1500:]
        tally = re.search(r"(\d+) caught, (\d+) survived[^\n]*", out)
        survivors = "\n".join(l for l in out.splitlines() if l.startswith("SURVIVED") or l.startswith("    "))
        if not tally:
            return code == 0, "\n".join(out.strip().splitlines()[-3:])
        # Each mutant it made is listed, so nobody makes the same break again by hand.
        made = "\n".join(l for l in out.splitlines() if re.match(r"\[\d+/\d+\] ", l))
        return int(tally.group(2)) == 0, "\n".join(x for x in (tally.group(0), made, survivors) if x)
    raise SystemExit(f"no check named {check}: {', '.join(ORDER)}")


SETTLE_DEPS = ("impl", "scen")


def survivors(summary):
    """The survivors of a recorded card-mutate run, from its summary: each `SURVIVED file:line: what` with its `was:` and
    `now:` lines. The whole text is the survivor's identity: the same mutation of the same line of the same text."""
    found = []
    for line in (summary or "").splitlines():
        if line.startswith("SURVIVED "):
            found.append([line[len("SURVIVED "):].strip()])
        elif found and line.startswith("    "):
            found[-1].append(line.strip())
    return ["\n".join(s) for s in found]


def unsettled(ledger, entry, current):
    """The survivors of a recorded mutate run that no reviewer has settled on these files, or None when the summary
    does not list as many survivors as its tally counts (nothing is then taken as settled)."""
    found = survivors(entry["summary"])
    tally = re.search(r"\d+ caught, (\d+) survived", entry["summary"] or "")
    if not tally or int(tally.group(1)) != len(found):
        return None
    return [m for m in found if not any(s["mutant"] == m and s["by"] == "reviewer" and not stale(s, current, SETTLE_DEPS)
                                        for s in ledger.get("settled", []))]


def passed(ledger, check, entry, current):
    """Whether a check's result is a pass: the tool said so, or it is a mutate run every survivor of which is settled."""
    return entry["ok"] or (check == "mutate" and unsettled(ledger, entry, current) == [])


def one_line(mutant):
    return mutant.replace("\n", " | ")


def cmd_run(args):
    checks = ORDER if args.checks == ["all"] else args.checks
    failed = False
    for check in checks:
        if check not in DEPS:
            raise SystemExit(f"no check named {check}: {', '.join(ORDER)}")
        current = inputs(args.card)
        ledger = load(args.card)
        entry = ledger["checks"].get(check)
        if entry and passed(ledger, check, entry, current) and not stale(entry, current, DEPS[check]) and not args.again:
            print(f"{check}: CLEAN since {entry['at']} - not run again ({entry['summary'].splitlines()[0]})", flush=True)
            continue
        ok, summary = run_check(args.card, check)
        # Hashed before the run: an edit made while it ran leaves the entry DIRTY, as it should be.
        with changing(args.card) as ledger:
            ledger["checks"][check] = entry = {"ok": ok, "summary": summary, "at": now(), "inputs": current}
        settled = not ok and passed(ledger, check, entry, current)
        failed |= not (ok or settled)
        verdict = "ok" if ok else f"ok - every survivor settled" if settled else "NOT OK"
        print(f"{check}: {verdict}\n" + "\n".join("  " + l for l in summary.splitlines()), flush=True)
    return 1 if failed else 0


def cmd_break(args):
    path = os.path.normpath(os.path.join(os.getcwd(), args.file))
    if os.path.commonpath([path, ROOT]) != ROOT:
        raise SystemExit(f"{path} is not in {ROOT}")
    original = open(path, "rb").read()
    text = original.decode("utf-8")
    for which in ("old", "new"):  # text with quotes in it comes from a file: a shell mangles it on the command line
        from_file = getattr(args, which + "_file")
        if from_file:
            setattr(args, which, open(from_file, encoding="utf-8").read().rstrip("\r\n"))
        if getattr(args, which) is None:
            raise SystemExit(f"give --{which} or --{which}-file")
    if text.count(args.old) != 1:
        raise SystemExit(f"--old must be in {args.file} exactly once; it is there {text.count(args.old)} times")
    return make_break(args.card, path, args.old, args.new, args.what)


def cmd_breaks(args):
    """Several breaks in one call, from a JSON file: a list of {"in": file, "old": text, "new": text, "what": text}
    (`in` relative to the repository's top). Each is one build and one run, a quarter of a minute; made one call
    apiece they cost an agent a turn each. Those already recorded as made on these files are passed over, so the
    same file can be run again. The call makes them all: on a busy machine one break alone can pass the three minutes
    at which the harness moves a command to the background, so the batch does not try to stay under it - it holds a
    marker from first break to last, and `wait "Card" breaks` waits on that, in the foreground, until it is done."""
    todo = json.load(open(args.file, encoding="utf-8"))
    marker = ledger_path(args.card) + ".breaking"
    os.makedirs(os.path.dirname(marker), exist_ok=True)
    try:
        return breaks_of(args, todo, marker)
    finally:
        if os.path.exists(marker):
            os.remove(marker)


def breaks_of(args, todo, marker):
    """Every break's text is looked for first, so one that is not in its file exactly once is NOT MADE at once - not
    after minutes of builds - and named again at the end, where an agent reads; the batch never ends "every break in
    the file is made" when one was not. Exit 3 when some are left to make, 1 when any was NOT MADE, else 2 when one
    SURVIVED, else 0. The verdict is the batch's own count of the breaks it did not make, never read back from the
    ledger, which other calls write too."""
    started, worst, left, todo_ok, missed = time.time(), 0, 0, [], []
    ledger, current = load(args.card), inputs(args.card)
    asked = {(os.path.relpath(os.path.normpath(os.path.join(ROOT, b["in"])), ROOT).replace("\\", "/"), b["old"], b["new"])
             for b in todo if isinstance(b.get("in"), str)}
    for i, b in enumerate(todo, 1):
        for key in ("in", "old", "new", "what"):
            if not isinstance(b.get(key), str):
                raise SystemExit(f"break {i} has no \"{key}\": each is {{\"in\", \"old\", \"new\", \"what\"}}")
        path = os.path.normpath(os.path.join(ROOT, b["in"]))
        if os.path.commonpath([path, ROOT]) != ROOT or not os.path.exists(path):
            raise SystemExit(f"break {i}: no file {b['in']} in {ROOT}")
        rel = os.path.relpath(path, ROOT).replace("\\", "/")
        if any((x["file"], x["old"], x["new"]) == (rel, b["old"], b["new"]) and not break_stale(x, current)
               for x in ledger["breaks"]):
            continue
        count = open(path, encoding="utf-8").read().count(b["old"])
        if count != 1:
            not_made(args.card, rel, b["old"], b["new"], b["what"],
                     f"\"old\" must be in {rel} exactly once; it is there {count} times", missed)
            continue
        todo_ok.append((b, path, rel))
    for b, path, rel in todo_ok:
        hold_marker(marker)  # held between breaks too, and its time renewed: `wait` reads a stale one as dead
        ledger, current = load(args.card), inputs(args.card)
        if any((x["file"], x["old"], x["new"]) == (rel, b["old"], b["new"]) and not break_stale(x, current)
               for x in ledger["breaks"]):
            continue
        if args.seconds and time.time() - started > args.seconds:
            left += 1
            continue
        worst = max(worst, make_break(args.card, path, b["old"], b["new"], b["what"], batch=True, missed=missed,
                                      asked=asked))
    if left:
        print(f"{left} more to make: run the same command again", flush=True)
    if missed:
        print(f"{len(missed)} of {len(todo)} breaks NOT MADE - fix each one's text in the breaks file and run the same "
              "command again (those made are passed over), or `drop` it:" +
              "".join(f"\n  NOT MADE: {n['what']} - {n['why']}" for n in missed), flush=True)
    elif not left:
        print("every break in the file is made", flush=True)
    return 3 if left else 1 if missed else worst


def not_made(card, rel, old, new, what, why, missed=None):
    """A break that could not be made: said, added to the call's own list (`missed`), and kept in the ledger (`status`
    shows it as NOT MADE) until a break of that text - or of that description in that file, its text put right - is
    made, or it is dropped."""
    print(f"NOT MADE: {what} - {why}", flush=True)
    entry = {"what": what, "file": rel, "old": old, "new": new, "why": why, "at": now()}
    if missed is not None:
        missed.append(entry)
    with changing(card) as ledger:
        ledger["not_made"] = [n for n in ledger.get("not_made", []) if (n["file"], n["old"], n["new"]) != (rel, old, new)]
        ledger["not_made"].append(entry)
    return 1


# A break is a shared file left wrong if its restore never happens, and a wrong shared file can be committed with a
# card. So the file's text from before the break is held in the ledger folder (`unrestored/`) before the break is
# written, with the process that made it; the restore is retried and read back; and the record goes only once the
# file holds its text again. A run killed between break and restore leaves the record, and the next card-check call
# in that worktree restores the file from it - or refuses to go on while it cannot (`restore` says what to do).
RESTORE_TRIES, RESTORE_WAIT = 8, 0.5  # seconds, waited longer each try: a transient lock (antivirus, a build reading it)


class RestoreFailed(Exception):
    """A broken file that could not be put back: the run stops at once, records nothing, and exits 4."""


def unrestored_dir():
    return os.path.join(COMMON, "cantrip-card-checks", "unrestored")


# A lock is an OS lock on the first byte of a file that is kept, never deleted: the OS frees it the moment its
# process ends, however it ends, so there is no stale lock to judge and nothing to remove - and no two processes can
# both take it (a lock file judged stale and deleted lets every call that judged it in at once).
def try_lock(path):
    """Takes the lock `path` names without waiting: its open descriptor, for `unlock`, or None while another process (or
    another descriptor of this one) holds it."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    fd = os.open(path, os.O_RDWR | os.O_CREAT)
    try:
        if os.name == "nt":
            import msvcrt
            os.lseek(fd, 0, os.SEEK_SET)
            msvcrt.locking(fd, msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        os.close(fd)
        return None
    return fd


def unlock(fd):
    try:
        if os.name == "nt":
            import msvcrt
            os.lseek(fd, 0, os.SEEK_SET)
            msvcrt.locking(fd, msvcrt.LK_UNLCK, 1)
        else:
            import fcntl
            fcntl.flock(fd, fcntl.LOCK_UN)
    finally:
        os.close(fd)


def replace_retrying(tmp, path, seconds=5):
    """Moves `tmp` over `path`, waiting out the moment a reader holding `path` open on Windows makes the move fail."""
    deadline = time.time() + seconds
    while True:
        try:
            os.replace(tmp, path)
            return
        except PermissionError:
            if time.time() > deadline:
                raise
            time.sleep(0.02)


def unique_tmp(path):
    """A scratch name beside `path` that no other writer - process or thread - shares."""
    import threading
    return f"{path}.{os.getpid()}-{threading.get_ident()}.tmp"


def clear_stale_tmps():
    """Removes the `unique_tmp` scratch files (a ledger, a hold's `.holder`) a writer killed between writing one and
    moving it into place left: those whose process no longer runs (`running`). A live writer's names its own running
    process and is never touched; one whose id a later process was given waits for that one to end."""
    folder = os.path.join(COMMON, "cantrip-card-checks")
    for where in (folder, os.path.join(folder, "running")):
        try:
            names = os.listdir(where)
        except OSError:
            continue
        for name in names:
            found = re.search(r"\.(\d+)-\d+\.tmp$", name)
            if found and int(found.group(1)) < 2 ** 31 and not running(int(found.group(1))):
                try:
                    os.remove(os.path.join(where, name))
                except OSError:
                    pass


def _put(path, data):
    """Writes the whole of `data` to `path`: into a file beside it moved over it, so the file is never half written;
    failing that (a reader that will not share the file's deletion), straight into it."""
    tmp = path + ".card-check-tmp"
    try:
        with open(tmp, "wb") as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        os.replace(tmp, path)
    except OSError:
        with open(path, "wb") as f:
            f.write(data)
    finally:
        if os.path.exists(tmp):
            try:
                os.remove(tmp)
            except OSError:
                pass


def write_verified(path, data):
    """Writes `data` to `path` and reads it back, trying again on a failed write or a file that reads back otherwise.
    None once the file holds `data`, else what went wrong the last time."""
    error = None
    for attempt in range(RESTORE_TRIES):
        if attempt:
            time.sleep(RESTORE_WAIT * attempt)
        try:
            _put(path, data)
            with open(path, "rb") as f:
                if f.read() == data:
                    return None
            error = "the file read back is not what was written"
        except OSError as e:
            error = f"{type(e).__name__}: {e}"
    return error


def _kernel32():
    import ctypes
    from ctypes import wintypes
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.OpenProcess.restype, k.OpenProcess.argtypes = wintypes.HANDLE, (wintypes.DWORD, wintypes.BOOL, wintypes.DWORD)
    k.GetExitCodeProcess.argtypes = (wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD))
    k.GetProcessTimes.argtypes = (wintypes.HANDLE,) + (ctypes.POINTER(wintypes.FILETIME),) * 4
    k.CloseHandle.argtypes = (wintypes.HANDLE,)
    return ctypes, wintypes, k


def process_started(pid):
    """When a process started, as a number that tells it from a later process given the same id; None if unknown."""
    if os.name == "nt":
        ctypes, wintypes, k = _kernel32()
        handle = k.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not handle:
            return None
        try:
            times = [wintypes.FILETIME() for _ in range(4)]
            if not k.GetProcessTimes(handle, *[ctypes.byref(t) for t in times]):
                return None
            return (times[0].dwHighDateTime << 32) | times[0].dwLowDateTime
        finally:
            k.CloseHandle(handle)
    try:
        with open(f"/proc/{pid}/stat") as f:
            return int(f.read().rsplit(")", 1)[1].split()[19])
    except (OSError, ValueError, IndexError):
        return None


def running(pid, started=None):
    """Whether the card-check run `pid` - the one that started at `started`, when that is known - still runs. A run the
    harness moved to the background still does; one that was killed does not. Every record is written by a card-check
    run of this user, which can always open its own processes: a process this user cannot open (a service given the
    id of a killed run - Windows reuses ids quickly) is not that run."""
    if not isinstance(pid, int) or pid <= 0:
        return False
    if os.name == "nt":
        ctypes, wintypes, k = _kernel32()
        handle = k.OpenProcess(0x1000, False, pid)
        if not handle:
            return False
        try:
            code = wintypes.DWORD()
            if not k.GetExitCodeProcess(handle, ctypes.byref(code)) or code.value != 259:  # STILL_ACTIVE
                return False
        finally:
            k.CloseHandle(handle)
    else:
        try:
            os.kill(pid, 0)
        except (ProcessLookupError, PermissionError):  # gone, or another user's
            return False
    return started is None or process_started(pid) in (None, started)


def hold_marker(marker):
    """Writes (or renews) the marker `wait "Card" breaks` watches, naming this process."""
    with open(marker, "w", encoding="utf-8") as f:
        f.write(f"{os.getpid()} {process_started(os.getpid()) or ''}")


def marker_live(marker):
    """Whether a break marker belongs to a run still going: its process runs (a killed run's marker is not waited on),
    or, for a marker that names none, it was renewed in the last half hour."""
    try:
        with open(marker, encoding="utf-8") as f:
            words = f.read().split()
        renewed = os.path.getmtime(marker)
    except OSError:
        return False
    if words and words[0].isdigit():
        return running(int(words[0]), int(words[1]) if len(words) > 1 and words[1].isdigit() else None)
    return time.time() - renewed < 1800


def _record_key(rel):
    return digest([os.path.normcase(ROOT), rel])


def hold_original(card, path, what, original, broken):
    """Keeps a file's text from before a break in the ledger folder, with what the break is and the process making it,
    before the break is written; `release_original` drops it once the file is restored."""
    rel = os.path.relpath(path, ROOT).replace("\\", "/")
    folder = unrestored_dir()
    os.makedirs(folder, exist_ok=True)
    held = os.path.join(folder, _record_key(rel) + ".json")
    if os.path.exists(held):  # the scan at the start of the call resolves every record of this worktree
        raise RestoreFailed(f"{rel} already has a break held in {held}: run `card-check.py restore` first")
    for name, data in ((held[:-5] + ".original", original),
                       (held + ".tmp", json.dumps({
                           "root": ROOT, "file": rel, "card": card, "what": what, "pid": os.getpid(),
                           "started": process_started(os.getpid()), "at": now(), "original": digest([original]),
                           "broken": digest([broken])}, indent=1).encode("utf-8"))):
        with open(name, "wb") as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
    os.replace(held + ".tmp", held)
    return held


def release_original(held):
    for name in (held, held[:-5] + ".original"):
        if os.path.exists(name):
            os.remove(name)


def restore_failed(path, what, held, error):
    rel = os.path.relpath(path, ROOT).replace("\\", "/")
    return (f"RESTORE FAILED: {path} still holds the break \"{what}\" after {RESTORE_TRIES} tries ({error}).\n"
            f"Its text from before the break is kept in {held[:-5] + '.original'}. Put it back before anything else - "
            f"copy that file over {rel} - then run `python tools/maintenance/card-check.py restore`. Nothing was "
            f"recorded for this break, and card-check refuses to run in this worktree until the file is restored.")


def held_breaks():
    """The breaks held in the ledger folder for this worktree: (record, its path)."""
    folder, out = unrestored_dir(), []
    for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
        if name.endswith(".json"):
            try:
                with open(os.path.join(folder, name), encoding="utf-8") as f:
                    record = json.load(f)
            except (OSError, ValueError):
                continue
            if os.path.normcase(record.get("root", "")) == os.path.normcase(ROOT):
                out.append((record, os.path.join(folder, name)))
    return out


def recover(record, held):
    """Puts back a file a run that is no longer running left broken. None when the file holds its text from before the
    break (restored now, or never broken), else why it cannot be put back."""
    path = os.path.join(ROOT, record["file"])
    what = f"the break \"{record['what']}\" ({record['card']}, {record['at']}, pid {record['pid']})"
    if os.path.exists(path + ".card-check-tmp"):  # a run killed inside `_put` leaves its scratch copy in the tree
        try:
            os.remove(path + ".card-check-tmp")
        except OSError:
            pass
    try:
        with open(held[:-5] + ".original", "rb") as f:
            original = f.read()
    except OSError:
        return (f"{record['file']} may hold {what}, and its text from before the break is missing from "
                f"{held[:-5] + '.original'}: read the file, put it right, then `card-check.py restore --keep "
                f"\"{record['file']}\"`")
    try:
        with open(path, "rb") as f:
            now_held = digest([f.read()])
    except OSError:
        now_held = None
    if now_held == record["original"]:
        release_original(held)
        return None
    if now_held != record["broken"]:
        return (f"{record['file']} holds neither its text from before {what} nor the break: it changed after a run "
                f"left the break in it. Its text from before is kept in {held[:-5] + '.original'}: compare the two, put "
                f"back what belongs, then `card-check.py restore --keep \"{record['file']}\"`")
    error = write_verified(path, original)
    if error:
        return restore_failed(path, f"the break \"{record['what']}\"", held, error)
    release_original(held)
    print(f"restored {record['file']}: {what} was left in it by a card-check run that stopped before its restore",
          flush=True)
    return None


GUARDED = {"run", "break", "breaks", "rebreak", "note", "settle"}  # what builds, plays or hashes the files a break changes


def way_out(holder):
    """What to do about a run that holds the worktree: wait for it - or, if it hangs, end it."""
    pid, card = holder.get("pid", "?"), holder.get("card", "Card")
    waited = "breaks" if holder.get("command") in ("break", "breaks", "rebreak", None) else " ".join(holder.get("checks", []))
    return (f"Wait for it - `card-check.py wait \"{card}\" {waited}` - then run this again. If it hangs, end it "
            f"(`taskkill /F /PID {pid}`, or `kill -9 {pid}`): the next card-check call puts back what it left broken.")


def check_held(command, stopped=()):
    """At the start of every call: restores what a stopped run left broken in this worktree, and says why the call
    cannot go on - 4 while a broken file cannot be restored, 5 while another run's break is under way here and the
    call would read the broken file - or None. `stopped` is pids said (`restore --stopped`) not to be card-check runs."""
    live, stuck = [], []
    for record, held in held_breaks():
        pid = record.get("pid", 0)
        if pid != os.getpid() and pid not in stopped and running(pid, record.get("started")):
            live.append(record)
            continue
        why = recover(record, held)
        if why:
            stuck.append(why)
    if stuck:
        print("\n\n".join(stuck) + ("" if command == "restore" else
                                    "\n\ncard-check refuses to go on while a break is left in this worktree."), flush=True)
        return 4
    for record in live:
        line = (f"a break is under way in {record['file']} (\"{record['what']}\", {record['card']}, pid {record['pid']}, "
                f"since {record['at']})")
        if command in GUARDED:
            print(f"{line}: `{command}` would read the broken file. {way_out(record)}", flush=True)
            return 5
        if command == "status":
            print(f"note: {line}; what reads that file sees it broken until it is restored", flush=True)
    return None


class Busy(Exception):
    """Another card-check run holds this worktree: the call refuses, exit 5."""


HOLDER = "CANTRIP_CARD_CHECK_HOLDER"  # the pid of the call holding the worktree, for the tools it starts (card-mutate)
TAKE_TRIES = 3  # tries at the worktree's hold before a call refused with no live holder to name gives up


def worktree_lock():
    return os.path.join(COMMON, "cantrip-card-checks", "running", _record_key("") + ".lock")


def write_holder(lock, card, command, checks=()):
    """Who holds a lock, written beside it (`<lock>.holder`) for the refusals to name; the lock itself says whether."""
    holder = {"pid": os.getpid(), "started": process_started(os.getpid()), "card": card, "command": command,
              "checks": list(checks), "at": now()}
    tmp = unique_tmp(lock + ".holder")
    with open(tmp, "w", encoding="utf-8") as f:
        json.dump(holder, f)
    replace_retrying(tmp, lock + ".holder")


def holder_of(lock):
    """Who holds the lock `lock` names: what it wrote beside it while it is held ({} until it has), None when it is
    free - a lock is free once its process has ended, however it ended. Whether it is free is seen by taking it for an
    instant (no OS lock here can be tested otherwise), which `take_worktree` allows for."""
    fd = try_lock(lock)
    if fd is not None:
        unlock(fd)
        return None
    deadline = time.time() + 2
    while True:
        try:
            with open(lock + ".holder", encoding="utf-8") as f:
                holder = json.load(f)
        except (OSError, ValueError):
            holder = {}
        # The details beside a lock just taken may still be the last holder's for a moment.
        if running(holder.get("pid", 0), holder.get("started")) or time.time() > deadline:
            return holder
        time.sleep(0.05)


def take_worktree(card, command, checks=()):
    """Holds this worktree for the whole of a call that builds, plays, writes or hashes its files - a batch from first
    break to last, a `run` (card-mutate's mutants included) - so no second such call runs beside it: two breaks played
    at once record a false "caught", and a check hashed on a broken file a false result. The hold is an OS lock
    (`try_lock`), freed when the call ends however it ends. Returns the release; raises Busy while another run holds
    it. A tool the call starts runs inside its hold (`HOLDER`).

    A try can also fail on a lock nobody holds: another call's `holder_of` takes it for an instant to see whether it is
    free, and a holder letting go is no holder by the time it is asked about. A refusal names a live holder, so a try
    that finds none tries again; only `try_lock` ever grants the hold, so it is still held by exactly one call."""
    lock = worktree_lock()
    for _ in range(TAKE_TRIES):
        fd = try_lock(lock)
        if fd is not None:
            break
        holder = holder_of(lock) or {}
        if holder.get("pid") is not None and str(holder.get("pid")) == os.environ.get(HOLDER):
            return lambda: None
        if running(holder.get("pid", 0), holder.get("started")):
            raise Busy(holder)
    else:
        raise Busy(holder)
    write_holder(lock, card, command, checks)
    os.environ[HOLDER] = str(os.getpid())

    def release():
        os.environ.pop(HOLDER, None)
        unlock(fd)
    return release


def free_stopped(pid):
    """`restore --stopped PID`: the breaks and markers a run left are taken as its own, to be put back, when its start
    time is unknown and its id now belongs to something else. Refused while that pid is the run itself - known by its
    start time - or holds the worktree: a run still going is never freed (end it, if it hangs)."""
    records = [r for r, _ in held_breaks() if r.get("pid") == pid]
    holder = holder_of(worktree_lock())
    if (holder and holder.get("pid") == pid) or any(r.get("started") is not None and running(pid, r.get("started"))
                                                    for r in records):
        print(f"pid {pid} is still the card-check run that holds this worktree or made its break: wait for it, or if "
              f"it hangs end it (`taskkill /F /PID {pid}`, or `kill -9 {pid}`) - the next call then puts back what it "
              "left broken.", flush=True)
        return False
    folder = os.path.join(COMMON, "cantrip-card-checks")
    for name in os.listdir(folder) if os.path.isdir(folder) else []:
        if name.endswith(".breaking"):
            try:
                with open(os.path.join(folder, name), encoding="utf-8") as f:
                    named = f.read().split()[:1]
                if named == [str(pid)]:
                    os.remove(os.path.join(folder, name))
            except OSError:
                pass
    return True


def drop_held(keep):
    """`restore --keep FILE`: drops the held break of a file put right by hand, leaving the file as it is."""
    rel = keep.replace("\\", "/")
    found = [(r, h) for r, h in held_breaks() if r["file"] == rel or
             os.path.normcase(os.path.join(ROOT, r["file"])) == os.path.normcase(os.path.abspath(keep))]
    if not found:
        print(f"no break is held for {keep}")
    for record, held in found:
        release_original(held)
        print(f"dropped the held break \"{record['what']}\" of {record['file']}; the file is left as it is")
    return bool(found)


def cmd_restore(args):
    """What is left once the scan every call starts with has restored what stopped runs left broken here: only breaks
    another run is making now."""
    left = held_breaks()
    for record, _ in left:
        print(f"under way: {record['file']} (\"{record['what']}\", {record['card']}, pid {record['pid']}) - its run "
              "restores it")
    if not left:
        print("no break is left in this worktree")
    return 5 if left else 0


def put_back(path, original, changed, held, what, detail, written=True):
    """Puts a file back after a change this call wrote to it (a break, a card-mutate mutant) was played - only while it
    still holds that change: an edit made to it meanwhile is never written over (the change is void, the file left as
    it is and its held text kept, and the call stops: RestoreFailed, so every call refuses until `restore --keep`), and
    a file someone else put back meanwhile means the scenarios may not have played the change at all ("put back": the
    result is void). None once it is restored; RestoreFailed when it cannot be."""
    try:
        with open(path, "rb") as f:
            now_held = f.read()
    except OSError:
        now_held = None
    if written and now_held == original:
        release_original(held)
        return "put back"
    if written and now_held != changed:
        rel = os.path.relpath(path, ROOT).replace("\\", "/")
        raise RestoreFailed(
            f"BREAK VOID: {path} changed while {what} was played; it is left as it is and nothing was recorded. It may "
            f"still hold the change ({detail}): its text from before is kept in {held[:-5] + '.original'}. Compare the "
            f"two, put back what belongs, then `card-check.py restore --keep \"{rel}\"`; card-check refuses to run in "
            "this worktree until then.")
    error = write_verified(path, original)
    if error:
        raise RestoreFailed(restore_failed(path, what, held, error))
    release_original(held)
    return None


def make_break(card, path, old, new, what, batch=False, missed=None, asked=()):
    """Makes one break, runs the card's scenarios on it, records the outcome and restores the file - certainly: the
    restore is retried and read back, and if it still fails the call stops (RestoreFailed) with the original kept. One
    not made is added to `missed`; `asked` is the (file, old, new) of every break of the calling batch."""
    original = open(path, "rb").read()
    text = original.decode("utf-8")
    recorded = (old, new)  # the ledger keeps the text as given, so a checkout with other line endings makes it again
    # A working copy checked out with CRLF (core.autocrlf) holds "\r\n" where the break's text, read and written
    # through text mode, holds "\n": a multi-line break would then change nothing and be recorded as SURVIVED.
    if "\r\n" in text and "\r\n" not in old:
        old, new = old.replace("\n", "\r\n"), new.replace("\n", "\r\n")
    rel = os.path.relpath(path, ROOT).replace("\\", "/")
    if text.count(old) != 1:
        return not_made(card, rel, *recorded, what, f"its text must be in {rel} exactly once; it is there "
                        f"{text.count(old)} times", missed)
    before = inputs(card)
    marker = ledger_path(card) + ".breaking"  # what `wait "Card" break` watches
    os.makedirs(os.path.dirname(marker), exist_ok=True)
    broken = text.replace(old, new).encode("utf-8")
    hold_marker(marker)
    held = hold_original(card, path, what, original, broken)
    written, voided = False, None
    try:
        error = write_verified(path, broken)
        written = error is None
        result, out = play_few(card) if written else (None, "")
    finally:
        try:
            voided = put_back(path, original, broken, held, f"the break \"{what}\"", f"{new!r} where {old!r} was",
                              written)
        finally:
            if not batch and os.path.exists(marker):
                os.remove(marker)
    rel = os.path.relpath(path, ROOT).replace("\\", "/")
    if voided == "put back":
        return not_made(card, rel, *recorded, what, f"{rel} was put back while its scenarios ran, so they may not have "
                        "played the break", missed)
    if not written:
        return not_made(card, rel, *recorded, what, f"the break could not be written to {rel} (the file is as it was)",
                        missed)
    if result is None:
        print(out[-1500:], flush=True)
        return not_made(card, rel, *recorded, what, "the broken card did not build (a break has to be a card that "
                        "compiles and is wrong)", missed)
    passed, failed, red, line = result
    verdict = "caught" if failed else "SURVIVED"
    entry = {"what": what, "file": rel, "old": recorded[0],
             "new": recorded[1], "result": verdict, "red": red, "line": line, "at": now(), "inputs": before,
             "caught": {n: h for n in red for h in [scenario_digest(n)] if h},
             "target": digest([original])}
    with changing(card) as ledger:
        ledger["breaks"] = [b for b in ledger["breaks"] if (b["file"], b["old"], b["new"]) !=
                            (entry["file"], entry["old"], entry["new"])] + [entry]
        # A break NOT MADE before is made now: the same text, or - when the batch no longer asks for its text - its
        # text put right under the same description. One this batch asks for again is its own, and stays.
        ledger["not_made"] = [n for n in ledger.get("not_made", []) if (n["file"], n["old"], n["new"]) != (rel, *recorded)
                              and ((n["file"], n["what"]) != (rel, what) or (n["file"], n["old"], n["new"]) in asked)]
    # Each failing scenario with the runner's reason (the line that did not hold), so the break need not be made
    # again by hand to see where it was caught.
    why = [l.strip()[:300] for l in out.splitlines() if re.match(r"\s*FAIL\s+\S", l)]
    print(f"{verdict}: {what}\n  the broken card built; {line}" + "".join(f"\n  {w}" for w in why), flush=True)
    return 0 if failed else 2


def cmd_rebreak(args):
    """Makes every DIRTY break again, as recorded, after an edit to the card or its scenarios. A break whose text is no
    longer in its file exactly once cannot be made as recorded: it is dropped from the ledger and named, for its
    author to make afresh on the code as it is now (or to leave out, if the decision it broke is gone)."""
    ledger, current, worst = load(args.card), inputs(args.card), 0
    dirty = [b for b in ledger["breaks"] if break_stale(b, current)]
    if not dirty:
        print("no break is DIRTY")
        return 0
    marker = ledger_path(args.card) + ".breaking"  # held throughout, as `breaks` holds it: `wait "Card" breaks`
    try:
        return rebreak_of(args, dirty, marker)
    finally:
        if os.path.exists(marker):
            os.remove(marker)


def rebreak_of(args, dirty, marker):
    """A break dropped for its text being gone is named as it goes, again at the end, and in `status` (with the
    dropped entries), as is one NOT MADE; the call then exits 1, and never ends as if every break were made again."""
    worst, dropped, missed = 0, [], []
    for b in dirty[: args.max] if args.max else dirty:
        hold_marker(marker)
        path = os.path.join(ROOT, b["file"])
        if not os.path.exists(path) or open(path, encoding="utf-8").read().count(b["old"]) != 1:
            why = f"its text {b['old']!r} is no longer in {b['file']} exactly once (rebreak)"
            with changing(args.card) as ledger:
                ledger["breaks"] = [x for x in ledger["breaks"] if
                                    (x["file"], x["old"], x["new"]) != (b["file"], b["old"], b["new"])]
                ledger.setdefault("dropped", []).append({"kind": "breaks", "what": b["what"], "why": why, "at": now()})
            print(f"DROPPED: {b['what']} - {why}; make it afresh if the code still decides this", flush=True)
            dropped.append(b["what"])
            continue
        worst = max(worst, make_break(args.card, path, b["old"], b["new"], b["what"], batch=True, missed=missed,
                                      asked={(x["file"], x["old"], x["new"]) for x in dirty}))
    left = len(dirty) - (args.max or len(dirty))
    if left > 0:
        print(f"{left} more DIRTY: run it again")
    if dropped:
        print(f"{len(dropped)} of {len(dirty)} DIRTY breaks DROPPED, their text gone - make each afresh if the code "
              "still decides it:" + "".join(f"\n  DROPPED: {w}" for w in dropped), flush=True)
    if missed:
        print(f"{len(missed)} of {len(dirty)} DIRTY breaks NOT MADE again:" +
              "".join(f"\n  NOT MADE: {n['what']} - {n['why']}" for n in missed), flush=True)
    if not (left > 0 or dropped or missed):
        print("every DIRTY break is made again", flush=True)
    return 1 if dropped or missed else worst


def cmd_note(args):
    current, gone = inputs(args.card), []
    if args.replace is not None:  # `note "Card" --replace "text"` and `note "Card" "text" --replace` both
        args.text = args.text or args.replace
    with changing(args.card) as ledger:  # a bare read and write: what is said of it is printed after
        if args.replace is not None:
            # A note is about the files it was written on; once they change it is read again and either still holds
            # (written afresh here) or does not (left out). The ledger is never edited by hand to be rid of one.
            gone = [n for n in ledger["notes"] if stale(n, current, ("impl", "scen"))]
            ledger["notes"] = [n for n in ledger["notes"] if n not in gone]
        if args.text:
            ledger["notes"].append({"text": args.text, "at": now(), "inputs": current})
    for n in gone:
        print(f"dropped (written before an edit): {n['text']}")
    if args.text:
        print("noted")
    return 0


def cmd_settle(args):
    """Settles one survivor of the recorded mutate run as a change that means the same as the code, with the reason.
    The words name exactly one survivor (its file:line, what was changed, or the text before or after). Settled again,
    a survivor keeps the newest settlement; settlements made on files since changed are void and go."""
    if args.why_file:  # text with quotes comes from a file, as `break`'s does
        args.why = open(args.why_file, encoding="utf-8").read().strip()
    if not args.why:
        raise SystemExit("give --why or --why-file: why the mutant means the same as the code")
    ledger, current = load(args.card), inputs(args.card)
    entry = ledger["checks"].get("mutate")
    if not entry or stale(entry, current, DEPS["mutate"]):
        print(f"no mutate run is recorded on these files: `run \"{args.card}\" mutate` first")
        return 2
    listed = survivors(entry["summary"])
    found = [m for m in listed if args.mutant.lower() in m.lower()]
    if len(found) != 1:
        print(f"{len(found)} survivors of the recorded mutate run match {args.mutant!r}; name exactly one:")
        for m in found or listed:
            print(f"  {one_line(m)}")
        return 2
    with changing(args.card) as ledger:  # a bare read and write: what is said of it is printed after
        kept, gone = [], []
        for s in ledger.get("settled", []):
            if stale(s, current, SETTLE_DEPS):
                gone.append(s)
            elif s["mutant"] != found[0]:
                kept.append(s)
        ledger["settled"] = kept + [{"mutant": found[0], "why": args.why, "by": args.by, "at": now(), "inputs": current}]
    for s in gone:
        print(f"dropped (made before an edit): {one_line(s['mutant'])}")
    left = unsettled(ledger, entry, current)
    print(f"{'settled' if args.by == 'reviewer' else 'proposed'} by {args.by}: {one_line(found[0])}"
          + (f"\n{len(left)} survivor(s) not settled" if left else "\nevery survivor settled: mutate is CLEAN"
             if left == [] else ""))
    return 0


def cmd_drop(args):
    """Takes one entry out of the ledger and says why: a break of code the card no longer calls (it can neither be
    replayed nor caught), or a note that was wrong though nothing it was written on has changed. The reason is kept,
    so a reviewer sees what went and why."""
    kind, text = ("breaks", args.what) if args.what else ("notes", args.note)
    if not text:
        print("name what to drop: --break \"<words of its description>\" or --note \"<words of the note>\"")
        return 2
    key = "what" if kind == "breaks" else "text"
    with changing(args.card) as ledger:  # a bare read and write: what is said of it is printed after
        # A break NOT MADE is dropped as a break made is: one given up, its decision broken some other way.
        lists = ("breaks", "not_made") if kind == "breaks" else ("notes",)
        pool = [(k, e) for k in lists for e in ledger.get(k, [])]
        # Two breaks can share a description (one written wrong, then remade): a break is also named by its id, which
        # `status` shows beside each that shares its description, and which stays the same while the ledger changes.
        found = [(k, e) for k, e in pool if kind == "breaks" and break_id(e, k) == text.strip().lstrip("#").lower()]
        # The whole description names one before words of it do: one description can be the start of another's.
        found = found or [(k, e) for k, e in pool if text.strip().lower() == e.get(key, "").strip().lower()]
        found = found or [(k, e) for k, e in pool if text.lower() in e.get(key, "").lower()]
        if len(found) == 1:
            where, entry = found[0]
            ledger[where] = [e for e in ledger[where] if e is not entry]
            ledger.setdefault("dropped", []).append({"kind": kind, key: entry.get(key, ""), "why": args.why, "at": now()})
    if len(found) != 1:
        print(f"{len(found)} {kind} match {text!r}; name exactly one" + (" - a break by its id, `--break <id>`:"
                                                                         if kind == "breaks" else ":"))
        for k, e in found:
            print(f"  {e.get(key, '')}" + (f"  [{e['file']}: {e['old']!r} -> {e['new']!r}]"
                                           f"{' NOT MADE' if k == 'not_made' else ''}  --break {break_id(e, k)}"
                                           if kind == "breaks" else ""))
        return 2
    print(f"dropped: {entry.get(key, '')}")
    return 0


def break_id(entry, kind="breaks"):
    """A break's short name, from what it changes and whether it was made (`breaks`) or NOT MADE (`not_made`): the same
    however the ledger is ordered, and different for two breaks of one description - and for a made break gone DIRTY
    and the NOT MADE of the same text, which a later batch records once that text is gone from the file."""
    return digest([kind, entry["file"], entry["old"], entry["new"]])[:6]


def basics_unread(name):
    """What the card's content file says that no line of its scenarios reads: its cost refused, its timing refused, its type line,
    its power and toughness. A reading of the scenarios' text and no more: a line found may still prove nothing, and one
    not found may be shown another way (`note` says which)."""
    contents = [f for f in impl_files(name) if f.endswith(".json")]
    if not contents:
        return []
    with open(contents[0], encoding="utf-8") as f:
        card = json.load(f)
    lines = []
    for path in scenario_files(name):
        with open(path, encoding="utf-8") as f:
            lines += [line.strip() for line in f if name in line and not line.lstrip().startswith("#")]
    types, at = card.get("type") or "", re.escape(name)

    def read(pattern):
        return any(re.search(pattern, line) for line in lines)
    missing = []
    if card.get("manaCost") and not read(rf"^!.*\.{at}\.Cast\(.*Mana: short"):
        missing.append(f"cost {card['manaCost']}: no line refuses the cast for want of mana (`! BotN.Hand.{name}.Cast(Mana: short)`)")
    if "Sorcery" in types and not read(rf"^!.*\.{at}\.Cast\s*$"):
        missing.append(f"timing: no line refuses the cast at instant speed with its cost payable (`! BotN.Hand.{name}.Cast`)")
    if not read(rf"{at}\.(Types|Subtypes|Supertypes)\b") and not ("Instant" in types or "Sorcery" in types):
        missing.append(f"type line '{types}': no line reads its Types, Subtypes or Supertypes")
    if "power" in card and not (read(rf"{at}\.Power\b") and read(rf"{at}\.Toughness\b")):
        missing.append(f"{card['power']}/{card.get('toughness')}: no line reads both its Power and its Toughness")
    return missing


def cmd_status(args):
    ledger, current = load(args.card), inputs(args.card)
    described = collections.Counter(e["what"].lower() for k in ("breaks", "not_made") for e in ledger.get(k, []))

    def named(e, kind="breaks"):  # what `drop --break` takes: for one NOT MADE, or whose words another's hold
        what = e["what"].lower()
        shared = sum(n for other, n in described.items() if what in other) > 1
        return f"  (drop: --break {break_id(e, kind)})" if shared or kind == "not_made" else ""
    print(f"{args.card}: {len(impl_files(args.card))} implementation file(s), {len(scenario_files(args.card))} scenario(s)")
    for check in ORDER:
        entry = ledger["checks"].get(check)
        if not entry:
            print(f"  MISSING  {check}")
            continue
        changed = stale(entry, current, DEPS[check])
        state = "DIRTY  " if changed else ("CLEAN  " if passed(ledger, check, entry, current) else "NOT OK ")
        why = f" - {'; '.join(WORDS[c] for c in changed)} since {entry['at']}" if changed else f" ({entry['at']})"
        if check == "mutate" and not entry["ok"] and not changed:
            left = unsettled(ledger, entry, current)
            count = len(survivors(entry["summary"]))
            why += (" - the survivors are not all listed: run it again" if left is None else
                    f" - {count - len(left)} of {count} survivor(s) settled")
        print(f"  {state}  {check}: {entry['summary'].splitlines()[0] if entry['summary'] else ''}{why}")
        if check == "mutate":
            listed = survivors(entry["summary"])
            for s in ledger.get("settled", []):
                if not changed and s["mutant"] not in listed:
                    continue  # a current run no longer has this survivor: nothing is left to settle
                gone = stale(s, current, SETTLE_DEPS)
                how = (f"DIRTY - {'; '.join(WORDS[c] for c in gone)}" if gone else
                       "not a survivor of the recorded run" if s["mutant"] not in listed else
                       "settled by reviewer" if s["by"] == "reviewer" else f"proposed by {s['by']}, not settled")
                print(f"      {how}: {one_line(s['mutant'])} - {s['why']}")
            for m in (unsettled(ledger, entry, current) or []) if not changed else []:
                print(f"      SURVIVED, not settled: {one_line(m)}")
    for gap in basics_unread(args.card):
        print(f"  UNREAD   {gap}")
    print(f"  breaks made: {len(ledger['breaks'])}")
    for b in ledger["breaks"]:
        changed = break_stale(b, current)
        state = "DIRTY  " if changed else ("CLEAN  " if b["result"] == "caught" else "SURVIVED")
        red = f" -> {', '.join(b['red'][:3])}" if b["red"] else ""
        why = f" - {'; '.join(WORDS[c] for c in changed)}" if changed else ""
        print(f"    {state}  {b['what']}  [{b['file']}: {b['old']!r} -> {b['new']!r}]{red}{why}{named(b)}")
    missed = ledger.get("not_made", [])
    if missed:
        print(f"  breaks NOT MADE: {len(missed)} - put its text right and make it, or `drop` it")
    for n in missed:
        print(f"    NOT MADE  {n['what']}  [{n['file']}: {n['old']!r} -> {n['new']!r}] - {n['why']} ({n['at']}){named(n, 'not_made')}")
    for n in ledger["notes"]:
        changed = stale(n, current, ("impl", "scen"))
        print(f"  note{' (DIRTY)' if changed else ''}: {n['text']}")
    for d in ledger.get("dropped", []):
        print(f"  dropped {d['kind'][:-1]}: {d.get('what') or d.get('text')} - {d['why']}")
    return 0


def cmd_wait(args):
    """Waits, in the foreground, for a `run` the harness moved to the background (it moves any command at three
    minutes): returns as soon as every named check has a result made on the files as they are, or after `--max`
    seconds with exit 3 - call it again. Never end a turn to wait: ending the turn gives the worktree up."""
    checks = ORDER if args.checks in ([], ["all"]) else args.checks
    breaking = any(c in ("break", "breaks", "rebreak") for c in checks)  # a break under way, not a check's result
    checks = [c for c in checks if c not in ("break", "breaks", "rebreak")]
    for c in checks:
        if c not in DEPS:
            raise SystemExit(f"no check named {c}: {', '.join(ORDER)}, or `break` for a break under way")
    marker = ledger_path(args.card) + ".breaking"
    deadline = time.time() + args.max
    while True:
        if breaking and marker_live(marker):
            if time.time() >= deadline:
                made = sum(1 for b in load(args.card)["breaks"] if not break_stale(b, inputs(args.card)))
                print(f"breaks are still being made after {args.max} s ({made} made so far on these files) - run "
                      "`wait` again", flush=True)
                return 3
            time.sleep(3)
            continue
        ledger, current = load(args.card), inputs(args.card)
        pending = [c for c in checks if c not in ledger["checks"] or stale(ledger["checks"][c], current, DEPS[c])]
        if not pending:
            return cmd_status(args)
        if time.time() >= deadline:
            print(f"still running after {args.max} s: {', '.join(pending)} - run `wait` again", flush=True)
            return 3
        time.sleep(5)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("status", help="what is clean, dirty and missing")
    p.add_argument("card")
    p = sub.add_parser("run", help="run checks that are missing or dirty, and record them")
    p.add_argument("card")
    p.add_argument("checks", nargs="+", help=f"{', '.join(ORDER)}, or all")
    p.add_argument("--again", action="store_true", help="run a clean check again anyway")
    p = sub.add_parser("break", help="make one wrong card, run its scenarios, record what went red, restore the file")
    p.add_argument("card")
    p.add_argument("--in", dest="file", required=True, help="the file to break (the card's file or its content JSON)")
    p.add_argument("--old", help="text that is in the file exactly once")
    p.add_argument("--new", help="what to put in its place")
    p.add_argument("--old-file", help="a file holding the --old text (text with quotes, which a shell mangles)")
    p.add_argument("--new-file", help="a file holding the --new text")
    p.add_argument("--what", required=True, help="the decision this breaks, e.g. \"target widened to any permanent\"")
    p = sub.add_parser("rebreak", help="make every DIRTY break again as recorded; drop those that no longer apply")
    p.add_argument("card")
    p.add_argument("--max", type=int, default=0, help="how many to make in this call (default: all of them; when "
                   "the call is moved to the background, `wait \"Card\" breaks` follows it)")
    p = sub.add_parser("breaks", help="make several breaks in one call, from a JSON file")
    p.add_argument("card")
    p.add_argument("file", help='a JSON list of {"in": file, "old": text, "new": text, "what": text}')
    p.add_argument("--seconds", type=int, default=0, help="start no new break after this long (default: make them all)")
    p = sub.add_parser("wait", help="wait in the foreground for a run that was moved to the background")
    p.add_argument("card")
    p.add_argument("checks", nargs="*", help="the checks the run was asked for (default: all)")
    p.add_argument("--max", type=int, default=120, help="seconds to wait in this call (well under the three minutes: "
                   "starting up and reading the ledger take a quarter of a minute on a busy machine)")
    p = sub.add_parser("note", help="record something checked by reading")
    p.add_argument("card")
    p.add_argument("text", nargs="?", default="")
    p.add_argument("--replace", nargs="?", const="", default=None, metavar="TEXT",
                   help="drop the DIRTY notes (written before an edit); the text, if given, is what still holds of them")
    p = sub.add_parser("drop", help="take one break or note out of the ledger, with the reason")
    p.add_argument("card")
    p.add_argument("--break", dest="what", default="", metavar="WORDS",
                   help="words of the break's description, or its id (`status` shows it where two share a description)")
    p.add_argument("--note", default="", metavar="WORDS", help="words of the note")
    p.add_argument("--why", required=True, help="why it no longer belongs (kept in the ledger)")
    p = sub.add_parser("settle", help="settle one survivor of the recorded mutate run as meaning the same, with why")
    p.add_argument("card")
    p.add_argument("--mutant", required=True, metavar="WORDS",
                   help="words of exactly one SURVIVED line or its was:/now: lines, e.g. \"lethal_scheme.rs:42:\"")
    p.add_argument("--why", help="why nothing can observe the change (kept in the ledger)")
    p.add_argument("--why-file", help="a file holding the --why text (text with quotes, which a shell mangles)")
    p.add_argument("--by", required=True, choices=["reviewer", "author"],
                   help="the reviewer settles, after reading; an author's is a proposal, shown and not counted")
    p = sub.add_parser("restore", help="put back a file a stopped run left broken (every call does this first)")
    p.add_argument("--keep", metavar="FILE", help="drop the held break of this file, put right by hand; the file is left as it is")
    p.add_argument("--stopped", type=int, metavar="PID", help="the run of pid N has ended though its id is in use again "
                   "(its start time unknown): put back what it left broken; refused while N is that run")
    args = parser.parse_args(argv)
    CALL["command"] = args.command
    clear_stale_tmps()
    if args.command == "restore" and args.keep and not drop_held(args.keep):  # put right by hand: its record goes
        return 2                                                                # before the scan reads it
    stopped = (args.stopped,) if args.command == "restore" and args.stopped else ()
    for pid in stopped:
        if not free_stopped(pid):
            return 5
    refused = check_held(args.command, stopped)
    if refused:
        return refused
    release = None
    if args.command in GUARDED:
        try:
            release = take_worktree(args.card, args.command, getattr(args, "checks", ()))
        except Busy as busy:
            holder = busy.args[0]
            print(f"another card-check run is using this worktree: `{holder.get('command', '?')}` for "
                  f"{holder.get('card', '?')} (pid {holder.get('pid', '?')}, since {holder.get('at', '?')}), and "
                  f"`{args.command}` beside it would play, build or hash what it changes. {way_out(holder)}", flush=True)
            return 5
    try:
        return {"status": cmd_status, "run": cmd_run, "break": cmd_break, "breaks": cmd_breaks, "rebreak": cmd_rebreak,
                "wait": cmd_wait, "restore": cmd_restore,
                "note": cmd_note, "drop": cmd_drop, "settle": cmd_settle}[args.command](args)
    except RestoreFailed as failed:  # the last thing printed, and the batch it stopped makes no more breaks
        print(str(failed), flush=True)
        return 4
    finally:
        if release:
            release()


if __name__ == "__main__":
    sys.exit(main())
