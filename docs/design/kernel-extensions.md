# カーネルの拡張（残りのカードが要る仕組み）

まだ動かないカードとランドスケープが要る仕組みを、1度ずつ作れる形に決め、作る順を書く。単位 L1 と T のコードがある。L の節と「聞き手の1つの形」のうち L1 の部分と、T の節は、作った形である。今のカーネルの決まりは [engine-architecture.md](engine-architecture.md)、手順の番号と窓の決まり W1 から W11 は [turn-structure.md](../rules/turn-structure.md)、カードの規則は [docs/rules/cards/](../rules/cards/) にある。

数には出し方を付ける。「実測」はこの文書を書いた木でコマンドが出した値、「計算」は実測の値からの計算、「見積り」は動かしていない値である。

## 一覧

`uv run tools/cards/kernel_list.py` が、`data/cards` の全部の札と、git の枝にあるカードのファイル（`engine/src/cards/<拡張>/<札>.rs`）を比べて、この節の数と表を出す。準備が受け入れるのはカードのファイルのある札なので、枝を読めば、マージ前の札も「作った」に入る。`--check` は、作っても動かしてもいない札が一覧から漏れるか2度出ると落ちる。

| | 枚数（実測） |
|---|---:|
| `data/cards` の札とランドスケープ | 783 |
| 作った。`origin/main` 151、`m2/batch-2` 71（`m2/cornucopia-a` を含む）、`m2/renaissance-rising-a` 11、`m2/allies-a` 9 | 242 |
| 動いている単位（`m2/allies-a`）が作っている | 1 |
| 残り | 540 |

残りの1枚ごとに、待つ単位を全部書いた（スクリプトの `NEEDS`）。表では、そのうち最後に作る単位の行に1度だけ置く。その単位が終わると、その札が作れる。括弧は、ほかに待つ単位である。1つの対局に一緒に入る札（分割された山、Traveller の列、Loot の 15 種、札とその Heirloom）は、どれか1枚が待つものを全部の札が待つ。割り当ては、拡張ごとの規則の文書とエンジンのコードを読んで決めた。作って確かめたのではないので、カードの単位が違いを見つけたら `NEEDS` の行を直す。

