import re
from pathlib import Path

from dominion import layout

DESIGN = Path(__file__).resolve().parents[2] / "docs" / "design" / "batch-and-python.md"
ZONE_WORDS = {
    "手札": "hand",
    "山札": "deck",
    "捨て札": "discard",
    "場": "in_play",
    "酒場マット": "tavern",
    "脇": "aside",
    "Supply": "supply",
    "廃棄置き場": "trash",
}


def table() -> list[tuple[str, int, tuple[int, ...], set[str]]]:
    rows = re.findall(
        r"^\| `([a-z_]+)` \| (\d+) \| (\([0-9, ]*\)) \| [^|]+ \| ([^|]+) \|$",
        DESIGN.read_text(encoding="utf-8"),
        re.MULTILINE,
    )
    return [(name, int(at), layout._shape(shape), set(re.findall(r"`([^`]+)`", reader))) for name, at, shape, reader in rows]


def test_the_design_document_lists_every_field_in_order():
    names = re.findall(r"^\| `([a-z_]+)` \| \d+ \|", DESIGN.read_text(encoding="utf-8"), re.MULTILINE)
    assert names == list(layout.FIELDS)


def test_each_field_s_position_shape_and_reader_match_the_document():
    rows = table()
    assert [r[0] for r in rows] == list(layout.FIELDS)
    for name, at, shape, readers in rows:
        f = layout.FIELDS[name]
        assert (at, shape) == (f.offset, f.shape), name
        assert readers == {r.strip() for r in f.reader.split(",")}, name


def test_the_zone_order_sentence_matches_the_layout():
    text = DESIGN.read_text(encoding="utf-8")
    (sentence,) = re.findall(r"区画の順（`size` と `known` の1つ目の軸）: (.*?)（`dominion\.layout\.ZONES`）", text)
    zones = []
    for part in sentence.split("、"):
        word, *player = part.split(" ")
        zones.append(ZONE_WORDS[word] + (player[0][1] if player else ""))
    assert zones == layout.ZONES
