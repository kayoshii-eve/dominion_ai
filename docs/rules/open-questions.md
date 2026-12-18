# 未決の質問

公開された裁定で決まらないルールと、範囲の判断をここにためる。統括がまとめてユーザーに出す。流れは [README.md](README.md) にある。

## 書式

各質問は次の項目を持つ。

- ID: `Q-0001` のように、連番で振る。欠番にしても詰め直さない。
- 質問した日: `YYYY-MM-DD`。
- 状態: `未回答`、`回答済み`、`反映済み` のどれか。
- 質問: 何を決めたいのか。
- 分かっていること: 事実と出典の URL。確認できたものと、確認できていないものを分けて書く。
- 選択肢: 自然な選択肢がある時だけ書く。
- 回答: 答えと日付。未回答の間は空にする。

出典のラベルは [docs/research/data-and-formats.md](../research/data-and-formats.md) に合わせる。`[確認]` は実物を読んで確かめたもの、`[二次]` は二次情報、`[未確認]` は確かめていないものを指す。

## Q-0001 dominion.games のレート戦の王国の決め方

- 質問した日: 2026-12-16
- 状態: 回答済み（2026-12-17、ユーザー。選び方は分からないという答え）
- 質問: dominion.games の2人戦のレート戦は、王国をどう作るのか。次の点を知りたい。
  - ランドスケープ（Events、Landmarks、Projects、Ways、Traits、Allies、Prophecies）を何枚入れるか。枚数と、選び方（王国カードと同じ山から選ぶのか、別に選ぶのか）。
  - Colony / Platinum と Shelters を使うかどうかの決め方と、その確率。
  - Young Witch の bane をどう選ぶか。
  - 除外されるカードやランドスケープ、選ばれやすさに重みがあるかどうか。
- 分かっていること（出典は [docs/research/data-and-formats.md](../research/data-and-formats.md) の2節）。どれも Shuffle iT フォーラムの投稿で、古いものは 2017〜2019 年頃のため、現行仕様の保証はない。
  - 卓の主催者が、王国の抽出元のカード集合と Advanced Options を指定する。Find a game は familiar cards を無視する。[確認: https://forum.shuffleit.nl/index.php?topic=845.0]
  - Colony / Platinum と Shelters は、管理者 Stef の返信によると、王国を作った後でカードを1枚ランダムにめくり、Prosperity なら Colony、Dark Ages なら Shelters を使う推奨ルール（flip）に従う。オンラインではこのルールを無視して手動で指定することもできる。レート戦で同じかどうかは記載がなく、確率の数値は未確認。[確認: https://forum.shuffleit.nl/index.php?topic=4051.0]
  - レート戦の王国の決め方、ランドスケープの枚数、Young Witch の bane の規則を定めた公式文書は見つかっていない。マッチメイキングのページ（topic=845）にランドスケープの語はない。[未確認]
  - 5人以上、bot 入り、familiar cards を尊重する卓は、常に unrated になる。[確認: https://forum.shuffleit.nl/index.php?topic=1679.0]
- 選択肢: なし。事実が分かれば決まる。ユーザーの経験で分かる範囲を教えてほしい。
- 回答（2026-12-17、ユーザー）: 王国の選び方は分からない。ランドスケープは最大4つになる時があり、その確率は低いという印象である（ユーザーの印象であり、測った値ではない）。

## Q-0002 プロモカードを対象にするか

- 質問した日: 2026-12-16
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: プロモカードをエンジンの対象に入れるか。ADR 0001 は全拡張を対象としているが、プロモカードの扱いは決めていない。
- 分かっていること:
  - 無料アカウントは 2nd edition の基本セットだけ。[二次]
  - dominion.games は、購読しているカードを卓の参加者のいずれかが持っていれば使える。[確認: https://forum.shuffleit.nl/index.php?topic=2246.0]
  - dominion.games がどのプロモカードを提供しているかは、確かめていない。[未確認]
  - dominiontabs の card_db には、set タグが promo のエントリが 14 件ある（ランドスケープ型 1、それ以外 13）。fan set や版違いを含むため、実際のプロモカードの枚数とは一致しない。名前、コスト、種別の事実は取れる。[確認: https://raw.githubusercontent.com/sumpfork/dominiontabs/master/card_db_src/cards_db.json を集計した結果、docs/research/data-and-formats.md の1.2節]
- 選択肢:
  - A. すべてのプロモカードを入れる。
  - B. dominion.games が提供するプロモカードだけを入れる。
  - C. プロモカードは入れない。
- 回答（2026-12-17、ユーザー）: 選択肢 B。dominion.games にあるプロモカードだけを入れる。

## Q-0003 dominion.games のログに、相手の引いたカード、Clean-up で捨てたカード、こっそり見たカードが出るか

- 質問した日: 2026-12-16
- 状態: 回答済み
- 質問: 人間の対局ログを再生に使うために、ログに何が残るかを知りたい。相手が引いたカード、Clean-up で捨てたカード、Sentry のように本人だけが見たカードは、相手の側から分かるか。
- 分かっていること:
  - 手札は枚数だけが公開で、捨て札は一番上の1枚だけが公開である。場のカードと脇に置いたカードは原則として公開である。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 9 ページ目]
  - 「見る」は本人だけが見る。「公開する」は全員が見る。[確認: 同 8 ページ目]
- 回答（2026-12-16、ユーザー）: 相手が引いたカードは、公開されたものだけ分かる。たとえば山札の上から何枚かを公開し、そのうち1枚を手札に加えるカードでは、どれが手札に入ったか分かる。Clean-up で捨てたカードは、捨て札の一番上の1枚だけが見える。それがどのカードになるかの規則は分からない（Q-0004 に分けた）。相手がこっそり見たカードは分からない。
  - エンジンへの反映（統括の読み）: 普通に引いたカードはログに出ないので、ログでは札のない出来事（`engine/src/log.rs` の `Event::Drew { card: None }`）として置き、ログに出た引きだけを照合する。札のない出来事は、`GameLog::fallback_seed` の乱数が答える。この乱数で埋めて最後まで届くのは、同じシードで記録したログだけである。人の対局のログは、再生の前に、後の公開の出来事から札を埋める（`docs/design/engine-architecture.md` の「ログと再生」）。

## Q-0004 Clean-up の後、捨て札の一番上にどのカードが来るか

- 質問した日: 2026-12-16
- 状態: 回答済み
- 質問: Clean-up で場のカードと手札を捨てた後、捨て札の一番上（公開される1枚）はどのカードか。dominion.games が使っている決まりを知りたい。Harbinger のように捨て札の途中から1枚を取った後の一番上も、同じく知りたい。
- 分かっていること:
  - 捨て札の一番上は公開で、それ以外の順番は意味を持たない。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 9 ページ目]
  - ユーザーの観察では、Clean-up の後に1枚だけ見えるが、どれになるかの規則は分からない（Q-0003 の回答）。
  - ルールブックでは、Clean-up で捨てる順番は問われず、手札の札を場の札の下に隠してもよい。どれを上にするかはプレイヤーに任されている。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 5 ページ目]
  - エンジンは当面、次の取り決めを仮定として置く。Clean-up では、手札と場の札を一度に捨て、捨てた札の中から `Chance` が選んだ1枚が一番上になる。プレイヤーは選ばない（決定にすると毎ターン1つ増える）。種類の番号の大きい札が上になる決まりにもしない（相手に、無かった種類が分かってしまう）。捨て札を探して1枚を取った後（Harbinger など）も、どの札が動いたかによらず、残りから `Chance` で一番上を決める。`engine/src/zones.rs` の `Own::discard_top` と、モジュールの説明に、この質問の ID を書いた。[未確認]
- 選択肢:
  - A. 手札の最後の1枚が上（サイトの捨てる順に依存する）。
  - B. 場のカードの最後の1枚が上。
  - C. プレイヤーが選ぶ。
- 回答（2026-12-16、ユーザー）: 「わからないので一旦乱数で進めて」。サイトの決まりは分からないので、当面は乱数で決める。
  - エンジンへの反映: 上の仮定（捨てた札の群の中から `Chance` が一番上を選び、捨て札から札が離れた後は、残りから `Chance` で選び直す）を、ユーザーがサイトの決まりを知るまでの決まりとして使う。コードは変えていない。PR 26 の観測の検査の読み（`engine/src/obscheck.rs` の `step_seen` は、同じフレームが表向きに捨てた札が一番上に出た時、その一番上を読まない）は、この決まりに依る。表向きに捨てた札の中から選ぶ一番上が隠れた札によらないことは、`engine/src/zones.rs` のテスト `the_top_after_a_bulk_discard_is_drawn_by_chance_from_the_cards_discarded` が確かめる。決まりを変える時は、区画と検査の読みを一緒に変える。

## Q-0005 1回の Attack に対して、同じ Reaction を何度も公開できるか

- 質問した日: 2026-12-16
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: 相手が Attack を出した時、Moat のような Reaction を、同じ Attack に対して2回以上公開できるか。手札に2枚ある時に、2枚とも公開できるか。
- 分かっていること:
  - Reaction は1枚ずつ使う。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 6 ページ目]
  - 同じカードを何度も使えるかは、手元の9冊のルールブックでは見つからなかった。[未確認]
  - エンジンは当面、1回の窓（同時に起きることを並べる場）で、Reaction の種類ごとに1回だけ選べるとする。`engine/src/turn.rs` の `Window::used` に、この質問の ID を書いた。
- 回答（2026-12-17、ユーザー）: 今のエンジンの決まりのままでよい。ルールの上は、同じ Attack に2回目の公開もできるはずである。ただし dominion.games は、そのような意味のない行為ができないように実装されていそうだ、とユーザーは言った。エンジンの決まりは変わらない。

## Q-0006 財宝を「まとめて出す」選択肢を設けるか

- 質問した日: 2026-12-16
- 状態: 回答済み
- 質問: 財宝を1枚ずつ出す決定とは別に、手札の財宝をまとめて出す選択肢を置くか。
- 分かっていること: 財宝は1枚ずつ、好きな順に出せる。出さずにおいてもよい。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 5 ページ目]
- 回答（2026-12-16、ユーザー）: あると便利だと思う。ユーザーの記憶では、dominion.games の自動の財宝出しは、出すと不利益が出る可能性がある財宝や、出す時に決定が要る財宝（Cursed Gold、Fool's Gold、Goat、持続の財宝など）を出さない。この一覧はユーザーの記憶で、確かめていない。
  - エンジンへの反映: 財宝を出す段に「まとめて出す」モードを足した。カードごとに「自動で出してよいか」を持たせ、財宝のカードでは書き忘れるとコンパイルが通らない（`engine/src/card.rs` の `Behavior::AUTOPLAY`、ADR 0010）。

