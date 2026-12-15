# Dominion AI ルールエンジン: 調査結果 (2026-12-15 時点)

凡例: [確認] = 実際にページや API を読んだ。[二次] = 検索要約・他人の書き込み・要約ツール経由のみ。[未確認] = 取れなかった。

## 0. 取得上の制約 (最重要)
- Dominion Strategy Wiki (wiki.dominionstrategy.com) は Anubis (proof-of-work の bot 判定) が前に立ち、WebFetch では全ページで判定画面しか返らなかった [確認]。
  判定の回避はしていない。
  したがって Wiki 由来の「拡張ごとの王国カード枚数・山札外枚数・ランドスケープ枚数・仕組み」は一次確認できていない。
- riograndegames.com も WebFetch は 403。
- dominion.games のトップは JS アプリで、本文テキストは「Dominion Online」のみ。利用規約本文は読めていない。

## 1. 拡張一覧
### 1.1 Wikipedia (https://en.wikipedia.org/wiki/Dominion_(card_game)) の表 [確認: WebFetch 要約]
Cards = 箱のカード総数, Kingdom piles = 王国カードの山の数 (Wikipedia 表の値)。

| 拡張 | 発売 | 総カード | 王国の山 | 備考 |
|---|---|---|---|---|
| Intrigue | 2009-07 (1st), 2016-10 (2nd) | 500 / 300 | 25 / 26 | 2nd は入れ替えあり |
| Seaside | 2009-10 / 2022-06 (2nd) | 300 | 26 / 27 | |
| Alchemy | 2010-05 | 150 | 12 | Potion |
| Prosperity | 2010-10 / 2022-06 (2nd) | 300 | 25 | Coin token, Colony/Platinum |
| Cornucopia | 2011-06 / 2024 (2nd, Guilds と同梱) | 150 | 13 | |
| Hinterlands | 2011-10 / 2022-07 (2nd) | 300 | 26 | |
| Dark Ages | 2012-08 | 500 | 35 | Shelters, Ruins, Knights 等 |
| Guilds | 2013-06 / 2024 (2nd) | 150 | 13 | Coffers, Overpay |
| Adventures | 2015-04 | 400 | 30 | Events, Reserve, Tavern mat |
| Empires | 2016-06 | 300 | 24 | Debt, Landmarks, Events, 分割山 |
| Nocturne | 2017-11 | 500 | 33 | Night, Boons/Hexes, Heirloom |
| Renaissance | 2018-11 | 300 | 25 | Villagers, Projects, Artifacts |
| Menagerie | 2020-03 | 400 | 30 | Horse, Exile, Ways |
| Allies | 2022-03 | 400 | 31 | Favors, Allies, Liaison |
| Plunder | 2022-12 | 500 | 40 | Loot, Traits 等 |
| Rising Sun | 2024-09 | 300 | 25 | Prophecies, Omen, Shadow |
| Arcana | 2026 予定 (下記) | - | - | 17 番目 |

- 2nd edition / 更新パック: Dominion と Intrigue (2016-10)、Seaside / Prosperity / Hinterlands (2022-06〜07)、Cornucopia & Guilds (2024-03) [確認: Wikipedia]。Wikipedia は更新パックを「replacement-card update packs」と呼ぶ。
- 2025 年: Wikipedia に 2025 年発売の拡張はなし [確認]。2025-12 に Arcana の名称と箱絵が Facebook で公開 [確認: Wikipedia]。
- Arcana: Rio Grande のページ (検索結果の表示) は "New Release Q4 2026" [二次]。RPGGeek 系は Summer/Fall 2026 [二次]。Steam の掲載: 500 枚、王国 37 山 (うち Victory 5)、Studies と Carts、Projects 再登場 [二次: 検索要約のみ、原ページ未読]。
  2026-12-15 時点で発売済みかどうかは確認できていない [未確認]。
- 発売時点の取れていない項目: 各拡張の山札外カード枚数、ランドスケープの種類別枚数、導入された仕組みの Wiki 上の定義。仕組み列は私の一般知識で、出典の確認なし。

### 1.2 dominiontabs の card_db からの機械集計 (参考) [確認: JSON を取得し集計]
出典: https://raw.githubusercontent.com/sumpfork/dominiontabs/master/card_db_src/cards_db.json (819 エントリ, 2026-12-14 時点の master)。
エントリは版違い (1stEdition / 2ndEdition / Removed / Upgrade) や fan set を含み、実カード枚数とは一致しない。
集計は types に Event/Landmark/Project/Way/Ally/Trait/Prophecy を含むかどうかでの分類で、Wiki との突き合わせ未実施。

