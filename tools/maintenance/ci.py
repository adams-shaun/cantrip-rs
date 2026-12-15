#!/usr/bin/env python3
"""The landing loop: reviewed changes are queued, and one loop lands them in batches, each batch tested by one full run.

    python tools/maintenance/ci.py queue <lease> --issue N [--issue M] [--card "Name"] [--dotnet]
    python tools/maintenance/ci.py run [--lease L] [--once]        (in the background; one loop per repository)
    python tools/maintenance/ci.py status
    python tools/maintenance/ci.py stop
    python tools/maintenance/ci.py release                         (the loop's slot back to the pool, while it is stopped)
    python tools/maintenance/ci.py restore <id> <lease>            (an ejected change's commits into a lease's slot)
    python tools/maintenance/ci.py drop <id> --reason "..."        (a queued or ejected change, given up)

An author and a reviewer run only what says something about their change (a card, its own scenarios); once the review
passes, the coordinator `queue`s the lease: the slot is rebased onto origin/main, its commits are kept on a ref of their
own (`refs/ci/ready/<id>`, with its issues, cards and the time it was queued in the loop's state), and the lease is
released, so the slot takes the next card at once. Nothing is tested at queue time.

`run` is the only full run and the only thing that pushes code. It holds a lease of its own (`--lease`, else the one it
held last, else a new one, taken when its first batch needs it) and keeps it until `release`, so its slot's build stays
warm, and repeats, for as long as changes are queued:

- the batch: origin/main with every queued change picked onto it in queue order (`git rebase --onto`). A change that
  does not apply is ejected as conflicted (its ref kept, under `refs/ci/ejected/<id>`) and the rest go on; a change
  whose commits are all on origin/main already is dropped as landed.
- the full run, once for the batch, as `tools\\test.cmd /engine` with no wall-clock test: `cargo check --profile
  checked --workspace --tests`, then `cargo test --profile checked --workspace --no-fail-fast` with `CANTRIP_VERIFY=1`
  (every crate's tests; the scenario corpus is cantrip-script's `scenarios` test, one test per scenario file, run on
  every core and played again with its seats driven - the corpus runner plays them on one thread and drives no seat).
  When a change touched `dotnet/` or the host, also the native host's build, `dotnet build` of the solution and its
  .NET tests that do not run on the wall clock (test.cmd's default filter). A batch that touches nothing a build reads
  (docs, tools) runs nothing.
- green: fetch; if origin/main moved meanwhile the batch is rebased onto it, and run again if code moved (anything but
  docs, tools, decks and leagues). Then it is pushed (`<tip>:main`, fast-forward only, from the loop's slot - the main
  checkout is never touched), each `--issue` is logged `landed` with its own change's last commit, and the refs go.
- red: each failing test is run again, alone, on origin/main (a test failing there is main's, logged MAIN BROKEN, and
  holds nothing), then on the whole batch (one that passes now is logged FLAKY and holds nothing), then bisected over
  the batch's prefixes: the first prefix that fails it names the change that broke it. That change is ejected (its
  ref under `refs/ci/ejected/<id>`, the failing tests and their output in `.git/cantrip-ci/reports/<id>.txt`), and
  the search goes on over the rest until the tests that failed pass. The rest then lands. A failure that stopped the
  run early (the type-check, the test build) sends the rest through the whole run again once its culprit is out; one
  that is main's own holds the batch until origin/main moves.
- every event is one line in `.git/cantrip-ci/log.txt` (watch it with Monitor): BATCH, LANDED, EJECTED, MAIN BROKEN,
  FLAKY, ERROR, WAITING. An error (a build that named no test, a full disk, git refusing) ends that attempt with its
  reason, the changes stay queued, and the loop waits for the queue or origin/main to change - at most a quarter of an
  hour - before it tries again. With nothing queued it waits quietly, looking at one file every few seconds.

`status` lists the loop, the batch running and its stage, the queue, what was ejected and why, and what landed last.
`stop` ends the loop between batches (or while it waits); a loop killed mid-batch leaves its changes queued.

An ejected change goes back to an author: `restore <id> <lease>` puts its commits into a fresh lease's slot (the
report names the tests), the fix is reviewed like any other, and the lease is queued again.

This replaces `card-land.py`, which still works for work in flight.
"""

import argparse
import contextlib
import datetime
import importlib.util
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
import traceback

sys.dont_write_bytecode = True  # no __pycache__ left in tools/maintenance
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

HERE = os.path.dirname(os.path.abspath(__file__))

# Paths nothing a build or a test reads: a batch of nothing else runs nothing, and origin/main moving by these alone
# does not run a batch again.
INERT = ("tools/", ".claude/", "docs/", "decks/", "leagues/")
# Paths whose change runs the .NET side too: the client and server, and the host they drive.
DOTNET = ("dotnet/", "crates/cantrip-host/")
REBASES = 3  # times origin/main may move with code under a green batch before the batch goes back in line
ERROR_PAUSE = 900  # seconds an attempt that ended in an error waits before the same queue is tried again
POLL = 5.0  # seconds between looks at the queue while waiting
MAIN_POLL = 300.0  # seconds between fetches while the batch waits for origin/main to be fixed
HEARTBEAT = 20.0
LIVE = 120.0  # a loop whose heartbeat is older than this is dead
LANDED_KEEP = 100
OUTPUT_KEEP = 20000  # characters of one test's output kept in a report
ROOM_GB = 70  # free space a full run needs: the workspace's test build is some sixty gigabytes


class Refused(Exception):
    """A command the loop says no to; the message says why."""


class InfraError(Exception):
    """A run that could not say anything about the changes: it ends the attempt, and nobody is ejected."""


def stamp():
    return datetime.datetime.now().astimezone().isoformat(timespec="seconds")


def git(cwd, *args, check=True, env=None):
    p = subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True, encoding="utf-8", errors="replace",
                       env=dict(os.environ, GIT_EDITOR="true", GIT_SEQUENCE_EDITOR="true", **(env or {})))
    if check and p.returncode:
        raise InfraError(f"git {' '.join(args)} failed in {cwd}:\n{(p.stderr or p.stdout).strip()[-2000:]}")
    return p.stdout.strip() if check else p


def common_dir(start):
    common = git(start, "rev-parse", "--path-format=absolute", "--git-common-dir")
    return os.path.normpath(common)


def load_tool(name):
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), os.path.join(HERE, f"{name}.py"))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


# --- running a command -----------------------------------------------------------------------------------------------

