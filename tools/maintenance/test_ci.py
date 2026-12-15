"""Tests of the landing loop (ci.py), each against a throwaway origin, a clone of it, an author's worktree and the
loop's slot, with a fake full run:

    python -m unittest tools/maintenance/test_ci.py
"""

import importlib.util
import os
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("ci", os.path.join(HERE, "ci.py"))
ci = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ci)

GIT_ENV = {"GIT_AUTHOR_NAME": "Test", "GIT_AUTHOR_EMAIL": "test@example.com", "GIT_COMMITTER_NAME": "Test",
           "GIT_COMMITTER_EMAIL": "test@example.com"}


def run(cwd, *args):
    return subprocess.run(["git", *args], cwd=cwd, check=True, capture_output=True, text=True).stdout.strip()


class FakeSuite:
    """The tests are `tests/<name>.t`: one whose text is `fail` fails, one whose text is `fail-if <path>` fails when that
    file exists. A `BROKEN` file at the top fails the type-check, which stops the run before the tests."""

    def __init__(self):
        self.full_runs = 0
        self.retests = 0
        self.before_full = None  # called as a full run starts: origin/main moving under a batch
        self.explode = None

    @staticmethod
    def failing(tree):
        found = {}
        folder = os.path.join(tree, "tests")
        for name in sorted(os.listdir(folder)) if os.path.isdir(folder) else []:
            with open(os.path.join(folder, name), encoding="utf-8") as f:
                text = f.read().strip()
            if text == "fail" or (text.startswith("fail-if ") and os.path.exists(os.path.join(tree, text[8:]))):
                found[f"t:{name}"] = f"{name} failed"
        return found

    def full(self, tree, engine, dotnet, outdir, stage):
        self.full_runs += 1
        if self.explode:
            raise RuntimeError(self.explode)
        if self.before_full:
            self.before_full()
            self.before_full = None
        stage("type-check")
        if os.path.exists(os.path.join(tree, "BROKEN")):
            return ci.Result({"check": "error[E0425]: BROKEN"}, complete=False)
        stage("tests")
        return ci.Result(self.failing(tree))

    def retest(self, tree, keys, outdir, stage):
        self.retests += 1
        found = {k: v for k, v in self.failing(tree).items() if k in keys}
        if "check" in keys and os.path.exists(os.path.join(tree, "BROKEN")):
            found["check"] = "error[E0425]: BROKEN"
        return found


