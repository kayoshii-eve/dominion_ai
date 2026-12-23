#!/usr/bin/env bash
# Card database checks. No network access is needed.
set -euo pipefail
export PYTHONDONTWRITEBYTECODE=1
cd "$(dirname "$0")/../.."

uv run tools/cards/validate.py
uv run tools/cards/test_cards.py
uv run tools/cards/capacity.py --check
uv run tools/cards/decisions.py
uv run tools/cards/test_decisions.py
uv run tools/wiki/test_wiki.py
uv run tools/wiki-jp/test_crawl.py

tracked=$(git ls-files sources)
if [ -n "$tracked" ]; then
  echo "files under sources/ are tracked (docs/adr/0007):" >&2
  echo "$tracked" >&2
  exit 1
fi
echo "10-cards: ok"