## Q-0007 Overlord の現行の文面はどちらか

- 質問した日: 2026-12-16
- 状態: 反映済み（2026-12-18、単位 4。答えは 2026-12-17、ユーザーが提供したページから出た。ユーザーの回答ではない）
- 質問: Overlord は、選んだカードに「なる」のか（場を離れるまでそのカードの名前、コスト、種別を持つ）、Band of Misfits の現行の文面のように、Supply のカードを Supply に置いたまま使うのか。また、Command のカードを選べないという制限はあるか。
- 分かっていること:
  - 手元の Empires のルールブックでは、Overlord は選んだカードに場を離れるまでなる。自分を動かす効果は Overlord を動かす。Throne Room で複数回使うと、選ぶのは1回目だけである。Command についての記述はない。[確認: sources/rulebooks/text/Dominion-Empires-Rules.txt の PDF 10 ページ目]
  - 手元の Dark Ages のルールブック（2020 年版）では、Band of Misfits は Supply のカードを Supply に置いたまま使い、そのカードは場に出ない。Command のカードは選べない。[確認: sources/rulebooks/text/Dominion-Rules-DarkAges.txt の PDF 5 ページ目]
  - ユーザーが提供した 2025 年 2 月のエラッタのページ（日本語のドミニオン wiki）の表では、現行の Band of Misfits と Overlord が選べるのは、Command でも Duration でもないカードである。同じ表は、Inheritance と Way of the Mouse も持続でないカードに限る。[ページから読んだ。どれも準備が受け入れない札で、作っていない]
  - `data/cards/empires/overlord.toml` は Overlord に Command の種別を付けている（dominiontabs の現行版の情報）。Empires のルールブックが後の改訂を反映していない可能性がある。[未確認]
  - エンジンは両方の形を表せる（`Plan::become_card` と `Plan::play_supply`）。Overlord のカードの単位で、この答えに合わせて選ぶ。
- 回答（2026-12-17、出典から）: Overlord はコスト 8 Debt の Action と Command である。使うたびに（Throne Room や Royal Carriage で使い直す時も選び直して）、Supply の山の一番上の札から、Action で、Command でも Duration でもなく、コストが 5 コイン以下（Potion も Debt もない）の札を1枚選び、その札を山に置いたまま使う。選んだ札に「なる」ことはなく、選んだ札の自分を動かす指示は失敗する。EM p.10 の規則は 2019 年のエラッタで置き換わった。出典: 日本語のドミニオン wiki の Overlord のページ（2026-12-09 の版）の表とその下のエラッタの注、詳細なルールの節。2019 年のエラッタのページのエラッタの表。2025 年 2 月のエラッタのページの、Duration に関わるエラッタの表。Band of Misfits のページの詳細なルールの節（Overlord のページがそこを指す）。どれもユーザーが提供し、リポジトリには入れない。
  - エンジンで合っているもの: `data/cards/empires/overlord.toml` の種別（Command を含む）とコスト。
  - エンジンで変えるもの（Overlord のカードの単位。[docs/design/play-in-place.md](../design/play-in-place.md) の「今の宣言では表せない規則」の 1 と 6）: `engine/src/cards/empires/overlord.rs` は `Plan::become_card` を使い、`allows` に Command と Duration の除外がない。`play_supply` に移し、`Step::Become`、`Plan::become_card`、`State::acting_as`、`Zones::act_as` を消す。
  - エンジンへの反映（単位 4、ブランチ `m1/overlord-debt`）: 上のとおり移し、4つを消した。`allows` は関数 `eligible`（Action で、Command でも Duration でもなく、コストが全部の部分で 5 コイン以下）。テストは `engine/src/cards/empires/overlord.rs` の `the_choice_offers_the_piles_the_rule_allows_and_nothing_else`、`throne_room_on_overlord_asks_for_each_play`、`royal_carriage_on_overlord_asks_again`、`the_inner_card_s_move_of_itself_fails`（一覧は [empires.md](cards/empires.md) の「エンジンのテスト」）。

## Q-0008 コストの「より安い」と、Debt を含むコストの比べ方

- 質問した日: 2026-12-16
- 状態: 反映済み（2026-12-18、単位 4。答えは 2026-12-17、ルールブックとユーザーが提供したページから出た。ユーザーの回答ではない）
- 質問: 「X より安いカード」は「X 以下で、X と等しくない」と読んでよいか。Debt を含むコストは、コイン、Potion、Debt のそれぞれで比べる（たとえば 8 Debt のカードは「5 コイン以下」に入らない）と読んでよいか。
- 分かっていること:
  - Potion は、比べる側のコストに Potion がある時だけ「以下」に入る。[確認: sources/rulebooks/text/Dominion-Alchemy-Rules.txt の PDF 2 ページ目]
  - 「より安い」の定義と、Debt の比べ方は、手元のルールブックでは見つからなかった。[未確認]（2026-12-17 の訂正: この項目は誤りだった。Dominion-Empires-Rules の p.4 の Debt の項が比べ方を書く。）
  - エンジンは当面、上の読みを仮定とする（`engine/src/ids.rs` の `Cost`）。Band of Misfits が選べるカードに効く。
- 回答（2026-12-17、出典から）: 読みのとおりである。コイン、Potion、Debt を別々に比べる。ある額が別の額より大きいのは、どの部分も小さくなく、少なくとも1つの部分が大きい時だけである。書いていない部分は 0 とする。そのため「X より安い」は「X 以下で X と等しくない」で、8 Debt の札は「5 コイン以下」にも「5 コインの札より安い」にも入らない。Potion の札も同じく入らない。出典: Dominion-Empires-Rules の p.4（Debt の項の比べ方）、Dominion-Alchemy-Rules の p.2（Potion）。Band of Misfits のページと Overlord のページの詳細なルールの節が、選べる範囲を「コイン 4（Overlord は 5）以下、Potion 0、Debt 0」と言い直す（ユーザーが提供したページ、リポジトリには入れない）。
  - エンジンで合っているもの: `engine/src/ids.rs` の `Cost::le`（部分ごとの以下）と `Cost::lt`（以下で等しくない）。
  - エンジンで変えるもの: 動きはない。`Cost` と `Cost::lt` の説明の「Assumption (Q-0008)」を、この出典を指す文に替える（`ids.rs` を次に触る単位がする。この単位は `engine/` を変えない）。
  - エンジンへの反映（単位 4）: `ids.rs` の説明を出典（Dominion-Empires-Rules p.4、Dominion-Alchemy-Rules p.2）に替えた。動きは変えていない。テストは `ids.rs` の比べのテストと、`overlord.rs` の `debt_and_potion_costs_are_never_cheap_enough`、`band_of_misfits.rs` の同じ名のテスト。