class CiTest(unittest.TestCase):
    def setUp(self):
        self.saved_env = {k: os.environ.get(k) for k in GIT_ENV}
        os.environ.update(GIT_ENV)
        self.tmp = tempfile.mkdtemp(prefix="ci-test-")
        self.origin = os.path.join(self.tmp, "origin.git")
        run(self.tmp, "init", "--quiet", "--bare", "-b", "main", self.origin)
        self.main = os.path.join(self.tmp, "main")
        run(self.tmp, "clone", "--quiet", self.origin, self.main)
        run(self.main, "checkout", "--quiet", "-b", "main")
        self.write(self.main, "README", "a repository\n")
        self.write(self.main, "shared.txt", "one\ntwo\nthree\n")
        self.write(self.main, "tests/base.t", "pass")
        self.commit(self.main, "first")
        run(self.main, "push", "--quiet", "-u", "origin", "main")
        # Another machine, which pushes to origin under the loop.
        self.other = os.path.join(self.tmp, "other")
        run(self.tmp, "clone", "--quiet", self.origin, self.other)
        self.author = os.path.join(self.tmp, "author")
        run(self.main, "worktree", "add", "--quiet", "--detach", self.author, "origin/main")
        self.slot = os.path.join(self.tmp, "slot")
        run(self.main, "worktree", "add", "--quiet", "--detach", self.slot, "origin/main")
        self.suite = FakeSuite()
        self.logged = []
        self.lines = []
        self.ci = ci.Ci(os.path.join(self.main, ".git"), slot=self.slot, suite=self.suite,
                        log_issue=lambda issue, sha: self.logged.append((issue, sha)), out=self.lines.append,
                        poll=0.01)

    def tearDown(self):
        for k, v in self.saved_env.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v
        shutil.rmtree(self.tmp, onerror=lambda f, p, e: (os.chmod(p, 0o700), f(p)))

    def write(self, where, name, text):
        path = os.path.join(where, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8") as f:
            f.write(text)

    def commit(self, where, message):
        run(where, "add", "-A")
        run(where, "commit", "--quiet", "-m", message)
        return run(where, "rev-parse", "HEAD")

    def change(self, name, files, issue, card=None):
        """An author's reviewed change, on origin/main as the author last fetched it, queued."""
        run(self.author, "fetch", "--quiet", "origin")
        run(self.author, "checkout", "--quiet", "--detach", "origin/main")
        base = run(self.author, "rev-parse", "HEAD")
        for path, text in files.items():
            self.write(self.author, path, text)
        head = self.commit(self.author, f"Card: {name}\n\nCloses #{issue}")
        return self.ci.enqueue(self.author, base, head, issues=[str(issue)], cards=[card or name])

    def push_from_other(self, path, text, message):
        run(self.other, "pull", "--quiet", "--rebase", "origin", "main")
        self.write(self.other, path, text)
        self.commit(self.other, message)
        run(self.other, "push", "--quiet", "origin", "HEAD:main")

    def landed_subjects(self):
        run(self.main, "fetch", "--quiet", "origin")
        return run(self.main, "log", "--reverse", "--format=%s", "origin/main").splitlines()

    def refs(self, kind):
        return run(self.main, "for-each-ref", "--format=%(refname)", f"refs/ci/{kind}").splitlines()

    def log_text(self):
        with open(self.ci.log_path, encoding="utf-8") as f:
            return f.read()

    def test_a_batch_lands_in_queue_order(self):
        a = self.change("Alpha", {"cards/alpha.txt": "alpha", "tests/alpha.t": "pass"}, 11)
        b = self.change("Beta", {"cards/beta.txt": "beta"}, 12)
        self.ci.run(once=True)
        self.assertEqual(["first", "Card: Alpha", "Card: Beta"], self.landed_subjects())
        self.assertEqual(1, self.suite.full_runs)
        self.assertEqual(0, self.suite.retests)
        self.assertEqual([], self.refs("ready"))
        state = self.ci.read()
        self.assertEqual({}, state["queue"])
        self.assertEqual([a, b], [entry["id"] for entry in state["landed"]])
        # Each issue is told the last commit of its own change, as it is on origin/main.
        shas = run(self.main, "log", "--reverse", "--format=%h", "-2", "origin/main").splitlines()
        self.assertEqual(["11", "12"], [issue for issue, _ in self.logged])
        for (_, logged), sha in zip(self.logged, shas):
            self.assertTrue(logged.startswith(sha[:7]), (logged, sha))
        self.assertIn("LANDED", self.log_text())
        self.assertIn("BATCH b1", self.log_text())

    def test_a_change_that_does_not_apply_is_ejected_and_the_rest_lands(self):
        self.change("Alpha", {"shared.txt": "one\nALPHA\nthree\n"}, 11)
        b = self.change("Beta", {"shared.txt": "one\nBETA\nthree\n"}, 12)  # from the same base: it conflicts
        c = self.change("Gamma", {"cards/gamma.txt": "gamma"}, 13)
        self.ci.run(once=True)
        self.assertEqual(["first", "Card: Alpha", "Card: Gamma"], self.landed_subjects())
        self.assertEqual([f"refs/ci/ejected/{b}"], self.refs("ejected"))
        self.assertEqual([], self.refs("ready"))
        ejected = self.ci.read()["ejected"][b]
        self.assertEqual("conflict", ejected["why"])
        self.assertIn("shared.txt", ejected["reason"])
        self.assertEqual(["11", "13"], [issue for issue, _ in self.logged])
        self.assertIn(f"EJECTED {b}", self.log_text())
        self.assertIn(b, self.ci.status())
        self.assertNotIn(c, self.ci.read()["queue"])

    def test_a_change_that_breaks_a_test_is_ejected_with_a_report_and_the_rest_lands(self):
        self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
        b = self.change("Beta", {"cards/beta.txt": "beta", "tests/beta.t": "fail"}, 12)
        self.change("Gamma", {"cards/gamma.txt": "gamma"}, 13)
        self.change("Delta", {"cards/delta.txt": "delta"}, 14)
        self.ci.run(once=True)
        self.assertEqual(["first", "Card: Alpha", "Card: Gamma", "Card: Delta"], self.landed_subjects())
        self.assertEqual(1, self.suite.full_runs)
        ejected = self.ci.read()["ejected"][b]
        self.assertEqual("failed", ejected["why"])
        self.assertEqual(["t:beta.t"], ejected["tests"])
        with open(ejected["report"], encoding="utf-8") as f:
            report = f.read()
        self.assertIn("t:beta.t", report)
        self.assertIn("beta.t failed", report)
        self.assertIn(f"refs/ci/ejected/{b}", report)
        self.assertEqual([f"refs/ci/ejected/{b}"], self.refs("ejected"))
        self.assertEqual(["11", "13", "14"], [issue for issue, _ in self.logged])

    def test_a_test_broken_only_by_two_changes_together_is_the_later_ones(self):
        self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
        b = self.change("Beta", {"cards/beta.txt": "beta"}, 12)
        c = self.change("Gamma", {"tests/gamma.t": "fail-if cards/beta.txt"}, 13)  # passes alone, fails after Beta
        self.change("Delta", {"cards/delta.txt": "delta"}, 14)
        e = self.change("Epsilon", {"tests/epsilon.t": "fail"}, 15)
        self.ci.run(once=True)
        self.assertEqual(["first", "Card: Alpha", "Card: Beta", "Card: Delta"], self.landed_subjects())
        self.assertEqual({c, e}, set(self.ci.read()["ejected"]))
        self.assertNotIn(b, self.ci.read()["ejected"])
        self.assertEqual(["t:gamma.t"], self.ci.read()["ejected"][c]["tests"])
        self.assertEqual(["t:epsilon.t"], self.ci.read()["ejected"][e]["tests"])

    def test_a_test_that_fails_on_main_is_mains_and_holds_nothing(self):
        self.push_from_other("tests/main.t", "fail", "main breaks itself")
        self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
        self.ci.run(once=True)
        self.assertEqual(["first", "main breaks itself", "Card: Alpha"], self.landed_subjects())
        self.assertEqual({}, self.ci.read()["ejected"])
        self.assertIn("MAIN BROKEN", self.log_text())
        self.assertIn("t:main.t", self.log_text())

    def test_a_type_check_broken_by_a_change_ejects_it_and_the_rest_runs_whole_again(self):
        self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
        b = self.change("Beta", {"BROKEN": "x"}, 12)
        self.change("Gamma", {"cards/gamma.txt": "gamma", "tests/gamma.t": "pass"}, 13)
        self.ci.run(once=True)
        self.assertEqual(["first", "Card: Alpha", "Card: Gamma"], self.landed_subjects())
        self.assertEqual(["check"], self.ci.read()["ejected"][b]["tests"])
        self.assertEqual(2, self.suite.full_runs)  # the rest had not been tested: it ran whole again

    def test_main_that_does_not_build_holds_the_batch(self):
        self.push_from_other("BROKEN", "x", "main does not build")
        a = self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
        self.ci.run(once=True)
        self.assertEqual(["first", "main does not build"], self.landed_subjects())
        state = self.ci.read()
        self.assertIn(a, state["queue"])
        self.assertEqual({}, state["ejected"])
        self.assertEqual([a], state["held"]["items"])
        self.assertIn("MAIN BROKEN", self.log_text())

    def test_main_moving_with_docs_alone_lands_without_running_again(self):
        self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
        self.suite.before_full = lambda: self.push_from_other("docs/notes.md", "notes", "Docs: notes")
        self.ci.run(once=True)
        self.assertEqual(["first", "Docs: notes", "Card: Alpha"], self.landed_subjects())
        self.assertEqual(1, self.suite.full_runs)

    def test_main_moving_with_code_runs_the_batch_again(self):
        self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
        self.suite.before_full = lambda: self.push_from_other("cards/other.txt", "other", "Card: Other")
        self.ci.run(once=True)
        self.assertEqual(["first", "Card: Other", "Card: Alpha"], self.landed_subjects())
        self.assertEqual(2, self.suite.full_runs)

    def test_an_error_ends_the_attempt_and_keeps_the_queue(self):
        a = self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
        self.suite.explode = "the disk is full"
        self.ci.run(once=True)
        self.assertIn(a, self.ci.read()["queue"])
        self.assertIn("ERROR the attempt ended: the disk is full", self.log_text())
        self.assertEqual(["first"], self.landed_subjects())
        self.assertIsNone(self.ci.read()["batch"])
        self.suite.explode = None
        self.ci.run(once=True)
        self.assertEqual(["first", "Card: Alpha"], self.landed_subjects())

    def test_with_nothing_queued_it_waits_until_stopped(self):
        loop = threading.Thread(target=self.ci.run, kwargs={"once": True})
        loop.start()
        deadline = time.time() + 20
        while "WAITING nothing queued" not in (self.log_text() if os.path.exists(self.ci.log_path) else ""):
            self.assertLess(time.time(), deadline)
            time.sleep(0.05)
        self.assertIn("Loop: running", self.ci.status())
        self.ci.stop()
        loop.join(20)
        self.assertFalse(loop.is_alive())
        self.assertIn("STOPPED", self.log_text())
        self.assertIn("Loop: not running", self.ci.status())

    def test_queueing_a_lease_keeps_its_commits_and_frees_its_slot(self):
        spec = importlib.util.spec_from_file_location("worktrees", os.path.join(HERE, "worktrees.py"))
        wt = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(wt)
        pool = wt.Pool(root=self.main, warm=lambda path: None, hooks_ready=lambda: True)
        pool.create()
        brief = pool.acquire("card: Alpha")
        lease = next(line.split()[1] for line in brief.splitlines() if line.startswith("LEASE "))
        slot = pool.path(pool.read()["leases"][lease]["slot"])
        self.write(slot, "cards/alpha.txt", "alpha")
        head = self.commit(slot, "Card: Alpha\n\nCloses #11")
        self.push_from_other("docs/notes.md", "notes", "Docs: notes")  # the slot is rebased onto this
        said = self.ci.queue_lease(lease, ["11"], ["Alpha"], False)
        self.assertIn("Released", said)
        self.assertNotIn(lease, pool.read()["leases"])
        change = self.ci.read()["queue"]["1-alpha"]
        self.assertEqual(run(self.main, "rev-parse", "origin/main"), change["base"])
        self.assertEqual(["Card: Alpha"], change["subjects"])
        self.assertNotEqual(head, change["head"])  # rebased
        self.ci.run(once=True)
        self.assertEqual(["first", "Docs: notes", "Card: Alpha"], self.landed_subjects())

    def test_the_loop_takes_its_slot_when_a_first_batch_needs_it(self):
        asked = []
        self.ci.slot, slot = None, self.slot
        self.ci.slot_provider = lambda: asked.append(1) or ("L-test", slot)
        loop = threading.Thread(target=self.ci.run)
        loop.start()
        try:
            deadline = time.time() + 20
            while "WAITING nothing queued" not in (self.log_text() if os.path.exists(self.ci.log_path) else ""):
                self.assertLess(time.time(), deadline)
                time.sleep(0.05)
            self.assertEqual([], asked)  # waiting takes no slot
            self.change("Alpha", {"cards/alpha.txt": "alpha"}, 11)
            while "LANDED" not in self.log_text():
                self.assertLess(time.time(), deadline)
                time.sleep(0.05)
        finally:
            self.ci.stop()
            loop.join(20)
        self.assertEqual([1], asked)
        self.assertEqual(["first", "Card: Alpha"], self.landed_subjects())

    def test_a_second_loop_is_refused(self):
        with open(self.ci.loop_path, "w", encoding="utf-8") as f:
            f.write('{"pid": -1, "since": "now"}')
        with self.assertRaises(ci.Refused):
            self.ci.run(once=True)


class ParseTest(unittest.TestCase):
    OUTPUT = "\n".join([
        "   Compiling cantrip-rules v0.1.0",
        "    Finished `checked` profile [optimized + debuginfo] target(s) in 1m 02s",
        r"     Running unittests src\lib.rs (target\checked\deps\cantrip_rules-0123456789abcdef.exe)",
        "",
        "running 2 tests",
        "test layers::order ... ok",
        "test stack::fizzle ... FAILED",
        "",
        "failures:",
        "",
        "---- stack::fizzle stdout ----",
        r"thread 'stack::fizzle' panicked at crates\cantrip-rules\src\stack.rs:10:5:",
        "the spell resolved",
        "",
        "failures:",
        "    stack::fizzle",
        "",
        "test result: FAILED. 1 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out",
        "",
        r"     Running tests\scenarios.rs (target\checked\deps\scenarios-fedcba9876543210.exe)",
        "running 2 tests",
        "test duress_takes_the_named_card ... FAILED",
        "test lightning_bolt_kills ... ok",
        "test slow_one has been running for over 60 seconds",
        "",
        "   Doc-tests cantrip_rules",
        r"test crates\cantrip-rules\src\lib.rs - doc (line 5) ... FAILED",
    ])
    TARGETS = {("cantrip_rules", "src/lib.rs"): ("cantrip-rules", "lib"),
               ("scenarios", "tests/scenarios.rs"): ("cantrip-script", "test=scenarios"),
               ("doc", "cantrip_rules"): ("cantrip-rules", "doc")}

    def test_failures_are_keyed_by_package_target_and_name(self):
        failures, built = ci.parse_cargo_test(self.OUTPUT, self.TARGETS)
        self.assertTrue(built)
        self.assertEqual({"cargo:cantrip-rules:lib:stack::fizzle",
                          "cargo:cantrip-script:test=scenarios:duress_takes_the_named_card",
                          r"cargo:cantrip-rules:doc:crates\cantrip-rules\src\lib.rs - doc (line 5)"}, set(failures))
        self.assertIn("the spell resolved", failures["cargo:cantrip-rules:lib:stack::fizzle"])

    def test_a_test_still_running_at_the_time_limit_is_hung(self):
        failures, _ = ci.parse_cargo_test(self.OUTPUT, self.TARGETS, timed_out=True)
        self.assertIn("hung", failures["cargo:cantrip-script:test=scenarios:slow_one"])

    def test_a_compile_error_is_no_test_run(self):
        failures, built = ci.parse_cargo_test("   Compiling x\nerror[E0425]: cannot find value `y`\n"
                                              "error: could not compile `x`\n", self.TARGETS)
        self.assertEqual(({}, False), (failures, built))
        self.assertIn("E0425", ci.compile_errors("Compiling x\n\nerror[E0425]: cannot find value `y`\n --> a.rs:1\n"
                                                  "12 | y\n\nwarning: unused\n"))

    def test_dotnet_failures(self):
        text = "  Passed A.B [1 ms]\n  Failed Cantrip.Server.Tests.Swiss.Pairs(n: 3) [12 ms]\n  Error Message:\n  boom\n"
        self.assertEqual({"dotnet:Cantrip.Server.Tests.Swiss.Pairs"}, set(ci.parse_dotnet_test(text)))


if __name__ == "__main__":
    unittest.main()
