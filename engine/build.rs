//! Generates the card table and the card registry, so that neither is a hand-kept list.
//!
//! - `card_table.rs`: `CARD_COUNT`, the `Types` bits, `INFO` (name, class, types, cost per
//!   `CardId`), one `id::NAME` constant per card, and the `BOONS` and `HEXES` index tables.
//!   Numbers come from `data/cards/ids.txt`, the append-only index that
//!   `tools/cards/validate.py` checks, so adding a card never renumbers another one.
//! - `cards.rs`: one module per file under `src/cards/<expansion>/<slug>.rs`, the `registry!`
//!   call, and one `const` assertion per hook that the card's types in `data/cards` require.
//!   A card file with no matching `data/cards/<expansion>/<slug>.toml` stops the build.
//!
//! One text check of card files remains, and it is a name lint, not a guarantee: a `modes!` enum
//! may not carry a variant with one of a few names that usually mean "decline" (B8). It cannot
//! read meaning, so another name for "no" passes. Whether a card plays other cards is the
//! `PlaysCards` declaration, which the compiler checks (card.rs), not text here.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

struct Card {
    id: String,
    kind: String,
    types: Vec<String>,
    cost: Option<(i64, bool, i64)>,
}

/// Mode names that usually mean "decline", a second encoding of Stop (name lint).
const DECLINE_NAMES: [&str; 7] = ["Stop", "No", "Decline", "Pass", "Nothing", "None", "Done"];

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let data = manifest.join("../data/cards");
    let cards_src = manifest.join("src/cards");
    println!("cargo:rerun-if-changed={}", data.display());
    println!("cargo:rerun-if-changed={}", cards_src.display());

    let index = read_index(&data.join("ids.txt"));
    let cards = read_cards(&data);
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    fs::write(out.join("card_table.rs"), card_table(&index, &cards)).unwrap();
    fs::write(out.join("cards.rs"), registry(&cards_src, &data, &index, &cards)).unwrap();
    fs::write(out.join("room.rs"), room()).unwrap();
}

fn read_index(path: &Path) -> Vec<(String, bool)> {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(
            fields[0],
            out.len().to_string(),
            "ids.txt: numbers must run 0, 1, 2, ...; run `uv run tools/cards/validate.py` for the first wrong line"
        );
        out.push((fields[1].to_string(), fields.get(2) == Some(&"retired")));
    }
    out
}