def kill_tree(proc):
    if os.name == "nt":
        subprocess.run(["taskkill", "/F", "/T", "/PID", str(proc.pid)], capture_output=True)
    else:
        with contextlib.suppress(OSError):
            os.killpg(proc.pid, signal.SIGKILL)


def run_to_file(args, cwd, path, env=None, timeout=None):
    """Runs a command with its output and errors, interleaved as they came, in a file. Returns (exit code or None on a
    timeout, the output). A timed-out command is killed with every process it started (a hung test binary under cargo)."""
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", errors="replace") as out:
        out.write(f"$ {' '.join(args)}\n")
        out.flush()
        kw = {"start_new_session": True} if os.name != "nt" else {}
        proc = subprocess.Popen(args, cwd=cwd, env=env, stdout=out, stderr=subprocess.STDOUT, **kw)
        try:
            code = proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            kill_tree(proc)
            proc.wait()
            code = None
    with open(path, encoding="utf-8", errors="replace") as f:
        return code, f.read()


def tail(text, n=OUTPUT_KEEP):
    return text if len(text) <= n else "...\n" + text[-n:]


# --- the full run ----------------------------------------------------------------------------------------------------

class Result:
    """What a full run found: each failing test by key, with its output, and whether the run got to the end (a
    type-check or test build that failed stops it before the tests)."""

    def __init__(self, failures=None, complete=True):
        self.failures = dict(failures or {})
        self.complete = complete


TEST_LINE = re.compile(r"^test (.+?) \.\.\. (ok|FAILED|ignored.*)$")
HUNG_LINE = re.compile(r"^test (.+?) has been running for over \d+ seconds$")
RUNNING_LINE = re.compile(r"^\s*Running (?:unittests )?(.+?) \((.+?)\)\s*$")
DOCTESTS_LINE = re.compile(r"^\s*Doc-tests (\S+)\s*$")
DOTNET_FAILED = re.compile(r"^\s*Failed (\S+?)(?:\(.*\))? \[")
NO_TARGET = re.compile(r"no (?:test|bin|library|lib) targets? (?:named|found)|did not match any packages|"
                       r"package(?:\(s\))? `[^`]*` not found|no library targets found")


class CargoSuite:
    """The full run of the Rust workspace and, when asked, the .NET solution; and any of its tests run again by key.

    Keys: `check` (the workspace type-check), `build` (the test build), `cargo:<package>:<target>:<test>` (target
    `lib`, `doc`, `bin=<name>` or `test=<name>`), `dotnet-build`, `dotnet:<fully qualified name>`."""

    def __init__(self, full_timeout=4 * 3600, retest_timeout=3600, room_gb=ROOM_GB):
        self.full_timeout, self.retest_timeout, self.room_gb = full_timeout, retest_timeout, room_gb

    @staticmethod
    def env():
        return dict(os.environ, CANTRIP_VERIFY="1", MSBUILDDISABLENODEREUSE="1")

    def room(self, tree):
        target = os.path.realpath(os.path.join(tree, "target"))
        free = shutil.disk_usage(target if os.path.exists(target) else tree).free / 2 ** 30
        if free < self.room_gb:
            raise InfraError(f"only {free:.0f} GB free where {target} is; a full run needs about {self.room_gb}")

    def full(self, tree, engine, dotnet, outdir, stage):
        self.room(tree)
        result = Result()
        if engine:
            stage("type-check")
            code, text = run_to_file(["cargo", "check", "--profile", "checked", "--workspace", "--tests"], tree,
                                     os.path.join(outdir, "check.txt"), self.env(), self.full_timeout)
            if code != 0:
                return Result({"check": tail(compile_errors(text))}, complete=False)
            stage("engine tests (build and run)")
            code, text = run_to_file(["cargo", "test", "--profile", "checked", "--workspace", "--no-fail-fast"], tree,
                                     os.path.join(outdir, "test.txt"), self.env(), self.full_timeout)
            failures, built = parse_cargo_test(text, targets_of(tree), timed_out=code is None)
            if not built:
                return Result({"build": tail(compile_errors(text))}, complete=False)
            if code and not failures:
                raise InfraError(f"cargo test failed ({'timed out' if code is None else code}) and named no failing "
                                 f"test: {os.path.join(outdir, 'test.txt')}")
            result.failures.update(failures)
        if dotnet:
            stage("dotnet build")
            built, text = self.dotnet_build(tree, outdir)
            if not built:
                result.failures["dotnet-build"] = tail(text)
                result.complete = False
                return result
            stage("dotnet tests")
            code, text = run_to_file(["dotnet", "test", os.path.join("dotnet", "Cantrip.sln"), "--no-build", "--nologo",
                                      "--filter", "Category!=WallClock&FullyQualifiedName!~Cantrip.Client.Web.Tests"],
                                     tree, os.path.join(outdir, "dotnet-test.txt"), self.env(), self.full_timeout)
            failures = parse_dotnet_test(text)
            if code and not failures:
                raise InfraError(f"dotnet test failed ({'timed out' if code is None else code}) and named no failing "
                                 f"test: {os.path.join(outdir, 'dotnet-test.txt')}")
            result.failures.update(failures)
        return result

    def dotnet_build(self, tree, outdir):
        # The .NET tests that play a table start the native host the cards profile built last (test.cmd does the same).
        code, host = run_to_file(["cargo", "build", "--profile", "cards", "-p", "cantrip-host"], tree,
                                 os.path.join(outdir, "host-build.txt"), self.env(), self.full_timeout)
        if code != 0:
            return False, compile_errors(host)
        code, text = run_to_file(["dotnet", "build", os.path.join("dotnet", "Cantrip.sln"), "-v", "q", "--nologo"],
                                 tree, os.path.join(outdir, "dotnet-build.txt"), self.env(), self.full_timeout)
        return code == 0, text

    def retest(self, tree, keys, outdir, stage):
        """The keys that still fail in `tree`, each with its output. A test that does not exist there passes."""
        failing = {}
        keys = sorted(keys)
        n = len(os.listdir(outdir)) if os.path.isdir(outdir) else 0

        def file(label):
            return os.path.join(outdir, f"{n:03d}-{re.sub(r'[^A-Za-z0-9_.=-]+', '_', label)[:60]}.txt")

        if "check" in keys:
            code, text = run_to_file(["cargo", "check", "--profile", "checked", "--workspace", "--tests"], tree,
                                     file("check"), self.env(), self.retest_timeout)
            if code != 0:
                failing["check"] = tail(compile_errors(text))
        if "build" in keys:
            code, text = run_to_file(["cargo", "test", "--profile", "checked", "--workspace", "--no-run"], tree,
                                     file("build"), self.env(), self.retest_timeout)
            if code != 0:
                failing["build"] = tail(compile_errors(text))
        groups = {}
        for key in keys:
            if key.startswith("cargo:"):
                _, package, target, name = key.split(":", 3)
                groups.setdefault((package, target), []).append(name)
        for (package, target), names in sorted(groups.items()):
            if package == "?":  # a binary the run's `Running` line did not tie to a target: every one, filtered
                select = ["--workspace", "--doc"] if target == "doc" else ["--workspace", "--lib", "--bins", "--tests"]
            else:
                select = ["-p", package, *({"lib": ["--lib"], "doc": ["--doc"]}.get(target)
                                           or [f"--{target.split('=')[0]}", target.split("=", 1)[1]])]
            code, text = run_to_file(["cargo", "test", "--profile", "checked", *select,
                                      "--no-fail-fast", "--", "--exact", *names], tree,
                                     file(f"{package}-{target}"), self.env(), self.retest_timeout)
            found = {}
            for key, out in parse_cargo_test(text, None, timed_out=code is None)[0].items():
                found[key.split(":", 3)[3]] = out
            for name in names:
                if name in found:
                    failing[f"cargo:{package}:{target}:{name}"] = found[name]
            if code and not found and not NO_TARGET.search(text):
                for name in names:  # it did not build here, or died: every test of the run fails with it
                    failing[f"cargo:{package}:{target}:{name}"] = tail(compile_errors(text))
        dotnet = [key.split(":", 1)[1] for key in keys if key.startswith("dotnet:")]
        if dotnet or "dotnet-build" in keys:
            built, text = self.dotnet_build(tree, outdir)
            if not built:
                for key in keys:
                    if key == "dotnet-build" or key.startswith("dotnet:"):
                        failing[key] = tail(text)
            elif dotnet:
                code, text = run_to_file(["dotnet", "test", os.path.join("dotnet", "Cantrip.sln"), "--no-build",
                                          "--nologo", "--filter", "|".join(f"FullyQualifiedName={t}" for t in dotnet)],
                                         tree, file("dotnet-test"), self.env(), self.retest_timeout)
                found = parse_dotnet_test(text)
                failing.update({k: v for k, v in found.items() if k in keys})
                if code and not found:
                    failing.update({f"dotnet:{t}": tail(text) for t in dotnet})
        return failing