## Q-0009 何枚かを一度に捨てた時、dominion.games のログには全部の札が出るか

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: Cellar や Militia のように、何枚かを一度に捨てる時、相手の側のログには捨てた札が全部出るか。それとも捨て札の一番上の1枚と枚数だけか。
- 分かっていること:
  - 何枚かを一度に捨てる時、一番上以外は見せなくてよく、枚数は公開である。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 12 ページ目、Cellar の説明]
  - Q-0003 の回答では、Clean-up で捨てた札は一番上の1枚だけが見える。それ以外の場面で何枚かを捨てた時のログは聞いていない。[未確認]
  - エンジンは当面、枚数だけを公開とし、捨てた札の中から `Chance` が選んだ1枚を一番上として公開する。どれを上にするかはルールブックではプレイヤーに任されているが（同 7 ページ目）、決定にはしない（`engine/src/zones.rs` の `Vis::TopOnly`）。この質問の ID を書いた。Sentry の2枚の捨ては、今は1枚ずつの捨てとして、それぞれ公開にしている。
- 選択肢:
  - A. 全部の札がログに出る。
  - B. 一番上の1枚と枚数だけが出る。
  - C. 場面によって違う（たとえば Attack で捨てた時は全部）。
- 回答:

## Q-0010 Possession のターンに、所有者は相手の捨て札と山札について何を見るか

- 質問した日: 2026-12-16
- 状態: 回答済み
- 質問: Possession で相手のターンを操る間、所有者は相手の捨て札の中身と、相手だけが前に見た山札の上の札を見られるか。dominion.games ではどう表示されるか。
- 分かっていること:
  - 所有者は、そのターンに相手が見るカードと、カードの効果で見るものを見る。[確認: sources/rulebooks/text/Dominion-Alchemy-Rules.txt の PDF 5 ページ目]
  - 捨て札の中を調べてはいけない。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 9 ページ目]
  - 所有者は、そのターンの Clean-up で、相手の次の手札を見る。[未確認: ルールブックの記述からの読み]
  - エンジンは当面、次のように仮定する。持ち主だけが見る移動は、ターンを操る人にも見せる（`engine/src/zones.rs` の `Vis::Owner`）。前のターンに相手だけが見た札（Sentry で戻した札など）と、捨て札の中身は、所有者に見せない（選択肢 A）。所有者は、そのターンに動いた札と、カードの効果で見た札だけを知る。
  - 所有者はそのターンの間、相手の札を見て、Clean-up で引いた次の手札も見る。カードの効果で相手が見てよい札も見る。[確認: sources/rulebooks/text/Dominion-Alchemy-Rules.txt の PDF 5 ページ目、3 ページ目の例]
  - 試金石の第1群の単位でのエンジンへの反映（2026-12-16）: そのターンの間、所有者の観測は相手の手札全部を持つ。相手が引いた札、見た山札の上、山札に置いた札は、所有者にも見た印が付き、ターンの後も残る。Clean-up で捨てた手札と引いた次の手札も、所有者が知る札として印が付く。Harbinger は捨て札を調べる手順（`Plan::look_discard`）を持ち、Possession のターンでは所有者がその時点の捨て札全部を知る。所有者はそこから札を選ぶので、見ないと合法手を観測から決められない。それ以外の捨て札の中身と、前のターンまでに相手だけが見た山札の位置は、選択肢 A のとおり見せない。`docs/design/engine-architecture.md` の「試金石の第1群」の節に、事実ごとの表がある。
- 選択肢:
  - A. そのターンに動いた札と、カードの効果で見た札だけを見る。
  - B. 相手が知っていることを全部見る（捨て札の中身、前に見た山札の上を含む）。
- 回答（2026-12-16、ユーザー）: 選択肢 A。対局の中で公開になったものは分かり、後から調べ直すことはできない。
  - エンジンへの反映: エンジンは前から選択肢 A で動いていたので、コードは変えていない。`docs/rules/cards/alchemy.md` の Possession の項目 4 と、`docs/rules/turn-structure.md` の手順 1.5 から「仮定」を外した。

## Q-0011 別のターンに予約された Possession のターンは、どの順で行うか

- 質問した日: 2026-12-16
- 状態: 回答済み。2026-12-17 の聞き直しで、ユーザーは今のエンジンの決まり（下の2つの wiki のページの決まり）のままでよいと答えた。この答えは、2026-12-16 の回答（選択肢 A）と違う所で、それに置き換わる。
- 質問: Possession の追加ターンが、別々のターンに予約されて、2人とも待っている時、どちらを先に行うか。たとえば、P0 が Possession を2回使い、P1 の1回目の Possession のターンに、P0 が P1 に Possession を使わせると、P1 の2回目のターンと、P0 の Possession のターンが両方待つ。dominion.games ではどちらが先か。
- 分かっていること:
  - 追加ターンは、今のターンが完全に終わった後に行う。同じターンに Outpost と Possession を使ったら、Outpost のターンが先である。[確認: sources/rulebooks/text/Dominion-Alchemy-Rules.txt の PDF 5 ページ目]
  - 同じルールブックの PDF 6 ページ目は Possession を重ねて使えるとするが、2023 年のエラッタで、1ターンに何回使っても Possession のターンは1つになり、同じ人の追加ターンの直後の Possession のターンは行わなくなった。[確認: 日本語のドミニオン wiki の Possession のページ、2026-11-14 の版、ユーザーが 2026-12-16 に提供。リポジトリには入れない] そのため、質問の例は今の規則ではそのとおりにならない（P1 の2回目の Possession のターンはない）。
  - 別のターンに予約されたものの間の順は、手元の9冊のルールブックでは見つからなかった。[未確認]
  - 同じ Possession のページの決まり: 待っている追加ターンは、直前のターンを行ったプレイヤーのものから手番の順に行い、1人に複数あればその人が選ぶ。追加ターンに関する 2023 年のエラッタのページ（2025-03-04 の版、ユーザーが 2026-12-17 に提供。リポジトリには入れない）のコメント欄も同じ順で数える。[確認]
  - Outpost も 2023 年 9 月のエラッタで変わり、追加ターンは、それがそのプレイヤーの3回続けてのターンになる時に行わない。[確認: エラッタのページ]
  - 2つの決まりを比べた（2026-12-17、ブランチ `m1/probe-turns`。回答の後に分かった事実）。
    - ページの決まりの中では、2人戦で各ターンに Outpost（0 回から 2 回）と Possession（使うか使わないか）を全部選んで進めると、1人に複数のターンが待つ時にその人がどの順を選んでも、行うターンは同じだった。エンジン（直前のターンのプレイヤーの項目を予約された順に取る）と、ページの決まりの選び方を全部、同じ手で並べて進めた。`cd engine && cargo test --locked --lib the_queue_takes -- --nocapture` が `extra turn model: joint_points=331 page_choices=347 outpost_not_taken=136 possessed_not_taken=24 longest_queue=3` と表示した。
    - 予約された順の決まり（回答）とページの決まりは、Outpost の 2023 年の制限があると違うターンを選ぶことがある。最小の例は下の「確かめたいこと」にある。どれだけの場合で分かれるかを数えた型はブランチの外の下書きで、リポジトリから動かし直せないので、その数は書かない。
  - エンジンの今: ページの決まりを実装している（`engine/src/turn.rs` の `ExtraTurns::take`、テスト `an_outpost_turn_that_would_be_a_third_in_a_row_lapses_before_the_possessed_turn`）。「続けて」は Q-0017 の選択肢 A（ターンの順で、直前のターンだけを見る）で数える。1ターンに得た追加ターンは、ターンが終わった時に、Outpost のターン、Possession のターンの順で列の最後に入る。2026-12-17 までは、予約された順に行っていた。
- 選択肢:
  - A. 予約された順に行う（先に予約されたものが先）。
  - B. 後に予約されたものを先に行う。
  - C. 手番のプレイヤーから時計回りなど、別の決まりがある。
- 回答（2026-12-16、ユーザー）: 選択肢 A、予約された順に行う。
- 確かめたいこと（2026-12-17）: 回答とページの決まりが分かれる最小の例である。あなたが1つのターンに Outpost と Possession を使い、その後のあなたの Outpost のターンでもう一度 Outpost を使う。すると、あなたの2つ目の Outpost のターンと、相手の Possession のターンの2つが待つ。
  - ページの決まり（エンジンの今）: 直前のターンはあなたのものなので、あなたの Outpost のターンを先に見る。それはあなたの3回続けてのターンになるので行わない。次に相手の Possession のターン（あなたが操る）、相手の普通のターン、あなたの普通のターンと続く。
  - 予約された順（回答）: 相手の Possession のターンを先に行う。その後のあなたの Outpost のターンは、間に相手のターンが入ったので3回続けてにならず、行う。その後に相手の普通のターンが来る。あなたは追加ターンを1つ多く得る。
  - エンジンはどちらに従うべきか。
- 回答（2026-12-17、ユーザー。上の「確かめたいこと」への答え）: 今のエンジンのままでよい。待っている追加ターンは、ページの決まりで行う。2026-12-16 の回答と違う所では、この答えが置き換える。

## Q-0012 dominion.games で、山札と捨て札の枚数、自分の捨て札の中身、相手の決定は見えるか

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: dominion.games の画面とログで、次のものが見えるか。観測（あるプレイヤーが知ることのできる情報）に何を入れるかを決めたい。
  - 各プレイヤーの山札の枚数と捨て札の枚数。自分のものと相手のもの。
  - 自分の捨て札の中身。
  - 相手が決定をしている時に、それが何の決定か（どのカードの、どの選択か）。また、選べる手が1つしかない決定を、サイトが自動で進めるか。
- 分かっていること:
  - 自分の山札は数えてよいが、自分の捨て札と、相手の山札と捨て札は、中を調べることも数えることも許されない。手札の枚数と捨て札の一番上は公開である。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 9 ページ目]
  - 移動した札の枚数は、どの移動でも公開である（引いた枚数は手札の枚数で、何枚かを一度に捨てた枚数は数で分かる）。そのため、全部を覚えているプレイヤーは、どの区画の枚数も知っている。[確認: 同 7 ページ目と 9 ページ目からの読み]
  - エンジンは当面、次のように仮定する。どの区画の枚数も観測に入れる。自分の捨て札と山札の中身（種類ごとの枚数）は、全部を覚えているとして観測に入れる。止まった決定の種類（誰が、誰のために、何の決定か）は両方に見せ、合法手は決めるプレイヤーだけに見せる。`engine/src/observe.rs` の説明に、この質問の ID を書いた。[未確認]
  - エンジンは、手が1つしかない決定を既定で自動で進める（`Rules::auto_single`）。その時、相手の決定があること自体が、相手の手札について何かを示す（Action の決定があれば、手札に Action がある）。これはルールではなく、エンジンの決まりから来る。
- 選択肢と、それぞれが観測（`engine/src/observe.rs`）に起こす変化:
  - A. 枚数も自分の捨て札の中身も見える（エンジンの今の仮定）。観測は今のまま。
  - B. 枚数は見えるが、自分の捨て札の中身は見えない。自分の捨て札は、相手の捨て札と同じく、一番上と印の札だけを残す。自分の札の合計は公開の出来事で決まるので、自分の山札の未知の部分と捨て札の中身が、合わせて1つの未知の集まりになる。`known(Zone::Discard(自分))` と `known(Zone::Deck(自分))` はその分を数えなくなり、観測に自分用の未知の札と、捨て札に隠れた枚数が加わる。`determinize` は、その集まりを自分の捨て札の空きと山札の未知の部分に配る。枚数（`size`）は変わらない。
  - C. 枚数も見えない。B の変化に加えて、相手の山札の枚数と捨て札の枚数が観測から外れ、2つの和だけが残る（相手の札の合計、手札の枚数、場の札は公開なので、和は分かる）。手札の枚数は Dominion2nd の PDF 9 ページ目で公開なので残る。自分の山札の枚数は数えてよいので残り、自分の捨て札の枚数はそこから引けるので残る。`size(Zone::Deck(相手))` と `size(Zone::Discard(相手))` は読めなくなり、相手の `hidden_discard` は観測から外れる。`determinize` は、相手の札を捨て札と山札にどう分けるかの枚数も引く必要があり、「一様」の意味を枚数の分け方まで広げて決め直す。
- 回答:

## Q-0013 Throne Room で2回使った Attack に、使用ごとに Reaction を公開できるか

- 質問した日: 2026-12-16
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: Throne Room が Militia のような Attack を2回使う時、相手は1回目の使用と2回目の使用のそれぞれに Moat を公開して、それぞれで影響を受けないようにできるか。それとも1枚の Attack への公開は1回で、2回目には働かないか。
- 分かっていること:
  - 1ターンや1巡に Attack が何回使われても、そのそれぞれに Moat を公開してよい。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 13 ページ目、Moat の説明]
  - Throne Room で使うのは、アクションを使わないことを除けば、普通に使うのと同じである。[確認: 同 14 ページ目、Throne Room の説明]
  - 1枚の Attack を Throne Room で2回使う場合を直接書いたところは、手元のルールブックでは見つからなかった。[未確認]
  - エンジンは当面、上の2つから、使用ごとに反応の窓を開き、影響を受けない印を使用ごとに消すとする（推論）。`engine/src/turn.rs` の `plan_play` と `docs/rules/cards/dominion.md` の Moat に、この質問の ID を書いた。
- 選択肢:
  - A. 使用ごとに公開できる（今のエンジン）。
  - B. 1回目の公開が2回目にも効き、2回目には窓を開かない。
  - C. 1回目の公開は1回目だけに効き、2回目には公開できない。
- 回答（2026-12-17、ユーザー）: 選択肢 A。使用ごとに公開できる。

## Q-0014 財宝をまとめて出す答えは、相手に見えるか

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: dominion.games で、相手が財宝をまとめて出した時（自動で出すボタン）、それが1枚ずつ出したのでなく、まとめて出したことが見えるか。とくに、まとめて出す途中で Silver に Merchant が働く時、その時点で相手に分かるか。
- 分かっていること:
  - サイトの自動の財宝出しは、害の出うる財宝を出さない、とユーザーは覚えている（Q-0006 の回答）。相手の画面での見え方は聞いていない。[未確認]
  - エンジンは、まとめて出す答え（`TreasureAnswer::PlayAll`）を、出す財宝ごとに1枚ずつ場に出し、残りを出すフレーム（`EngineFrame::PlayAll`）をスタックに残す。Merchant のある王国では、Silver を出した所で窓が止まり、その時の観測はそのフレームを相手にも見せる。
  - 二つの世界の検査（`engine/src/obscheck.rs`）は、フェイズの決定への答えを相手に見えるものとして読む。出し終えた後の場の札が示すのは、どの財宝を出したかであって、まとめて出したことではない。まとめて出したことは、出す財宝が手札に残っていないことも示す（`EngineFrame::PlayAll` は、出して安全な財宝を全部出す）。それでも観測は、その答えを持ち続けない。`PlayAll` のフレームは出し終われば消え、印も残さないので、観測に違いが出るのは窓で止まった間だけである。[推論]
- 選択肢と、それぞれが観測に起こす変化:
  - A. 見える（エンジンと検査の今の仮定）。観測は今のまま。
  - B. 出し終わるまで見えない。止まった間、相手の観測から `PlayAll` のフレームを外し、サンプリングはそれを戻す方法を決める必要がある。検査の読みから、財宝のフェイズの答えを外す。
- 回答:

## Q-0015 Possession のターンに脇に置いた廃棄の札は、どの順で捨て札に戻すか

- 質問した日: 2026-12-16
- 状態: 回答済み（2026-12-17、ユーザーは分からないと答えた。待ちではない）
- 質問: Possession のターンに操られた人が何枚かの札を廃棄した時、Clean-up の後でそれらを捨て札に置く順（とくに、どれが捨て札の一番上になるか）は、誰が決めるか。dominion.games ではどう扱われるか。
- 分かっていること:
  - 操られた人の廃棄した札は脇に置かれ、ターンの終わりの Clean-up の後で、その人の捨て札に置かれる。戻すことは獲得ではない。[確認: sources/rulebooks/text/Dominion-Alchemy-Rules.txt の PDF 5 ページ目、3 ページ目の例]
  - 何枚かを戻す時の順は、手元のルールブックでは見つからなかった。[未確認]
  - エンジンは当面、種類の番号の順に1枚ずつ捨て札に置き、最後に置いた札（番号の最も大きい種類）を一番上とする（`engine/src/turn.rs` の `end_turn`）。戻す札は全部、廃棄で公開された札なので、どの順でも相手に新しく分かることはない。
- 選択肢:
  - A. 操られた人が順を選ぶ。
  - B. 操った人が順を選ぶ。
  - C. 決まった順（エンジンの今の決まり）か偶然。
