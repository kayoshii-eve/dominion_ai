# Dominion AI 研究用エンジン: 既存実装と先行研究の事実集

調査日: 2026-12-15。判断は含めない。事実と出典のみ。
凡例:
- [確認] gh API / リポジトリのファイル / 論文 PDF を実際に読んで確かめた
- [要約] WebSearch の要約文や検索スニペットで得た。原典を読んでいない
- [未確認] 調べたが分からなかった、または分からないまま推測を避けた

GitHub のメタデータ (言語・ライセンス・最終コミット・サイズ) は `gh api repos/<owner>/<repo>` の値。
「ライセンス: なし」は GitHub が license を検出しなかった意味で、LICENSE ファイルが無い、またはあっても標準形式でない。

---

## 1. エンジン比較表

| エンジン | URL | 言語 | ライセンス | 最終コミット | 対応カード | 選択の渡し方 | 状態の clone | 隠れ情報 | テスト | 速度 |
|---|---|---|---|---|---|---|---|---|---|---|
| Geronimoo DominionSim | https://github.com/Geronimoo/DominionSim | Java | MIT | 2026-07-28 | 拡張 19 セット (Base/OldBase/Intrigue/Seaside/Alchemy/Prosperity/Cornucopia/Hinterlands/Dark Ages/Guilds/Adventures/Empires/Nocturne/Promo/Plunder/Rising Sun ほか)。cards/ に約 621 個の Card クラス | ボット XML の buy ルール + Java にハードコードされたカード別ロジック。決定点ごとに止まる API なし | DomPlayer に clone/コピー処理あり (行 3459)。ゲーム途中の複製用途かは未確認 | 未確認 | src/test に 2 ファイル (カード集合の整合性のみ) | 2011 年の告知記事で「1,000 ゲームを 1 分未満」(作者の主張) |
| Dominiate (rspeer) | https://github.com/rspeer/dominiate | CoffeeScript (JS) | MIT (LICENSE.txt 確認) | 2021-04-21 | card_list.txt で完成 158 枚、未実装 12 枚 (Possession, Scheme, Stash 等)。Base〜Prosperity/Hinterlands 辺りまで | 戦略オブジェクト (buy 優先リスト) + BasicAI のコールバック。step 型でない | `State.copy()` あり。ただしコメントに「未知の情報をランダム化した copy を AI に渡すのは未実装 (TODO)」 | `hypothetical(ai)` で山札を乱数で埋めた状態を作る設計 (コードのコメント) | testSimulation.coffee 1 ファイル (nodeunit) | 未確認 |
| pydominion (dwagon) | https://github.com/dwagon/pydominion | Python | なし (GitHub 未検出、LICENSE ファイル無し) | 2026-06-04 | cards/ 直下に約 543 ファイル + cards/old に 55。Event/Landmark/Project/Way/Ally/Trait/Prophecy/Hex/Boon/Artifact まで別モジュールで実装 | Player 基底クラスの同期コールバック (`card_sel`, `plr_choose_options`, `user_input` が NotImplementedError の抽象メソッド)。TextPlayer / BotPlayer / RandobotPlayer。step 型でない | code search で deepcopy ヒットなし。専用 clone API は確認できず | 未確認 | tests/ に 64 ファイル + GitHub Actions (tests.yml) | 未確認 |
| pyminion (evanofslack) | https://github.com/evanofslack/pyminion | Python (3.12+) | MIT | 2026-12-07 (v0.6.0 は 2026-11-07) | expansions/ に base, intrigue, seaside, alchemy のみ。1 ファイルあたり 14〜34 定義 | Decider / BotDecider のコールバック (`action_priority`, `buy_priority`)。step 型でない。Human クラスあり | `Game.__copy__` は「プレイヤー・設定を共有して順序・trash・効果レジストリを作り直す」シミュレータ用で、ゲーム途中の複製ではない | 未確認 | tests/ に 115 の test_*.py | README の例は 1,000 ゲームのシミュレーションだが速度の記載なし |
| DomRL (benzyx) | https://github.com/benzyx/DomRL | Python | MIT | 2021-03-20 | Base のみ (cards/base.py に 11 クラス)。README「現状 Base 全カード対応」 | `Agent.policy(decision, state_view) -> List[int]` のコールバック。Decision オブジェクトに選択肢と num_select。ゲームループは `Game.run()` が回す | code search で deepcopy ヒットなし。「シリアライズ可能な状態」を目標と README に記載 | StateView が相手の手札を None に伏せる。ただし自分の draw_pile の中身と順序を名前で渡す (コメント「Provincial 機能のため追加」) | tests/ に 3 ファイル。README 自身が「正しさのテストが必要」と記載 | 記載なし |
| JCA374/dominion-engine | https://github.com/JCA374/dominion-engine | Python + C | なし (未検出) | 2026-11-25 | Base 第 2 版の 26 王国カードのみ (Steam 版ルール) | Python 版はジェネレータ: `gen = g.run(); d = next(gen); d = gen.send(answer)` で決定点ごとに止まる step 型。C 版は decide コールバック | C 版は「ゲームは素の struct」で複製可能。`de_hide` で行動者に見えない情報を再配布。`de_resume_buy` / `de_resume_action` で途中から続行 | `de_hide` (C のみ) | test_parity.py (Python と C の同一シード一致)、test_cards_all.py、test_rules.py | 「C 版は Python 版の約 60 倍速 (GA エージェントで実測)」。絶対値の games/sec は記載なし |
| Dominulator (NathanTeeuwen) | https://github.com/NathanTeeuwen/Dominulator (sparant/Dominulator に同内容。GitHub の言語表示は HTML だが実体は C#) | C# | なし (未検出) | 2026-04-07 (NathanTeeuwen 側 commits) / sparant 側 pushed 2026-04-10 | Dominion/Cards/ に 15 ファイル、`card = new` 行の合計約 519 (Adventures 58, Alchemy 13, Base 32, Cornucopia 19, Dark Ages 52, Empires 76, Guilds 13, Hinterlands 26, Intrigue 25, Nocturne 77, Promo 11, Prosperity 27, Renaissance 50, Seaside 26, SecondEdition 14)。非王国カード・重複を含む概数 | `IPlayerAction` インタフェースの多数のコールバック (`GetCardFromSupplyToBuy` ほか数十個)。step 型でない | 未確認 | 未確認 | TestPrograms/ にシミュレーション実行プログラム (xUnit 形式のテストは未確認) | 未確認 |
| Provincial (techmatt) | https://github.com/techmatt/Provincial | C++ (DLL) + C# UI | MIT (GitHub API。作者ページには "All rights reserved" とあり不一致) | 2014-04-13 | Base, Alchemy, Intrigue, Prosperity, Seaside (CardEffect*.h) + 作者の友人考案のカスタム。個数は記載なし | 戦略 (buy メニュー + play 優先リスト) + `PlayerHeuristic.cpp` の簡易先読み | 未確認 | 未確認 | 未確認 | 作者ページ: 8 コアで約 40,000 ゲーム/秒 |
| dominion-az-v1 (JCA374) | https://github.com/JCA374/dominion-az-v1 | Python + C | なし | 2026-11-24 | dominion-engine (上記) の 26 枚 | IS-MCTS が購入決定のみ探索、他の決定は GA ゲノムが担当 | engine 側の C struct 複製を使用 | determinization (自分の山札順序・相手の手札と山札を毎シミュレーションで再配布) | pytest (engine ピン一致のテストを含む) | 1 購入あたり 400 シミュレーション。games/sec 記載なし |
| patricka3125/dominion-transformer | https://github.com/patricka3125/dominion-transformer | C++ | なし | 2025-12-09 | Base の一部のみ (cards/ に cellar, chapel, merchant, militia, mine, moneylender, remodel, throne_room, witch, workshop)。README に既知バグ (Throne Room) | OpenSpiel 互換を謳う (OpenSpiel の木には Dominion は無く外部実装)。AlphaZero 風を計画 | 未確認 | 未確認 | game/src/*_test.cpp あり | 記載なし |
| 0hDEADBEAF/crw | https://github.com/0hDEADBEAF/crw | Rust | なし | 2026-11-27 | 説明は "Dominion engine"。`crates/game/src/lib.rs` は 21 行の `add` 関数のみで、ゲームロジックは未実装 | - | - | - | プレースホルダのテスト 1 つ | - |

