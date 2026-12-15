# Card database

Metadata for every current-edition Dominion card: name, expansion, cost, types, and pile
membership. One TOML file per card, at `data/cards/<expansion-id>/<card-slug>.toml`.

The files hold facts only (docs/adr/0007). They hold no card text and no images.
Effects and rulings are written later, one expansion at a time, into the reserved fields below.

`SUMMARY.md` (counts per expansion and kind, kingdom piles against the Wikipedia table) and
`EXCLUDED.md` (every dominiontabs entry that is not a card file, with the reason) are generated.
Do not edit them, or any card file that has `origin = "dominiontabs"`, by hand.

## Commands

Run all commands from the repository root. They need `uv` and nothing else.

```
uv run tools/cards/import_dominiontabs.py --sha <40-character commit>   # regenerate data/cards
uv run tools/cards/import_dominiontabs.py --check                       # fail if data/cards differs
uv run tools/cards/validate.py                                          # check every card file
uv run tools/cards/test_cards.py                                        # importer and validator tests
uv run tools/wiki/make_page_lists.py                                    # write sources/wiki-pages/*.txt
uv run tools/wiki/check_export.py sources/wiki/*.xml                    # check a wiki export
bash ci/checks/10-cards.sh                                              # what CI runs
```

`--sha` defaults to the commit pinned in `PINNED_SHA` in the importer. The importer downloads
`cards_db.json`, `sets_db.json`, `types_db.json` and `en_us/cards_en_us.json` from
`raw.githubusercontent.com` into `sources/dominiontabs/<sha>/` unless they are already there.
`sources/` is ignored by git. Running the importer twice leaves no `git diff`.
`--print-master-sha` prints the current `master` commit of dominiontabs.

CI runs the validator and the tests, not the importer. By design CI does not use the network,
and the importer needs the downloaded sources. `--check` is the reviewer's tool for confirming
that the committed tree is what the importer generates from the pinned commit.

## Provenance

The source is `card_db_src/` of https://github.com/sumpfork/dominiontabs (MIT, with an exception:
card text and images belong to Rio Grande Games). The importer reads `card_tag`, `cardset_tags`,
`cost`, `potcost`, `debtcost`, `types`, `group_tag`, `group_top`, `randomizer` and `count` from
`cards_db.json`, the set flags from `sets_db.json`, and the `name` of each entry in
`cards_en_us.json`. The importer parses the upstream files in full, but from the language file
it keeps only the `name`. It writes no `description`, `extra` or `notes` content.
Every card file records the commit in `[source].sha`.

## Current-edition rule (docs/adr/0006)

dominiontabs lists each card once per edition it appeared in, through `cardset_tags`.
`sets_db.json` gives each set tag an `edition` list. A tag with `"latest"` in that list belongs
to the current edition. Examples: `dominion2ndEdition` has it, `dominion1stEdition` and
`dominion1stEditionRemoved` do not, and neither do the `...2ndEditionUpgrade` pack tags.

An entry is a current-edition card when at least one of its `cardset_tags` is a primary tag. A
primary tag is a tag with `"latest"` that is not a fan set (`"fan": true`), not one of the German
big box tags (`guilds-bigbox2-de`, `promo-bigbox2-de`), and not `extras`. This keeps the 2nd
edition cards and the cards that did not change, and drops cards removed in a 2nd edition or
update pack, fan cards, and big box duplicates. The reason for every excluded entry is in
`EXCLUDED.md`.

dominiontabs also holds entries that are not cards: `Start Deck` and `Trash`, and one sheet
entry for each split pile (`group_top` with `count` 0) and for Knights, Castles, Ruins and
Loot. These are excluded too. For split piles the cards are listed individually. For Knights,
Castles, Ruins and Loot the source lacks the cards, and the importer adds them from
`tools/cards/supplement.toml`.

The expansion of a card comes from its primary tag. `cornucopiaAndGuilds2ndEdition` is split
into `cornucopia` and `guilds` by the other tags of the entry. The basic cards take the
expansion of their set (Copper to Estate and Curse in `dominion`, Potion in `alchemy`,
Platinum and Colony in `prosperity`). A new current-edition tag the importer does not know
stops the import.

Promo cards are under the expansion id `promo`. Whether promos are in scope is an open question
for the user. Adding `--drop-expansion promo` to the importer command (also with `--check`)
regenerates the database without them and records them in `EXCLUDED.md`. Nothing else refers to
the `promo` directory.

## Card file

```toml
id = "Catapult"
expansion = "empires"
kind = "kingdom"
kingdom_pile = "Catapult - Rocks"
types = ["Action", "Attack"]

[cost]
coins = 3

[pile]
group = "Catapult - Rocks"
randomizer = false
count = 5

[source]
origin = "dominiontabs"
sha = "b10025b1ce4a1deabe674977c82724eecabaff07"
card_tag = "Catapult"
cardset_tags = ["empires"]
```