| 仕組み | 単位 | 枚数 | カードとランドスケープ |
|---|---|---:|---|
| カードのファイルだけ、または小さい動詞 | - | 92 | Alms、Bonfire、Expedition、Quest、Scouting Party、Raze、Storyteller、Scrying Pool、Capital City、Feodum、Donate、Annex、Bandit Fort、Fountain、Keep、Museum、Obelisk、Orchard、Palace、Tower、Triumphal Arch、Wall、Wolf Den、Engineer、Forum、Border Village、Farmland、Nomads、Inn、Souk、Bridge、Mining Village、Alliance、Bargain、Demand、Desperation、Enhance、Gamble、March、Populate、Ride、Stampede、Toil、Way of the Butterfly、Way of the Goat、Way of the Horse、Way of the Monkey、Way of the Mule、Way of the Otter、Way of the Pig、Animal Fair、Hostelry、Snowy Village、Bard、Cobbler、Conclave、Cursed Village、Fool、Lost in the Woods、Lucky Coin、Idol、Pixie、Goat、Raider、Shepherd、Pasture、Skulk、Tragic Hero、Cabin Boy、Crew、Fortune Hunter、Bury、Maelstrom、Dismantle、Envoy、Governor、Marchland、Investment、Mint、Experiment、Inventor、Mountain Village、Change、Craftsman、Gold Mine、Imperial Envoy、Litter、Root Cellar、Snake Witch、Asceticism、Credit、Practice |
| 聞き手の表 | L1 | 9 | Galleria、Charm、Groundskeeper、Haggler、Collection、Hoard、Priest、Livery、Kiln |
| 聞き手の表 | L2 | 25 | Blessed Village、Haunted Woods、Hireling、Swamp Hag、Highwayman、Skirmisher、Enchantress、Corsair、Lighthouse、Monkey、Abundance、Frigate、Landing Party、Secluded Shrine、Samurai、Footpad（K1）、Patron（K1）、Sailor（T）、Guardian（T）、Blockade（T Z2）、Warlord（M1 T）、Battle Plan（M1 T）、Archer（M1 T）、Territory（M1 T）、Road Network（R1） |
| 動いた札の行き先 | T | 31 | Travelling Fair（L1）、Tiara（L1）、Tracker（L1）、Pouch（L1）、Way of the Seal（L1）、Mining Road（L1）、Mirror（L1）、Rush（L1）、Fortress、Graverobber、Rogue、Berserker、Tunnel、Lurker、Den of Sin、Ghost Town、Night Watchman、Buried Treasure、Gondola、Siren、Shaman、Fawning、Nearby、Pious、Rich、Scrounge、Watchtower、Farmhands（Z2）、Faithful Hound（Z2）、Hasty（Z2）、Summon（Z2） |
| 値段と種別の計算 | C | 17 | Bridge Troll（K1 L2）、Fisherman、Charlatan、Grand Market、Peddler、Quarry、Courser（A K1 X1）、Demesne（A K1 X1）、Housecarl（A K1 X1）、Joust（A K1 X1）、Huge Turnip（A K1 X1）、Renown（A K1 X1）、Coronet（A K1 X1）、Canal（R1）、Capitalism（R1）、Enlightenment（R3）、Flourishing Trade（R3） |
| フェイズの境目 | P | 27 | Wine Merchant、Alchemist、Herbalist、Merchant Camp、Capital、Scheme、Way of the Frog、Friendly、Shy、Launch、Walled Village、Improve、Treasury、Cavalry、Merchant Guild（K1）、Villa（T）、Continue（T）、Hermit（X1）、Madman（X1）、Trickster（Z2）、Tireless（Z2）、Garrison（L2 M1）、Hill Fort（L2 M1）、Stronghold（L2 M1）、Tent（L2 M1）、Exploration（K1 R1）、Pageant（K1 R1） |
| 使うトークンと支払い | K1 | 19 | Ball、Borrow、Raid、Pilgrimage、Giant、Ranger、Relic、Butcher、Candlestick Maker、Plaza、Baker、Acting Troupe、Ducat、Lackeys、Recruiter、Sculptor、Silk Merchant、Spices、Villain |
| 使うトークンと支払い | K2 | 4 | Stonemason、Farrier、Herald、Infirmary（A） |
| 脇の札と追放 | Z1 | 14 | Gatekeeper（L2）、Invest（L2）、Banish、Enclave、Transport、Way of the Camel、Way of the Worm、Bounty Hunter、Camel Train、Cardinal、Coven、Displace、Sanctuary、Stockpile |
| 脇の札と追放 | Z2 | 17 | Cargo Ship（L1）、Deliver（L1）、Gear、Save、Archive、Delay、Reap、Way of the Turtle、Crypt、Cage、Grotto、Quartermaster、Patient、Prepare、Church、Research、Foresight |
| 順のある山 | M1 | 18 | Settlers、Bustling Village、Catapult、Rocks、Patrician、Emporium、Sauna、Avanto、Crumbling Castle、Grand Castle、Haunted Castle、Humble Castle、King's Castle、Opulent Castle、Small Castle、Sprawling Castle、Plunder（Z2）、Encampment（Z2） |
| 順のある山 | M2 | 44 | Abandoned Mine、Ruined Library、Ruined Market、Ruined Village、Survivors、Cultist、Dame Anna、Dame Josephine、Dame Molly、Dame Natalie、Dame Sylvia、Sir Bailey、Sir Destry、Sir Martin、Sir Michael、Sir Vander、Death Cart（T）、Cutthroat（L2 T Z2）、Search（L2 T Z2）、Endless Chalice（L2 T Z2）、Insignia（L2 T Z2）、Jewelled Egg（L2 T Z2）、Pickaxe（L2 T Z2）、Sack of Loot（L2 T Z2）、Foray（L2 T Z2）、Invasion（L2 T Z2）、Looting（L2 T Z2）、Peril（L2 T Z2）、Prosper（L2 T Z2）、Cursed（L2 T Z2）、Amphora（L2 T Z2）、Doubloons（L2 T Z2）、Figurehead（L2 T Z2）、Hammer（L2 T Z2）、Jewels（L2 T Z2）、Orb（L2 T Z2）、Prize Goat（L2 T Z2）、Sextant（L2 T Z2）、Shield（L2 T Z2）、Spell Scroll（L2 T Z2）、Staff（L2 T Z2）、Sword（L2 T Z2）、Wealthy Village（L2 T Z2）、Puzzle Box（L2 T Z2） |
| 山とランドスケープの上のトークン | B | 19 | Lost Arts、Pathfinding、Plan、Seaway、Training、Aqueduct、Arena、Basilica、Battlefield、Colonnade、Defiled Shrine、Tax、Farmers' Market、Temple、Wild Hunt、Ferry（C）、Sinister Plot（R1）、Family of Inventors（R2）、Harsh Winter（R3） |
| 準備で加わる山、返却、交換 | X1 | 29 | Urchin（L2）、Marauder（M2）、Swap、Young Witch、Bandit Camp、Pillage、Spoils、Hovel、Necropolis、Overgrown Estate、Imp、Leprechaun、Magic Lamp、Secret Cave、Wish、Tormentor、Inherited、Colony、Platinum、Necromancer（A）、Zombie Apprentice（A）、Zombie Mason（A）、Zombie Spy（A）、Mercenary（L2）、Ferryman（T）、Exorcist（A Z2）、Ghost（A Z2）、Haunted Mirror（A Z2）、Cemetery（A Z2） |
| 準備で加わる山、返却、交換 | X2 | 14 | Vampire、Bat、Trader、Changeling（T）、Peasant（A B）、Soldier（A B）、Fugitive（A B）、Disciple（A B）、Teacher（A B）、Champion（H L2）、Page（H L2）、Hero（H L2）、Warrior（H L2）、Treasure Hunter（H L2） |
| 持ち主のあるランドスケープ | R1 | 19 | Border Guard、Flag、Flag Bearer、Horn、Lantern、Barracks、Cathedral、City Gate、Crop Rotation、Fair、Sewers、Silos、Swashbuckler（K1）、Treasure Chest（K1）、Academy（K1）、Guildhall（K1）、Key（T）、Treasurer（T）、Innovation（T） |
| 持ち主のあるランドスケープ | R2 | 27 | Broker、Emissary、Importer、Underling、Architects' Guild、Band of Nomads、Cave Dwellers、Circle of Witches、City-state、Coastal Haven、Crafters' Guild、Desert Guides、Fellowship of Scribes、Forest Dwellers、Gang of Pickpockets、League of Bankers、League of Shopkeepers、Market Towns、Mountain Folk、Peaceful Cult、Plateau Shepherds、Trappers' Lodge、Woodworkers' Guild、Guildmaster（L1）、Sycophant（T）、Contract（Z2）、Bauble（L1 T） |
| 持ち主のあるランドスケープ | R3 | 15 | Kitsune、Mountain Shrine、Poet、Rustic Village、Tea House、Bureaucracy、Great Leader、Growth、Kind Emperor、Sickness、Approaching Army、Progress（T）、Panic（X1）、Biding Time（Z2）、Rapid Expansion（Z2） |
| 手番でない人の使用 | O | 20 | Gladiator（M1）、Fortune（M1）、Caravan Guard、Duplicate、Diplomat、Masquerade、Fool's Gold、Guard Dog、Black Cat、Falconer、Sheepdog、Village Green、Mapmaker、Stowaway、Pirate、Sacred Grove、Mountain Pass、Sleigh（T）、Trail（T）、Weaver（T） |
| ターンの記録 | H | 20 | Cauldron（L1）、Taskmaster（L2）、Messenger（T）、Destrier（C）、Wayfarer（C）、Baths（B）、Labyrinth（B）、Devil's Workshop（X1）、River Shrine（R3）、Good Harvest（R3）、Conspirator、Smugglers、Conquest、Triumph、Commerce、Goatherd、Monastery、Harbor Village、Kintsugi、Receive Tribute |
| 使い直しと別の場所からの使用 | A | 22 | Daimyo（L1）、Flagship（L2）、Royal Galley（Z2）、Mastermind（Z2）、Prince（Z2）、Town Crier（M1）、Blacksmith（M1）、Miller（M1）、Elder（M1）、Citadel（R1）、Piazza（R1）、Golem、Counterfeit、Procession、Clerk、Crystal Ball、Crown、Inspiring、Captain、Scepter、Way of the Chameleon、Riverboat |
| 山札の順と名指し | D | 24 | Herb Gatherer（M1）、Acolyte（M1）、Sibyl（M1）、Sorceress（M1）、Black Market（M2）、Star Chart（R1）、Order of Astrologers（R2）、Order of Masons（R2）、Apothecary、Journeyman、Mystic、Rebuild、Patrol、Secret Passage、Pursue、War Chest、Avoid、Fated、Stash、Alley（A）、Fishmonger（A）、Ninja（A）、Ronin（A）、Tanuki（A） |
| 追加ターンと終わり | E | 14 | Old Map（M1）、Sunken Treasure（M1）、Distant Shore（M1）、Voyage（M1）、Conjurer（D K1 M1 R2 T）、Sorcerer（D K1 M1 R2 T）、Student（D K1 M1 R2 T）、Lich（D K1 M1 R2 T）、Fleet（R1）、Island Folk（R2）、Divine Wind（R3）、Mission、Seize the Day、Journey |

仕組みごとの枚数（実測）: - 92、L 34、T 31、C 17、P 27、K 23、Z 31、M 62、B 19、X 43、R 61、O 20、H 20、A 22、D 24、E 14、合計 540。

「-」の 92 枚は、カーネルの単位を待たない。今のカードの単位と同じ形で、いつでも並べて作れる。小さい動詞が要るのは、ランドスケープの得点（Landmark 11 枚）、ターンに1回の Event の印（Alms、Desperation）、場の札の廃棄（Bonfire、Mint）、捨て札からの使用（March）、札を持たない登録で始めの窓より前に働くもの（Donate）である。Promo の13枚の規則は [cards/promo.md](../rules/cards/promo.md) にあり、仕組みはこの表のとおりである。

## 仕組み

どの行も、バイトは `State` に足す分である。L と脇の群の行は作ってあり、今の `State` は 19,340 バイトで（実測、`cargo test --release --lib print_sizes`）、テスト `print_sizes` の上限は 19,942 バイトである。下の表のうちまだ作っていない分の和は、表の下に書く。

フレームの積みの上限は `STACK_CAP` = 800 である。局所探索（使い捨てのテスト）で見つけた大きい王国を次の表に示す。どれも Tomb、Sewers、Vassal を置いた Way of the Mouse、Inheritance、Reckless を持つ。右の列は、Sewers を外した同じ王国の `stack_bound` を main のコードで測った値である。

| 王国の要 | `stack_bound` | Sewers なし（main） |
|---|---|---|
| Cursed Village と Catacombs | 504 | - |
| Souk と Bridge | 568 | 510 |
| 上の形に Cheap の Souk | 776 | 616 |

