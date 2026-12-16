# Seaside の試金石のカード（M1）

エンジンが動かす Seaside 第2版のカード2種の裁定を、カードごとに短く書く。出典は `sources/rulebooks/text/Seaside2nd.txt` で、ページは PDF のページ順（文字起こしの改ページで数えた番号）である。カードの文面は写さず、私たちの言葉で書いた。ルールブックで決まらない読みは「仮定」と書き、[未決の質問](../open-questions.md) の ID を添える。

各カードのテストは、そのカードのファイル `engine/src/cards/seaside/<名前>.rs` の `tests` にあり、コメントに確かめたページを書いた。ターンの手順と窓は [turn-structure.md](../turn-structure.md) にある。

## 共通の決まり（Duration）

- Duration は、まだすることが残っている間、Clean-up で捨てない。最後に何かをしたターンの Clean-up まで場に残る（PDF 3 ページ目）。エンジンでは、後の効果か「場に残すだけの項目」を登録した札が、その項目が使い終わるまで保留効果のホストになり、Clean-up で残る。
- Throne Room が Duration を2回使うと、Throne Room もその Duration と同じだけ場に残る（PDF 3 ページ目）。エンジンでは、使われた札の `keeps` に Throne Room が入り、残る札が残す札も残る。Throne Room が Throne Room を使い、その Throne Room が Duration を使った時は、2枚の Throne Room がどちらも残る（推論。PDF 3 ページ目は Throne Room が直接使った場合を書く）。
- 次のターンの始めにする効果は必須で、持ち主のターンの始めの窓に出る。同じ効果を何回登録しても1つの項目にまとめ、1回ずつ解決する。

## カード

- **Caravan**（PDF 4 ページ目、3 ページ目）: 使うと1枚引き、+1 アクション。持ち主の次のターンの始めに1枚引く。次のターンは持ち主のターンなら種類を問わない（Outpost のターンでも、Possession で操られるターンでもよい）。その時に引く札は持ち主だけが知る（Possession のターンなら操る人も知る）。引く札がなくても場に残り、次のターンに何も引かずに、そのターンの Clean-up で捨てる。Throne Room で使うと、今2枚、次のターンに2枚引き、Throne Room も残る。
- **Outpost**（PDF 5 ページ目、3 ページ目）: そのターンに初めて使った Outpost で、前のターンが他のプレイヤーのものだった時だけ働く。働くと、このターンの Clean-up で3枚だけ引き、このターンの後に追加ターンを1回行う。追加ターンは手札の枚数のほかは普通のターンで、同点の判定に数えない。働いた Outpost は追加ターンが始まるまで場に残す項目を持ち、追加ターンの Clean-up で捨てる（PDF 3 ページ目の Duration の決まりからの読み）。働かなかった Outpost（2枚目、追加ターンの中で使ったもの）は、そのターンの Clean-up で捨てる。Throne Room で使うと追加ターンは1回で、Throne Room も追加ターンの Clean-up まで残る。ゲームが終わるターンに使っても、追加ターンは行わない（Dominion-Alchemy-Rules の PDF 6 ページ目）。
  - 条件の言い方: 日本語のドミニオン wiki の Possession のページ（2026-11-14 の版、ユーザーが提供）は、Outpost の条件を、1人のターンが3つ以上続くことになるなら追加ターンを得ない、と言い換えている。2人戦で Outpost と Possession だけなら、働いた Outpost のターンはいつも、使ったターンのすぐ次に行われる。そのため「前のターンが自分のものでない」と「3つ続かない」は、どの場面でも同じ答えになる。自分の Possession のターンの直後の自分の普通のターンで使った Outpost は、どちらでも働かない（型のテスト `outpost_s_rule_is_both_wordings_of_its_limit`、`engine/src/turn.rs`）。同じページの脚注は、Outpost も追加ターンを続けて得られない、と書く。この言い方は、Possession のターンに使った Outpost だけで違う答えを出す（Seaside2nd と Dominion-Alchemy-Rules の PDF 5 ページ目は働くとする）。エンジンは Seaside2nd に従う。