- 回答（2026-12-17、ユーザー）: 分からない。エンジンの今の決まり（選択肢 C）は、ユーザーが確かめたものではなく、読みとして残す。

## Q-0016 働いた Outpost は、追加ターンの Clean-up まで場に残るか

- 質問した日: 2026-12-16
- 状態: 回答済み（2026-12-17、ユーザーは分からないと答えた。待ちではない）
- 質問: 追加ターンを与えた Outpost は、追加ターンの Clean-up まで場に残るか。それとも追加ターンが始まる前（与えたターンの Clean-up）に捨てるか。
- 分かっていること:
  - Duration は、まだすることが残っている間は Clean-up で捨てず、最後に何かをしたターンの Clean-up まで場に残る。Throne Room で何回か使った Duration では、Throne Room も残る。[確認: sources/rulebooks/text/Seaside2nd.txt の PDF 3 ページ目]
  - Outpost の項は、働く条件、3枚の手札、追加ターンを書くが、Outpost がいつ場を離れるかは書いていない。[確認: 同 5 ページ目]
  - エンジンは当面、追加ターンを「することが残っている」と読み、Outpost を追加ターンの始めまで場に残す項目を登録して、追加ターンの Clean-up で捨てる（`engine/src/cards/seaside/outpost.rs`、`Plan::hold_until_next_turn`）。働かなかった Outpost は、そのターンの Clean-up で捨てる。
- 選択肢:
  - A. 追加ターンの Clean-up まで残る（エンジンの今の読み）。
  - B. 与えたターンの Clean-up で捨てる。
- 確かめたいこと（2026-12-17、1ターンに使った2枚目の Outpost。よく起きる場合）: 2023 年のエラッタの後、1ターンに得る追加ターンは1つで、2枚目の Outpost の追加ターンは、あなたの3回続けてのターンになるので来ない。次の手札はどちらの Outpost でも3枚になる。最小の例: Village を使い、手札の Outpost を2枚使う。
  - エンジンの今: 1枚目の Outpost は追加ターンの Clean-up まで場に残り、2枚目の Outpost は使ったターンの Clean-up で捨てる（テスト `of_two_outposts_in_one_turn_only_the_first_stays`、`engine/src/cards/seaside/outpost.rs`）。
  - もう1つの答え: 2枚とも追加ターンの Clean-up まで場に残る。
  - 違いは、2枚目の Outpost が1ターンの間あなたの山札の巡りの外にあるかだけである。どちらがよいか。
- 確かめたいこと（2026-12-17、追加ターンが来ない Outpost）: 2023 年のエラッタの後は、追加ターンが来ない時も Outpost を使える（次の手札は3枚になる）。最小の例: あなたの Possession のターン（相手が操る）の直後のあなたの普通のターンに、あなたが Outpost を使う。その追加ターンはあなたの3回続けてのターンになるので来ない。次の手札は3枚である。
  - エンジンの今: この Outpost は、使ったターンの Clean-up で捨てる。後のターンにすることがないので、Seaside2nd の PDF 3 ページ目の Duration の決まりから、そう読んだ。Outpost について直接書いた出典はない。
  - もう1つの答え: あなたの次のターンの Clean-up まで場に残る。
  - 違いは、どの札が1ターンの間あなたの山札の巡りの外にあるかだけである。どちらがよいか。
- 回答（2026-12-17、ユーザー）: 分からない。エンジンの今の読み（選択肢 A と、上の2つの「確かめたいこと」のエンジンの今）は、ユーザーが確かめたものではなく、読みとして残す。

## Q-0017 Possession の「2回続けての追加ターン」は、間に相手のターンがあれば切れるか

- 質問した日: 2026-12-17
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: 2023 年のエラッタの後の Possession は、操られた人の2回続けての追加ターンになる時、追加のターンを与えない。この「続けて」は、ターンが行われる順で直前のターンだけを見るのか（間に相手のターンがあれば切れる）、そのプレイヤー自身のターンの並びで見るのか（間の相手のターンを飛ばして、自分の前のターンが追加ターンなら続きとみる）。
  - 2つの読みが分かれる最小の例（2人戦、4ターン）: P0 が最初のターンに Outpost を使い、Outpost のターンを行う。次の P1 の普通のターンに、P1 が Possession を使う。この後の P0 の Possession のターンは、ターンの順で読めば直前が P1 のターンなので行い、P0 自身のターンの並びで読めば P0 の前のターン（Outpost のターン）が追加ターンなので行わない。
  - 同じ長さのもう1つの例: P0 が Possession を使い、P1 の Possession のターンで P0 が P1 に Possession を使わせ、P0 の Possession のターンで P1 が P0 に Possession を使わせる。この後の P1 の2回目の Possession のターンも、読みで分かれる。
- 分かっていること:
  - 日本語のドミニオン wiki の Possession のページ（2026-11-14 の版、ユーザーが提供）の3人戦の例では、ある人の Possession のターンの直後に、別の人の Possession のターンを行う。[確認] どちらの読みでもそうなる。
  - 同じページのコメント欄に、ターンの順で読む前提の例を書いた投稿がある。それを確かめた回答はない。[確認]
  - 追加ターンに関する 2023 年のエラッタのページ（2025-03-04 の版、ユーザーが提供）のコメント欄には、2人戦で、2人の Possession のターンの間に操る人のターンが挟まれば制限にかからない、という書き込みがある。ターンの順で読む選択肢 A に合う。同じコメント欄の、同じ人に Possession のターンと Outpost のターンが待つ例も、取る時にターンの順で数えている。[確認]
  - 上の最小の例をはっきり書いた所は、どちらのページにも手元のルールブックにもない。[未確認]
  - エンジンは当面、ターンの順で読む（選択肢 A）。`engine/src/turn.rs` の `ExtraTurns::take` と、2つの例のテスト `a_possessed_turn_after_the_other_player_s_turn_is_taken_after_an_outpost_turn`、`possessed_turns_of_the_two_players_may_follow_each_other`（`engine/src/cards/alchemy/possession.rs`）に、この質問の ID を書いた。
  - Q-0011 との関係: 待っている追加ターンを取る時、エンジンは Possession のターンの「2回続け」と Outpost のターンの「3回続け」を、どちらも直前のターンから見る（`ExtraTurns::take`）。Q-0011 でエンジンが従うページの決まりも、直前のターンを行ったプレイヤーのものから取るので、この読みの上に立つ。B を選ぶと Possession のターンを取るかどうかの数え方が変わるので、Q-0011 の例で行うターンが変わるかもしれない。変わる場合の数は測っていない [未測定]。
- 選択肢:
  - A. ターンの順で、直前のターンだけを見る（エンジンの今の読み）。
  - B. そのプレイヤー自身のターンの並びで見る。
- 確かめたいこと（2026-12-17）: あなたが Outpost のターンを行い、次の相手の普通のターンに、相手が Possession を使う。
  - エンジンの今（A）: 直前のターンは相手のものなので、あなたの Possession のターンを行う。
  - もう1つの読み（B）: あなたの前のターンは追加ターン（Outpost のターン）なので、あなたの Possession のターンは自分の追加ターンの直後になり、行わない。
  - どのページもこの例をはっきり書かない。Possession のページのコメント欄と3人戦の例、エラッタのページのコメント欄は A に合う。どちらがよいか。
- 回答（2026-12-17、ユーザー）: 選択肢 A（ターンの順で、直前のターンだけを見る）。ユーザーは確かには分からないが、wiki のコメント欄の数え方でよさそうと答えた。

## Q-0018 操られたターンに使った Outpost の追加ターンを行うか

