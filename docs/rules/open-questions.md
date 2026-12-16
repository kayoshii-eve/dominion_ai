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
- 状態: 未回答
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
- 回答:

## Q-0002 プロモカードを対象にするか

- 質問した日: 2026-12-16
- 状態: 未回答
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
- 回答:

## Q-0003 dominion.games のログに、相手の引いたカード、Clean-up で捨てたカード、こっそり見たカードが出るか

- 質問した日: 2026-12-16
- 状態: 回答済み
- 質問: 人間の対局ログを再生に使うために、ログに何が残るかを知りたい。相手が引いたカード、Clean-up で捨てたカード、Sentry のように本人だけが見たカードは、相手の側から分かるか。
- 分かっていること:
  - 手札は枚数だけが公開で、捨て札は一番上の1枚だけが公開である。場のカードと脇に置いたカードは原則として公開である。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 9 ページ目]
  - 「見る」は本人だけが見る。「公開する」は全員が見る。[確認: 同 8 ページ目]
- 回答（2026-12-16、ユーザー）: 相手が引いたカードは、公開されたものだけ分かる。たとえば山札の上から何枚かを公開し、そのうち1枚を手札に加えるカードでは、どれが手札に入ったか分かる。Clean-up で捨てたカードは、捨て札の一番上の1枚だけが見える。それがどのカードになるかの規則は分からない（Q-0004 に分けた）。相手がこっそり見たカードは分からない。
  - エンジンへの反映（統括の読み）: 普通に引いたカードはログに出ないので、再生では、ログにない引きを別の乱数で埋める（`engine/src/log.rs` の `Script::with_fallback`）。ログに出た引きだけを照合する。

## Q-0004 Clean-up の後、捨て札の一番上にどのカードが来るか

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: Clean-up で場のカードと手札を捨てた後、捨て札の一番上（公開される1枚）はどのカードか。dominion.games が使っている決まりを知りたい。Harbinger のように捨て札の途中から1枚を取った後の一番上も、同じく知りたい。
- 分かっていること:
  - 捨て札の一番上は公開で、それ以外の順番は意味を持たない。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 9 ページ目]
  - ユーザーの観察では、Clean-up の後に1枚だけ見えるが、どれになるかの規則は分からない（Q-0003 の回答）。
  - エンジンは当面、次の取り決めを仮定として置く。Clean-up は場のカードを先に、手札を後に、それぞれ種類の番号（`Slot`）の小さい順に捨てる。最後に捨てたカードが一番上になる。`engine/src/zones.rs` の `Own::discard_top` に、この質問の ID を書いた。[未確認]
- 選択肢:
  - A. 手札の最後の1枚が上（サイトの捨てる順に依存する）。
  - B. 場のカードの最後の1枚が上。
  - C. プレイヤーが選ぶ。
- 回答:

## Q-0005 1回の Attack に対して、同じ Reaction を何度も公開できるか

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: 相手が Attack を出した時、Moat のような Reaction を、同じ Attack に対して2回以上公開できるか。手札に2枚ある時に、2枚とも公開できるか。
- 分かっていること:
  - Reaction は1枚ずつ使う。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 6 ページ目]
  - 同じカードを何度も使えるかは、手元の9冊のルールブックでは見つからなかった。[未確認]
  - エンジンは当面、1回の窓（同時に起きることを並べる場）で、Reaction の種類ごとに1回だけ選べるとする。`engine/src/turn.rs` の `Window::used` に、この質問の ID を書いた。
- 回答:

## Q-0006 財宝を「まとめて出す」選択肢を設けるか

- 質問した日: 2026-12-16
- 状態: 回答済み
- 質問: 財宝を1枚ずつ出す決定とは別に、手札の財宝をまとめて出す選択肢を置くか。
- 分かっていること: 財宝は1枚ずつ、好きな順に出せる。出さずにおいてもよい。[確認: sources/rulebooks/text/Dominion2nd.txt の PDF 5 ページ目]
- 回答（2026-12-16、ユーザー）: あると便利だと思う。ユーザーの記憶では、dominion.games の自動の財宝出しは、出すと不利益が出うる財宝や、出す時に決定が要る財宝（Cursed Gold、Fool's Gold、Goat、持続の財宝など）を出さない。この一覧はユーザーの記憶で、確かめていない。
  - エンジンへの反映: 財宝を出す段に「まとめて出す」モードを足した。カードごとに「自動で出してよいか」を持たせ、財宝のカードでは書き忘れるとコンパイルが通らない（`engine/src/card.rs` の `Behavior::AUTOPLAY`、ADR 0010）。

## Q-0007 Overlord の現行の文面はどちらか

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: Overlord は、選んだカードに「なる」のか（場を離れるまでそのカードの名前、コスト、種別を持つ）、Band of Misfits の現行の文面のように、Supply のカードを Supply に置いたまま使うのか。また、Command のカードを選べないという制限はあるか。
- 分かっていること:
  - 手元の Empires のルールブックでは、Overlord は選んだカードに場を離れるまでなる。自分を動かす効果は Overlord を動かす。Throne Room で複数回使うと、選ぶのは1回目だけである。Command についての記述はない。[確認: sources/rulebooks/text/Dominion-Empires-Rules.txt の PDF 10 ページ目]
  - 手元の Dark Ages のルールブック（2020 年版）では、Band of Misfits は Supply のカードを Supply に置いたまま使い、そのカードは場に出ない。Command のカードは選べない。[確認: sources/rulebooks/text/Dominion-Rules-DarkAges.txt の PDF 5 ページ目]
  - `data/cards/empires/overlord.toml` は Overlord に Command の種別を付けている（dominiontabs の現行版の情報）。Empires のルールブックが後の改訂を反映していない可能性がある。[未確認]
  - エンジンは両方の形を表せる（`Plan::become_card` と `Plan::play_supply`）。Overlord のカードの単位で、この答えに合わせて選ぶ。
- 回答:

## Q-0008 コストの「より安い」と、Debt を含むコストの比べ方

- 質問した日: 2026-12-16
- 状態: 未回答
- 質問: 「X より安いカード」は「X 以下で、X と等しくない」と読んでよいか。Debt を含むコストは、コイン、Potion、Debt のそれぞれで比べる（たとえば 8 Debt のカードは「5 コイン以下」に入らない）と読んでよいか。
- 分かっていること:
  - Potion は、比べる側のコストに Potion がある時だけ「以下」に入る。[確認: sources/rulebooks/text/Dominion-Alchemy-Rules.txt の PDF 2 ページ目]
  - 「より安い」の定義と、Debt の比べ方は、手元のルールブックでは見つからなかった。[未確認]
  - エンジンは当面、上の読みを仮定とする（`engine/src/ids.rs` の `Cost`）。Band of Misfits が選べるカードに効く。
- 回答:
