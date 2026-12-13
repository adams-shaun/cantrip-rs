"""What tools/maintenance/cr-renumber.py takes for a citation, and what it makes of it.

    python tools/maintenance/test_cr_renumber.py
"""

import importlib.util
import os
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
spec = importlib.util.spec_from_file_location("cr_renumber", os.path.join(HERE, "cr-renumber.py"))
tool = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tool)

RULES = tool.Map("from", "20260925")


class Root(unittest.TestCase):
    """Each test in an empty directory the tool takes for the repository."""

    def setUp(self):
        self.was, self.dir = tool.cr.ROOT, tempfile.TemporaryDirectory()
        tool.cr.ROOT = self.dir.name

    def tearDown(self):
        tool.cr.ROOT = self.was
        self.dir.cleanup()

    def write(self, name, text):
        path = os.path.join(tool.cr.ROOT, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        tool.write(path, text)

    def read(self, name):
        with open(os.path.join(tool.cr.ROOT, name), encoding="utf-8", newline="") as file:
            return file.read()


class Citations(Root):
    def becomes(self, text, new, name="a.rs"):
        self.write(name, text)
        left = tool.renumber(name, RULES)[1]
        self.assertEqual(self.read(name), new)
        return left

    def test_a_list_goes_on_over_a_wrapped_comment(self):
        self.becomes("// a meld card (CR 400.7, 712.4,\r\n    /// 730.3c-d and 715.4)\r\n", "// a meld card (CR 400.7, 713.1,\r\n    /// 731.3c-d and 716.4)\r\n")

    def test_a_number_is_changed_once(self):
        self.becomes('"CR 712.5, 713.2, 714.2"', '"CR 713.2, 714.2, 715.2"')

    def test_a_section_is_a_citation_after_cr_or_rule_only(self):
        self.becomes("// rule 702.140a, 730.2; CR 715, the Adventure: 715 cards", "// rule 702.140a, 731.2; CR 716, the Adventure: 715 cards")
        self.becomes('"(CR 702.160a, 718)"', '"(CR 702.160a, 719)"')
        self.becomes("cast prototyped (702.160a, 718)", "cast prototyped (702.160a, 719)", "a.md")

    def test_a_rule_number_on_its_own_is_one_in_a_comment_only(self):
        self.becomes("let x = 724.1; // it ends (724.1), 724.1c", "let x = 724.1; // it ends (725.1), 725.1c")

    def test_a_measure_is_no_citation(self):
        self.becomes("# 715.2 us a decision, 723.4 KB, ~715.3\nin 715.4 of them (715.4)", "# 715.2 us a decision, 723.4 KB, ~715.3\nin 716.4 of them (716.4)", "a.md")

    def test_ranges(self):
        self.becomes("CR 712.8d-e, 732.4-5, 718.1-718.2, 601.2a-h", "CR 712.6c-d, 733.4-5, 719.1-719.2, 601.2a-h")

    def test_a_split_rule_and_a_range_over_one_are_left_to_read(self):
        left = self.becomes("a\n// CR 712.9, 715.4\n// CR 712.8a-c", "a\n// CR 712.9, 716.4\n// CR 712.8a-c")
        self.assertEqual([(n, old) for n, old, *_ in left], [(2, "712.9"), (3, "712.8a-c")])


class Branch(Root):
    def git(self, *args):
        subprocess.run(["git", "-c", "user.name=a", "-c", "user.email=a@a", *args], cwd=tool.cr.ROOT, check=True, capture_output=True)

    def test_only_what_the_branch_adds_and_only_once(self):
        os.environ.update(GIT_AUTHOR_NAME="a", GIT_AUTHOR_EMAIL="a@a", GIT_COMMITTER_NAME="a", GIT_COMMITTER_EMAIL="a@a")
        self.write("docs/rules/MagicCompRules 20261106.txt", "")
        self.write("a.rs", "// main's (CR 716.4)\n// reworded (CR 713.1)\n// moved (CR 714.2)\n")
        self.git("init", "-q", "-b", "main")
        self.git("add", ".")
        self.git("commit", "-q", "-m", "main")
        self.git("switch", "-q", "-c", "card")
        self.write("a.rs", "// main's (CR 716.4)\n// reworded here (CR 713.1, 715.4)\n")
        self.write("b.rs", "// moved (CR 714.2)\n// the branch's (CR 730.3c)\n")
        with self.assertRaises(SystemExit):
            tool.branch("main")
        self.git("add", ".")
        self.git("commit", "-q", "-m", "card")
        tool.branch("main")
        self.assertEqual(self.read("a.rs"), "// main's (CR 716.4)\n// reworded here (CR 713.1, 716.4)\n")
        self.assertEqual(self.read("b.rs"), "// moved (CR 714.2)\n// the branch's (CR 731.3c)\n")
        with self.assertRaises(SystemExit):
            tool.branch("main")


if __name__ == "__main__":
    unittest.main()
