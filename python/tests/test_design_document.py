import re
from pathlib import Path

from dominion import layout

DESIGN = Path(__file__).resolve().parents[2] / "docs" / "design" / "batch-and-python.md"


def test_the_design_document_lists_every_field_in_order():
    names = re.findall(r"^\| `([a-z_]+)` \| \d+ \|", DESIGN.read_text(encoding="utf-8"), re.MULTILINE)
    assert names == list(layout.FIELDS)