def compile_errors(text):
    """The compiler's errors out of a build's output (rustc ends each diagnostic with a blank line), or its end when
    it has none."""
    blocks = [b for b in re.split(r"\n\s*\n", text) if re.match(r"\s*error(?:\[E\d+\])?:", b)]
    return tail("\n\n".join(blocks) if blocks else text)


def targets_of(tree):
    """The workspace's test targets, by the name its test binary is built under and its source path: the `Running`
    line of `cargo test` names only the binary and the source file, relative to the package."""
    p = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"], cwd=tree, capture_output=True,
                       text=True, encoding="utf-8", errors="replace")
    if p.returncode:
        return {}
    found = {}
    for package in json.loads(p.stdout)["packages"]:
        home = os.path.dirname(package["manifest_path"])
        for target in package["targets"]:
            kind = target["kind"][0]
            select = ("lib" if kind in ("lib", "rlib", "cdylib", "dylib", "proc-macro", "staticlib") else
                      f"bin={target['name']}" if kind == "bin" else f"test={target['name']}" if kind == "test" else None)
            if not select:
                continue
            source = os.path.relpath(target["src_path"], home).replace("\\", "/")
            found[(target["name"].replace("-", "_"), source)] = (package["name"], select)
            if select == "lib":
                found[("doc", target["name"].replace("-", "_"))] = (package["name"], "doc")
    return found


def parse_cargo_test(text, targets, timed_out=False):
    """The failing tests of a `cargo test` run, by key, with each one's output; and whether the tests were built (a
    compile error stops cargo before it runs any). With `targets` None the run was one target's, and the keys carry
    only the test's name (`cargo:?:?:<name>`). A test that was running when a timed-out run was killed fails as hung."""
    failing, outputs, running = {}, {}, {}
    current = ("?", "?")
    started = False
    lines = text.splitlines()
    for i, line in enumerate(lines):
        m = RUNNING_LINE.match(line)
        if m:
            started = True
            source = m.group(1).replace("\\", "/")
            binary = re.sub(r"-[0-9a-f]{8,}$", "", os.path.splitext(os.path.basename(m.group(2)))[0])
            current = lookup(targets, binary, source)
            continue
        m = DOCTESTS_LINE.match(line)
        if m:
            started = True
            current = (targets or {}).get(("doc", m.group(1)), ("?", "doc")) if targets is not None else ("?", "doc")
            continue
        m = TEST_LINE.match(line)
        if m:
            running.pop((current, m.group(1)), None)
            if m.group(2) == "FAILED":
                failing[(current, m.group(1))] = ""
            continue
        m = HUNG_LINE.match(line)
        if m:
            running[(current, m.group(1))] = True
            continue
        m = re.match(r"^---- (.+?) stdout ----$", line)
        if m:
            body = []
            for later in lines[i + 1:]:
                if later.startswith("---- ") or later in ("failures:", "successes:"):
                    break
                body.append(later)
            outputs[(current, m.group(1))] = "\n".join(body).strip()
    if timed_out:
        for where in running:
            failing[where] = "hung: still running when the run was stopped at its time limit"
    keys = {}
    for (target, name), why in failing.items():
        keys[f"cargo:{target[0]}:{target[1]}:{name}"] = tail(outputs.get((target, name)) or why or "(no output)")
    built = started or not re.search(r"^error(?:\[E\d+\])?:|could not compile", text, re.M)
    return keys, built


def lookup(targets, binary, source):
    if targets is None:
        return ("?", "?")
    if (binary, source) in targets:
        return targets[(binary, source)]
    by_source = [v for (b, s), v in targets.items() if s == source and b != "doc"]
    if len(by_source) == 1:
        return by_source[0]
    by_name = [v for (b, s), v in targets.items() if b == binary]
    return by_name[0] if len(by_name) == 1 else ("?", "?")


def parse_dotnet_test(text):
    """The failing tests of a `dotnet test` run, by key, each with the lines its failure printed."""
    found = {}
    for m in map(DOTNET_FAILED.match, text.splitlines()):
        if m:
            at = text.find(f"Failed {m.group(1)}")
            found[f"dotnet:{m.group(1)}"] = text[at:at + 4000]
    return found