fn read_cards(root: &Path) -> BTreeMap<(String, String), Card> {
    let mut out = BTreeMap::new();
    for dir in sorted_entries(root).into_iter().filter(|p| p.is_dir()) {
        for file in sorted_entries(&dir) {
            if file.extension().and_then(|e| e.to_str()) != Some("toml") {
                continue;
            }
            let text = fs::read_to_string(&file).unwrap();
            let t: toml::Table = text.parse().unwrap_or_else(|e| panic!("{}: {e}", file.display()));
            let s = |k: &str| t[k].as_str().unwrap().to_string();
            let cost = t.get("cost").and_then(|c| c.as_table()).map(|c| {
                (
                    c["coins"].as_integer().unwrap(),
                    c.get("potion").and_then(|v| v.as_bool()).unwrap_or(false),
                    c.get("debt").and_then(|v| v.as_integer()).unwrap_or(0),
                )
            });
            let types = t["types"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
            let key = (stem(&dir), stem(&file));
            out.insert(key, Card { id: s("id"), kind: s("kind"), types, cost });
        }
    }
    out
}

fn card_table(index: &[(String, bool)], cards: &BTreeMap<(String, String), Card>) -> String {
    let by_id: BTreeMap<&str, &Card> = cards.values().map(|c| (c.id.as_str(), c)).collect();
    let all_types: BTreeSet<&str> = cards.values().flat_map(|c| c.types.iter().map(|t| t.as_str())).collect();
    assert!(all_types.len() <= 64, "more than 64 card types: Types is a u64");
    let bit: BTreeMap<&str, usize> = all_types.iter().enumerate().map(|(i, t)| (*t, i)).collect();

    let missing: Vec<&str> = by_id.keys().copied().filter(|id| !index.iter().any(|(i, _)| i == id)).collect();
    assert!(
        missing.is_empty(),
        "cards with no number in data/cards/ids.txt: {missing:?}. Append one line per card at the end, \
         '<next number><TAB><id>', then run `uv run tools/cards/validate.py`"
    );

    let mut s = String::new();
    writeln!(s, "pub const CARD_COUNT: usize = {};", index.len()).unwrap();
    s.push_str("impl Types {\n");
    for (t, i) in &bit {
        writeln!(s, "    pub const {}: Types = Types(1 << {i});", screaming(t)).unwrap();
    }
    s.push_str("}\n");
    s.push_str("pub(crate) static INFO: [Info; CARD_COUNT] = [\n");
    let mut boons = Vec::new();
    let mut hexes = Vec::new();
    for (n, (id, retired)) in index.iter().enumerate() {
        let Some(card) = by_id.get(id.as_str()).filter(|_| !retired) else {
            assert!(*retired, "ids.txt names {id:?}, which has no card file; mark the line retired instead");
            writeln!(s, "    Info {{ name: {id:?}, class: Class::Retired, types: Types(0), cost: None }},").unwrap();
            continue;
        };
        if card.types.iter().any(|t| t == "Boon") {
            boons.push(n);
        }
        if card.types.iter().any(|t| t == "Hex") {
            hexes.push(n);
        }
        let types: u64 = card.types.iter().map(|t| 1u64 << bit[t.as_str()]).sum();
        let cost = match card.cost {
            Some((coins, potion, debt)) => format!("Some(Cost {{ coins: {coins}, potion: {potion}, debt: {debt} }})"),
            None => "None".to_string(),
        };
        let class = match card.kind.as_str() {
            "kingdom" => "Kingdom",
            "basic_supply" => "BasicSupply",
            "special_supply" => "SpecialSupply",
            "non_supply" => "NonSupply",
            "landscape" => "Landscape",
            "component" => "Component",
            other => panic!("unknown kind {other:?} for {id:?}"),
        };
        writeln!(s, "    Info {{ name: {id:?}, class: Class::{class}, types: Types({types:#x}), cost: {cost} }},")
            .unwrap();
    }
    s.push_str("];\n");
    assert_eq!(boons.len(), 12, "a Boon deck is a 12-bit set");
    assert_eq!(hexes.len(), 12, "a Hex deck is a 12-bit set");
    let list = |v: &[usize]| v.iter().map(|n| format!("CardId({n})")).collect::<Vec<_>>().join(", ");
    writeln!(s, "/// The Boons, in card-number order. A `Boon` is an index here.").unwrap();
    writeln!(s, "pub(crate) const BOONS: [CardId; 12] = [{}];", list(&boons)).unwrap();
    writeln!(s, "/// The Hexes, in card-number order. A `Hex` is an index here.").unwrap();
    writeln!(s, "pub(crate) const HEXES: [CardId; 12] = [{}];", list(&hexes)).unwrap();
    s.push_str("pub(crate) mod id {\n    use super::CardId;\n");
    let mut names = BTreeSet::new();
    for (n, (id, _)) in index.iter().enumerate() {
        let name = screaming(id);
        assert!(names.insert(name.clone()), "two cards map to the constant {name}");
        writeln!(s, "    pub(crate) const {name}: CardId = CardId({n});").unwrap();
    }
    s.push_str("}\n");
    s
}

/// Hooks that a card's types require. Mirrors `card::Behavior`.
fn required_hooks(types: &[String]) -> Vec<(&'static str, &'static str)> {
    let has = |t: &str| types.iter().any(|x| x == t);
    let mut out = Vec::new();
    if has("Action") || has("Treasure") || has("Night") {
        out.push(("PLAY.is_some()", "PLAY"));
    }
    if has("Treasure") {
        out.push(("AUTOPLAY.is_set()", "AUTOPLAY"));
    }
    // A Victory Reserve card is never called (Distant Lands), so it has no trigger.
    if has("Reaction") || (has("Reserve") && !has("Victory")) {
        out.push(("!TRIGGERS.is_empty()", "TRIGGERS"));
    }
    if has("Event") {
        out.push(("BUY.is_some()", "BUY"));
    }
    if has("Way") {
        out.push(("WAY.is_some()", "WAY"));
    }
    if has("Trait") {
        out.push(("TRAIT.is_some()", "TRAIT"));
    }
    if has("Boon") || has("Hex") {
        out.push(("RECEIVE.is_some()", "RECEIVE"));
    }
    if has("Victory") || has("Curse") {
        out.push(("SCORE.is_some()", "SCORE"));
    }
    out
}

/// The card file without line comments, for the name lint.
fn code_of(text: &str) -> String {
    text.lines().map(|l| l.split("//").next().unwrap()).collect::<Vec<_>>().join("\n")
}

/// The decline-name lint (B8): names only, see the module documentation.
fn decline_names(file: &Path, code: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for decl in code.split("modes!(").skip(1) {
        let variants = decl.split('{').nth(1).and_then(|v| v.split('}').next()).unwrap_or("");
        for v in variants.split(',').map(str::trim).filter(|v| DECLINE_NAMES.contains(v)) {
            errors.push(format!(
                "{}: mode {v} reads as decline; answer Option<..> so that Stop declines (B8, a name lint)",
                file.display()
            ));
        }
    }
    errors
}

fn registry(src: &Path, data: &Path, index: &[(String, bool)], cards: &BTreeMap<(String, String), Card>) -> String {
    let mut mods = String::new();
    let mut entries = String::new();
    let mut pauses = Vec::new();
    let mut checks = String::new();
    let mut errors = Vec::new();
    for dir in sorted_entries(src).into_iter().filter(|p| p.is_dir()) {
        let module = stem(&dir);
        writeln!(mods, "mod {module} {{").unwrap();
        for file in sorted_entries(&dir) {
            let slug = stem(&file);
            let key = (module.replace('_', "-"), slug.replace('_', "-"));
            let card = cards.get(&key).unwrap_or_else(|| {
                panic!(
                    "{} has no card in {}: a card module must match data/cards/<expansion>/<slug>.toml",
                    file.display(),
                    data.join(&key.0).join(format!("{}.toml", key.1)).display()
                )
            });
            let code = code_of(&fs::read_to_string(&file).unwrap());
            errors.extend(decline_names(&file, &code));
            let name = camel(&card.id);
            writeln!(mods, "    #[path = {:?}]\n    pub(crate) mod {slug};", file.display().to_string()).unwrap();
            writeln!(entries, "    {name} => {module}::{slug},").unwrap();
            let number = index.iter().position(|(id, _)| *id == card.id).expect("`card_table` checked the index");
            pauses.push((number, name.clone(), format!("{module}::{slug}")));
            let msg = |what: &str| format!("{} has types {:?} and so needs {what}", card.id, card.types);
            writeln!(
                checks,
                "const _: () = assert!(<{name} as Behavior>::ID.index() == crate::ids::id::{}.index(), {:?});",
                screaming(&card.id),
                format!("{name}::ID is not the id of {}", card.id)
            )
            .unwrap();
            for (expr, hook) in required_hooks(&card.types) {
                let expr = match expr.strip_prefix('!') {
                    Some(rest) => format!("!<{name} as Behavior>::{rest}"),
                    None => format!("<{name} as Behavior>::{expr}"),
                };
                writeln!(checks, "const _: () = assert!({expr}, {:?});", msg(hook)).unwrap();
            }
        }
        mods.push_str("}\n");
    }
    assert!(errors.is_empty(), "card files fail the decline-name lint:\n{}", errors.join("\n"));
    format!("{mods}\nregistry! {{\n{entries}}}\n\n{}\n{checks}", frame(&pauses))
}

/// Cards in one group of `Frame`: what a tag of one byte tells apart.
const GROUP: usize = 256;

/// `Frame`, one paused computation: the engine's, or a pause of one of `cards` (number, name,
/// module). The tag of `Frame` says whose it is, the engine's or which group's, and a group's own
/// tag says which card's, so each of the two is one byte whatever the count of cards: a card is in
/// the group its number divided by `GROUP` names, and a group is written when it has a card.
///
/// `of_frame!` is the one match on the groups. Everything else asks a `Frame`, and names no group.
fn frame(cards: &[(usize, String, String)]) -> String {
    let mut groups: BTreeMap<usize, String> = BTreeMap::new();
    for (number, name, module) in cards {
        writeln!(groups.entry(number / GROUP).or_default(), "    {name} => {module},").unwrap();
    }
    let each = |f: &dyn Fn(usize) -> String| groups.keys().map(|g| f(*g)).collect::<String>();
    let variants = each(&|g| format!("    Cards{g}(Cards{g}),\n"));
    let arms = each(&|g| format!("                $crate::cards::Frame::Cards{g}($c) => $card,\n"));
    let enums: String = groups.iter().map(|(g, list)| format!("frame_group! {{ Cards{g};\n{list}}}\n")).collect();
    format!(
        "/// One paused computation: the turn structure's and the engine's steps (`Engine`), or a card's
/// pause, in the group of the card's number (`build.rs`). Only `of_frame!` names a group. A pause
/// struct that is not listed in its card's `frames!` has no `Into<Frame>` and cannot be planned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Frame {{
    Engine(EngineFrame),
{variants}}}

/// `of_frame!(f, e => .., c => ..)`: what the engine's frame `e`, or a card's `c`, answers. The
/// engine's is matched first and alone: most frames are the engine's, and to tell the groups apart
/// for every frame makes a game 0.3 percent more instructions.
macro_rules! of_frame {{
    ($f:expr, $e:pat => $engine:expr, $c:pat => $card:expr) => {{
        match $f {{
            $crate::cards::Frame::Engine($e) => $engine,
            card => match card {{
{arms}                $crate::cards::Frame::Engine(_) => unreachable!(),
            }},
        }}
    }};
}}
pub(crate) use of_frame;

{enums}"
    )
}

/// `Frame` as `frame` writes it for made-up cards that all pause, for the test in `cards/mod.rs`:
/// past one group, past two, past the 783 numbers of `ids.txt`, and past four groups.
fn room() -> String {
    let made_up = |n: usize| (0..n).map(|i| (i, format!("Card{i}"), "made::up".to_string())).collect::<Vec<_>>();
    [257, 513, 784, 1025]
        .iter()
        .map(|&n| format!("mod cards_{n} {{\nuse super::EngineFrame;\n{}}}\n", frame(&made_up(n))))
        .collect()
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    v
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap().to_str().unwrap().to_string()
}

fn words(id: &str) -> Vec<String> {
    id.replace(['\'', '\u{2019}'], "")
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

fn screaming(id: &str) -> String {
    words(id).join("_").to_ascii_uppercase()
}

fn camel(id: &str) -> String {
    words(id)
        .iter()
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect()
}