テスト `no_legal_kingdom_of_the_accepted_cards_passes_a_capacity` が全部の項の最大を足して出す天井は 488 で、上の王国より小さい。廃棄と獲得の項をテストが選んだ王国から取るので、天井になっていない。そのためテストは上の3つの王国も持ち、どれも上限に収まることを確かめる（`cargo test --release --lib no_legal_kingdom_of_the_accepted -- --nocapture`）。

Watchtower と Sewers の両方を持つ王国は、`STACK_CAP` を超えうる。`moved_bound` が、廃棄で札を得る札と Rats の1枚ごとに段を数えるからである。上の3つの王国の1山を Watchtower に替えた最大は、順に 678、762、1,107 である。Watchtower を残した局所探索（使い捨てのテスト）の最大は、Sewers ありで 1,527、Sewers なしで 746 である。超える王国は準備が拒む（`SetupError::Capacity`）。無作為に引いた Watchtower と Sewers の王国 100,000 個では超えるものがなく、最大は 634 だった（使い捨てのテスト。Inheritance も持つ 100,000 個では 553）。上の3つの王国は、Watchtower がないので、この段を持たない。

Growth のある王国は、Priest がなければ、見つけた限りどれも収まる。Priest は廃棄の窓1つに `Marks` を1フレーム足し、Watchtower と Sewers が廃棄を重ねる鎖の1段ごとに効くので、Sewers もある王国は `STACK_CAP`（800）を超えうる。局所探索（使い捨てのテスト。受け入れる王国カードの全部から1山ずつ替え、Trait は Cheap と Reckless の7通りを試す）で見つけた最大は次のとおりである。真の最大の下限なので、証明ではない。

| Growth と一緒にあるもの | 見つけた最大の `stack_bound` |
|---|---|
| なし | 675 |
| Sewers | 803 |
| Sewers、Tomb、Vassal を置いた Way of the Mouse | 807 |
| 上の行と Inheritance | 849 |
| 上の行と Travelling Fair | 881 |
| Sewers、Way of the Seal、Travelling Fair | 832 |
| Sewers、Circle of Witches。Poet、Underling、Priest、Cultist、Dame Anna を固定 | 563 |
| 上の行と、Vassal を置いた Way of the Mouse、Inheritance | 693 |

800 を超える王国は準備が拒む（`SetupError::Capacity`）。どれも Watchtower、Market Square、Rats、Priest、Hunting Grounds、Squire、Catacombs と Growth、Sewers を一緒に持つ。テスト `the_largest_bounds_found_with_growth` が、収まる王国と超える王国の Trait なしの値を持つ。無作為に引いた 20,000 個では、拒む王国はない。数え方の根拠は `Kingdom::growth_bound` の説明にある。深くなるように選ぶ使用（テスト `dives_stay_under_the_bound` を 28,000 回に増やした実測。Priest などが入る前の版）で上限を超えたものはなく、最も深い積みは、上限 434 の王国の 216 フレームだった。

| | データ | バイト | 積み、保留、場の記録 |
|---|---|---:|---|
| L 聞き手の表 | `Listener` の `Policy`。`Moved` に人と購入の印 | +96（実測、L1 と L2 で 48 ずつ） | 窓1つに `Marks` 1段。相手の窓で獲得1回に +1 段。項目は 24、そのうち `EachTime` は1人の窓に 11 まで |
| T 動いた札の行き先 | `Moved` に「まだそこにある」の印。獲得先を変える手順 | 0 | 動いた札の使用で、獲得の窓の上に使用1回分の段 |
| C 値段と種別（作った） | `Turn` に Action の値引き、`KindTable` に種別が増える種類とその種別 | +4（実測、`State` は 19,340） | なし |
| P フェイズの境目 | `When` に 2 つ、`Turn` に「Action に戻る」の印 | +1 | Clean-up の窓 1 段。戻る時は Buy のフレームを積み残さない |
| K トークンと支払い | `Tokens` に Coffers、Villagers、Favors、印の 1 バイト | +12（Favors は人ごとの `u16` で、`Tokens` の並びの余りを入れて 8） | 過払いの決定 1 段 |
| Z 脇の札と追放 | 追放のマット（人ごとの `Counts`）。脇は今の `Waiting` の束と、束ごとの効果の表 `GroupEffect` | +126、脇は +1,246（実測） | 使用ごとに束の効果が1項目（5 バイト）、最も悪い王国で 120 |
| M 順のある山 | 山ごとの知っている札の列と場の札を使った順 244（M1、計算）。裏向きの枚数、Ruins の列、`WAITING_CAP` の 8 枚 60（M2、実測） | +304 | なし |
| B 山とランドスケープのトークン | 山は今の `Pile::tokens`。人ごとの 6 つのトークンの場所、ランドスケープごとの数 | +18 | 使用の前の足し 1 段 |
| X 準備で加わる山、返却、交換 | `Companion` に種類を足す。準備の選択 | +4 | 種類が増える（上限 63） |
| R 持ち主のあるランドスケープ | 人ごとのキューブのビット、Artifact の持ち主、聞き手のあるランドスケープのビット、Sun | +16（実測、Sun を除く） | ランドスケープの聞き手は表に入れない |
| O 手番でない人の使用 | なし。数を足す手順にプレイヤーを付ける | 0 | 相手の使用の段が、手番の使用の上に積まれる |
| H ターンの記録 | 今のターンの獲得の `Counts`、各人の前のターンの獲得の `Counts`、小さい数 3 | +192 | なし |
| A 使い直しと別の場所からの使用 | `Step::Play` の `from` を広げる | 0 | `Impl::plays_cards` の段が増える |
| D 山札の順と名指し | Shadow の裏面の印（位置ごとに 1 ビット、2人分） | +256 | なし |
| E 追加ターンと終わり | `TurnKind` を足し、飛ばす数と終わりの一巡 | +4 | 追加ターンの列の容量 4 を数え直す |

L と脇の群のほかのバイトは、欄の大きさの和である（計算）。まだ作っていないのは、P の 1、Z の追放のマットの 126、B の 18、R の Sun の 1、X の 4、H の 192、D の 256、E の 4 で、和は 602 バイトである（計算。Sun は見積り）。全部を作ると `State` は 19,942 バイトになり、`print_sizes` の上限はこの和である。見積りより大きいのは M で、見積りは M1 が 134、M2 が 3 だった。M1 の 244 は列 222 と使った順 22 の和（計算）、M2 の 60 は列に足した 44 と待つ札の 16 の和で、実測とも合う。大きさが速さに及ぼす分は、engine-architecture.md の「サイズの測り方」にある。

以下、仕組みごとに、データ、手順、窓、誰が決めるか、誰が見るか、検査が覚えることを書く。

### L 聞き手の表

次の節に書く。単位は2つである。L1 は自分の出来事を自分のターンの間だけ聞くもの、L2 はターンをまたぐもの、相手の出来事を聞くもの、いつも成り立つ事実である。どちらも作った。

