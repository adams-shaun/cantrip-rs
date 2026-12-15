#!/usr/bin/env python3
"""Lands a reviewed lease: its gate runs in the lease's own pool slot, and the main checkout only merges and pushes.

REPLACED by the landing loop, `ci.py` (`coordinator.md` step 5): new work is queued (`ci.py queue <lease> --issue N
--card "Name"`) and lands in a batch that one full run tests. This still works for work already in flight.

    python tools/maintenance/card-land.py <lease> --card "Name" [--card "Other"] [--issue N]
                                          [--workspace] [--dotnet] [--also "<command>"] [--keep]

The slot is rebased onto origin/main (`worktree.cmd sync`), so it holds exactly what main will hold. The gate then
runs there - where the change was built, so the build is warm - and several leases can be gated at once, each in its
slot, while main stays free:

- always: the scenario runner is built and each `--card`'s scenarios are run (`CANTRIP_VERIFY=1`), every one passing;
- always: the scenarios the change adds or edits are played at a hosted table too, every answer given in the seat's own
  handles (`scenarios_at_a_table`): the runner above never goes through the host, so a question a player could not
  answer - or that gave another card than the one clicked - passed every landing (#4132);
- the test files of the harness (`crates/cantrip-script/tests`) that name a landed card, and with `--workspace` the broad
  ones besides (`BROAD_TESTS`): they are no scenarios, so six of them were red on main for days (#4224);
- `--workspace` (shared mechanics, the harness, the core, the host): `cargo check --profile checked --workspace
  --tests` first, so everything that compiles against the change still type-checks. Building and running every test
  is the once-per-chunk run's (`tools/test.cmd`), not a landing's: the full test build took four to thirteen minutes
  a landing and sixty gigabytes a slot (owner, 2026-11-30);
- `--dotnet` (anything under `dotnet/`): `dotnet build dotnet/Cantrip.sln`;
- `--also "<command>"`: any further focused run the author or reviewer named, run in the slot; it must exit 0.

On a pass the slot's commits are cherry-picked onto main, main is pushed, each `--issue` is logged `landed` and the
lease is released (`--keep` leaves it). A card-only landing does not care that origin/main moved during its gate
(another card landing changes none of its files). A `--workspace` landing does: if only cards landed meanwhile it
rebases, builds the runner and runs its cards again (a new card is all that can have broken); if shared code landed,
it runs the whole gate again. Run from the main checkout, by whoever holds the lease, with no member in the slot.
"""
import argparse
import glob
import json
import os
import re
import shutil
import subprocess
import sys
import time
import unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))


