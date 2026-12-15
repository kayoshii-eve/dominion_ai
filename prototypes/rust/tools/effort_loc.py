"""Attribute each non-blank, non-comment line of the prototype to the commit that last changed it."""

import collections
import pathlib
import subprocess

ROOT = pathlib.Path(__file__).resolve().parents[1]
EXTENSIONS = {".rs": "//", ".py": "#", ".toml": "#"}
ENGINE_FILES = {"engine/src/cards.rs", "engine/src/game.rs", "engine/src/rng.rs"}


def blame(path):
    out = subprocess.run(
        ["git", "blame", "--line-porcelain", "HEAD", "--", str(path)],
        cwd=ROOT, capture_output=True, text=True, check=True,
    ).stdout
    subject = None
    for line in out.splitlines():
        if line.startswith("summary "):
            subject = line[len("summary "):]
        elif line.startswith("\t"):
            yield subject, line[1:]


def main():
    files = subprocess.run(
        ["git", "ls-files"], cwd=ROOT, capture_output=True, text=True, check=True
    ).stdout.split()
    engine = collections.Counter()
    other = collections.Counter()
    tests = collections.Counter()
    for name in files:
        comment = EXTENSIONS.get(pathlib.Path(name).suffix)
        if comment is None:
            continue
        is_engine = name in ENGINE_FILES
        in_tests = False
        for subject, text in blame(ROOT / name):
            stripped = text.strip()
            if stripped == "#[cfg(test)]":
                in_tests = True
            if not stripped or stripped.startswith(comment):
                continue
            (tests if in_tests else engine if is_engine else other)[subject] += 1
    print("| commit | engine lines | program, binding and build lines | test lines |")
    print("|---|---|---|---|")
    for subject in sorted(set(engine) | set(other) | set(tests), key=lambda s: -engine[s]):
        print(f"| {subject} | {engine[subject]} | {other[subject]} | {tests[subject]} |")
    print(f"| total | {sum(engine.values())} | {sum(other.values())} | {sum(tests.values())} |")


if __name__ == "__main__":
    main()