- 質問した日: 2026-12-17
- 状態: 回答済み（2026-12-17、ユーザーは分からないと答えた。待ちではない）
- 質問: 相手に操られたあなたのターンに、あなたが Outpost を使う。その直後にあなたの Outpost のターンを行うか。
- 分かっていること:
  - 2023 年のエラッタの Outpost は、追加ターンがそのプレイヤーの3回続けてのターンになる時だけ行わない。操られたターンはあなたのターンに数える（Dominion-Alchemy-Rules の PDF 5 ページ目）。操られたターンの前は相手のターンなので、Outpost のターンは2回続けてで、行う。[確認: 追加ターンに関する 2023 年のエラッタのページ（2025-03-04 の版、ユーザーが提供、リポジトリには入れない）、Dominion-Alchemy-Rules の PDF 5 ページ目]
  - Possession のページ（2026-11-14 の版、ユーザーが提供、リポジトリには入れない）の本文（ほかの追加ターンのカードとの兼ね合いを述べる節）は、支配ターンを被支配者のターンに数える。Outpost などが追加ターンを得られないのは、直前のターンが支配ターンの時だと書く。操られたターンの直前は操る人のターンなので、本文の字のとおりに取ると、この Outpost のターンは行う。同じ節は、支配ターンの中で得た追加ターンも、ふつうに予約されると書く。[確認]
  - 同じページの脚注は、追加のターンを生むカードについて、追加ターンの直後の追加ターンは得られないとまとめている。字のとおりに取ると、この Outpost のターンは行わない。[確認]
  - 最小の例: 相手が普通のターンに Possession を使う。あなたの操られたターンに、あなたが Outpost を使う（決めるのは相手）。
    - エンジンの今（A）: その直後にあなたの Outpost のターンを行い、あなたが自分で決める。その後にあなたの普通のターンが来る。あなたは3ターン続けて行い、初めの2つが追加ターンである。テスト `outpost_in_a_possessed_turn_gives_the_possessed_player_an_extra_turn_of_their_own`（`engine/src/cards/alchemy/possession.rs`）。
    - もう1つの答え（B）: Outpost のターンは行わない（次の手札は3枚のまま）。操られたターンの後は、あなたの普通のターンになる。
  - エンジンはエラッタのページの Outpost の文面、Possession のページの本文、Dominion-Alchemy-Rules の PDF 5 ページ目に従い、A を選んでいる。脚注は要約と読んだ。
- 選択肢:
  - A. 行う（エンジンの今）。
  - B. 行わない。
- 回答（2026-12-17、ユーザー）: 分からない。エンジンの今の読み（選択肢 A）は、ユーザーが確かめたものではなく、読みとして残す。

## Q-0019 Way of the Mouse の札の使用に、もう一度 Way を使えるか

- 質問した日: 2026-12-17
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: Way of the Mouse を使って脇の札を使う時、その脇の札の使用にも Way（Way of the Mouse を含む）を使えるか。
  - 最小の例: Way of the Mouse の脇の札が Village で、手札の Smithy を使う時に Way of the Mouse を選ぶ。脇の Village が使われる。この Village の使用で、もう一度 Way of the Mouse を選べるか。
  - 答え A（使えない）: 脇の Village は自分の指示に従い、+1 カード、+2 Action になる。Smithy の使用と Village の使用の2回で終わる。
  - 答え B（使える）: Village の使用で Way of the Mouse を選ぶと、また脇の Village を使い、その使用でもまた選べる。プレイヤーが Village の指示を選ぶまで続き、そのたびに Action の使用の数が増える。エンジンはこの繰り返しに上限を置くか、繰り返しを手から外す必要がある。
- 分かっていること:
  - Way は Action の札の使用ごとに、札の指示の代わりに選べる。何回か使われる札は使用ごとに選ぶ。普通でない時期の使用も含め、例外を置かない。[確認: sources/rulebooks/text/Dominion-Menagerie-Rules.txt の p.3]
  - Way of the Mouse は脇の札を脇に置いたまま使う。脇の札は 2 か 3 コインの、王国にない Action で、2025 年 2 月から Duration でないもの。[確認: 同 p.14、ユーザーが提供した 2025 年 2 月のエラッタのページ]
  - 脇の札の使用も Action の札の使用である。上の p.3 の規則を字のとおりに取ると、答えは B になる。A は、使用がいつも終わるようにモデルとエンジンが置いた、規則からの外れである。脇の札の使用について直接書いた所は、手元のルールブックとページにない。[確認: 同 p.3、p.14]
  - Band of Misfits、Overlord、Inheritance の Estate が置いたまま使う札の使用には Way を使える。これは p.3 の同じ規則で決まり、この問いに含めない（[docs/rules/cards/menagerie.md](cards/menagerie.md)）。[確認: 同 p.3、Dominion-Rules-DarkAges.txt の p.5、Dominion-Adventures-Rules.txt の p.7]
  - B なら A に比べてプレイヤーが得るもの（[確認: 下のモデルの実行と、その読み]）: B で脇の札の使用に Way を使うと、その使用は、同じ脇の札のもう1回の使用に置き換わる。どの使用も、札の指示に従うか Way を使うかのどちらかなので、繰り返しの一番内側の1回だけが札の指示に従う。A でも B でも、脇の札の指示に従うのは Way を1回選ぶごとに1回で、+カード、+Action、コインは変わらない。B で増えるのは、指示に何もしない使用の数だけである。そのため B で A に届かない結果は、このターンの Action の使用の数が大きいことと、それを読む効果（このターンに使った Action の数を数える札、Action を使うたびに働く効果）の違いである。脇の札は王国になく、Supply の山がないので、Adventures のトークンは乗らない。B は A の選択肢を全部含むので、A で届く結果は B でも届く。
    - モデルでの確かめ: `docs/design/models/play-in-place/` の `MouseReadsA.cfg` と `MouseReadsB.cfg`。手札は Village と、このターンの使用の数を読む札（`Cns`）、脇の札は `Exp`。A では `Cns` が読む数は 3 以下で、TLC は `No error has been found` を出した。B では、Village、`Exp`、`Exp`、`Cns` の順の使用で `Cns` が 4 を読み、TLC は `Invariant ReadsAtMostThreePlays is violated` を出した。反例の `Exp` の指示に従った記録は1回だけである。数と時間は `docs/design/play-in-place.md` の「数」。
  - モデルとエンジンは当面、A とする。場所は `docs/design/models/play-in-place/PlayInPlace.tla` の `WayLegal`（1つの式）。B にすると、変種 `LoopMouse.cfg` が示すとおり、使用の入れ子に上限がなくなる。その時は性質 P1 を「プレイヤーが止めれば終わる」に書き直し、エンジンは繰り返しを「何回か」の1つの決定にするか上限を置く（上限は規則からの外れとして書く）。
- 選択肢:
  - A. 使えない（モデルとエンジンの今の仮定。規則からの外れ）。
  - B. Way of the Mouse を含め、使える（p.3 を字のとおりに取った答え）。
  - C. Way of the Mouse 以外の Way なら使える。
- 回答（2026-12-17、ユーザー）: 使えない。Way of the Mouse の札の使用に、もう一度 Way を使うことはできない（答え A）。

## Q-0020 Supply の Throne Room が手札の Duration を2回使う時、Band of Misfits は残るか

- 質問した日: 2026-12-17
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: Band of Misfits（または Overlord、Inheritance の Estate）が Supply の Throne Room を使い、その Throne Room が手札の Duration を2回使う。2025 年 2 月の Duration の規則の変更のもとで、Band of Misfits は Duration と一緒に次のターンまで残り、2回目の使用の効果も残るか。
  - 最小の例: 手札の Band of Misfits を使い、Supply の Throne Room を選び、手札の Caravan を2回使う。
  - 答え A（Band of Misfits が Throne Room の代わりに残る）: Caravan と Band of Misfits が次のターンまで場に残り、次のターンの始めに 2 枚引く。
  - 答え B（2025 年の規則が Supply の Throne Room に効く）: Throne Room がターンの終わりに場にないので、2回目の使用の分の効果を失う。Caravan は残って次のターンに 1 枚引き、Band of Misfits はこのターンの Clean-up で捨てる。
- 分かっていること:
  - Band of Misfits は、使った札が場に出ていたら離れたはずの Clean-up まで残る。Supply の Throne Room が Duration を2回使えば、その Throne Room が残ったはずの間だけ残る。[確認: sources/rulebooks/text/Dominion-Rules-DarkAges.txt の p.5（2020 年の版）、Band of Misfits のページの、場から捨てられる時期の節]
  - 2025 年 2 月の規則の変更: Duration か、それを使い直した札がターンの終わりに場にないと、その分の使用時の効果を失う。[確認: ユーザーが提供した 2025 年 2 月のエラッタのページの、Duration の規則の変更の節]
  - Band of Misfits のページの、置いたまま使う意味の節は、置いたまま使う札と Duration を使い直す札の組み合わせに注意が要るとし、詳細を別のページ（Duration のページ）に回している。そのページは手元にない。[未確認]
  - 同じエラッタのページのコメント欄に、ちょうどこの場合を尋ねた書き込みがあり、答えはない。[確認]
  - モデルは当面、A とする。場所は `docs/design/models/play-in-place/PlayInPlace.tla` の `TRKeeps`（1つの式）。エンジンでは `engine/src/cards/dominion/throne_room.rs` の `Choose::resume` が `self.me` を渡し、置いたまま使う Throne Room の `me.host` が Band of Misfits なので、A の形になる。B なら、Duration の保留効果の項目に「使い直した札が場にないので失う」印が要る。