# --- the loop's state ------------------------------------------------------------------------------------------------

class Ci:
    """The queue, the loop and its state, for one repository. `suite` and `log_issue` are replaced by the tests; `slot`
    is the worktree the loop builds in."""

    def __init__(self, common, slot=None, suite=None, log_issue=None, out=None, remote="origin", branch="main",
                 poll=POLL, slot_provider=None):
        self.common = common
        self.dir = os.path.join(common, "cantrip-ci")
        os.makedirs(self.dir, exist_ok=True)
        self.state_path = os.path.join(self.dir, "state.json")
        self.lock_path = self.state_path + ".lock"
        self.log_path = os.path.join(self.dir, "log.txt")
        self.loop_path = os.path.join(self.dir, "loop.json")
        self.stop_path = os.path.join(self.dir, "stop")
        self.slot = slot
        self.slot_provider = slot_provider  # (lease, path) of the loop's slot, asked for when a first batch needs it
        self.beat = {}
        self.suite = suite or CargoSuite()
        self.log_issue = log_issue or self.card_issues_log
        self.out = out or (lambda line: print(line, flush=True))
        self.remote, self.branch = remote, branch
        self.poll = poll
        self.main_failures = {}  # base sha -> {key: failing there?}: a test run again on main once per base

    # --- state, under a lock --------------------------------------------------------------------------------------

    def read(self):
        for attempt in range(20):
            try:
                with open(self.state_path, encoding="utf-8") as f:
                    state = json.load(f)
                break
            except FileNotFoundError:
                state = {}
                break
            except (PermissionError, json.JSONDecodeError):
                if attempt == 19:
                    raise
                time.sleep(0.05)
        state.setdefault("next", 1)
        state.setdefault("batches", 0)
        for key in ("queue", "ejected"):
            state.setdefault(key, {})
        state.setdefault("landed", [])
        state.setdefault("batch", None)
        state.setdefault("held", None)
        return state

    @contextlib.contextmanager
    def locked(self):
        deadline = time.monotonic() + 30
        while True:
            try:
                os.close(os.open(self.lock_path, os.O_CREAT | os.O_EXCL | os.O_WRONLY))
                break
            except FileExistsError:
                with contextlib.suppress(FileNotFoundError):
                    if time.time() - os.path.getmtime(self.lock_path) > 120:
                        os.remove(self.lock_path)
                        continue
                if time.monotonic() > deadline:
                    raise Refused(f"the landing loop's state lock {self.lock_path} has been held for 30 s; try again")
                time.sleep(0.05)
        try:
            state = self.read()
            yield state
            state["landed"] = state["landed"][-LANDED_KEEP:]
            temp = f"{self.state_path}.{os.getpid()}.tmp"
            with open(temp, "w", encoding="utf-8") as f:
                json.dump(state, f, indent=1, sort_keys=True)
            for attempt in range(50):
                try:
                    os.replace(temp, self.state_path)
                    break
                except PermissionError:
                    if attempt == 49:
                        raise
                    time.sleep(0.05)
        finally:
            os.remove(self.lock_path)

    def event(self, kind, text):
        """One line of the log a coordinator watches."""
        line = f"{stamp()} {kind} {text}"
        with open(self.log_path, "a", encoding="utf-8") as f:
            f.write(line + "\n")
        self.out(line)

    # --- queue ----------------------------------------------------------------------------------------------------

    def enqueue(self, tree, base, head, issues=(), cards=(), dotnet=False, source=""):
        """Keeps base..head on a ref of its own and puts it in the queue. Returns the change's id."""
        commits = git(tree, "rev-list", "--reverse", f"{base}..{head}").split()
        if not commits:
            raise Refused(f"{source or tree} holds no commit that is not on origin/main: nothing to queue")
        subjects = git(tree, "log", "--reverse", "--format=%s", f"{base}..{head}").splitlines()
        with self.locked() as state:
            n = state["next"]
            state["next"] = n + 1
            label = (cards[0] if cards else f"issue {issues[0]}" if issues else subjects[0]).lower()
            change = f"{n}-{re.sub(r'[^a-z0-9]+', '-', label).strip('-')[:40]}"
            git(tree, "update-ref", f"refs/ci/ready/{change}", head)
            state["queue"][change] = {"id": change, "n": n, "base": base, "head": head, "commits": len(commits),
                                      "subjects": subjects, "issues": [str(i) for i in issues], "cards": list(cards),
                                      "dotnet": bool(dotnet), "queued": stamp(), "source": source}
        self.event("QUEUED", f"{change}: {describe(state['queue'][change])}")
        return change

    def queue_lease(self, lease, issues, cards, dotnet):
        """The coordinator's command: the lease's slot is rebased onto origin/main, its commits queued, the lease
        released."""
        worktrees = load_tool("worktrees")
        pool = worktrees.Pool(root=os.path.dirname(self.common))
        state = pool.read()
        if lease not in state["leases"]:
            raise Refused(f"no lease {lease}: it was released, or never was (tools\\worktree.cmd status)")
        slot = state["leases"][lease]["slot"]
        path = pool.path(slot)
        try:
            synced = pool.sync(lease)
        except worktrees.Refused as e:
            raise Refused(str(e))
        if "stopped on a conflict" in synced:
            files = git(path, "diff", "--name-only", "--diff-filter=U").split()
            git(path, "rebase", "--abort", check=False)
            raise Refused(f"{slot}'s commits conflict with origin/main in: {', '.join(files) or '(see git)'}\n"
                          "nothing was queued; the rebase was taken back. An agent in the slot rebases it, resolves "
                          "and runs its card's scenarios; then queue it again.")
        base = git(path, "rev-parse", f"{self.remote}/{self.branch}")
        head = git(path, "rev-parse", "HEAD")
        change = self.enqueue(path, base, head, issues, cards, dotnet, source=f"{slot}, lease {lease}")
        try:
            released = pool.release(lease, discard=True, reason=f"queued for the landing loop as {change}")
        except worktrees.Refused as e:
            released = f"The lease was not released: {e}"
        return f"Queued {change}: refs/ci/ready/{change}.\n{released}"

    def drop(self, change, reason):
        with self.locked() as state:
            entry = state["queue"].pop(change, None) or state["ejected"].pop(change, None)
            if not entry:
                raise Refused(f"no queued or ejected change {change} (ci.py status)")
            if state["batch"] and change in state["batch"]["items"]:
                raise Refused(f"{change} is in the batch running now; drop it once the batch is over")
        for kind in ("ready", "ejected"):
            git(self.common, "update-ref", "-d", f"refs/ci/{kind}/{change}", check=False)
        self.event("DROPPED", f"{change}: {reason}")
        return f"Dropped {change}."

    def restore(self, change, lease):
        """An ejected change's commits into a lease's slot, for an author to fix: the slot must be clean and on
        origin/main."""
        worktrees = load_tool("worktrees")
        pool = worktrees.Pool(root=os.path.dirname(self.common))
        state = pool.read()
        if lease not in state["leases"]:
            raise Refused(f"no lease {lease}")
        if pool.member_of(state, lease)[1]:
            raise Refused("the slot has a member; restore before its agent joins")
        entry = self.read()["ejected"].get(change)
        if not entry:
            raise Refused(f"no ejected change {change} (ci.py status)")
        path = pool.path(state["leases"][lease]["slot"])
        if pool.dirty(path) or git(path, "rev-list", f"{self.remote}/{self.branch}..HEAD"):
            raise Refused("the slot is not clean on origin/main: restore into a fresh lease")
        git(path, "reset", "-q", "--hard", f"refs/ci/ejected/{change}")
        with self.locked() as state:
            state["ejected"].pop(change, None)
        git(self.common, "update-ref", "-d", f"refs/ci/ejected/{change}", check=False)
        self.event("RESTORED", f"{change} into {state_slot(pool, lease)} for a fix")
        report = entry.get("report")
        return (f"{change}'s {entry['commits']} commit(s) are in the slot, on the base it was queued on (the author "
                f"rebases). Why it was ejected: {entry['reason']}" + (f"\nThe report: {report}" if report else ""))

    # --- the loop -------------------------------------------------------------------------------------------------

    def loop_alive(self):
        try:
            with open(self.loop_path, encoding="utf-8") as f:
                loop = json.load(f)
        except (FileNotFoundError, json.JSONDecodeError):
            return None
        return loop if time.time() - os.path.getmtime(self.loop_path) < LIVE else None

    def run(self, once=False, lease=None):
        alive = self.loop_alive()
        if alive and alive.get("pid") != os.getpid():
            raise Refused(f"a landing loop is already running (pid {alive['pid']}, since {alive['since']})")
        with contextlib.suppress(FileNotFoundError):
            os.remove(self.stop_path)
        beat = self.beat = {"pid": os.getpid(), "since": stamp(), "slot": self.slot, "lease": lease}
        done = threading.Event()

        def heartbeat():
            while not done.is_set():
                with contextlib.suppress(OSError):  # a `status` reading it at that moment
                    with open(self.loop_path, "w", encoding="utf-8") as f:
                        json.dump(beat, f)
                done.wait(HEARTBEAT)

        thread = threading.Thread(target=heartbeat, daemon=True)
        thread.start()
        with self.locked() as state:
            interrupted = state["batch"]
            state["batch"] = None
        if interrupted:
            self.event("ERROR", f"{interrupted['id']} was cut off ({interrupted['stage']}); its changes are still queued")
        if self.slot:
            self.tidy_slot()  # a loop killed mid-batch may have left a rebase half done
        self.event("STARTED", f"the landing loop, in {self.slot or 'no slot yet: it takes a lease for its first batch'}")
        paused = None  # (the queue as it was, until when) after an error
        try:
            while True:
                if not self.wait_for_work(paused):
                    break
                paused = None
                try:
                    outcome = self.attempt()
                except Exception as e:  # noqa: BLE001 - a bad item ends its attempt, never the loop
                    first = (str(e).strip().splitlines() or [type(e).__name__])[0][:300]
                    self.event("ERROR", f"the attempt ended: {first} (the whole of it: "
                                        f"{os.path.join(self.dir, 'error.txt')}); its changes stay queued")
                    with open(os.path.join(self.dir, "error.txt"), "w", encoding="utf-8") as f:
                        f.write(f"{stamp()}\n{traceback.format_exc()}\n{e}\n")
                    outcome = "error"
                finally:
                    with contextlib.suppress(Exception):
                        with self.locked() as state:
                            state["batch"] = None
                    if self.slot:
                        with contextlib.suppress(Exception):
                            self.tidy_slot()
                if outcome == "error":
                    paused = (sorted(self.read()["queue"]), time.time() + ERROR_PAUSE)
                if once:
                    break
        finally:
            done.set()
            with contextlib.suppress(FileNotFoundError):
                os.remove(self.loop_path)
            self.event("STOPPED", "the landing loop")
        return 0

    def stop(self):
        open(self.stop_path, "w").close()
        alive = self.loop_alive()
        return ("The loop stops once its batch is over (or at once, if it is waiting)." if alive
                else "No loop is running.")

    def wait_for_work(self, paused):
        """Waits until something is queued (and an error's pause, or a hold on a broken main, is over). False when
        told to stop."""
        said = None
        last_fetch = 0.0
        while True:
            if os.path.exists(self.stop_path):
                os.remove(self.stop_path)
                return False
            state = self.read()
            queued = sorted(state["queue"])
            held = state["held"]
            why = None
            if not queued:
                why = "nothing queued"
            elif paused and queued == paused[0] and time.time() < paused[1]:
                why = f"after an error, until the queue changes or {time.strftime('%H:%M', time.localtime(paused[1]))}"
            elif held and set(queued) <= set(held["items"]):
                if time.time() - last_fetch > MAIN_POLL:
                    last_fetch = time.time()
                    try:
                        self.fetch()
                        moved = self.origin() != held["base"]
                    except InfraError:
                        moved = False
                    if moved:
                        with self.locked() as state:
                            state["held"] = None
                        continue
                why = f"origin/main is broken at {held['base'][:9]} ({held['why']}): until it moves"
            if not why:
                return True
            if why != said:
                self.event("WAITING", why)
                said = why
            time.sleep(self.poll)

    # --- git in the slot ------------------------------------------------------------------------------------------

    def ensure_slot(self):
        """The loop's slot, taken (or found again) when its first batch needs it, and kept: its build stays warm."""
        if self.slot:
            return
        lease, self.slot = self.slot_provider()
        self.beat.update(slot=self.slot, lease=lease)
        self.event("SLOT", f"the loop builds in {self.slot} (lease kept until `ci.py release`)")
        self.tidy_slot()

    def fetch(self):
        for attempt in range(5):
            if git(self.slot, "fetch", "-q", self.remote, check=False).returncode == 0:
                return
            time.sleep(1 + attempt)
        git(self.slot, "fetch", "-q", self.remote)

    def origin(self):
        return git(self.slot, "rev-parse", f"{self.remote}/{self.branch}")

    def tidy_slot(self):
        """The slot on origin/main, nothing half done in it."""
        for args in (("rebase", "--abort"), ("cherry-pick", "--abort")):
            git(self.slot, *args, check=False)
        with contextlib.suppress(InfraError):
            git(self.slot, "checkout", "-q", "-f", "--detach", f"{self.remote}/{self.branch}")
            git(self.slot, "clean", "-q", "-fd")

    def checkout(self, sha):
        git(self.slot, "checkout", "-q", "-f", "--detach", sha)
        git(self.slot, "clean", "-q", "-fd")  # untracked files, never the ignored target/

    def chain(self, base, items):
        """Picks each change onto base in order. Returns (the tip after each applied change, by id, in order; the
        changes that did not apply, with their files; the changes already on base)."""
        tips, conflicted, already = {}, [], []
        self.checkout(base)
        head = base
        for item in items:
            p = git(self.slot, "rebase", "-q", "--onto", head, item["base"], f"refs/ci/ready/{item['id']}",
                    check=False)
            if p.returncode:
                files = git(self.slot, "diff", "--name-only", "--diff-filter=U", check=False).stdout.split()
                git(self.slot, "rebase", "--abort", check=False)
                self.checkout(head)
                conflicted.append((item, files or [(p.stdout + p.stderr).strip()[-300:]]))
                continue
            now = git(self.slot, "rev-parse", "HEAD")
            if now == head:
                already.append(item)
                self.checkout(head)
                continue
            tips[item["id"]] = now
            head = now
        return tips, conflicted, already

    # --- a batch --------------------------------------------------------------------------------------------------

    def stage(self, text):
        with self.locked() as state:
            if state["batch"]:
                state["batch"]["stage"] = text
                state["batch"]["since"] = stamp()

    def attempt(self):
        """One batch: everything queued, picked onto origin/main, run once, landed or ejected. Returns an outcome."""
        state = self.read()
        items = sorted(state["queue"].values(), key=lambda i: i["n"])
        if not items:
            return "empty"
        self.ensure_slot()
        with self.locked() as state:
            state["batches"] += 1
            state["held"] = None
            batch = f"b{state['batches']}"
            state["batch"] = {"id": batch, "items": [i["id"] for i in items], "stage": "picking the changes",
                              "since": stamp(), "started": stamp()}
        self.outdir = os.path.join(self.dir, "runs", batch)
        self.prune_runs()
        self.fetch()
        base = self.origin()
        self.event("BATCH", f"{batch} on {base[:9]}: {len(items)} change(s): " + "; ".join(
            f"{i['id']} ({describe(i)})" for i in items))
        moves, runs = 0, 0
        while True:
            items, tips = self.pick(batch, base, items)
            if not items:
                return "nothing"
            tip = tips[items[-1]["id"]]
            engine, dotnet = self.what_runs(base, tip, items)
            runs += 1
            if engine or dotnet:
                self.checkout(tip)
                result = self.suite.full(self.slot, engine, dotnet, os.path.join(self.outdir, f"full-{runs}"),
                                         self.stage)
            else:
                result = Result()
            if result.failures:
                self.stage("finding which change broke what")
                items, verdict = self.attribute(batch, base, items, tips, result)
                if verdict == "held":
                    return "held"
                if not items:
                    return "ejected"
                if verdict == "again":
                    # The run stopped early (a type-check or build): what is left has not been tested yet.
                    if runs > 2 + len(state["batch"]["items"]):
                        raise InfraError(f"{batch}: the run kept stopping early with no culprit found")
                    self.event("BATCH", f"{batch}: the rest runs whole again: " + "; ".join(i["id"] for i in items))
                    continue
            self.stage("landing")
            landed, base, items = self.land(batch, base, items)
            if landed:
                return "landed"
            if not items:
                return "ejected"
            moves += 1
            if moves > REBASES:
                self.event("ERROR", f"{batch}: origin/main kept moving under it; its changes stay queued")
                return "moved"

    def pick(self, batch, base, items):
        tips, conflicted, already = self.chain(base, items)
        for item, files in conflicted:
            self.eject(item, "conflict", f"does not apply over origin/main and the changes before it in {batch}: "
                                         + ", ".join(files))
        for item in already:
            self.finish(item, None, "already on origin/main")
        return [i for i in items if i["id"] in tips], tips

    def what_runs(self, base, tip, items):
        files = git(self.slot, "diff", "--name-only", base, tip).splitlines()
        engine = any(not f.startswith(INERT) and not f.startswith("dotnet/") for f in files)
        dotnet = any(f.startswith(DOTNET) for f in files) or any(i.get("dotnet") for i in items)
        return engine, dotnet

    def attribute(self, batch, base, items, tips, result):
        """Which change broke which failing test. Returns (the changes that go on, and "land", "again" - the run
        stopped early, so the rest is run whole again - or "held")."""
        keys = set(result.failures)
        on_main = self.failing_on_main(base, keys)
        if on_main:
            self.event("MAIN BROKEN", f"origin/main {base[:9]} fails {len(on_main)} of the batch's failures itself: "
                                      + ", ".join(sorted(on_main)[:10]))
        keys -= on_main
        if not keys:
            if result.complete:
                return items, "land"
            # The run stopped on main's own failure, so the batch's tests never ran: nothing can be said of it.
            with self.locked() as state:
                state["held"] = {"base": base, "items": [i["id"] for i in items],
                                 "why": ", ".join(sorted(on_main)[:5])}
            self.event("WAITING", f"{batch}: origin/main does not build ({', '.join(sorted(on_main))}); its changes "
                                  "stay queued until origin/main moves")
            return items, "held"
        tip = tips[items[-1]["id"]]
        self.checkout(tip)
        still = self.retest(keys)
        flaky = keys - set(still)
        if flaky:
            self.event("FLAKY", f"{batch}: failed in the full run, passed when run again on the batch: "
                                + ", ".join(sorted(flaky)[:10]))
            self.write_flaky(batch, flaky, result)
        keys = set(still)
        if not keys:
            return items, "land" if result.complete else "again"
        # Bisected over the batch's prefixes: `good` changes are known to pass every key (none: main, run above), and
        # the whole batch fails them. The first prefix that fails names its last change.
        failing_hi = still
        good = 0
        ejected = False
        while keys:
            lo, hi = good, len(items)
            while hi - lo > 1:
                mid = (lo + hi) // 2
                self.checkout(tips[items[mid - 1]["id"]])
                found = self.retest(keys)
                if found:
                    hi, failing_hi = mid, found
                else:
                    lo = mid
            guilty = items[hi - 1]
            self.eject(guilty, "failed", "with it fails " + ", ".join(label(k) for k in sorted(failing_hi)[:10])
                       + (f" and {len(failing_hi) - 10} more" if len(failing_hi) > 10 else ""), failing_hi, result)
            ejected = True
            items = items[:hi - 1] + items[hi:]
            good = hi - 1
            if not items:
                break
            # The changes after the ejected one are picked again without it: one that needed it now conflicts.
            items, tips = self.pick(batch, base, items)
            if good >= len(items):
                break
            self.checkout(tips[items[-1]["id"]])
            found = self.retest(keys)
            if not found:
                break
            failing_hi, keys = found, set(found)  # another change breaks these: on with the search after `good`
        return items, "again" if not result.complete and ejected else "land"

    def retest(self, keys):
        self.stage(f"running {len(keys)} failing test(s) again")
        return self.suite.retest(self.slot, keys, os.path.join(self.outdir, "retest"), self.stage)

    def failing_on_main(self, base, keys):
        known = self.main_failures.setdefault(base, {})
        unknown = [k for k in keys if k not in known]
        if unknown:
            self.checkout(base)
            found = self.retest(set(unknown))
            for k in unknown:
                known[k] = k in found
        return {k for k in keys if known[k]}

    def land(self, batch, base, items):
        """Pushes the batch, picked again onto origin/main as it is now. Returns (landed, the base to run on, the
        changes left): when code moved on origin/main since `base`, or a change no longer applies, nothing is pushed
        and the rest is to run again on the new base."""
        for _ in range(5):
            self.fetch()
            now = self.origin()
            moved = git(self.slot, "diff", "--name-only", base, now).splitlines() if now != base else []
            code = [f for f in moved if not f.startswith(INERT)]
            picked, tips = self.pick(batch, now, items)
            if not picked:
                return False, now, []
            if len(picked) < len(items) or code:
                self.event("BATCH", f"{batch}: origin/main moved to {now[:9]}"
                           + (f" with code ({', '.join(code[:5])}): the batch runs again on it" if code else
                              ": a change no longer applies over it, the rest runs again"))
                return False, now, picked
            base, items = now, picked  # what moved, if anything, is nothing a build or a test reads
            tip = tips[items[-1]["id"]]
            pushed = git(self.slot, "push", "-q", self.remote, f"{tip}:refs/heads/{self.branch}", check=False)
            if pushed.returncode == 0:
                self.fetch()
                self.event("LANDED", f"{batch} at {tip[:9]}: " + "; ".join(
                    f"{i['id']} {tips[i['id']][:9]}" for i in items))
                for item in items:
                    self.finish(item, tips[item["id"]], "landed")
                return True, now, items
            # Refused: someone pushed first. Fetch and look again.
        raise InfraError(f"{batch}: the push was refused five times")

    def finish(self, item, sha, how):
        """A change is on origin/main: its issues are told, its ref goes."""
        short = sha[:9] if sha else None
        for issue in item["issues"]:
            if short:
                self.log_issue(issue, short)
        git(self.common, "update-ref", "-d", f"refs/ci/ready/{item['id']}", check=False)
        with self.locked() as state:
            state["queue"].pop(item["id"], None)
            state["landed"].append({"id": item["id"], "commit": sha, "issues": item["issues"], "cards": item["cards"],
                                    "how": how, "when": stamp()})
        if not sha:
            self.event("LANDED", f"{item['id']}: {how}; dropped from the queue")

    def eject(self, item, why, reason, failing=None, result=None):
        """A change out of the batch: its ref kept under refs/ci/ejected, the reason and the tests' output in a report."""
        report = None
        if failing:
            report = os.path.join(self.dir, "reports", f"{item['id']}.txt")
            os.makedirs(os.path.dirname(report), exist_ok=True)
            with open(report, "w", encoding="utf-8") as f:
                f.write(f"{item['id']}: {describe(item)}\nejected {stamp()}: {reason}\n"
                        f"its commits: refs/ci/ejected/{item['id']} (on {item['base'][:9]})\n"
                        + "".join(f"  {s}\n" for s in item["subjects"]) + "\n")
                for key in sorted(failing):
                    f.write(f"=== {key}\n--- run again with this change, without those after it:\n"
                            f"{failing[key] or '(no output)'}\n")
                    if result and result.failures.get(key):
                        f.write(f"--- in the batch's full run:\n{result.failures[key]}\n")
                    f.write("\n")
        git(self.common, "update-ref", f"refs/ci/ejected/{item['id']}", f"refs/ci/ready/{item['id']}", check=False)
        git(self.common, "update-ref", "-d", f"refs/ci/ready/{item['id']}", check=False)
        with self.locked() as state:
            entry = state["queue"].pop(item["id"], None) or dict(item)
            entry.update(why=why, reason=reason, report=report, ejected=stamp(),
                         tests=sorted(failing) if failing else [])
            state["ejected"][item["id"]] = entry
        self.event("EJECTED", f"{item['id']} ({describe(item)}): {reason}" + (f"; report: {report}" if report else ""))

    def write_flaky(self, batch, keys, result):
        path = os.path.join(self.dir, "reports", f"flaky-{batch}.txt")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            for key in sorted(keys):
                f.write(f"=== {key}\n{result.failures.get(key) or '(no output)'}\n\n")

    def prune_runs(self, keep=20):
        runs = os.path.join(self.dir, "runs")
        if os.path.isdir(runs):
            old = sorted(os.listdir(runs), key=lambda d: os.path.getmtime(os.path.join(runs, d)))
            for d in old[:-keep]:
                shutil.rmtree(os.path.join(runs, d), ignore_errors=True)

    # --- reports --------------------------------------------------------------------------------------------------

    def status(self):
        state = self.read()
        alive = self.loop_alive()
        lines = [f"Loop: running, pid {alive['pid']}, since {alive['since']}, in "
                 f"{alive.get('slot') or 'no slot yet (it takes a lease for its first batch)'}" if alive
                 else "Loop: not running (ci.py run)"]
        if state["batch"]:
            b = state["batch"]
            lines.append(f"Batch {b['id']}, since {b['started']}: {b['stage']} (since {b['since']})")
            lines += [f"  {i}" for i in b["items"]]
        if state["held"]:
            lines.append(f"Held: origin/main {state['held']['base'][:9]} is broken ({state['held']['why']})")
        lines.append(f"Queued ({len(state['queue'])}):")
        for item in sorted(state["queue"].values(), key=lambda i: i["n"]):
            lines.append(f"  {item['id']}  {describe(item)}, queued {item['queued']}")
        if state["ejected"]:
            lines.append(f"Ejected ({len(state['ejected'])}) - refs/ci/ejected/<id>; `restore <id> <lease>` for a fix:")
            for item in sorted(state["ejected"].values(), key=lambda i: i["n"]):
                lines.append(f"  {item['id']}  {describe(item)}: {item['why']} {item['ejected']}: {item['reason']}"
                             + (f"\n    report: {item['report']}" if item.get("report") else ""))
        if state["landed"]:
            lines.append("Landed last:")
            for item in state["landed"][-5:]:
                lines.append(f"  {item['id']}  {(item['commit'] or '')[:9]} {item['how']} {item['when']}")
        lines.append(f"Log: {self.log_path}")
        return "\n".join(lines)

    def card_issues_log(self, issue, sha):
        p = subprocess.run([sys.executable, os.path.join(HERE, "card-issues.py"), "log", issue, "landed", "--commit",
                            sha], cwd=os.path.dirname(self.common), capture_output=True, text=True, encoding="utf-8",
                           errors="replace")
        if p.returncode:
            self.event("ERROR", f"could not log #{issue} landed: {(p.stderr or p.stdout).strip()[-200:]}")


