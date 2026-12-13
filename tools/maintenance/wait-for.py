"""Waits, in the foreground, for a long command an agent started with its output in a file.

    <command> > .agent-scratch\run.txt 2>&1 & echo exit $? >> .agent-scratch\run.txt      (bash; or however it was started)
    python tools/maintenance/wait-for.py .agent-scratch\run.txt [--max 120] [--done "test result:|exit \\d+"]

A command that runs past about three minutes is moved to the background by the harness. An agent that then ends its
turn to wait is dropped from its pool slot (a slot has one member, and a stopped agent is not one), and comes back to
find every command refused. This waits instead: it returns as soon as the file's tail matches `--done` (by default a
line `exit <n>`, a cargo `Finished`/`error` line or a test result - the last two only once nothing has followed them for
a few seconds, since `cargo test` goes on after both), or after `--max` seconds, printing the tail either
way. Exit status 0 when done, 3 when still running: call it again.
"""
import argparse
import os
import re
import sys
import time


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("file")
    ap.add_argument("--max", type=int, default=120, help="seconds to wait before returning (default 120)")
    ap.add_argument("--done", default=r"^exit \d+\s*$|^test result: |^\s*Finished |^error(\[|:)| scenarios?: \d+ pass",
                    help="a regular expression a line of the output's tail matches when the command is over")
    ap.add_argument("--tail", type=int, default=12, help="lines of the output to print")
    args = ap.parse_args()
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")  # the output waited for holds what a Windows code page lacks
    done, until = re.compile(args.done, re.M), time.time() + args.max
    quiet, seen = time.time(), None
    while True:
        text = ""
        if os.path.exists(args.file):
            with open(args.file, encoding="utf-8", errors="replace") as f:
                text = f.read()
        last = "\n".join(text.strip().splitlines()[-args.tail:])
        if text != seen:
            quiet, seen = time.time(), text
        tail = "\n".join(text.strip().splitlines()[-3:])
        hit = max(done.finditer(tail), key=lambda m: m.end(), default=None)
        # `cargo test` prints `Finished`, then `Running` and a result for each test binary: those say it is over only when the
        # output ends there and stays so. The line that says the command has exited needs no wait.
        goes_on = hit and re.search(r"^\s*(Running|Doc-tests|Compiling|running \d)", tail[hit.end():], re.M)
        cargo = hit and re.match(r"\s*Finished |test result: ", hit.group(0))
        if hit and not goes_on and (not cargo or time.time() - quiet > 5):
            print(last)
            return 0
        if time.time() >= until:
            print(last)
            print(f"-- still running after {args.max} s: run this again; do not end your turn")
            return 3
        time.sleep(2)


if __name__ == "__main__":
    sys.exit(main())