### OpenSpiel
- [確認] google-deepmind/open_spiel (Apache-2.0, 最終 push 2026-12-11) の git tree を `gh api .../git/trees/master?recursive=1` で全探索し、"domin" を含むパスは block_dominoes / team_dominoes (ドミノ) のみ。Dominion 実装は本体に存在しない。
- [確認] 外部の OpenSpiel 互換実装として patricka3125/dominion-transformer (上表、2025-11 作成、Base の約 10 枚) が見つかった。
- 出典: https://github.com/google-deepmind/open_spiel , https://github.com/patricka3125/dominion-transformer

### gym 形式の強化学習環境
- 汎用の公開 "Dominion gym" 環境は検索で見つからなかった (GitHub の "dominion gym" 検索は TypeScript の無関係な 2 件のみ)。
- kdchoi-mkt/reinforcement-learning-dominion (最終 2026-12-15, ライセンスなし): pyminion 0.6.0 を `greenlet` でラップして Gymnasium の `DominionEnv` にしている。ゲームループを greenlet で決定点ごとに止める方式 (`rush/gym_env.py` で `greenlet(self._game.play)` を確認)。行動 ID は固定 224 個、観測は 384 次元、Base 10 枚の固定王国で PPO。README 上、Big Money 相手の最後の 200 戦で 192 勝 (96.0%)。[確認 README とコード行]
- Yes-and/bachelors-thesis (2025-10-08): チェコの学位論文 (vskp.vse.cz) 用。pyminion ベース。README 上 REINFORCE が Big Money に 95%、Smithy Bot に 88%。[確認 README]
- yoshimura-tomoya/dominion_for_ReinforcementLearning (MIT, 2026-02-19): 修士論文コード。「pyminion の game ロジックを改変」と README 記載 (Kyushu 大 GPWS 2024 論文と同一著者名、下記)。[確認 README と tree]
- sdthompson1/dominion-rl (BSD-3, 2025-03-19): 1 人用の簡略 Dominion、約 20 枚 (Base/Alchemy/Seaside)、DQN。自前の Environment 抽象クラス。ゲームは固定ターン数で終了。[確認 README]
- benzyx/DomRL: 上表 (Base のみ)。arXiv 2405.06846 の謝辞が DomRL の拡張に言及 [確認]。
- 他に garrickf/dominion-rl (2021, Stanford CS238 の学期末課題), Tyler-Shepherd/dominion_RL (2019), stefandtw/dominion-agent (2022) が存在。中身は未精査。[ヒットのみ確認]