- L1 の動詞は `each_time`、L2 の動詞は `each_time_for_others`、`watch_others`、`unaffected_until_next_turn`、`instead_for_others`、`next_time`、`each_turn` である。どれをどの文に使うかは `card.rs` の「Later effects」に書いてある。後の2つと `watch_others` を使う札はまだなく、表に手で登録したテストだけが確かめる。Enchantress の置き換えと Way は、使う人がどちらか1つを選ぶので（[empires.md](../rules/cards/empires.md)）、置き換えは `ChooseWay` の選択肢に並ぶ。
- 容量: 準備の `pending_bound` は、`later` と `each` の変種の数にプレイヤーの数を掛け、24 を超える王国を拒む。`each_time_bound` は `each` だけを、プレイヤーの数を掛けずに数え、11 を超える王国を拒む。`Marks` の番号は窓のプレイヤーの窓に並ぶ項目だけの順だからである。1つの変種は1つの `Policy` で登録するので、2人の項目は別々の人の窓に並び（`Listener::acts_for`）、1人の窓には変種ごとに1つである。
- まだ数えていないフレーム: 受け入れた札が窓の下に `Marks` を積むのは、獲得、廃棄、捨て札の窓だけなので、`stack_bound` はそこだけを数える。Corsair と Frigate（使用の窓の下の `Marks`）、Hireling と Samurai（ターンの始めの窓の下の `Marks`、`setup::START`）、Monkey（獲得の2つ目の窓とその `Marks`、`gain_bound`）は、その札の単位が足す。最初の2枚は `marks_counted` の `debug_assert!` が、ほかは動詞の `#[expect(dead_code)]` が、足す前に知らせる。
- 問い: Q-0060、Q-0061、Q-0102、Q-0135、Q-0180、Q-0213、Q-0320、Q-0321。
- 観測、ログ、符号化: 登録は公開の使用から決まるので、観測は表をそのまま写す。表が札の種類や束の番号を持つ時は、`Holds` で宣言する。ログは今の行いで足りる。行に足す欄は下の「待つ効果の欄」に書く。
- 自己検査: 登録と、働いた数を、使った札と公開のログから数える記録。働くべき出来事に働かないことと、2度働くことの両方で落ちる植えた誤りを1つずつ持つ。
- 二つの世界の検査: 相手の窓が開くことは公開である。相手の窓の下に待つ手順が、相手の知らない札を名指さないことを確かめる（Sentry の `settle` の形）。

### T 動いた札の行き先

作った。形は [engine-architecture.md](engine-architecture.md) の「動いた札の行き先」、規則は [turn-structure.md](../rules/turn-structure.md) の W11 にある。後のカードの単位は、`card.rs` の動詞（`take_moved`、`play_moved`、`reveal_moved`、`gain_from_trash`、`GAINED_TO`、`Fired::lies`）を使う。効果が自分で獲得した札をさらに動かす時は、`Outcome::lies` を読む（Replace。Continue、Summon も同じ形）。

- 捨ての窓は `Live::Moved` を `When::Discard` でも使う（Tunnel。Trail、Weaver も同じ形）。まとめて捨てる手順は、聞くものがある時だけ1枚ずつの窓を開く。
- 決める人は獲得した人（Possession では操る人）。行き先は公開で、山札の上に置いた札は両者が知る。
- 問い: Q-0112、Q-0192、Q-0227、Q-0410、Q-0411。

まだないもの。

- 符号化の欄: 窓が尋ねている札（どの札か）と、その札がまだ動いた先にあるか。これがないので、`check_setup` は Watchtower、Tunnel、Den of Sin のある対局を拒む。欄を足す単位が、版を上げる。
- Trait の「この山の札を獲得した時」: `TraitRule` に trigger がない。

### C 値段と種別の計算

単位 C で作った形である。

- 読み手は `State::cost_of` と `types_of` の1つずつである。値段の順は、印刷された値段か札自身の式（`Behavior::COST`、Peddler）、次に値引き（Trait の Cheap、ターンの `Turn::cheaper`、その時に Action である札だけの `Turn::cheaper_actions`）で、0 未満にはならず、Debt と Potion は変わらない。式は `KindTable::own_costs` が立つ対局だけで引く。
- 値引きの動詞は `Plan::lower_costs` と `Plan::lower_action_costs`（Quarry）である。場に残る値引き（Bridge Troll）、持ち主のターンの値引き（Canal）、山のトークン（Ferry、単位 B）は、`cost_of` に1項ずつ足す。
- 対局で決まる種別は `Behavior::MAKES`（Charlatan）が言い、準備が `KindTable::made` に入れ、`KindTable::types` が読む。終了時の得点もこれを読む。ターンで変わる種別（Capitalism、Enlightenment）は `types_of` の項にする。Inheritance の Estate と同じく、先にターンのプレイヤーを1度比べるので、それらのない対局の費用は比較1つである。`info(..).types` は、印刷された種別か山の種別を意図する所だけが読む。
- 買えるかの判定は `Behavior::MAY_BUY`（Grand Market）で、`BuyAnswer::each` が、払える札だけに聞く。獲得は妨げない。
- 観測は計算の元だけを持つ。行に種類ごとの今の値段と種別の欄がないので、`check_setup` は Quarry、Peddler、Charlatan を Highway と同じ理由で拒む。Grand Market は合法手が条件を表すので受け付ける。
- 自己検査の独立の記録は `selfcheck/prices.rs`（`PriceRecord`）である。決定のたびに、全部の種類の値段と種別を、公開のログの使用（Quarry、Highway、Bridge、Inventor）、積みの底で待つフェイズ、場の Action、Cheap、`types_in_game`、Inheritance から計算し、`cost_of` と `types_of` に比べる。まだ指示に従っていない使用は引く。購入の決定では、買える札の並びも比べる。値段か種別を変える札を足す単位は、ここに項を足す。
- 自己検査のプール 90（`PRICE_POOL`）: プール 79 の札、この4枚、値段か種別を読むか、値引きに関わる札 22 枚。
- 準備の上限: `Kingdom::treasures` は Charlatan の対局で Curse を数える。Crypt が脇に置ける札が 10 枚増える。
- 次にこの読みを使う札に足りないもの:

  | 札 | 足りないもの |
  |---|---|
  | Fisherman | なし。`COST` の式が、ターンのプレイヤーの捨て札が空かを読む。値段は Buy フェイズの外でも変わる |
  | Canal | `cost_of` の項1つ（`owns_project` をターンのプレイヤーに聞く）と、符号化の欄 |
  | Bridge Troll | 使ったターンの分は `lower_costs` で足りる。次のターンの分は、始めの窓に並ぶ前から効くので、待つ効果の数を読む項が要る |
  | Ferry | 山の上のトークン（B）。`cost_of` で Trait の隣に足す |
  | Capitalism | `types_of` の項、文面に +コイン がある札の表、Action の札を財宝の段で使う手順（使用は Action でもあるので Way を選べる）、その札の `AUTOPLAY` |
  | Enlightenment | `types_of` の項（Prophecy が働いているか）、Action フェイズに使った Treasure の指示を +1 Card、+1 Action に替える手順、財宝を Action と数える `setup.rs` の上限 |
  | Flourishing Trade | `cost_of` の項（Prophecy が働いているか）と、`Buys` が残りの Action を Buy の代わりに使う手順 |

### P フェイズの境目

- `When::BuyPhaseEnd` を、`Buys` の Stop と Night または Clean-up の間に置く。`When::Discard` を場の札の捨てにも使い、Clean-up はまとめて動かす前に、聞き手のある札だけを1枚ずつ捨てて窓を開く。残りは今のとおり1つの動きで動かす。
- 「Action フェイズに戻る」（Villa、Cavalry、Continue、Launch）は、`Turn` の印である。獲得の窓を閉じた後に `Buys` が読み、自分を積み直さずに `SetPhase(Action)` と `ActionPhase` を積む。戻るたびに積みは深くならない。Night の間に戻る時は、Night のフレームが同じ印を読む。
- 問い: Q-0070、Q-0084、Q-0121、Q-0134、Q-0200。
- 検査: `docs/rules/turn-structure.md` の番号に手順を足し、`verify_turns` に戻るターンを足す。Clean-up で捨てる順の選択は、手札の順を教えない。

### K 使うトークンと支払い