def label(key):
    """A failing key as the log says it."""
    return {"check": "the workspace type-check", "build": "the workspace's test build",
            "dotnet-build": "the .NET build"}.get(key, key)


def describe(item):
    parts = []
    if item.get("cards"):
        parts.append(", ".join(item["cards"]))
    if item.get("issues"):
        parts.append(" ".join(f"#{i}" for i in item["issues"]))
    parts.append(f"{item['commits']} commit(s)")
    return ", ".join(parts)


def state_slot(pool, lease):
    return pool.read()["leases"].get(lease, {}).get("slot", "?")


def loop_slot(ci, lease):
    """The loop's lease and its slot's path: the one given, else the one it held last, else a new one."""
    worktrees = load_tool("worktrees")
    pool = worktrees.Pool(root=os.path.dirname(ci.common))
    remembered = os.path.join(ci.dir, "lease")
    if not lease and os.path.exists(remembered):
        with open(remembered, encoding="utf-8") as f:
            lease = f.read().strip()
        if lease not in pool.read()["leases"]:
            lease = None
    if not lease:
        try:
            granted = pool.acquire("ci: the landing loop", name="ci.py")
        except worktrees.Refused as e:
            raise Refused(str(e))
        lease = next(line.split()[1] for line in granted.splitlines() if line.startswith("LEASE "))
    state = pool.read()
    if lease not in state["leases"]:
        raise Refused(f"no lease {lease}")
    mid, member = pool.member_of(state, lease)
    if member:
        raise Refused(f"the loop's slot has a member ({mid}); it builds there alone")
    with open(remembered, "w", encoding="utf-8") as f:
        f.write(lease)
    return lease, pool.path(state["leases"][lease]["slot"])