### 他言語の実装 (検索で見つかったもの。ほとんど休眠または小規模)
- Haskell: egonSchiele/dominion (2016, 111 stars), tuor713/dominion (2016)
- Rust: dradtke/rust-dominion (2014), oliverlee/dominion (2019)。0hDEADBEAF/crw は上述
- Go: pcarleton/go.dominion (2014), nickaubert/dominionator (2017), manishrjain/dominion (Apache-2.0, 2015)
- Julia: samanklesaria/jdom (2018, 1 件のみ)
- C++: kittikun/dominionrules (2015, 非活動と自称), bryant-ferguson/dominion (MIT, 2019), techmatt/Provincial (上表)
- Java: chadsprice/dominion-bot-arena (MIT, 2020): サーバ + ボット開発フレームワーク。Base 1・2 版, Intrigue, Seaside, Prosperity, Cornucopia, Hinterlands, Dark Ages, Guilds を README に記載 [確認]
- Clojure: kanwei/masquerade, piotrwocal/clojure-dominion
- いずれも中身は精査していない。上の「言語別 GitHub 検索」の結果一覧 (名前・最終 push) のみ確認。

---

## 2. Dominion AI の研究と試み

### 2.1 論文・学位論文 (一次資料を読めたもの)

| 文献 | 手法 | カード範囲 | 報告された強さ | 状態 |
|---|---|---|---|---|
| Gerigk & Engels, "Playing Various Strategies in Dominion with Deep Reinforcement Learning", AIIDE 2023 (Toronto)。https://ojs.aaai.org/index.php/AIIDE/article/download/27518/27291/31569 | Soft Actor-Critic (離散版)、多重集合ベースの状態表現。全決定をヒューリスティック無しで学習。自己対戦的に旧エージェントのコピーと対戦 | Base の王国カード 26 枚 (「32 枚中」) を使用。2 人用で訓練 | Big Money Bot に 74%。Single Witch 54%、Double Witch 42%、Chapel Bot 76.5% (Witch 入り訓練で 59.5%/57%)。Gardens Bot に 80.5% (専用に訓練した場合)。3 体の Big Money Bot 相手の 4 人戦で 63.5%。人間との対戦は未報告。「現エージェントの強さは人間水準に届かない」と明記 | [確認] curl で PDF を取得し pdftotext で全文を読んだ |
| Halawi et al., "Dominion: A New Frontier for AI Research", arXiv:2405.06846 (2024-05)。https://arxiv.org/abs/2405.06846 | Rainbow DQN の自己対戦。購入(gain)決定のみ学習し、アクションカード使用は Provincial のヒューリスティック。Dominion Online の 200 万局超のログをデータセットとして公開と記載 | Base 第 2 版のみ、2 人戦、王国はランダム 10 枚 | 1,000 局ずつ: vs Big Money 912 勝/27 分/61 敗、vs Double Witch 561/63/376、vs Village/Smithy Engine 418/24/558、vs Provincial の buy メニュー 575/62/363。人間との勝率は未報告 | [確認] arXiv HTML を WebFetch で読んだ。コードの URL は本文から確認できず。ハードウェアは 1080 Ti で 7,000 局に 45 分 |
| Jansen & Tollisen, "AIs for Dominion Using Monte-Carlo Tree Search", LNCS 9101 (IEA/AIE 2015)。修士論文 (Agder 大 2014) "An AI for Dominion based on Monte-Carlo methods"。コード: https://github.com/RobinTo/UCTDom (C++, ライセンス NOASSERTION, 2015-01-09) | UCT/MCTS。確率的ドローとプレイヤー間相互作用への独自対応 | 少数カード (範囲は未確認) | Gerigk 論文の引用によれば Witch 入り拡張 Big Money に 68.5%。検索要約では「中程度の経験の人間に 87.5% 勝ち、SingleWitch/DoubleWitch に 68.5%」(修士論文) | 書誌は Crossref で [確認]。数値は [要約] + Gerigk 論文内の引用 [確認] |
| Fisher, "Provincial: A Kingdom-Adaptive AI for Dominion" (2014)。https://graphics.stanford.edu/~mdfisher/DominionAI.html | 競争的共進化 (約 100 戦略を 5 つの上位戦略と対戦)。戦略は buy メニュー + play 優先リスト、`PlayerHeuristic.cpp` の簡易先読み | Base, Prosperity, Intrigue, Seaside の大半 + カスタム | 作者の主張: 経験者に十分対抗でき、Isotropic 上で高レベルでも勝率 5 割超、Goko の AI を「(trivially) destroy」。公式な人間評価なし。ベンチマークは自作カーネル (各カードセット 1 万局)。速度は 8 コアで約 40,000 局/秒 | [確認] 作者ページ。Gerigk 論文も「正式な評価は行われていない」と記載 |
| Fenner, "Artificial Neural Network-Assisted Heuristic Tree Search in Computer Dominion" (Oklahoma MSc 2014)。https://www.ou.edu/content/dam/CoE/CS/Thesis_Dissertations/2014/Spring%202014/cfenner-thesis.pdf | 分枝限定のヒューリスティック木探索 + 前向き NN で評価 | 自作シミュレータ。未知の拡張カードでも動作と記載 | 単純戦略相手の 4 人戦で 60% 超、未知カードの拡張でも最多勝を維持 (要旨) | [確認] PDF 全文 (要旨) |
| Slangen, "Strategies for the Deck Building Game Dominion" (Leiden 学部論文 2023-04) | Random / Smart / Monte Carlo (標準、Double、MCTS) / NN | 要旨に範囲記載なし | 「Smart 戦略が非常に強く、Monte Carlo の rollout に使うとさらに高い」 | [確認] PDF 冒頭と結論の一部のみ |
| 吉村・美添 (九州大), GPWS 2024, "デッキ構築型カードゲーム Dominion において多様なカードセットに対応可能な agent" | A3C ベースの自己対戦 RL、LSTM モデル。少数カードセットで訓練して未見のセットで評価 | 少数の選抜セット | 数値なし。未見のセットでも勝率が向上したと記載 | [確認] IPSJ のページ (https://ipsj.ixsq.nii.ac.jp/records/240729) |
| Scripts of Tribute 関連 (Kowalski ら arXiv:2305.08234、Loós AAU 2026 修士) | Dominion の論文ではない (Tales of Tribute の AI コンペ)。Dominion は背景として言及のみ | - | - | [確認] 読んで Dominion でないと判明。除外 |

Gerigk 論文が引く他の先行研究 [確認 (論文内の記述)]:
- Winder (2014): NN + TD/ヒルクライム/GA、Big Money に 74.7%。
- Fynbo & Nellemann (2010, ITU Copenhagen): 共進化 + NEAT、Big Money 3 体の 4 人戦で 54.33%。
- Angelopoulos & Metafas (2021): Q 学習、Chapel/Smithy のみ、3 ボット相手 57.44%。
- Geronimoo の "Challenges - First Game": 手作りヒューリスティックが Smithy Bot に 89% (単一王国)。
- Heijden (2014): Dominion の形式的記述。

### 2.2 その他 [要約] (原典未読)
- Mahlmann, Togelius, Yannakakis, "Evolving Card Sets Towards Balancing Dominion" (2012): 進化計算によるカードセットのバランス調整。URL は http://julian.togelius.com/Mahlmann2012Evolving.pdf (Tyler-Shepherd/dominion_RL の README が列挙)。
- Stanford CS230 (2019) ポスター/報告: Monte Carlo 学習で購入フェーズのみ、ヒューリスティック AI に 85% 超 [要約]。
- Q 学習の ResearchGate 論文 (Angelopoulos & Metafas とみられる) [ヒットのみ]。
- 2025〜2026 年の Dominion に関する新しい論文は、検索 (標準・拡張の 2 回) では見つからなかった。ただし検索の網羅性は保証できない。

### 2.3 非公式な試み (GitHub)
- JCA374/dominion-az-v1 (2026-11): IS-MCTS + 小さな MLP (AlphaZero 風)、Base 26 枚。README 上、GA ゲノムに対し 1,000 局で 69〜70% (400 シミュレーション/購入)、NN 単体 66.7%。[確認 README]
- Provincial の移植版が DomRL の `provincial_agent.py` として存在 [確認 tree]。

---

## 3. dominion.games 組み込みボット

- dominion.games は Shuffle iT のクライアントである。Gerigk 論文 (AIIDE 2023) が脚注 2 で https://dominion.games/ を指し、「Shuffle IT のエージェントはヒューリスティックベースで、Temple Gates のものより一般に弱いと見なされる」と記載 [確認 PDF]。
- "Lord Rattington" の存在: colonelpanic8/dominion-navigator の `data/card-data-audit-notes.md` に「`New Table` で空きスロットの add-bot アイコンを押すと `Lord Rattington` が参加する」とあり、dominion.games の卓に追加するボットの名前 [確認 gh API でファイル本文]。
- 強さ: 公式な強さ指標・レーティングは見つからなかった。非公式のデータとして colonelpanic8/dominion-game-logs (MIT, 2026-11) に LLM エージェントが Lord Rattington と戦った記録がある。READMEの一覧 (2026-11-11/12) に載る 10 局では Lord Rattington の勝ちが 3 局 (legacy-game08, 11, 12)、LLM 側が 7 局。標本が小さく、LLM 側の設定も一定でない。[確認 README 表の目視集計]
- 挙動の観察 (legacy-game08 の報告 [確認]): 王国に Colony/Platinum があるとき Platinum を購入し、5 Province + 2 Colony で終了。アクション王国 (Corsair, Cultist 等) と Landmark (Quest, Museum) を含むゲームを遂行。ゲームの複数拡張に対応。
- 実装方針の公開: ボットのソース・アルゴリズムの公開情報は見つからなかった。Beat the Bot (dominionstrategy.com 2017) は Lord Rattington を「Province を買い続ける、弱い対戦相手」の比喩として使うが、Geronimoo のシミュレータのボットの話で、dominion.games の記述ではない [確認 WebFetch]。
- 別系統: Temple Gates Games の Steam 版 Dominion AI。
  - Alex Irpan (2021-05): AlphaZero 風、Transformer、自己対戦のみ、ハードコードしたプレイルールなし [確認 WebFetch]。https://alexirpan.com/2021/05/23/dominion-temple.html
  - Theresa Duringer (GameTek, 2023-04): TD 学習 + AlphaZero 型探索、カード埋め込み、「500 枚超・15 拡張」、「勝率は 80% 超」と記載 (対戦相手は記載なし) [確認 WebFetch]。https://gametek.substack.com/p/big-brain-small-phone-ai-for-dominion
  - PC Gamer が「ニューラルネットによる AI」と報じる [見出しのみ確認]。
  - 公開されたソースは見つからなかった。dominion.games のボットとは別製品である。

---

## 4. 確認できなかった点

- Geronimoo DominionSim: ゲーム途中の状態複製 API の有無 (行 3459 の copy が何をするか)、隠れ情報の扱い、実測速度。
- Dominiate: 実測速度。拡張の網羅範囲 (card_list.txt の 158 枚の内訳は一部のみ確認)。
- pydominion: 状態複製、隠れ情報、速度。ライセンスは GitHub で未検出で LICENSE ファイルもない。
- pyminion: 途中状態の複製、速度、Prosperity 以降の対応 (tree には 4 拡張のみ)。
- Dominulator: 状態複製、隠れ情報、テスト、速度、ライセンス。
- Provincial: 状態複製、隠れ情報、テスト。ライセンスは GitHub MIT と作者ページの "All rights reserved" が食い違う。
- Dominiate の README 外の検索結果では AGPL-3 と書かれた要約があったが、リポジトリの LICENSE.txt (2021) は MIT 文面。古い版の可能性があり未確定。
- 各エンジンの games/sec は、Provincial (約 40,000/秒、8 コア、作者主張) 以外は公表値を見つけられなかった。実測はしていない。
- dominion.games ボットの実装・強さの公式情報。
- Wiki の Simulators ページ (wiki.dominionstrategy.com/index.php/Simulators) は Anubis のボット除けで取得できず、一覧を参照できていない。ほかに存在するシミュレータを見落としている可能性がある。
- Halawi 論文のコード・データセットの URL (本文から取れず)。
- Jansen & Tollisen の修士論文・Mahlmann 論文は原典を読んでいない。

---

## 5. 出典 URL

- Geronimoo/DominionSim: https://github.com/Geronimoo/DominionSim (DomSet.java, src/test を確認)
- 旧フォーク: https://github.com/Hyphen-ated/Geronimoo-s-Dominion-Simulator (2012)
- Geronimoo 告知: https://dominionstrategy.com/2011/06/22/geronimoos-dominion-simulator
- Dominiate: https://github.com/rspeer/dominiate (README, card_list.txt, gameState.coffee, testSimulation.coffee)
- pydominion: https://github.com/dwagon/pydominion (README, tree, dominion/Player.py)
- pyminion: https://github.com/evanofslack/pyminion (README, game.py, tree)
- DomRL: https://github.com/benzyx/DomRL (README, engine/game.py, agent.py, state_view.py)
- dominion-engine: https://github.com/JCA374/dominion-engine (README, RULES.md)
- dominion-v1: https://github.com/JCA374/dominion-v1 , dominion-az-v1: https://github.com/JCA374/dominion-az-v1
- Dominulator: https://github.com/NathanTeeuwen/Dominulator (Dominion/Cards/*.cs, IPlayerAction.cs)
- Provincial: https://github.com/techmatt/Provincial , https://graphics.stanford.edu/~mdfisher/DominionAI.html
- UCTDom: https://github.com/RobinTo/UCTDom
- OpenSpiel: https://github.com/google-deepmind/open_spiel
- dominion-transformer: https://github.com/patricka3125/dominion-transformer
- kdchoi-mkt RL: https://github.com/kdchoi-mkt/reinforcement-learning-dominion
- Yes-and thesis: https://github.com/Yes-and/bachelors-thesis
- yoshimura RL: https://github.com/yoshimura-tomoya/dominion_for_ReinforcementLearning
- sdthompson1: https://github.com/sdthompson1/dominion-rl
- dominion-bot-arena: https://github.com/chadsprice/dominion-bot-arena
- dominion.games ボット: https://github.com/colonelpanic8/dominion-navigator (data/card-data-audit-notes.md), https://github.com/colonelpanic8/dominion-game-logs
- Gerigk & Engels: https://ojs.aaai.org/index.php/AIIDE/article/download/27518/27291/31569
- Halawi et al.: https://arxiv.org/abs/2405.06846 , https://arxiv.org/html/2405.06846v1
- Jansen & Tollisen 書誌: https://api.crossref.org/works/10.1007/978-3-319-19066-2_5
- Fenner: https://www.ou.edu/content/dam/CoE/CS/Thesis_Dissertations/2014/Spring%202014/cfenner-thesis.pdf
- Slangen: https://theses.liacs.nl/pdf/2022-2023-SlangenFFemke.pdf
- 吉村・美添: https://ipsj.ixsq.nii.ac.jp/records/240729
- Irpan: https://alexirpan.com/2021/05/23/dominion-temple.html
- GameTek: https://gametek.substack.com/p/big-brain-small-phone-ai-for-dominion
- Beat the Bot: https://dominionstrategy.com/2017/10/10/beat-the-bot-1/