- Coffers、Villagers、Favors は人ごとの数、-1 Card、-1 コイン、Journey は1ビットずつである。引く手順とコインを足す手順が、印を先に見る。
- Coffers を使う手は、Debt の返済（`offers_debt`、`Choice::PAY_DEBT`）と同じ所に並べる。モードの番号 7 は返済が使うので、Coffers に 6、Villagers に 5 を使う。決定ごとの選択肢が2つ増える。
- 過払い（単位 K2）は、`Pay` と獲得の間に、いくら足すかを1コインずつ尋ねる。獲得の窓に、足した額を持つ本人の trigger が働く。
- 支払いと獲得の間の問いは、対象がターンのプレイヤーなら Coffers を使う手が自然に並ぶ。払ったコインは `turn::gain_coins` を通らない。
- `remove_coffers` と `flip_journey` を使う受け付け済みの札はない。最初に使う札の単位は、その札を通したテストを足す。
- `turn::spend_villager` は Action を直接足し、`Counter::Actions` を通らない。後の Action を無視する札や置き換える札は、両方を直す。
- 1枚引く札やコインを与える札を足す単位は、`selfcheck/tokens.rs` の表に足す。引いた枚数やコインを数える記録は、`coins_due`、`cards_due`、`next_hand` を通す。
- 未使用の Action の数を読む札を受け付ける時は、Villagers を Action フェイズの決定だけに出す形を見直す。
- 札が自分で使えるモードは 0 から 5 の 6 つまでである（番号 5 は Action フェイズの決定でだけ Villagers を指す）。
- 問い: Q-0100、Q-0181、Q-0182、Q-0183、Q-0203、Q-0219。
- 観測は数をそのまま持ち、行に人ごとの欄を足す。自己検査は、得た数と使った数の差が残りに等しいことを確かめる。

### Z 脇の札と追放

- 追放のマットは表向きなので、`Loc::Exile(Player)` の `Counts` で持つ。獲得の窓で、同じ種類を全部捨ててよい、という本人の選択を1つの源（`Source::Exile`）にする。
- 1回の使用に付く脇の札は、`Group` の空いている番号を使う（Archive、Gear、Crypt で作った。Cage、Grotto も同じ）。効果は聞き手（`Listener`）でなく `GroupEffect` で、`Plan::keep_group` が残し、札の `GROUP` フックがターンの始めごとに動く。形と理由は [engine-architecture.md](engine-architecture.md) の「マット、待つ効果の脇の札、「この札」」にある。
- 「ターンの終わりに手札へ」（Deliver、Trickster、Cage、Save）は作っていない。`GroupEffect` は時期を持たず、ターンの始めにだけ動く。時期の1バイトと、`When::TurnEnd` の窓に群を出す行が要る。次の行のカードは、それだけでは足りない。
- Save、Delay などの Event: 今の形に入らない。`GroupEffect` は札の `Slot` と場の記録を要り、場に札のない群は戻す効果を失う。`PlayRef::UNUSED` は代わりにならない（`Pending::hosts` が記録 0 番と読む）。
- Church: 何も置かなくても次のターンに働くので、その場合は普通の `later` の項目が要る。
- Cage: 相手のターンに自身を廃棄できる。`TurnEnd` の窓を群の持ち主にも開く。
- Grotto: 群から捨て札への移動が要る。
- Quartermaster: 置き場が空でも効果が続き、置き場は札1枚に1つである。今は群が空になると効果が終わり、番号が空く。
- ターンの始めに手札から使う最初の札に働く効果: 群の順で結果が変わりうる。順を尋ねない条件（`Window::order_matters`）を一緒に変える。
- `WAITING_CAP` は 352 である。王国を変えながら探して見つかった最大で、証明ではない。これを超える王国は準備が断る。
- 問い: Q-0114。Delay の札が表向きかは出典で決まっていない（[menagerie.md](../rules/cards/menagerie.md)）。
- 検査: 裏向きの束は、今の Haven の決まりで足りる。Crypt と Research は枚数が公開で、中身は持ち主だけが知る。

### M 順のある山

- 単位 M1 のコードがある。分割された山と Castle の山は下から上への種類の列（`PileOrder::Column`、1つの山は 16 枚まで）で、戻した札は一番上に載るので、同じ種類が離れて並ぶことがある。順は公開である。形は [engine-architecture.md](engine-architecture.md) の「順のある山」にある。Settlers、Bustling Village、Patrician、Emporium、8種の Castle が動く。Catapult/Rocks と Sauna/Avanto は、同じ表に行を足す形で後の単位が作る。
- 単位 M2 の Ruins と Knights は、同じ列（`PileOrder::Column`）に、裏向きの枚数（`Column::hidden`）を足した山である。列は表になった札だけを持ち、最後の 1 枚が離れた時に、次の札を `Chance`（`DrawKind::Pile`）が、まだ見えていない札から選ぶ（山札の不明な位置と同じ）。戻した札は、見えている札の上に載る。Loot は一番上も見えないので、見えている札のない列になる（後の単位）。Ruins の5種、Cultist、Knights の10種が動く。山の上のトークン（単位 B）は山に1つなので、この山でも同じ場所に付く。トークンを置く札はまだない。
- 値段と種別を読む「山」は、今の一番上の札である。空の山は、列が空の山である。Trait は、始めに一番上にある種類の名前で山に付く。
- 種類の数: 452 の王国の山から 10 を選ぶ王国 1,000,000 個で、山と一緒に入る札を足した種類は最も多くて 48 だった（使い捨てのスクリプトの実測。Loot を使う Event は足していない）。基本の札と Shelter、Platinum、Horse などの 14 を足しても 63 に収まる。Black Market と、わざと選んだ王国は `TooManyKinds` で拒む。
- 問い: Q-0080、Q-0217。
- 検査: `Chance` がめくる札は、観測のサンプリングが残りから引き直す。二つの世界は、隠れた山の中身を変えた組を足す。

### B 山とランドスケープの上のトークン

- Adventures のトークンは、人ごとの「どの山にあるか」6つである。+1 Card、+1 Action、+1 Buy、+1 コインは、使用の `Played` の窓の前に足す（窓を使わない）。Plan は獲得の窓のランドスケープの源、Ferry は値段の項である。
- 勝利点と Debt は `Pile::tokens` の2バイト、ランドスケープの上の数は `Landscapes` に1枚1バイトである。
- どれも公開である。行に山ごとの欄を足す。
- 検査: 山の上の数と人の数の和が、置いた数に等しいこと。Q-0091 は Way of the Mouse の脇の札が Farmers' Market の時の読みである。

### X 準備で加わる山、返却、交換

- Rewards、Travellers、Horse、Spoils、Wish、Bat、Imp、Ghost は `Companion::Pile` で足りる。Bane、Ferryman の相手、Shelter、Platinum と Colony は、準備の選択を `Kingdom` の欄にする。終わりの条件に Colony の山を足す。
- 返却は今の `to_pile`。交換（単位 X2）は、返す、取る、を1つの手順にし、獲得の窓を開かない。取る札の種別か山が合わない時は何もしない。
- 問い: Q-0082、Q-0083、Q-0110、Q-0111。
- 検査: 札の数の恒等式に、交換を足す。

### R 持ち主のあるランドスケープ