- 選択肢:
  - A. Band of Misfits が Throne Room の代わりに残り、効果も残る（モデルの今の仮定）。
  - B. 2回目の効果を失い、Band of Misfits はこのターンに捨てる。
  - C. ユーザーが Duration のページを提供し、それに従う。
- 回答（2026-12-17、ユーザー）: 残らない。Band of Misfits は、そのターンの Clean-up で捨て札になる（答え B）。
  - エンジンへの反映（単位 2）: Supply の Throne Room は場にないので、それが使う札の `keeps` に何も足さない。Band of Misfits は使ったターンの Clean-up で場を離れ、Duration は手札から使った Duration と同じく残る。2回目からの使用が後のターンのために残すものは、そのフックが書いた時に落とす（2025 年 2 月の Duration の規則を、Supply の Throne Room が場にないことに当てた統括の読み。Caravan なら次のターンに 1 枚だけ引く）。決める所は `engine/src/card.rs` の `Plan::play` の1つの `match` で、テストは `engine/src/cards/dark_ages/band_of_misfits.rs` の `a_supply_throne_room_s_second_caravan_play_is_lost_and_band_of_misfits_leaves`。モデルの `TRKeeps` は A のままで、直しておらず走らせ直していない。
  - 確かめ（2026-12-18）: ユーザーが提供した参照サイトの対局の記録で、この場合の動きが答え B と同じだった。Band of Misfits はそのターンに捨て札になり、Throne Room の下では1回目の使用の後のターンの効果が残り、使い直しの分は失われた。Caravan では次のターンに 1 枚だけ引いた。記録はリポジトリに入れない。

## Q-0021 Debt はいつ返せるか

- 質問した日: 2026-12-17
- 状態: 反映済み（2026-12-18、単位 4。回答は 2026-12-17、ユーザー）
- 質問: 2024 年の規則の変更で、Debt は自分のターンの中ならいつでも返せる。エンジンは、どの決定の時に返す手を出せばよいか。とくに、カードの指示を解決している途中（カードの決定の時）にも返せるか。
  - 最小の例: Debt が 2 あり、Action フェイズに +2 コインのカードを使った。次の Action を使う前に Debt を 2 返せるか（答え A でも B でも返せる）。次に、コインの数を読むカード（たとえば「持っているコインを全部払い、払った数だけ引く」カード）の指示の途中で、払う前に Debt を返せるか。
  - 答え A（フェイズの決定の時だけ）: Action フェイズの決定（次の Action を選ぶ時）、財宝の決定、購入の決定、Night の決定で返せる。カードの指示の途中では返せない。上の例の後半は返せない。
  - 答え B（どの決定の時でも）: カードが尋ねる決定の時にも返せる。上の例の後半でも返せ、引く枚数が変わる。
- 分かっていること:
  - Debt があるとカードも Event も買えない。1 コインで1つ返し、Buy を使わない。[確認: sources/rulebooks/text/Dominion-Empires-Rules.txt の p.4]
  - 2024 年の変更で、自分のターンの中ならいつでも返せる。[確認: ユーザーが提供した 2024 年のエラッタのページの、Debt の規則の変更の節]
  - 自分のターンでない時に返す機会を与えていた Capital の文は 2025 年 2 月に外れた。[確認: 2025 年 2 月のエラッタのページの、Debt の変更に伴う文面の節]
  - 「いつでも」がカードの指示の途中を含むかは書いていない。[未確認]
  - エンジンの今の宣言は、返すことを購入の答え `BuyAnswer::PayDebt` だけに置く（`engine/src/turn.rs`、`todo!()`）。モデルには Debt を入れていない。当面の仮定は A で、仮定の場所はエンジンのフェイズの決定の合法手の一覧（`ActionPhase`、`Treasures`、`Buys`、`Night`）である。
- 選択肢:
  - A. フェイズの決定の時だけ（仮定）。
  - B. どの決定の時でも。
- 回答（2026-12-17、ユーザー）: 返せる。カードの指示の途中でも返せる。ユーザーの例: Souk の効果でコインを得た後、それが減る前に Debt を返せる（答え B）。
  - エンジンへの反映（単位 4）: `BuyAnswer::PayDebt` を消した。手番のプレイヤーが答えるどの決定でも（フェイズの決定、窓、カードの決定）、決定自身の合法手があり、Debt とコインが 1 以上なら、合法手の最後に返す手 `Choice::PAY_DEBT`（モード 7）を出す。決めるのは1つの関数 `turn::offers_debt` で、表は [engine-architecture.md](../design/engine-architecture.md) の「Overlord と Debt の単位」にある。相手のプレイヤーの決定では出さない。テストは `overlord.rs` の `debt_is_paid_at_each_phase_decision`、`debt_is_paid_at_a_card_s_decision`（受け入れる札にコインを減らすものはないので、Festival のコインを Workshop の決定で返し、その後の購入の決定が札を出すことを見る）、`the_other_player_does_not_pay_in_my_turn`、`in_a_possessed_turn_the_possessor_pays_the_possessed_player_s_debt_and_takes_bought_debt`、`selfcheck.rs` の `the_last_mode_means_paying_off_debt_at_every_decision_kind`。

## Q-0022 Adventures のトークンは、Inheritance の脇の札の使用に働くか

- 質問した日: 2026-12-17
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: Supply の山に置いたプレイヤーのトークン（+1 カード、+1 Action など）は、その山の札を使った時に働く。Inheritance の Estate が脇の札を使う時、その札の山にある自分のトークンは働くか。
  - 最小の例: Village を Inheritance で脇に置き、自分の +1 カードのトークンを Village の山に置いている。Estate を使い、脇の Village を使う。
  - 答え A（働く）: +1 カードを得てから Village の指示に従う。Band of Misfits が Supply の Village を使った時と同じになる。
  - 答え B（働かない）: 脇の Village は山から使ったのではないので、トークンは働かない。Band of Misfits と Estate で結果が違う。
- 分かっていること:
  - トークンは、その持ち主が「その山の札」を使う時に、先にボーナスを与える。[確認: sources/rulebooks/text/Dominion-Adventures-Rules.txt の p.6]
  - Band of Misfits が Supply の札を使う時は、その札の山のトークンも働く。[確認: Band of Misfits のページの詳細なルールの例 2]
  - Inheritance の脇の札について書いた所は、手元のページとルールブックにない。[未確認]
  - Way of the Mouse の脇の札は王国にない札なので、その山は Supply になく、トークンを置けない。[確認: Dominion-Menagerie-Rules の p.14 からの読み]
  - モデルにはトークンを入れていない。答えが B なら、`docs/design/play-in-place.md` の性質 P7 の「出典が言う違い」に足す。M1 の群にトークンを置くカード（Teacher、Lost Arts など）はないので、急がない。
- 選択肢:
  - A. 働く。
  - B. 働かない。
- 回答（2026-12-17、ユーザー）: 働く。

## Q-0023 手札が空の時に Ratcatcher を呼べるか

- 質問した日: 2026-12-17
- 状態: 回答済み（2026-12-17、ルールブックから答えが出た。ユーザーの回答ではない）
- 質問: Ratcatcher を呼ぶと、手札の札を1枚廃棄する。ターンの始めに手札が空の時、Ratcatcher を呼べるか。
  - 最小の例: 前のターンの Clean-up で山札と捨て札が尽き、手札が 0 枚でターンが始まった。酒場マットに Ratcatcher がある。
  - 答え A（呼べる）: Ratcatcher は場に出て、何も廃棄しない。そのターンの Clean-up で捨て札に行き、山札の巡りに戻る。
  - 答え B（呼べない）: Ratcatcher はマットに残る。
- 分かっていること:
  - 呼ぶことは任意で、札ごとに決まった時に行う。[確認: sources/rulebooks/text/Dominion-Adventures-Rules.txt の p.5]
  - Ratcatcher の注は、手札が空の場合を書かない。[確認: 同 p.14]
  - 呼ぶと手札を1枚廃棄する別の Reserve の札（Transmogrify）の注は、廃棄する札がない時の続きを書いている。手札が空でも呼べることを前提にしていると読める。[確認: 同 p.15、読み]
  - 書いたことを全部はできない札も使え、できることだけを行う。[確認: sources/rulebooks/text/Dominion2nd.txt の p.4]
  - エンジンは A で動く。窓は手札の枚数を見ずに Ratcatcher を出し、廃棄の決定は手がなければ何もしない（`engine/src/turn.rs` の `Window::card_trigger`、テスト `a_ratcatcher_called_with_an_empty_hand_moves_into_play_and_trashes_nothing`）。
- 選択肢:
  - A. 呼べ、何も廃棄しない（仮定）。
  - B. 呼べない。
