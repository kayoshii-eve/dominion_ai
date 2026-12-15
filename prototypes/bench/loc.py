"""Counts non-blank, non-comment engine lines in both prototypes with one rule.

Rust: engine/src/{cards,game,rng}.rs, a line starting with // is a comment, and the
#[cfg(test)] module to the end of the file is counted apart as test lines.
Python: src/dominion_proto/engine.py, a line starting with # is a comment.
"""

import json
import sys
from pathlib import Path


def count(path, comment):
    code = tests = 0
    in_tests = False
    for ln in path.read_text().splitlines():
        s = ln.strip()
        if s.startswith("#[cfg(test)]"):
            in_tests = True
        if not s or s.startswith(comment):
            continue
        if in_tests:
            tests += 1
        else:
            code += 1
    return code, tests


def main():
    protos = Path(sys.argv[1])
    rust = {}
    for name in ("cards.rs", "game.rs", "rng.rs"):
        code, tests = count(protos / "rust" / "engine" / "src" / name, "//")
        rust[name] = {"code": code, "tests": tests}
    py_code, _ = count(protos / "python" / "src" / "dominion_proto" / "engine.py", "#")
    print(json.dumps({
        "rust_engine": rust,
        "rust_engine_code_total": sum(v["code"] for v in rust.values()),
        "rust_engine_test_total": sum(v["tests"] for v in rust.values()),
        "python_engine_code_total": py_code,
    }))


if __name__ == "__main__":
    main()