- Project は、人ごとのビット（ランドスケープの番号）で持ち、窓は `Live::Table` に「持ち主だけ」を足した `Live::Owned` で聞く。Ally は両者の `Live::Table` で、Favor を払える時だけ候補になる。札を使う単位が書くのは、`WANTS` で `State::favors` を読むことと、始めの手順の `Plan::spend_favors` である（engine-architecture.md の「Ally と Favor の単位」）。Prophecy は、最後の Sun を取った時に聞き手のビットが立ち、その時に開いている窓には並ばない（`turn::come_true`、Q-0229、Q-0620）。取った時に働く分は `Behavior::LAST_SUN` に書く。どれも表に写さない。
- `turn::come_true` が印を付けるのは、開いている窓だけである。一度に動いた札の、まだ開いていない窓（`EngineFrame::WindowEach`）には付けない。廃棄か捨てを聞く Prophecy を足す時は、そこにも付ける。下の表の Prophecy に、廃棄か捨てを聞くものはない。
- まだ動かない Prophecy に要る動詞:

  | Prophecy | 要るもの |
  |---|---|
  | Bureaucracy | 今の動詞で足りる。獲得の窓で、値段が 0 でない札なら Copper を獲得する |
  | Sickness | 今の動詞で足りる。ターンの始めの窓で、Curse の獲得か 3 枚の捨てを選ぶ |
  | Progress | 今の動詞で足りる。獲得の窓の `take_moved` で山札の上に置く |
  | Good Harvest | 今の動詞で足りる。`When::Played` の窓は使用の指示より先に開き、そのターンの種類ごとの使用の数（`played_this_turn`）が最初の1回を見分ける |
  | Panic | 使用の窓の +2 Buys は今の動詞で足りる。場から捨てる Treasure を元の山に戻す手順がない（`Plan::to_pile` が戻すのは、使った札自身だけである）（X） |
  | Approaching Army | 準備で加える Attack の山（X）。Attack の使用が終わった後の窓は `When::ActionResolved` で足りる |
  | Biding Time、Rapid Expansion | 次の自分のターンまで脇に置く群。Rapid Expansion は、その群の札の使用も要る（Z） |
  | Divine Wind | `LAST_SUN` の中で Supply の山を入れ替える手順。種類の表と容量の確認が対局の途中で変わる |
  | Enlightenment、Flourishing Trade | 種別と値段の読みが、Prophecy が働いているかを見る項（C）。Flourishing Trade は Action を Buy の代わりに使うことも要る |
  | Harsh Winter | 山の上の Debt（B） |

- Artifact は持ち主の番号で、`Live::Held` を State と同じ形で使う。
- 問い: Q-0200、Q-0203、Q-0214、Q-0215、Q-0225、Q-0229。
- 観測は公開の欄だけである。行のランドスケープの欄に、持ち主とトークンを足す。
- 検査: 購入のログからキューブを数える記録。

### O 手番でない人の使用

- 使用の手順は今も `owner` を持つ。足すのは3つである。1つ目に、Action、Buy、コインを足す手順は、手番でない人の使用では何もしない。`Turn` の数は手番の人のものだからである。2つ目に、Clean-up は、手番でない人の場の札も捨てる。3つ目に、`Live::HandPlay` は手札から使う Reaction で、手札を離れるので、`HandDiscard` と同じく窓の印を付けない。
- Masquerade は、相手の選択を見ずに選ぶ2つの決定と、持ち主を変える動きである。先に選んだ札は、`Holds` が後の人から隠す。
- Diplomat は、手札に残って何度も使える Reaction なので、W4 の印を付けない `Live::Hand` にする。
- 問い: Q-0101、Q-0192。
- 検査: 二つの世界の `hand_worlds` は、相手が自分の手番に使う形だけを試す。手番の外の使用の組を足す。Possession のターンでは、操られた人の手番の外に、操る人の Reaction が働く。

### H ターンの記録

- 今のターンに獲得した種類ごとの数、各人の前のターンの同じ数（Smugglers、Treasure Hunter）、廃棄した数、Action の使用の数、対局で Gold を得たかの印。どれも公開のログから誰でも数えられる。
- ターンの終わりに写す。Possession のターンの獲得は、獲得した人のものとして数える（[seaside.md](../rules/cards/seaside.md)）。
- 問い: Q-0124、Q-0132、Q-0223。
- 検査: 自己検査がログから同じ数を数える。

### A 使い直しと別の場所からの使用

- `Step::Play` の `from` に、山札の上、廃棄置き場、開いた脇の群を足す。置いたまま使う形は今の `This::Supply` と `This::Aside` である。Procession は使った後の廃棄、Scepter は場の札を選ぶ `Replay`、Citadel は使い直しの札のない `Replay` である（`by` を `Option` にする）。
- 積みの上限は `plays_cards` の段で、Golem と Zombie は1枚で2回の使用を下に残さない。
- 問い: Q-0130、Q-0210、Q-0220、Q-0226。
- 検査: 使用の記録（`enter_play`、`keep`）は今のままで、場にない札の使用をログに足す。

### D 山札の順と名指し

- 札の名を言う決定は Wishing Well の形で足りる。相手が言う時（War Chest）は `subject` を相手にする。
- Secret Passage は、山札の位置を選ぶ動きである。Patrol と Apothecary は、「どの札かは知るが順を知らない」で、`PutBack` が順を隠す今の形を使う。
- Shadow は、裏面が見える札である。相手は、山札と手札のどこに Shadow があるかを知り、名前は知らない。見た印は「種類を知る」しか言えないので、位置ごとの印を足す。
- 問い: Q-0072、Q-0136、Q-0172、Q-0214、Q-0221、Q-0222。
- 検査: 二つの世界で、Shadow の種類だけを入れ替えた組が等しいことを確かめる。

### E 追加ターンと終わり

- `TurnKind` に Mission、Seize the Day、Journey、Voyage、Island Folk を足し、`ExtraTurns` の列の容量を型の検査で数え直す。Lich は飛ばす数、Fleet は終わりの後の一巡である。
- この単位は、`verify-turn-sequence` の手順で確かめる。
- 問い: Q-0123、Q-0137、Q-0201、Q-0202、Q-0211、Q-0224。

## 聞き手の1つの形

### 答え

「X が起きたら、Z の間、Y をする」は、1つの窓に並べられる。1つの表には入れない。Z が、すでに状態にある事実（札が手札にある、キューブを持つ、トークンが山にある）の時は、窓が状態から候補を数える。Z が状態のどこにもない時（ターンの間、次のターンまで、次の1回）だけ、表の項目にする。同じ事実を2か所に持つと、札が動くたびに表を直すことになり、直し忘れが誤りになるからである。

```rust
struct Listener {
    player: Player,          // 登録した人
    when: When,
    policy: Policy,          // 下の4つ
    //  hears: Mine | Others                              出来事の本人が、登録した人か
    //  acts:  Owner | Subject                            誰の窓に並び、誰が順を選ぶか
    //  life:  ThisTurn | NextStart | UntilMyTurn | Game  場にある間（WhileInPlay）は Champion の単位が足す
    //  uses:  Once | EachTime | Standing
    count: u16,              // Once では残りの数、EachTime では作られた数
    hosts: HostSet,          // 場に残す札
    frame: Option<Frame>,    // 札の中断。場に残すだけの項目では None
}
```