- 回答（2026-12-17、出典から）: A。手札が空でも Ratcatcher を呼べ、札は場に出て、何も廃棄しない。そのターンの Clean-up で捨て札に行く。出典: Dominion-Adventures-Rules の p.15（Transmogrify の注が、廃棄する札がない時の呼び出しの続きを書く）と、Dominion2nd の p.4（できることだけを行う）。PR 27 のレビューが出典を読んで A を支えると報告し、統括が出典から閉じた。
  - エンジンで合っているもの: 窓が手札の枚数を見ないこと、廃棄の決定が手のない時に何もしないこと（テスト `a_ratcatcher_called_with_an_empty_hand_moves_into_play_and_trashes_nothing`）。照合も空の手札での呼び出しを廃棄に数えない（`Spec::trashes`、テスト `a_ratcatcher_called_with_an_empty_hand_before_a_caravan_draw_trashes_nothing`）。
  - エンジンで変えるもの: なし。

## Q-0024 Possession のターンに、どちらの酒場マットの札を呼べるか

- 質問した日: 2026-12-17
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: P0 が P1 を操るターンの始めに、P1 の酒場マットの Ratcatcher は呼べるか。呼べるなら誰が決めるか。P0 自身の酒場マットの Ratcatcher は呼べるか。
  - 最小の例: P0 が Possession を使った。P1 の酒場マットにも P0 の酒場マットにも Ratcatcher が1枚ある。P1 の手札は Estate と Copper 4枚。
  - 答え A（操られた人のマット、決めるのは操る人）: P1 のマットの Ratcatcher を呼べ、P0 が呼ぶかと廃棄する札を決める。廃棄した札は脇に置き、Clean-up の後に P1 の捨て札に戻る。P0 のマットの札はこのターンに呼べない。
  - 答え B（操る人のマット）: P0 のマットの Ratcatcher を呼び、P1 の手札から廃棄する、または P0 の手札から廃棄する。
- 分かっていること:
  - 操られたターンは操られた人のターンで、操る人がその人の決定を全部行う。操られた人が廃棄する札は脇に置き、Clean-up の後に戻る。[確認: sources/rulebooks/text/Dominion-Alchemy-Rules.txt の p.5、Possession のページの詳細なルール]
  - そのターンのカードの「あなた」は操られた人を指す。同じページは、操る人がそのターンに操られた人のマット（Native Village）の札を見ること、Supply の山にある操られた人のプレイヤートークンが働き、操る人のものは働かないことを書く。[確認: Possession のページの詳細なルールの節とトークンの節]
  - Ratcatcher は持ち主のターンの始めに呼ぶ。[確認: sources/rulebooks/text/Dominion-Adventures-Rules.txt の p.14]
  - 酒場マットの札を Possession のターンに呼ぶことを直接書いた所は、手元のルールブックとページにない。[未確認]
  - 上の出典は答え A の読みを支える（「あなたのターンの始め」と「あなたの酒場マット」は操られた人を指す）が、Reserve の札を呼ぶことを名指ししない。そのため、出典から閉じずに読みのまま開けておく（2026-12-17、PR 27 のレビューを受けた統括の決定）。
  - エンジンは A で動く。窓はターンのプレイヤーのマットを読み、決定は操る人に行く（`engine/src/turn.rs` の `Window::card_trigger`、`State::actor`。テスト `in_a_possessed_turn_the_possessor_calls_from_the_possessed_player_s_mat`、`the_possessor_s_own_mat_offers_nothing_in_the_possessed_turn`）。Royal Carriage の節（[cards/adventures.md](cards/adventures.md)）も同じ読みである。
- 選択肢:
  - A. 操られた人のマットの札を、操る人が呼ぶ（仮定）。
  - B. 操る人のマットの札を呼ぶ。
- 回答（2026-12-17、ユーザー）: 上に書いた読み（答え A）が正しいはず、とユーザーは答えた。

## Q-0025 酒場マットの札は相手に見えるか

- 質問した日: 2026-12-17
- 状態: 回答済み（2026-12-17、ユーザー）
- 質問: 酒場マットに置いた札は、相手にどの札か見えるか。それとも、札があることと枚数だけが見えるか。
  - 最小の例: P0 の酒場マットに Ratcatcher が1枚ある。P1 には、それが Ratcatcher だと分かるか、札が1枚あることだけが分かるか。
  - 答え A（札が見える）: 両方のプレイヤーが、マットの札の種類を見る。
  - 答え B（枚数だけ）: 相手にはマットの札の枚数だけが見え、種類は持ち主だけが見る。
- 分かっていること:
  - Reserve の札は、使うと指示の一部としてその札を持ち主の酒場マットに置く。マットの札が表向きか裏向きかは書かれていない。[確認: sources/rulebooks/text/Dominion-Adventures-Rules.txt の p.5]
  - ほかの拡張のマットは決まりが分かれる。追放マットの札は表向きで公開である。Island のマットの札は表向きで、誰でも見てよい。Native Village のマットの札は裏向きで、持ち主だけが見てよい。[確認: sources/rulebooks/text/Dominion-Menagerie-Rules.txt の p.3、sources/rulebooks/text/Seaside2nd.txt の p.4 と p.5]
  - 見えるものについてのユーザーの回答（Q-0003、Q-0010）は、マットに触れない。サイトの画面で何が見えるかを聞いた Q-0012 は未回答である。
  - エンジンは A として扱う。酒場マットは両方の観測に入る（`Zone::Tavern`。[engine-architecture.md](../design/engine-architecture.md) の「見えるもの」の表）。
  - Ratcatcher では、答えで何も変わらない。Ratcatcher がマットに来るのは使った時に場からだけで、マットを離れるのは呼んだ時に場へだけである。どちらの移動も公開なので、全部を覚えているプレイヤーは、どちらの答えでもマットの札を知っている。[読み]
  - 答えが効くのは、見せずにマットに来る札が後の単位で入る時である。その時は、答えに合わせて観測を決める。
- 選択肢:
  - A. 札が見える（エンジンの今の仮定）。観測は今のまま。
  - B. 枚数だけが見える。相手の観測の `Zone::Tavern` は枚数だけを持ち、種類は持ち主の観測だけが持つ。見せて置いた札（今の Reserve の札は全部）は、覚えているプレイヤーには A と同じに見える。
- 回答（2026-12-17、ユーザー）: 見える。相手も酒場マットの札を見る（答え A）。

## Q-0026 Duration を使った Throne Room を使い直した Royal Carriage は残るか

- 質問した日: 2026-12-18
- 状態: 未回答
- 質問: Royal Carriage で Throne Room を使い直し、その Throne Room が手札の Duration を2回使う。Throne Room は Duration を使ったので次のターンまで場に残る。Royal Carriage も残るか。
  - 最小の例: 酒場マットに Royal Carriage がある。Throne Room で Village を2回使い、Throne Room の解決の後に Royal Carriage を呼ぶ。使い直した Throne Room が手札の Caravan を2回使う。
  - 答え A（1段で読む）: Royal Carriage が使い直したのは Throne Room で、Throne Room は Duration でない。Royal Carriage はこのターンの Clean-up で捨て札になり、Throne Room と Caravan は残る。
  - 答え B（Throne Room と同じだけ残る）: Royal Carriage は、使い直した Throne Room が残る間だけ残る。
- 分かっていること:
  - Duration を使い直した Royal Carriage は、その Duration が場を離れるまで残る（[adventures.md](cards/adventures.md) の Royal Carriage の節）。Duration でない札を使い直した Royal Carriage は、呼んだターンに捨てる（同じ節）。
  - Duration を使った札が残るのは、その Duration を直接使った札だけで、Throne Room を使った Throne Room は残らない（`Zones::staying` の1段の決まり）。[読み]
  - 使い直した札が Duration を使った札である場合を直接書いた出典は手元にない。[未確認]
  - エンジンは A として扱う。場所は `engine/src/turn.rs` の `Step::Replay`（呼んだ札を的の `keeps` に足す）と `Zones::staying`（1段）である。自然な対局の照合は同じ読みを `engine/src/verify_turns.rs` の `Carriage::Leaves` に書き、`natural::tests::a_called_carriage_stays_exactly_while_the_card_it_replayed_stays` がこの場合を組む。
- 選択肢:
  - A. 1段で読み、Royal Carriage は捨てる（エンジンの今の仮定）。
  - B. 使い直した札が残る間だけ残る。エンジンでは、使い直した Royal Carriage を的と同じだけ残す決まりを `Zones::staying` に足す。照合では `Carriage` に Throne Room の場合を足す。
