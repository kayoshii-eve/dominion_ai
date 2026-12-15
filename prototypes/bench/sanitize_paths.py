"""Replaces machine-specific absolute paths in a results directory, in place.

The repository or worktree root becomes <repo>; any remaining home-directory
prefix becomes ~. Longest prefix first. Running it twice changes nothing.

Usage: sanitize_paths.py <results-dir>...
"""
import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[2]

_REPO_PATTERNS = [
    re.escape(str(REPO_ROOT)),
    r"(?:/Users|/home)/[^/\s\"']+/work/dominion_ai(?:/\.claude/worktrees/[^/\s\"']+)?",
]
_REPO_RE = re.compile("|".join(_REPO_PATTERNS))
_HOME_RE = re.compile(r"(?:/Users|/home)/[^/\s\"']+")


def sanitize_text(text: str) -> str:
    return _HOME_RE.sub("~", _REPO_RE.sub("<repo>", text))


def sanitize_dir(root: Path) -> list[Path]:
    changed = []
    for path in sorted(p for p in root.rglob("*") if p.is_file()):
        try:
            text = path.read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        new = sanitize_text(text)
        if new != text:
            path.write_text(new, encoding="utf-8")
            changed.append(path)
    return changed


def main(argv: list[str]) -> int:
    if not argv:
        print(__doc__, file=sys.stderr)
        return 2
    for arg in argv:
        for path in sanitize_dir(Path(arg)):
            print(f"sanitized {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