- `Once` は今の `take_one` で消える。`EachTime` は、出来事ごとに `count` 回働き、消えない。
- `Standing` は窓に出ない事実である。Attack の使用（Lighthouse、Champion、Guardian）と指示の置き換え（`turn::instead`、Enchantress）が読む。`cost_of` が読むもの（Bridge Troll）は単位 C が足す。
- 条件（最初の Action か、購入か、勝利点か）は、カードの `WANTS` が状態から読む。「ターンで最初の Action」は、表でなく `State::first_action`（`Flag::ActionPlayed`）から読む。登録の前に使った札も数え（Q-0321）、`Turn::played` は2人の使用を一緒に数えるからである。獲得の数を読む Cauldron と Taskmaster は、単位 H も待つ。
- `EachTime` の写しのうち、この出来事にまだ働いていない数は、窓のすぐ下の `EngineFrame::Marks([u8; 11])` が持つ。出来事が起きた時に、その窓のプレイヤーの窓に並ぶ `EachTime` の項目だけを表の順に数えた番号ごとに、`count` を1バイトずつ写し、1つの写しが働くたびに1つ減らす。働けるものがなければ積まない。後から登録したものは写しに入らないので、登録の前の出来事には働かない（[prosperity.md](../rules/cards/prosperity.md) の Collection）。入れ子の獲得は自分の窓と `Marks` を持つので、同じ聞き手がもう一度働く。番号は同じ人の窓に並ぶ `EachTime` の項目だけの順なので、窓の途中で `Once` の項目が消えて表が詰まっても変わらない。`EachTime` の項目が消えるのはターンとターンの間で、窓は開いていない。窓の途中で消える `EachTime`（`WhileInPlay`）を足す時は、消える番号より後を、積みの中の `Marks` の全部で詰める。
- 一度に動いた札の窓は、同じ出来事の時に `Marks` を持つので、全部が持つか、どれも持たない。`WindowEach` の下の `Marks` は、開く窓ごとに写す。`Window::group` は間の `Marks` を読み飛ばし、`take_own` は窓と一緒に `Marks` も入れ替える。
- 場を離れた Duration は、ターンの終わりに後の効果を失う（[seaside.md](../rules/cards/seaside.md)）。受け入れた札では、登録した Duration が場を離れることはない（読んで確かめた。探してはいない）。
- Horse と Butterfly の準備の拒否（`setup.rs`）を外すには、登録の数を Duration の札ごと、かつそれを使い直した札ごとに持ち、空いた場の記録をターンの終わりに項目の持ち主の一覧から落とす。
- これがないと2つの対局が誤る。Throne Room の Caravan の2回目を Way of the Horse にすると次の手札が6枚になり、次の Smithy が場に残る。Throne Room の使った Throne Room の2回目を同じ Way にすると次の手札が7枚になる。
- 獲得、廃棄、使用の後には、出来事の本人でない人の窓も開く。上に来るのは手番の人の窓である（W2）。本人の trigger（`Moved::own`）は本人の窓だけが持つ。相手の窓は、相手の表の項目が今それを聞いている時だけ積む（`turn::open_both`）。まとめて動いた札の窓は1人のもので、2つ目を持たない。

大きさ（実測。`print_sizes`）: 項目は 52 バイト、24 項目の表は 1,250 バイトである。

### 待つ効果の欄（提案）

行はどの待つ効果も持たない。`check_setup` は、待つことを知らないと手の値を誤る札（Swamp Hag、Lighthouse、Enchantress、Haggler、Hoard）を拒む。版 8 では拒んだままにする。

どの札にも同じ1つの欄で足りる。カード番号が、何を聞いて何をするかを決めるからである。

- `lasting`: 24 項目（`PENDING_CAP`）。1項目は4つの数である。
  - 登録した札のカード番号（ランドスケープ、Boon、State も。空の項目は -1）
  - 登録した人
  - いつまでか: 0 はこのターンの終わり、1 はその人の次のターンの始めに働いて終わる、2 はその人の次のターンが始まるまで、3 は対局の終わりか、待つ出来事まで
  - 数
- 読み手は表を (札、人、いつまで) でまとめ、カード番号の順に並べる。Swamp Hag は、2（Curse）と 1（3 コイン）の2項目になる。Moat を見せられた Swamp Hag は 1 だけである。
- 費用: `int16` 96 個、192 バイトで、行（3,458 個）の 2.8 パーセント（計算）。種類ごとの欄（63 種 × 2人 × 4つの寿命 = 504 個、14.6 パーセント）は、Boon とランドスケープを持てない上に大きい。ネットワークの費用は測っていない。
- 見えるもの: 登録は公開の使用から決まるので、2人の行で同じになる。
- 足すと拒まなくてよい札: 上の5枚。Caravan や Merchant のように今も受け入れている札が待つことも、方策に見えるようになる。脇の束（`GroupEffect`）は、束の中身の欄と一緒に別に要る。

### 10 枚で確かめる

| 札 | 聞く出来事 | 並ぶ所 | 寿命と回数 | 置き場 |
|---|---|---|---|---|
| Haggler | 自分の獲得で、購入したもの | 自分の窓 | ThisTurn、EachTime | 表 |
| Hoard | 自分の獲得で、購入した勝利点 | 自分の窓 | ThisTurn、EachTime | 表 |
| Collection | 自分の獲得で、Action | 自分の窓 | ThisTurn、EachTime | 表 |
| Swamp Hag | 相手の獲得で、購入したもの | 相手の窓（Curse を得るのは相手） | UntilMyTurn、EachTime。ほかに NextStart、Once の +3 コイン | 表に2項目 |
| Blockade | 相手の手番の獲得で、脇の札と同じ種類 | 相手の窓 | UntilMyTurn、EachTime。脇の札を戻すのは NextStart、Once | 表に2項目（種類の1バイトを持つ） |
| Enchantress | 相手の使用で、ターンで最初の Action | 相手の `ChooseWay`。Way がなければ必ず置き換わる | UntilMyTurn、Standing（条件が1回にする）。ほかに NextStart | 表に2項目 |
| Lighthouse | なし（Attack が影響しない事実） | 窓に出ない | UntilMyTurn、Standing。ほかに NextStart の +1 コイン | 表に2項目 |
| Champion | 自分の Action の使用と、Attack が影響しない事実 | 自分の `Played` の窓 | WhileInPlay、EachTime と Standing | 表に2項目。場に残る |
| Project（Academy、Road Network） | 自分の獲得、相手の獲得 | 持ち主の窓 | キューブがある間 | 表に入れない。`Live::Owned` |
| Guard Dog | 相手の Attack の使用 | 持ち主の窓 | 手札にある間 | 表に入れない。`Live::HandPlay`（単位 O） |

表に入らない2枚も、窓の中では同じ源の列に並び、順を選ぶ決まり（W1、W2）は1つである。Blockade の「脇にある間だけ」は、`WANTS` が束を読む。Moat で守られた相手には、相手を聞く項目を登録しない。2回目の使用が `Played::unaffected` を消しても、1回目の項目は変わらない。

### 2つの案

| | 案 1（勧める）: 状態から数える源と、登録した表 | 案 2: 全部を表に登録する |
|---|---|---|
| 登録するもの | Z が状態にないものだけ | 手札の Reaction、場の札、Project、山のトークンも |
| 表の大きさ | 24 項目、+96 バイト（実測） | 手札と場の札の写しごとに1項目。128 項目で +5.8 KiB（計算） |
| 札が動く時 | 何もしない | 引く、捨てる、シャッフルするたびに登録と取り消し |
| 隠れた情報 | 表は公開の登録だけを持つ | 手札の Reaction が表にあると、観測が隠す欄になる |
| 速さ | 下の実測 | 複製が約 111 ns（35 パーセント）、`observe` が約 205 ns（28 パーセント）増える（計算）。動きごとの費用は測っていない |
| よい所 | 今の `Live` と窓をそのまま使う | 窓が1つの表だけを読む |

案 1 の速さの上限を測った。獲得のたびに、相手の窓と空のフレームを1つずつ必ず積む変更（使い捨て）を、`speed play 0 3000 1 <種>` の種 5 と 6 で比べた。決定の数は同じで、命令は 1.009 倍と 1.009 倍、サイクルは 1.02 倍と 1.01 倍である（共有の機械で、load average は 28 から 50）。聞く札がない対局では積まないので、実際の費用はこれより小さい。廃棄と使用の窓でも相手の窓を開く時の費用は、測っていない。

カードごとに `Turn` に数を足す形（`Turn::hoards` など）は、比べた上で外した。1枚の費用は最も小さいが、`turn.rs` が札の名を知り、残りの聞き手の数だけ `State` とカーネルの分岐が増える。