def run(args, cwd, env=None, check=False):
    p = subprocess.run(args, cwd=cwd, env=env, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if check and p.returncode:
        raise SystemExit(f"FAILED ({p.returncode}): {' '.join(args)}\n{(p.stdout + p.stderr)[-3000:]}")
    return p


def git(*args, cwd=ROOT, check=True):
    return run(["git", *args], cwd, check=check).stdout.strip()


def fetch():
    """Fetches origin. Another fetch or push from this repository at the same moment moves origin/main's ref first and this one
    fails on its lock ("cannot lock ref"): nothing is wrong, so it is tried again."""
    for attempt in range(5):
        if run(["git", "fetch", "-q"], ROOT).returncode == 0:
            return
        time.sleep(1 + attempt)
    git("fetch", "-q")


def pool(*args):
    return run([sys.executable, os.path.join(HERE, "worktrees.py"), *args], ROOT)


def step(label, started):
    print(f"  {label} ({time.time() - started:.0f} s)", flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("lease")
    ap.add_argument("--card", action="append", default=[], help="a card whose scenarios are the gate (repeat)")
    ap.add_argument("--issue", action="append", default=[], help="an issue to log `landed` on (repeat)")
    ap.add_argument("--workspace", action="store_true", help="also compile every test in the workspace")
    ap.add_argument("--dotnet", action="store_true", help="also build the .NET solution")
    ap.add_argument("--also", action="append", default=[], help="a further command to run in the slot (repeat)")
    ap.add_argument("--keep", action="store_true", help="do not release the lease")
    ap.add_argument("--with", dest="train", action="append", default=[], metavar="LEASE",
                    help="another reviewed lease landed in the same turn: its commits are picked onto this slot, the "
                         "gate (name every lease's cards and runs) is run once over all of them (repeat)")
    args = ap.parse_args()
    args.card = [c.strip() for c in args.card]
    args.joined = []
    if not args.card and not args.also:
        raise SystemExit("name at least one --card (or an --also run): a landing with no gate is not one")

    # Landings that change shared code gate one at a time: two gating side by side each compile the workspace, and
    # whichever lands second finds shared code moved under it and gates all over again.
    started = time.time()
    if args.workspace:
        print("shared code lands one at a time: type-checking the slot while this one waits its turn", flush=True)
    warming = warm(args) if args.workspace else None
    wide = take_lock("cantrip-land-wide.lock", stale=3600, patience=7200) if args.workspace else None
    try:
        if warming:
            warming.wait()
        if args.workspace:
            step("its turn has come, and the slot is warm", started)
        return gate_and_land(args)
    finally:
        if wide:
            os.remove(wide)


def warm(args):
    """While a shared-code landing waits its turn, its slot type-checks the workspace as it stands: the turn itself
    then checks only what moved on `main` meanwhile. Five landings in line each took seven or eight minutes of
    type-check with the lock held; warmed beforehand, in parallel, the same checks took six in all."""
    synced = pool("sync", args.lease)
    m = re.search(r"(pool-\d+) is rebased onto origin/main", synced.stdout)
    if not m:
        return None  # the turn's own sync reports what is wrong
    slot = os.path.join(ROOT, ".claude", "worktrees", m.group(1))
    if not args.train:
        unknown_cards(slot, args.card)  # here, before the wait: one wrong name cost a landing its whole turn in line
    try:
        room(slot, WORKSPACE_ROOM)
    except SystemExit:
        return None
    return subprocess.Popen(["cargo", "check", "--profile", "checked", "--workspace", "--tests"], cwd=slot,
                            env=dict(os.environ, CANTRIP_VERIFY="1"), stdout=subprocess.DEVNULL,
                            stderr=subprocess.DEVNULL)


def conflict(synced):
    """A rebase that stopped on a conflict is taken back, so the slot holds its commits as they were, and the files
    that conflicted are named: whoever resolves it starts from a known state, not from a rebase left half way."""
    m = re.search(r"The rebase of (pool-\d+) onto origin/main stopped on a conflict", synced.stdout)
    if not m:
        return None
    slot = os.path.join(ROOT, ".claude", "worktrees", m.group(1))
    files = subprocess.run(["git", "diff", "--name-only", "--diff-filter=U"], cwd=slot, capture_output=True,
                           text=True).stdout.split()
    subprocess.run(["git", "rebase", "--abort"], cwd=slot, capture_output=True, text=True)
    return (f"{m.group(1)}'s commits conflict with origin/main in: {', '.join(files) or '(see git)'}\n"
            "nothing landed; the rebase was taken back and the slot holds its commits as they were. An agent in the "
            "slot rebases it (`git rebase origin/main`), resolves and tests; then run this again.")


def unknown_cards(slot, cards):
    """A `--card` name no card file has stops the landing before anything is built: the scenario runner refuses
    such a name only at the end of the gate, after the builds - two landings lost half an hour each to one wrong
    name. A name (a card's, or one of its faces' or halves') is looked for as the JSON files spell it: first in the
    file named for it, then in all of them - thirty thousand reads, which took seven minutes on a busy disk."""
    wanted = {json.dumps(c, ensure_ascii=False): c for c in cards}
    folders = glob.glob(os.path.join(slot, "content", "*", "cards"))
    for spelled, card in list(wanted.items()):
        plain = unicodedata.normalize("NFKD", card).encode("ascii", "ignore").decode().lower()
        file = re.sub(r"[^a-z0-9]+", "-", re.sub(r"['’]", "", plain)).strip("-") + ".json"
        for path in (os.path.join(folder, file) for folder in folders):
            if os.path.exists(path):
                with open(path, encoding="utf-8") as f:
                    if f'"name": {spelled}' in f.read():
                        del wanted[spelled]
                        break
    for folder in folders:
        for entry in os.scandir(folder):
            if not wanted:
                return
            if entry.name.endswith(".json"):
                with open(entry.path, encoding="utf-8") as f:
                    text = f.read()
                for spelled in [s for s in wanted if f'"name": {s}' in text]:
                    del wanted[spelled]
    if wanted:
        raise SystemExit("no card is named " + ", ".join(repr(c) for c in wanted.values())
                         + ": a misspelling, or stray whitespace - nothing was built or landed")


def gate_and_land(args):
    synced = pool("sync", args.lease)
    m = re.search(r"(pool-\d+) is rebased onto origin/main", synced.stdout)
    if not m:
        raise SystemExit(conflict(synced) or f"could not sync the lease's slot:\n{synced.stdout}{synced.stderr}")
    slot = os.path.join(ROOT, ".claude", "worktrees", m.group(1))
    base = git("rev-parse", "origin/main")
    room(slot, WORKSPACE_ROOM if args.workspace else 20)
    for lease in args.train:
        couple(args, slot, lease)
    if len(args.joined) < len(args.train):
        # Its cards are still named for the gate, and would fail it as cards with no scenarios - after the type-check.
        raise SystemExit("a lease was left out (above): nothing landed. Run this again without it, and without its "
                         "--card, --issue and --also; it lands on its own once it applies.")
    unknown_cards(slot, args.card)  # after the train is coupled: its cards are in this slot only then
    commits = git("rev-list", "--reverse", f"{base}..HEAD", cwd=slot).split()
    if not commits:
        raise SystemExit(f"{m.group(1)} holds no commit that is not on origin/main")
    print(f"{m.group(1)}: {len(commits)} commit(s) on {base[:9]}", flush=True)
    for line in git("log", "--format=  %h %s", f"{base}..HEAD", cwd=slot).splitlines():
        print(line)
    in_the_way(slot, base)

    gate(args, slot, wide=True)
    return land(args, slot, base, commits)


def in_the_way(slot, base):
    """Refuses, before the gate and not after it, a landing one of whose new files is an untracked file of the main
    checkout: the pick onto main would stop there. (An agent's stray, empty copy of a scenario cost a five-card
    landing its whole gate.)"""
    added = git("diff", "--name-only", "--diff-filter=A", f"{base}..HEAD", cwd=slot).splitlines()
    stray = [f for f in added if os.path.exists(os.path.join(ROOT, f))
             and run(["git", "ls-files", "--error-unmatch", f], ROOT).returncode]
    if stray:
        raise SystemExit("could not land: the main checkout holds untracked files this landing adds - look at each, "
                         "then delete or move it:\n  " + "\n  ".join(stray))


def couple(args, slot, lease):
    """Picks another lease's commits onto the landing's slot, so several reviewed changes to shared code gate once and
    land together: five of them in line each took a type-check of the workspace, one after another, with every agent's
    slot held meanwhile. A lease whose commits do not apply over those before it is left out, by name, and lands on
    its own afterwards; the rest go on."""
    synced = pool("sync", lease)
    m = re.search(r"(pool-\d+) is rebased onto origin/main", synced.stdout)
    if not m:
        print(f"left out of this landing: {lease}: {conflict(synced) or (synced.stdout + synced.stderr).strip()}",
              flush=True)
        return
    other = os.path.join(ROOT, ".claude", "worktrees", m.group(1))
    before = git("rev-parse", "HEAD", cwd=slot)
    picked = git("rev-list", "--reverse", "origin/main..HEAD", cwd=other).split()
    # A landing run again after it failed finds the slot already holding what the first run picked (the pool's sync
    # keeps a slot's commits): such a commit is passed over, not picked onto itself - that left four reviewed
    # leases out of a second run, which then landed nothing.
    held = {line[2:] for line in git("cherry", "HEAD", git("rev-parse", "HEAD", cwd=other), "origin/main",
                                     cwd=slot).splitlines() if line.startswith("- ")}
    for c in picked:
        if c in held:
            continue
        if run(["git", "cherry-pick", c], slot).returncode:
            run(["git", "cherry-pick", "--abort"], slot)
            git("reset", "-q", "--hard", before, cwd=slot)
            print(f"left out of this landing: {lease} ({m.group(1)}): {c[:9]} does not apply over the changes before "
                  "it; land it on its own afterwards", flush=True)
            return
    if picked:
        args.joined.append(lease)
        print(f"with {m.group(1)}: {len(picked)} commit(s)", flush=True)


# What a gate with the workspace's type-check needs free: the check is some 8 GB in a slot (measured 2026-12-12; the
# sixty it once needed were the workspace's tests built and run, which no landing does now), the scenario runner's build
# the rest, with room for the agents' own builds beside it.
WORKSPACE_ROOM = 35


def room(slot, gigabytes):
    """Refuses to start a gate the disk cannot hold. A full disk fails a build half way - as a write error, or as the
    compiler itself crashing - and leaves the slot's build output broken."""
    target = os.path.realpath(os.path.join(slot, "target"))
    free = shutil.disk_usage(target if os.path.exists(target) else slot).free / 2 ** 30
    if free < gigabytes:
        raise SystemExit(f"only {free:.0f} GB free where {target} is; this gate needs about {gigabytes}: free some "
                         "(a slot's target\\checked is a workspace test build nothing else uses) and run it again")


def sweep(slot):
    """A landed workspace gate's test build is not reused - the next change to shared code rebuilds it - and at
    sixty gigabytes a slot eleven of them fill a two-terabyte disk. It is removed once the landing is pushed."""
    built = os.path.join(os.path.realpath(os.path.join(slot, "target")), "checked")
    # Kept while the disk has room: the gate is a type-check now, and a slot that keeps its last one checks the next
    # change in two or three minutes where a cold one takes eight.
    if os.path.isdir(built) and shutil.disk_usage(built).free / 2 ** 30 < 100:
        shutil.rmtree(built, ignore_errors=True)
        print("  removed the slot's workspace test build", flush=True)


CARD_ONLY = ("content/", "crates/cantrip-cards/src/cards/", "scenarios/")
MECHANICS = ("crates/cantrip-mechanics/",)
INERT = ("tools/", ".claude/", "docs/", "decks/", "leagues/")  # nothing a build or a scenario reads


def gate(args, slot, wide):
    """The gate, in the slot. `wide` is the whole of it; without it only what a card landing on main since could
    have broken is run again: the runner (which compiles every card against the change) and the cards' scenarios."""
    env = dict(os.environ, CANTRIP_VERIFY="1")
    if wide == "check":  # shared functions were added on main: the type-check says whether the two still fit
        args = argparse.Namespace(**{**vars(args), "dotnet": False, "also": []})
    elif not wide:
        args = argparse.Namespace(**{**vars(args), "workspace": False, "dotnet": False, "also": []})
    if args.workspace:
        t = time.time()
        run(["cargo", "check", "--profile", "checked", "--workspace", "--tests"], slot, env, check=True)
        step("the workspace and its tests type-check", t)
    if args.dotnet:
        t = time.time()
        run(["dotnet", "build", os.path.join("dotnet", "Cantrip.sln"), "-v", "q", "--nologo"], slot, check=True)
        step("the .NET solution builds", t)
    if args.card:
        t = time.time()
        run(["cargo", "build", "--profile", "cards", "-p", "cantrip-script", "--bin", "corpus"], slot, env, check=True)
        step("the scenario runner builds", t)
        corpus = os.path.join(slot, "target", "cards", "corpus.exe" if os.name == "nt" else "corpus")
        for card in args.card:
            out = run([corpus, "--card", card, "--brief"], slot, env)
            last = (out.stdout.strip().splitlines() or [""])[-1]
            ran = re.search(r"(\d+) pass, (\d+) fail", last)
            if out.returncode or not ran or int(ran.group(1)) == 0 or int(ran.group(2)):
                raise SystemExit(f"GATE FAILED: {card}: {last}\n{(out.stdout + out.stderr)[-3000:]}")
            print(f"  {card}: {last}", flush=True)
        # The cards crate's own checks read every card at once (token names against the texts, X restrictions, how
        # instructions are written): a card can break one without any of its scenarios failing, and each takes
        # well under a second once built. They link against the cards build the runner just made.
        t = time.time()
        p = run(["cargo", "test", "--profile", "cards", "-p", "cantrip-cards", "--test", "*"], slot, env)
        tallies = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", p.stdout)
        if p.returncode or not tallies or any(int(b) for _, b in tallies):
            raise SystemExit(f"GATE FAILED: the cards crate's checks\n{(p.stdout + p.stderr)[-4000:]}")
        step(f"the cards crate's checks: {sum(int(a) for a, _ in tallies)} passed in {len(tallies)} test binaries", t)
        at_a_table(slot, env)
    harness_tests(args, slot, env)
    for command in args.also:
        t = time.time()
        p = subprocess.run(command, cwd=slot, env=env, shell=True, capture_output=True, text=True, encoding="utf-8",
                           errors="replace")
        if p.returncode:
            raise SystemExit(f"GATE FAILED ({p.returncode}): {command}\n{(p.stdout + p.stderr)[-3000:]}")
        # A test run ends on its emptiest section (the doc-tests' "0 passed"): show the totals, not the last line.
        tallies = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", p.stdout)
        shown = (f"{sum(int(a) for a, _ in tallies)} passed, {sum(int(b) for _, b in tallies)} failed in "
                 f"{len(tallies)} test binaries" if tallies else (p.stdout.strip().splitlines() or ["ok"])[-1][:120])
        step(f"{command}: {shown}", t)



# The harness's test files a `--workspace` landing always runs: the broadest of those that are no card's alone. Half a minute.
BROAD_TESTS = ("cost_bans", "real_cards")
# More files than this naming the landed cards are the chunk run's: each is a binary to link.
MOST_NAMED_TESTS = 10


def harness_tests(args, slot, env):
    """The test files of cantrip-script that name a landed card, and with `--workspace` the broad ones too. They aren't
    scenarios, so nothing else of the gate runs them: six of them were red on main for up to six days (#4224)."""
    folder = os.path.join(slot, "crates", "cantrip-script", "tests")
    files = {}
    for where, _, names in os.walk(folder):
        for name in names:
            if name.endswith(".rs"):
                path = os.path.join(where, name)
                binary = os.path.relpath(path, folder).split(os.sep)[0].removesuffix(".rs")
                with open(path, encoding="utf-8") as f:
                    files[binary] = files.get(binary, "") + f.read()
    # A folder is a test of its own only with a `main.rs`; the others are modules the tests share.
    files = {b: text for b, text in files.items()
             if any(os.path.exists(os.path.join(folder, at)) for at in (f"{b}.rs", os.path.join(b, "main.rs")))}
    # Those called after a card first: the others may only have it in a deck.
    slugs = [re.sub(r"[^a-z0-9]+", "_", card.lower().replace("'", "")) for card in args.card or ()]
    named = sorted((b for b, text in files.items() if any(card in text for card in args.card or ())),
                   key=lambda b: (not any(b.startswith(slug) for slug in slugs), b))
    if len(named) > MOST_NAMED_TESTS:
        print(f"  {len(named)} test files name these cards; the first {MOST_NAMED_TESTS} are run, not: "
              + ", ".join(named[MOST_NAMED_TESTS:]), flush=True)
        named = named[:MOST_NAMED_TESTS]
    wanted = sorted({*named, *(b for b in BROAD_TESTS if args.workspace and b in files)})
    if not wanted:
        return
    t = time.time()
    p = run(["cargo", "test", "--profile", "cards", "-p", "cantrip-script", "--no-fail-fast",
             *(part for b in wanted for part in ("--test", b))], slot, env)
    tallies = re.findall(r"test result: \w+\. (\d+) passed; (\d+) failed", p.stdout)
    if p.returncode or len(tallies) != len(wanted):
        raise SystemExit(f"GATE FAILED: the harness's tests ({', '.join(wanted)})\n{(p.stdout + p.stderr)[-4000:]}")
    step(f"the harness's tests ({', '.join(wanted)}): {sum(int(a) for a, _ in tallies)} passed", t)


# Windows holds an environment variable to about 32,000 characters.
TABLE_NAMES = 24000


def at_a_table(slot, env):
    """The scenarios the slot's commits add or edit, played at a hosted table with Bot1's seat driven from its prompts."""
    changed = git("diff", "--name-only", "--diff-filter=AMR", "origin/main...HEAD", "--", "scenarios", cwd=slot).splitlines()
    names = []
    for path in changed:
        if path.endswith(".cantrip"):
            with open(os.path.join(slot, path), encoding="utf-8") as f:
                if "# Known bug:" not in f.read():  # expected to fail, and passed over at a table
                    names.append(os.path.basename(path)[:-len(".cantrip")])
    t = time.time()
    batches = [[]]
    for name in names:
        if sum(len(n) + 1 for n in batches[-1]) + len(name) > TABLE_NAMES:
            batches.append([])
        batches[-1].append(name)
    for batch in filter(None, batches):
        p = run(["cargo", "test", "--profile", "cards", "-p", "cantrip-host", "--test", "scenarios_at_a_table",
                 "every_scenario_passes_at_a_table_with_bot1_driven", "--", "--nocapture"], slot,
                dict(env, CANTRIP_SCENARIO=",".join(batch)))
        if p.returncode or f"{len(batch)} of {len(batch)} scenarios played at a table" not in p.stdout:
            raise SystemExit(f"GATE FAILED: the changed scenarios at a hosted table\n{(p.stdout + p.stderr)[-4000:]}")
    if names:
        step(f"{len(names)} changed scenarios pass at a hosted table", t)


def land(args, slot, base, commits):
    try:
        return land_gated(args, slot, base, commits)
    finally:
        if args.workspace:
            sweep(slot)


def land_gated(args, slot, base, commits):
    """The gate passed in the slot; main only merges and pushes - one landing at a time, under a lock that is never
    held across a build.

    A landing that changes shared code has four tries, and each card landed under it costs one (the runner and the
    cards again): three cards passing review while it settled failed a gate that had passed. So while it settles
    it leaves a mark, and a card-only landing waits for the mark to go before it pushes - a quarter of an hour at
    most, and never for a mark nobody has touched in that long (a landing that died)."""
    settling = os.path.join(ROOT, ".git", "cantrip-land-settling")
    if not args.workspace:
        began = time.time()
        while time.time() - began < 900:
            try:
                if time.time() - os.path.getmtime(settling) > 900:
                    break
            except OSError:
                break
            time.sleep(10)
        return land_settled(args, slot, base, commits)
    try:
        return land_settled(args, slot, base, commits, settling)
    finally:
        try:
            os.remove(settling)
        except OSError:
            pass


def land_settled(args, slot, base, commits, settling=None):
    for _ in range(4):
        if settling:
            open(settling, "w").close()
        lock = take_lock()
        try:
            fetch()
            now = git("rev-parse", "origin/main")
            moved = [f for f in git("diff", "--name-only", base, now).splitlines()
                     if not f.startswith(INERT) and not only_comments(base, now, f)]
            if not moved or not args.workspace:
                return merge_and_push(args, commits)
        finally:
            os.remove(lock)
        # origin/main moved under a landing that changes shared code. If only cards landed, the one thing that can
        # have broken is a new card against the change: rebase, build the runner, run the cards again.
        # Another machine lands a card with its new shared function every few minutes: a landing here that ran its
        # whole gate again each time (ten minutes, with the crates' tests) never caught up - three rounds in a row.
        # What moved in `cantrip-mechanics` alone was gated where it landed; here it only has to fit this change:
        # the type-check, the runner and the cards. Anything deeper (the core, the harness, the host) is the whole gate.
        beyond = [f for f in moved if not f.startswith(CARD_ONLY)]
        wide = (True if any(not f.startswith(MECHANICS) for f in beyond) else "check") if beyond else False
        again = {True: "shared code among it: the whole gate again", "check": "shared mechanics among it: the "
                 "type-check, the runner and the cards again", False: "cards only: the runner and the cards again"}[wide]
        print(f"origin/main moved during the gate ({base[:9]} -> {now[:9]}, {again})", flush=True)
        synced = pool("sync", args.lease)
        if "is rebased onto origin/main" not in synced.stdout:
            raise SystemExit(conflict(synced)
                             or "could not rebase the slot again; nothing landed: " + synced.stdout + synced.stderr)
        base = git("rev-parse", "origin/main")
        commits = git("rev-list", "--reverse", f"{base}..HEAD", cwd=slot).split()
        gate(args, slot, wide)
    raise SystemExit("origin/main kept moving under the gate: nothing landed, run it again")


def only_comments(base, now, path):
    """Whether a Rust file's change between two commits touched nothing but comment lines and blank lines: a doc
    comment naming one more card that prints a shared function is no reason to gate a shared-code landing again."""
    if not path.endswith(".rs"):
        return False
    changed = [l[1:].strip() for l in git("diff", "-U0", base, now, "--", path).splitlines()
               if l[:1] in "+-" and not l.startswith(("+++", "---"))]
    return bool(changed) and all(not l or l.startswith("//") for l in changed)


def take_lock(name="cantrip-land.lock", stale=600, patience=900):
    lock = os.path.join(ROOT, ".git", name)
    waited = time.time()
    # Those waiting take the lock in the order they came: each keeps a ticket named for when it began, touched as it
    # waits, and only the oldest live ticket may take the lock. Without it whoever polled first won, and a landing
    # that had waited an hour was passed by one that had just started.
    queue = lock + ".queue"
    os.makedirs(queue, exist_ok=True)
    ticket = os.path.join(queue, f"{time.time():017.3f}-{os.getpid()}")
    open(ticket, "w").close()
    try:
        return wait_for_lock(lock, queue, ticket, name, stale, patience, waited)
    finally:
        try:
            os.remove(ticket)
        except OSError:
            pass


def wait_for_lock(lock, queue, ticket, name, stale, patience, waited):
    while True:
        os.utime(ticket)
        ahead = False
        for other in sorted(os.listdir(queue)):
            path = os.path.join(queue, other)
            if path == ticket:
                break
            try:
                if time.time() - os.path.getmtime(path) > 30:  # its waiter died: it touches the ticket every 2 s
                    os.remove(path)
                else:
                    ahead = True
                    break
            except OSError:
                continue
        if ahead:
            if time.time() - waited > patience:
                raise SystemExit(f"waited {patience // 60} minutes in line for {name}: nothing landed")
            time.sleep(2)
            continue
        try:
            os.close(os.open(lock, os.O_CREAT | os.O_EXCL | os.O_WRONLY))
            return lock
        except FileExistsError:
            try:
                dead = time.time() - os.path.getmtime(lock) > stale  # a landing that died holding it
            except OSError:
                continue
            if dead:
                os.remove(lock)
            elif time.time() - waited > patience:
                raise SystemExit(f"another landing has held {name} for {patience // 60} minutes: nothing landed")
            else:
                time.sleep(2)


def merge_and_push(args, commits):
    # Edits under way in the main checkout (a tool being worked on) are left alone and do not hold a landing, unless
    # they are to a file the landing changes.
    dirty = {l[3:].strip().strip('"') for l in git("status", "--porcelain", "--untracked-files=no").splitlines()}
    touched = set()
    for c in commits:
        touched |= set(git("show", "--name-only", "--format=", c).splitlines())
    if dirty & touched:
        raise SystemExit("the main checkout has uncommitted changes to files this landing changes "
                         f"({', '.join(sorted(dirty & touched))}): nothing landed")
    if git("rev-parse", "--abbrev-ref", "HEAD") != "main":
        raise SystemExit("the main checkout is not on main: nothing landed")
    fetch()
    if git("rev-list", "origin/main..main"):
        raise SystemExit("main holds commits that are not on origin/main (another landing in flight?): nothing landed")
    git("merge", "-q", "--ff-only", "origin/main")
    for c in commits:
        if run(["git", "cherry-pick", c], ROOT).returncode:
            run(["git", "cherry-pick", "--abort"], ROOT)
            git("reset", "-q", "--keep", "origin/main")
            raise SystemExit(f"{c[:9]} does not apply on origin/main as it is now: nothing landed, sync and run again")
    head = git("rev-parse", "--short", "HEAD")  # the landing's own last commit, read before anything else can follow it
    pushed = run(["git", "push", "origin", "main"], ROOT)
    if pushed.returncode:
        git("reset", "-q", "--keep", "origin/main")
        raise SystemExit(f"the push was refused; nothing landed, run it again:\n{pushed.stderr[-600:]}")
    print(f"LANDED and pushed: {head}", flush=True)
    for issue in args.issue:
        logged = run([sys.executable, os.path.join(HERE, "card-issues.py"), "log", issue, "landed", "--commit", head],
                     ROOT)
        print("  " + (logged.stdout.strip().splitlines() or [logged.stderr.strip()])[-1])
    for lease in ([] if args.keep else [args.lease]) + args.joined:
        released = pool("release", lease)
        if released.returncode or "Released" not in released.stdout:
            released = pool("release", lease, "--discard", "--reason", f"landed-as-{head}")
        print("  " + (released.stdout.strip().splitlines() or [released.stderr.strip()])[-1])
    return 0


if __name__ == "__main__":
    sys.exit(main())
