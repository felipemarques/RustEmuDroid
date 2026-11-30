"""Turns the end of a failed CI step's log into one error annotation, readable without signing in.

  python tools/ci_failure.py <log> <title>

The annotation holds the compiler errors and failed tests found in the log (or its last lines when there are
none), at most about 3 KB, so that the reason shows on the run's summary page.
"""
import re
import sys
from pathlib import Path

LIMIT = 3000
MARKERS = re.compile(r"^(error(\[E\d+\])?:|warning: unused|thread '.*' panicked|---- .* stdout ----|test .* FAILED|"
                     r"failures:|\s+-->|Traceback|\w*Error\b|FAILED|BUILD FAILED)")


def summary(text):
    lines = text.replace("\r", "").splitlines()
    picked = []
    for i, line in enumerate(lines):
        if MARKERS.search(line):
            picked.extend(lines[i:i + 6])
    body = "\n".join(picked) if picked else "\n".join(lines[-40:])
    return body[-LIMIT:]


def escape(text):
    return text.replace("%", "%25").replace("\r", "").replace("\n", "%0A")


def main():
    log, title = Path(sys.argv[1]), sys.argv[2]
    text = log.read_text(encoding="utf-8", errors="replace") if log.exists() else "(no log)"
    print(f"::error title={escape(title)}::{escape(summary(text))}")


if __name__ == "__main__":
    main()