def release_slot(ci):
    """The loop's lease back to the pool, its slot on origin/main: while no loop runs (the next `run` takes a new one)."""
    if ci.loop_alive():
        raise Refused("the loop is running: `ci.py stop` first")
    remembered = os.path.join(ci.dir, "lease")
    if not os.path.exists(remembered):
        return "The loop holds no lease."
    with open(remembered, encoding="utf-8") as f:
        lease = f.read().strip()
    worktrees = load_tool("worktrees")
    pool = worktrees.Pool(root=os.path.dirname(ci.common))
    state = pool.read()
    if lease in state["leases"]:
        ci.slot = pool.path(state["leases"][lease]["slot"])
        ci.tidy_slot()
        try:
            said = pool.release(lease)
        except worktrees.Refused as e:
            raise Refused(str(e))
    else:
        said = f"Its lease {lease} was already released."
    os.remove(remembered)
    return said


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)
    p = sub.add_parser("queue", help="queue a reviewed lease's commits and release the lease")
    p.add_argument("lease")
    p.add_argument("--issue", action="append", default=[], help="an issue to log `landed` on (repeat)")
    p.add_argument("--card", action="append", default=[], help="a card the change adds or fixes (repeat; for the log)")
    p.add_argument("--dotnet", action="store_true", help="run the .NET side too (a dotnet/ change does by itself)")
    p = sub.add_parser("run", help="the loop: batches, one full run each, landed or ejected")
    p.add_argument("--lease", help="the loop's own lease (else the one it held last, else a new one)")
    p.add_argument("--once", action="store_true", help="one batch (waiting for one if the queue is empty), then stop")
    sub.add_parser("status", help="the loop, its batch, the queue, what was ejected")
    sub.add_parser("stop", help="stop the loop once its batch is over")
    sub.add_parser("release", help="give the loop's slot back to the pool (while no loop runs)")
    p = sub.add_parser("restore", help="an ejected change's commits into a lease's slot, for a fix")
    p.add_argument("id")
    p.add_argument("lease")
    p = sub.add_parser("drop", help="give up a queued or ejected change")
    p.add_argument("id")
    p.add_argument("--reason", required=True)
    args = ap.parse_args()

    ci = Ci(common_dir(HERE))
    try:
        if args.command == "queue":
            if not args.issue and not args.card:
                raise Refused("name the change's --issue (and its --card): the log and the issues say what landed")
            print(ci.queue_lease(args.lease, [i.lstrip("#") for i in args.issue], [c.strip() for c in args.card],
                                 args.dotnet))
        elif args.command == "run":
            if args.lease:
                lease, ci.slot = loop_slot(ci, args.lease)
            else:
                lease, ci.slot_provider = None, lambda: loop_slot(ci, None)
            return ci.run(once=args.once, lease=lease)
        elif args.command == "release":
            print(release_slot(ci))
        elif args.command == "status":
            print(ci.status())
        elif args.command == "stop":
            print(ci.stop())
        elif args.command == "restore":
            print(ci.restore(args.id, args.lease))
        elif args.command == "drop":
            print(ci.drop(args.id, args.reason))
    except Refused as e:
        print(f"REFUSED: {e}")
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