## 作る順

単位は 22 で、主に書くファイルで3本の列に分ける。1つの回は、列ごとに1つの単位である。

| 回 | 窓とターンの列（`turn.rs`、`state.rs`） | 区画と準備の列（`zones.rs`、`setup.rs`） | 数とランドスケープの列（`state.rs` の `Tokens`、`encode.rs`） | 開く枚数 | 累計 |
|---:|---|---|---|---:|---:|
| 0 | カードの単位だけ | | | 92 | 92 |
| 1 | L1 | Z2 | K1 | 45 | 137 |
| 2 | T | M1 | R1 | 68 | 205 |
| 3 | L2 | M2 | R2 | 96 | 301 |
| 4 | A | X1 | R3 | 66 | 367 |
| 5 | P | D | C | 68 | 435 |
| 6 | O | B | K2 | 43 | 478 |
| 7 | H | X2 | | 34 | 512 |
| 8 | E | Z1 | | 28 | 540 |

枚数は `uv run tools/cards/kernel_list.py --order` の実測である。1枚が待つ回の平均は 3.32 で、1つの単位を動かして得られる最もよい順は 3.30（T を L1 の前に置く）だった。L1 を先にするのは、T が L1 の広げる `Moved` を使い、L1 が最も危ない単位だからである。後の単位が前の単位の上に立つ関係は、スクリプトの `AFTER` にある（L2 は L1、O は L2、X2 は X1 と P、R2 は R1 と K1、R3 は R1、M2 は M1 の後）。

カーネルの単位は1つが 100 回の道具の呼び出しに収まる大きさで、仕組みと、それを使う札 2 から 4 枚だけを入れる。残りの札は、その回の3つの単位がマージされた後に、10 枚前後ずつのカードの単位で並べて作る。

| 単位 | 触るファイル（`engine/src/`） | 仕組みと一緒に入れる札 |
|---|---|---|
| L1 | `state.rs`、`turn.rs`、`card.rs`、`frame.rs`、`setup.rs` の `pending_bound` | Haggler、Collection、Hoard |
| L2 | 同じ。ほかに `obscheck.rs` の相手の窓 | Swamp Hag、Lighthouse、Enchantress |
| T | `turn.rs`、`zones.rs`、`card.rs`、`obscheck.rs` の `places` | Watchtower、Den of Sin、Tunnel |
| P | `turn.rs`、`docs/rules/turn-structure.md`、`verify_turns.rs` | Villa、Treasury、Wine Merchant |
| A | `turn.rs`、`card.rs`、`setup.rs` の段 | Crown、Procession、Crystal Ball |
| O | `turn.rs`、`card.rs`、`observe.rs`、`obscheck.rs` | Guard Dog、Fool's Gold、Masquerade |
| H | `turn.rs`、`state.rs`、`observe.rs` | Smugglers、Monastery |
| E | `turn.rs` の `ExtraTurns`、`verify_turns.rs` | Mission、Seize the Day |
| Z1、Z2 | `zones.rs`、`observe.rs`、`setup.rs` の `waiting_bound` | Z1 は Camel Train と Way of the Worm、Z2 は Archive と Gear |
| M1、M2 | `zones.rs` の `Supply`、`setup.rs`、`chance.rs`、`observe.rs` | M1 は Settlers と Castles、M2 は Ruins と Knights |
| X1、X2 | `setup.rs`、`card.rs` の `Companion`、`zones.rs` | X1 は Bandit Camp と Shelter、X2 は Vampire と Trader |
| D | `zones.rs`、`decision.rs`、`obscheck.rs` | Secret Passage、Mystic、Alley |
| B | `zones.rs` の `Pile`、`turn.rs` の `Playing`、`encode.rs` | Training、Defiled Shrine |
| K1、K2 | `state.rs`、`turn.rs` の返済と `Pay`、`encode.rs` | K1 は Baker と Relic、K2 は Stonemason |
| R1、R2、R3 | `state.rs`、`turn.rs` の `Buys` と窓、`encode.rs` | Barracks、Underling と Cave Dwellers、Rustic Village と Growth |
| C | `state.rs`、`encode.rs`、`batch.rs` | Quarry、Peddler、Charlatan |

どの単位も、`card.rs` の動詞、`Step`、`step_holds`、`RUNS`、自己検査の表に行を足す。そこは足すだけなので、ぶつかったら両方の行を残す（下の「外れるとしたら」の 3）。

道具の呼び出しから見た大きさ（見積り）: カーネルの単位 22 と、カードの単位が約 50 である（540 枚を 11 枚ずつ）。1つの回を1日とすると、カーネルは8日かかる。過去の例は1つで、`m2/triggers`（`Live::Moved` と 9 枚）は、最初のコミットが 12 月 22 日 17:39、最後のマージが 23 日 3:16 だった（枝の git log）。1月の末に間に合うかを決めるのはカーネルでなく、カードの単位を並べる数と、審査の回である。

### 最後に残す札

| 札 | 理由 |
|---|---|
| Black Market | 王国の外の札を対局に入れる。種類の上限 63 と、準備が作る `KindTable` の前提を1枚で崩す |
| Divine Wind | 対局の途中で Supply の 10 山が替わる。準備で数えた上限が全部やり直しになる |
| Way of the Chameleon | カードとコインを足す手順の全部に割り込む |
| Wizards の山（Student、Conjurer、Sorcerer、Lich） | 4 枚が一緒に入り、5 つの仕組みと追加ターンを待つ |
| Capitalism、Enlightenment | 種別がターンで変わるので、種別を読む全部の札と検査の記録に触る |
| Shadow の 5 枚 | 裏面の情報が、観測、サンプリング、検査の3つに欄を足す。5 枚のために払う費用が最も大きい |
| Fleet、Voyage、Island Folk、Seize the Day | ターンの順の検査を作り直す単位にまとめる |

## 外れるとしたら

どれも、カーネルの単位を始める前に、使い捨ての枝で確かめられる。

1. `Marks` で、どの写しも出来事1回に1度だけ、どの順でも働く。作って確かめた: Haggler 2 枚と Hoard 2 枚で Duchy を1枚買い、窓の答えの全部の順をたどるテスト `two_hagglers_and_two_hoards_act_once_each_on_one_purchase_in_every_order`。どの順でも獲得は 5 枚で、順は 6 通り、増えた獲得では誰も働かない。
2. **相手の窓を足しても、二つの世界の検査が通る。** 最も小さい試し: Road Network の形の聞き手（相手の獲得で1枚引く）だけを入れ、Remodel、Sentry、Possession のある 12 枚のプールで `obscheck 500 5 1000 1 1000` を動かす。手番の人の手順が下に待つ間に相手が引くので、フレームが名指す札の宣言が足りなければここで落ちる。速さの上限は上の実測の 1 パーセントで、廃棄と使用の窓も足して測り直す。
3. **3本の列は並べて進む。** 最も小さい試し: L1、Z2、K1 の型と手順の骨だけを3つの枝に書き、`cargo check` を通してから、3つを順にマージする。手で直す所が、足した行の並び以外にあれば、列を2本に減らす。2本の時は、数とランドスケープの列を窓の列の後ろに回す。並べて作ったカードの枝の例では、`m2/dark-ages-a` と `m2/plunder-a` を試しにマージすると（`git merge-tree`）、`engine/src/` では `selfcheck.rs`、`selfcheck/mats.rs`、`setup.rs`、`state.rs` がぶつかり、`turn.rs` と `zones.rs` はぶつからなかった。どちらもカーネルを大きく変えない枝なので、カーネルの単位どうしの例ではない。
