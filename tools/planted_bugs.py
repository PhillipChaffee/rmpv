"""Plants bugs in a port, one at a time, and expects its tests to notice.

The `tools/mutate*.py` of each difftest crate holds the list of bugs for that
crate and calls `run` from the repository root.

A bug counts as caught only if its test ran and failed, or never ended, as a
loop without its exit does. A build that breaks is no proof that the test
notices anything, so it does not count. For the same reason the tests must
build, and pass, without a bug: `run` checks this first.
"""
import os
import re
import signal
import subprocess
import sys
from pathlib import Path
from typing import NamedTuple

# The release profile optimizes the whole program, which takes longer than most
# of the tests. This one builds again in seconds.
QUICK = os.environ | {
    "CARGO_INCREMENTAL": "1",
    "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "64",
    "CARGO_PROFILE_RELEASE_LTO": "off",
    "CARGO_PROFILE_RELEASE_OPT_LEVEL": "1",
}

# Seconds after which a test that is built counts as one that never ends. Each
# takes well under a minute without a bug.
ENDLESS = 300


class Bug(NamedTuple):
    """One planted bug, and the test that must notice it."""

    file: str
    old: str
    new: str
    test: str
    """Exact name of the test, in the test binary `binary`."""
    binary: str = "difftest"


def outcome(package: str, binary: str, test: str) -> str:
    """`ok`, `FAILED` or `endless` for a test that ran, else `did not run`."""
    target = ["cargo", "test", "-q", "-j2", "-p", package, "--release", "--test", binary]
    if subprocess.run([*target, "--no-run"], capture_output=True, check=False, env=QUICK).returncode != 0:
        return "did not run"
    with subprocess.Popen([*target, "--", "--exact", test], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          text=True, env=QUICK, start_new_session=True) as running:
        try:
            out, err = running.communicate(timeout=ENDLESS)
        except subprocess.TimeoutExpired:
            os.killpg(running.pid, signal.SIGKILL)
            return "endless"
    if result := re.search(r"^test result: (ok|FAILED)\. (?:1 passed; 0|0 passed; 1) failed", out, re.MULTILINE):
        return result[1]
    # A test that ends the process, by a signal or an abort, prints no result.
    return "FAILED" if "running 1 test" in out and "signal:" in err else "did not run"


def caught(package: str, path: Path, bug: Bug) -> bool:
    """Plant one bug and say whether its test fails with it."""
    source = path.read_text(encoding="utf-8")
    if bug.old not in source:
        print("MISSING   ", path.name, bug.old[:50].replace("\n", " "), flush=True)
        return False
    path.write_text(source.replace(bug.old, bug.new, 1), encoding="utf-8")
    try:
        result = outcome(package, bug.binary, bug.test)
    finally:
        path.write_text(source, encoding="utf-8")
    verdict = {"FAILED": "caught    ", "endless": "ENDLESS   ", "ok": "NOT CAUGHT"}.get(result, "NOT RUN   ")
    print(verdict, path.name, bug.test, "|", (bug.new or "(removed) " + bug.old)[:60].replace("\n", " "), flush=True)
    return result in ("FAILED", "endless")


def run(package: str, source: str, bugs: list[Bug]) -> None:
    """Plant each bug in the folder `source` and exit non-zero unless all are caught."""
    for binary, test in sorted({(bug.binary, bug.test) for bug in bugs}):
        if (result := outcome(package, binary, test)) != "ok":
            sys.exit(f"{test} without a bug: {result}")
    results = [caught(package, Path(source) / bug.file, bug) for bug in bugs]
    print(f"{sum(results)} of {len(results)} planted bugs caught")
    sys.exit(0 if all(results) else 1)