| field | meaning |
|---|---|
| `id` | English card name as dominiontabs spells it (`card_tag`). Unique across the database. |
| `expansion` | One of the 18 directory names: `dominion`, `intrigue`, `seaside`, `alchemy`, `prosperity`, `cornucopia`, `hinterlands`, `dark-ages`, `guilds`, `adventures`, `empires`, `nocturne`, `renaissance`, `menagerie`, `allies`, `plunder`, `rising-sun`, `promo`. Equals the directory. |
| `kind` | See below. |
| `kingdom_pile` | Only on `kingdom` cards. The id of the kingdom pile the card sits in. It is the card's own id for a single-card pile, and the `group` for a split pile, Knights or Castles. Counting distinct values per expansion gives the kingdom pile count. |
| `types` | Type tags in dominiontabs order. Each is in the known list in `tools/cards/validate.py`. |
| `assumed` | `true` when the card is not in dominiontabs and every value comes from `tools/cards/supplement.toml`. Verify these cards before relying on them. |
| `name_ja`, `name_ja_source` | Reserved. Both are absent from every card now, because no source of Japanese names is known. They appear together or not at all. |
| `effect`, `rulings` | Reserved for the per-expansion work in later milestones. The validator accepts them and checks nothing inside. Nothing writes them now. |

`[cost]`

| field | meaning |
|---|---|
| `coins` | Printed coin cost. 0 for a card that costs only a potion or debt. |
| `potion` | `true` when the card costs a potion. Absent otherwise. |
| `debt` | Debt cost, 1 or more. Absent otherwise. |
| `suffix` | The `+` or `*` that follows the cost in dominiontabs. Not interpreted. `+` appears on four kingdom cards with overpay (Stonemason, Herald, Farrier, Infirmary). `*` appears on 23 `non_supply` cards (Madman, Spoils, Horse and others) and on 5 single-card kingdom piles (Peddler, Destrier, Fisherman, Wayfarer, Animal Fair). It appears on no card of a split pile. Counted with a script over `data/cards`. Read the card spec for the meaning. |

A landscape or component with no cost (Landmark, Way, Ally, Trait, Prophecy, Boon, Hex, State,
Artifact) has no `[cost]` table. Events and Projects have one. Every other kind must have one.

`[pile]` holds what dominiontabs encodes about grouping. Keys are present only when the source
has them. It is absent for landscapes, and for components whose group only names their category
(`nocturne boons`).

| field | meaning |
|---|---|
| `group` | dominiontabs `group_tag`, unchanged. Groups a pile or a card with the cards it relates to: split piles (`Catapult - Rocks`), Travellers (`Page -> Champion`), Heirlooms (`Fool - Lucky Coin`), Hermit and Madman, Shelters, Joust and Rewards, Loot, Knights, Castles, Ruins. |
| `group_top` | `true` on the card dominiontabs treats as the head of its group. |
| `randomizer` | dominiontabs `randomizer`. `false` means the card is not a kingdom card of its own. Absent means the source does not say, and the importer treats that as `true`. |
| `count` | dominiontabs `count`. Not interpreted, and absent on most cards. |

`[source]`: `origin` is `dominiontabs` or `supplement`. `sha` is the dominiontabs commit.
`card_tag` is the source entry key (for a supplement card, the sheet entry it stands for).
`cardset_tags` lists the dominiontabs set tags (dominiontabs cards only). `header` and
`en_us_name_found` appear on supplement cards only.

### `kind`

| value | cards | rule in the importer |
|---|---|---|
| `kingdom` | A card a kingdom pile is made of, including each card of a split pile, Knights and Castles. | Not a landscape or component, not basic, and either in a group with a sheet entry or `randomizer` is not `false`. |
| `basic_supply` | Copper, Silver, Gold, Estate, Duchy, Province, Curse, Potion, Platinum, Colony. | Has the `base` set tag. |
| `special_supply` | Ruins. In the supply when a Looter is in the kingdom, never chosen by the randomizer. | `randomizer` is `false` and types include `Ruins`. |
| `non_supply` | Cards that start outside the supply: Rewards, Spoils, Madman, Mercenary, Horse, Spirits, Wish, Zombies, Heirlooms, Shelters, Loot, the other Travellers. Every Prize is excluded as removed (`EXCLUDED.md`), so none is here. | `randomizer` is `false`, otherwise not matched above. |
| `landscape` | Event, Landmark, Project, Way, Ally, Trait, Prophecy. | Types include one of these. |
| `component` | Boon, Hex, State, Artifact. | Types include one of these. |

Shelters are `non_supply` because they replace the starting Estates and are not in the supply.
Colony and Platinum are `basic_supply` although a game may not use them.

## Known gaps

dominiontabs does not encode these facts, so no card file holds them. The engine will need them.

- Which kingdom card brings which non-supply card into the game (Madman for Hermit, Spoils for
  Bandit Camp, Horse, Loot, Artifacts). `[pile].group` links some pairs without a direction.
- The order of the cards inside a split pile, Knights and Castles, and the pile sizes.
- The meaning of the `*` cost suffix, and how a variable cost such as Peddler's is computed.
- The rules for choosing landscapes, Boons, Hexes and Shelters at setup.
- Japanese names.
- Arcana is not in dominiontabs at the pinned commit.

## Supplement

`tools/cards/supplement.toml` holds the 38 cards of four piles that dominiontabs lists as one
sheet entry each: Knights (10), Castles (8), Ruins (5), Loot (15). Their ids, costs and types
were written from memory and are not verified, so each of these cards has `assumed = true`.
Replace each card with a checked value when the wiki export is available. The importer stops
if dominiontabs gains a card the supplement lists, so the supplement entry has to be removed.

## Known doubts

These values come from upstream or were assumed. They are tracked in
https://github.com/kayoshii-eve/dominion_ai/issues/7 and will be checked against the wiki export.
Until then the database keeps the upstream value.

- The 38 supplement cards (Knights, Castles, Ruins, Loot) carry `assumed = true`.
- Barbarian: the upstream types are Action only.
- Ferryman: the cost.
- Harem: the upstream English name is "Harem / Farm", while the id is `Harem`.