| set タグ | ランドスケープ型 | それ以外 |
|---|---|---|
| adventures | 20 | 38 |
| allies | 23 | 55 |
| empires | 34 | 34 |
| menagerie | 40 | 31 |
| plunder | 30 | 41 |
| renaissance | 20 | 30 |
| risingSun | 25 | 25 |
| nocturne | 0 | 75 |
| alchemy / darkAges | 0 | 13 / 42 |
| promo | 1 | 13 |

- 「それ以外」には王国カードのほか山札外カード (Heirloom, Boon, Hex, State, Artifact, Loot, Shelter, Ruins, Prize, Horse 等) と、sheet/ラベル用エントリが含まれる。分離はしていない。
- types に現れるタグ全種 (確認): Action, Ally, Artifact, Attack, Augur, Boon, Castle, Clash, Command, Curse, Doom, Duration, Event, Fate, Fort, Gathering, Heirloom, Hex, Knight, Landmark, Liaison, Loot, Looter, Night, Odyssey, Omen, Prize, Project, Prophecy, Reaction, Reserve, Reward, Ruins, Shadow, Shelter, Spirit, Start Deck, State, Townsfolk, Trait, Trash, Traveller, Treasure, Victory, Way, Wizard, Zombie.
- Arcana の set タグは card_db に存在しない [確認: sets_db.json のキー一覧に無し]。

