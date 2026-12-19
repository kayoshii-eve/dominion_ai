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
    "Possession廃棄置き場": "possessed_trash",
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


README = Path(__file__).resolve().parents[2] / "README.md"


def bullets(path: Path, heading: str) -> list[str]:
    text = path.read_text(encoding="utf-8")
    start = text.index(heading) + len(heading)
    section = re.split(r"^#{2,3} ", text[start:], maxsplit=1, flags=re.MULTILINE)[0]
    return [line for line in section.splitlines() if line.startswith("- ")]


def test_the_list_of_what_version_2_does_not_carry_is_the_readmes():
    """The README and the design document name the same seven groups, each by the same engine
    types: a group added to one and not the other fails here."""
    readme = bullets(README, "### What encoding version 2 does not carry")
    design = bullets(DESIGN, "## 版 2 が持たないもの")
    assert len(readme) == len(design) == 7
    names = [set(re.findall(r"`([^`]+)`", b.split(": ", 1)[0])) for b in readme]
    assert [set(re.findall(r"`([^`]+)`", b.split(": ", 1)[0])) for b in design] == names
    assert all(names), "every group names the engine's own types"
    assert {"Own::selected", "Seen", "own_unseen", "Stack", "unreached", "ExtraTurns", "TurnKind"} <= set().union(*names)
    assert {"FateDecks", "Tokens", "Pending", "returned", "return_first"} <= set().union(*names)


def test_the_readme_says_which_manifest_states_rust_version():
    python = (README.parent / "python" / "Cargo.toml").read_text(encoding="utf-8")
    engine = (README.parent / "engine" / "Cargo.toml").read_text(encoding="utf-8")
    (version,) = re.findall(r'^rust-version = "([0-9.]+)"', python, re.MULTILINE)
    assert "rust-version" not in engine
    text = README.read_text(encoding="utf-8")
    assert f"`python/Cargo.toml` states `rust-version = \"{version}\"`" in text
    assert "`engine/Cargo.toml` states none" in text


def test_the_readme_says_how_many_times_a_step_copies_actions():
    """The README, the docstring and the code agree: the Python layer copies the caller's array
    once and checks the copy, and the native call copies that again before it releases the GIL."""
    import inspect

    import dominion as dm
    from dominion import batch

    text = " ".join(README.read_text(encoding="utf-8").split())
    assert "The step copies `actions` in each layer, so twice per `VecEnv.step`" in text
    doc = " ".join((dm.VecEnv.__doc__ or "").split())
    assert "copies ``actions`` in each layer, once here and once in the native call" in doc
    assert inspect.getsource(batch._actions).count("np.array(actions)") == 1
    native = (README.parent / "python" / "rust" / "lib.rs").read_text(encoding="utf-8")
    step = native[native.index("    fn step(\n") : native.index("py.detach(|| env.step(&actions")]
    assert step.count("actions.as_slice()?.to_vec()") == 1, "one native copy, made before the GIL is released"