## 2. dominion.games
全て Shuffle iT フォーラムの投稿 (古いものは 2017〜2019 年頃) で、現行仕様の保証はない。
- 運営: Shuffle iT (2017-01 から) [確認: Wikipedia 経由]。以前は Goko (2013-03 開始)、Making Fun (2015-10 の 2.0)。
- カード範囲: 商標の「全カード実装、新拡張は即時追加」は [二次: playpile 等の商品紹介]。サブスクリプション (Silver/Gold) 制で、無料アカウントは 2nd edition 基本のみ [二次]。プレイ時、卓の参加者のいずれかが購読しているカードを使える [確認: Official FAQ topic=2246]。
- レーティング [確認: https://forum.shuffleit.nl/index.php?topic=1679.0]: Glicko-2 (μ, φ, σ)。順位は μ-2φ、Level = 50 + 7.5 x (μ-2φ) を四捨五入、下限 0、新規は 20。勝敗/引分のみ反映 (点差は無関係)、投了は負け。2 人戦と 3-4 人戦は別系統。3 人戦の 2 位は 1 位に負け、3 位に勝ちの扱い。リーダーボードは毎日 00:00 UTC 更新、上位 20 と自分・フレンドを表示。5 人以上、bot 入り、familiar cards を尊重する卓は常に unrated。
- 対局の形式 [確認: topic=845 Matchmaking]: Quick Match / Good Match (レート近傍。Equal opponent は約 15 レベル差まで、Any は約 60) / Bot Match。マッチングタブは 1v1。卓主催者が王国の抽出元カード集合と Advanced Options を指定する。Find a game は familiar cards を無視する。
  → 「レート戦の王国の決め方」「ランドスケープ枚数」「Young Witch の bane の規則」を定めた公式文書は見つかっていない [未確認]。ランドスケープの語はこれらのページに無かった。
- Colony/Platinum と Shelters [確認: https://forum.shuffleit.nl/index.php?topic=4051.0, 管理者 Stef の返信]: 「王国を作った後でカードを 1 枚ランダムにめくり、Prosperity ならコロニー、Dark Ages なら Shelters」という推奨ルール (flip) に従う。「Online also allows you to ignore this rule」で、卓設定で手動指定もできる。レート戦で同じかどうかは記載なし。確率の数値は未確認。
- 公式 FAQ [確認: topic=2246]: 再生 (replay) 機能なし。ゲーム番号はログ冒頭・チャット・終了画面に出る。bot 規約・スクリプト規約への言及なし。
- bot の扱い [確認: Shuffle iT フォーラム]: 公式 bot (Lord Rattington) あり。卓に bot を追加できる。bot 入りは unrated。第三者 bot の可否を定める規約本文は未確認 [未確認]。
  参考: 2019 年選手権ルールは card tracker (部分的にでも自動化したもの) を禁止 (7.5) [確認: topic=3509]。大会ルールであり、サイト一般の規約ではない。
- 2021 年に Temple Gates Games 版 (別製品、NN 製 AI 付き) が early access [確認: Wikipedia]。

## 3. 人間の対局ログ
- Dominion Online Dataset (Halawi ら、arXiv 2405.06846 "Dominion: A New Frontier for AI Research", 2024-05) [確認: ar5iv と PDF を読了]:
  - サーバーに 2,000,000 局超のログがあり、うち 30,000 局 (レート付き 2 人戦、2nd edition 基本カードのみ) を整理して「made easily available online」と記載。ただし本文に URL は無い。ダウンロード先は見つからず [未確認]。許諾/ライセンスの記載も無し。
  - 各局にプレイヤー両者の μ, φ が付く。
  - ログ形式 (Table 3): 先頭にプレイヤー ID 2 つ、Supply 行、ゲーム ID。以降 1 行 1 イベントで "P1 - PLAY: 1 Harbinger", "DRAW: 1 Cellar", "GETS ACTION (1)", "LOOK AT: ...", "TOPDECK", "DISCARD", "REVEAL", "GAIN", "PLAY TREASURES FOR (4)", "BUY AND GAIN", "SHUFFLES", "NEW TURN (10, 0)", "STARTS WITH: 7 Copper"。
  - 本ログで確認できる点: DRAW 行に引いたカード名が入る。SHUFFLES 行はあるが、シャッフル後の山の並び (順序) 自体の行は無い。乱数 seed の記載も無い。
- 再現性の判定材料 (事実のみ): 引いたカード列 (DRAW, LOOK AT, REVEAL) が記録されているので、各シャッフル後の実際の引き順は事後に復元できる。しかしログは「イベントの結果」の列で、選択肢の一覧 (選べたが選ばなかった候補、プレイ可能手の集合) は載っていない (抜粋を見た範囲)。完全な全選択・全選択肢の再現ができるかは、全体 (30,000 局) を見ていないので [未確認]。
- 抜粋 (Table 3) 以外のログ全文、ブラウザ側の dominion.games ログ URL 形式、API の有無は確認できていない [未確認]。検索では dominion.games の log を URL で引ける根拠は見つからなかった。FAQ は replay 機能なしと記載。
- コピペログを解析するスクリプト例: https://gist.github.com/mathandy/9395296a87c7e0fc48169ae5018e840a ("starts with", "buys and gains", "gains", "exiles" の文字列で解析。手作業で log.txt に貼る方式) [確認]。
- Isotropic / Councilroom 時代 [確認: https://groups.google.com/g/councilroom-dev/c/GEzZphHos-s, 2016-11 のスレッド]:
  - raw_games 約 18.0 百万局 (圧縮済みで約 33 GB)、games (パース済み JSON 風) 約 16.0 百万局 (非圧縮約 92 GB)、DB 全体約 161 GB。MongoDB に格納。
  - 提供は DB ダンプ、コレクション単位のダンプ、サーバーのアカウントのいずれか、と Mike McCallister が申し出ていた。S3 に月単位で置いてある可能性も言及。2016 年時点の話で、現在の公開状況は [未確認]。
  - 期間の記載なし。2010〜2013 年という前提は本スレッドでは確認できない。
  - 1 ログ形式は「raw は Isotropic のテキストログ」と読めるが、本文の確認は取れていない [二次]。
  - 関連リポジトリ: https://github.com/andrewblim/dominionstats (fork of rrenaud/dominionstats)。update_loop.py が councilroom から 1 か月分のログを取得・パースして DB に入れる。README では、データが欲しければ rrenaud へメールを、と書かれる。ライセンス記載なし。URL 形式・ログ形式は README に無い。
- スクレイピングの規約: Shuffle iT の利用規約 ("Terms and Rules" ページ) 本文には到達できなかった [未確認]。大量取得は行っていない。

## 4. 機械可読カード DB
- sumpfork/dominiontabs [確認: GitHub API, raw ファイル]:
  - 場所: card_db_src/ (ソース、JSON) と src/domdiv/card_db/ (パッケージ用生成物、.json.gz)。ファイル: cards_db.json, sets_db.json, types_db.json, labels_db.json、言語ディレクトリ。
  - 言語 (card_db_src): cs, de, en_us, es, fr, it, nl_nl, xx。**ja (日本語) は無い**。
  - 形式: cards_db.json は配列。要素は {card_tag, cardset_tags, cost, group_tag, randomizer, types, ...}。言語ファイル (例 cards_en_us.json) に description, extra (裁定の説明文を含む) が入る。
  - ライセンス: LICENSE.md は MIT (Peter Gorniak, 2010-2025)。ただし「Dominion の文章と画像の権利は Rio Grande Games にあり、非商用に限る」という例外が付く [確認]。GitHub API の license 判定は NOASSERTION。
  - 最終 push 2026-12-14 [確認]。Arcana のデータは未収録 [確認]。
- 他の DB: 検索で出たのは kmk_tools (silasary) 等の言及のみで、内容は未確認 [未確認]。Wiki のカードリスト (Anubis で不可)、dominionstats のカード定義も未確認。
- 日本語名: 上記 DB に無し。日本語名の出所は本調査では確認できなかった [未確認]。

## 5. ルールの拠り所
- 公式ルールブック PDF (Rio Grande Games) [確認: https://forum.shuffleit.nl/index.php?topic=4256.0 のモデレーター投稿に列挙。PDF 自体は未取得]:
  - 基本 2nd: https://www.riograndegames.com/wp-content/uploads/2016/09/Dominion2nd.pdf
  - Intrigue 2nd: https://www.riograndegames.com/wp-content/uploads/2016/09/Dominion-Intrigue-2nd-Edition-Rules.pdf
  - Seaside 2nd: .../2022/01/Seaside2nd.pdf, Prosperity 2nd: .../2022/05/Prosperity2nd.pdf, Hinterlands 2nd: .../2022/05/Hinterlands2nd.pdf
  - Cornucopia/Guilds: .../2024/02/CornucopiaGuilds.pdf, Dark Ages: .../2022/03/Dominion-Rules-DarkAges.pdf
  - Alchemy: .../2013/02/Dominion-Alchemy-Rules.pdf, Adventures: .../2015/01/Dominion-Adventures-Rules.pdf, Empires: .../2016/01/Dominion-Empires-Rules.pdf, Nocturne: .../2017/08/Dominion-Nocturne-Rules.pdf, Renaissance: .../2018/08/Dominion-Renaissance-Rules.pdf, Menagerie: .../2020/01/Dominion-Menagerie-Rules.pdf, Allies: .../2021/09/Dominion-Allies-Rules.pdf, Plunder: .../2022/08/DomPlunder.pdf, Rising Sun: .../2024/04/DomRisingSunRules.pdf
  - 全て https://www.riograndegames.com/wp-content/uploads/ 配下。Arcana のルールブックは未確認。
  - 同投稿は、基本の別 URL (Dominion-2nd-Edition-Rules.pdf) が 404 だったという報告も載せる。
- Wiki の構成・裁定ページ: Anubis で読めず [未確認]。検索結果に Base, Intrigue, Nocturne, 2nd_edition, Expansion, Shuffle_it ページが出る (内容は未確認)。
- Donald X. の裁定: dominionstrategy.com の Wiki カードページや forum の裁定スレッドが集約先と推測されるが、本調査では確認できていない [未確認]。
- 他: BGG の Dominion FAQ (https://boardgamegeek.com/wiki/page/Dominion%20FAQ) がルールブック一覧の存在に言及 [二次]。
- dominiontabs の extra フィールドに、カード別の裁定文 (英語) が含まれている [確認: 抜粋を目視]。出典の範囲は未検証。
- 2019 年のルール調整: https://forum.shuffleit.nl/index.php?topic=3767.0 (Dominion 2019 Errata and Rules Tweaks) [二次: タイトルのみ]。

## 出典 URL 一覧
- https://en.wikipedia.org/wiki/Dominion_(card_game)
- https://arxiv.org/abs/2405.06846 , https://ar5iv.labs.arxiv.org/html/2405.06846
- https://groups.google.com/g/councilroom-dev/c/GEzZphHos-s
- https://github.com/andrewblim/dominionstats
- https://github.com/sumpfork/dominiontabs , https://raw.githubusercontent.com/sumpfork/dominiontabs/master/LICENSE.md
- https://forum.shuffleit.nl/index.php?topic=845.0 / 1679.0 / 2246.0 / 1100.0 / 3509.0 / 4051.0 / 4256.0
- https://gist.github.com/mathandy/9395296a87c7e0fc48169ae5018e840a
- 読めなかった: wiki.dominionstrategy.com 各ページ (Anubis)、riograndegames.com (403)、rpggeek.com (403)
