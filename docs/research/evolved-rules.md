# 進化させた買い方則（候補 (d)）

[1人用の形](../design/one-player-form.md) の課題の組（6組 × 3目標）で、種を固定した進化の探索が見つけた買い方則と、[固定の規則の基準](solitaire-baselines.md) の一番強い規則を並べる。[1段目の学習者](../design/stage1-learner.md) の対照（候補 (d)）で、学習者の相手になる。

規則は `python/src/dominion/evolved_rules.json` にあり、`dominion.evolved.bot_of("First Game", 2)` が課題の bot を返す。パッケージの中に置くのは、学習者を評価するコードが、入れてある `dominion` から課題の名前で相手を読めるようにするためである。

## 結果

値は種 10001 の 2,000 局の min(T, C) の平均（C は 100、小さいほど速い）。`difference` は進化させた規則の平均から手で書いた規則の平均を引いた値で、`dominion.evaluate.compare` の 95% 区間を付ける。手で書いた規則は、種 1 の 2,000 局で一番のものである。

| kingdom | goal | best hand-written | mean | evolved | difference, 95% interval | kingdom cards bought |
|---|---:|---|---:|---:|---|---|
| First Game | 1 | `smithy` | 14.79 | 14.79 | +0.00 [-0.11, +0.11] | Smithy |
| First Game | 2 | `smithy-pure` | 23.64 | 23.43 | -0.20 [-0.33, -0.07] | Market, Smithy |
| First Game | 3 | `piles` | 34.86 | 18.02 | -16.84 [-17.10, -16.57] | Remodel, Village |
| Size Distortion | 1 | `money` | 16.73 | 15.66 | -1.07 [-1.18, -0.96] | Sentry |
| Size Distortion | 2 | `money` | 25.89 | 23.83 | -2.06 [-2.19, -1.93] | Festival, Sentry |
| Size Distortion | 3 | `piles` | 34.79 | 16.18 | -18.61 [-18.87, -18.35] | Workshop |
| Deck Top | 1 | `money` | 16.73 | 14.35 | -2.37 [-2.48, -2.26] | Council Room, Village |
| Deck Top | 2 | `money` | 25.89 | 23.42 | -2.47 [-2.60, -2.34] | Laboratory, Sentry |
| Deck Top | 3 | `money-greening` | 90.66 | 16.75 | -73.91 [-74.80, -73.02] | Festival, Harbinger, Vassal |
| Sleight of Hand | 1 | `smithy` | 14.79 | 14.52 | -0.27 [-0.39, -0.14] | Council Room, Smithy |
| Sleight of Hand | 2 | `smithy-pure` | 23.64 | 22.02 | -1.61 [-1.74, -1.49] | Council Room |
| Sleight of Hand | 3 | `piles` | 34.79 | 26.42 | -8.37 [-8.66, -8.08] | Cellar, Festival |
| Improvements | 1 | `money` | 16.73 | 15.54 | -1.19 [-1.29, -1.09] | Cellar, Market, Poacher |
| Improvements | 2 | `money` | 25.89 | 23.57 | -2.32 [-2.45, -2.20] | Market, Mine, Moat, Moneylender, Poacher |
| Improvements | 3 | `piles` | 34.86 | 19.69 | -15.17 [-15.45, -14.89] | Cellar, Remodel |
| Silver & Gold | 1 | `money` | 16.73 | 14.63 | -2.09 [-2.21, -1.98] | Chapel, Laboratory |
| Silver & Gold | 2 | `money` | 25.89 | 24.19 | -1.70 [-1.84, -1.56] | Chapel, Laboratory, Merchant |
| Silver & Gold | 3 | `piles` | 34.79 | 28.04 | -6.75 [-7.01, -6.49] | Chapel |

### 規則

買う順は上から読み、札が買えて条件が全部成り立つ最初の行を買う。`[]` は条件で、`own X<=n` は自分の山札の X の枚数、`pile<=n` は山の残り、`deck>=n` は自分の山札の枚数である。

| kingdom | goal | rules (buy, top down) / play |
|---|---:|---|
| First Game | 1 | `Province; Gold; Smithy [own Smithy<=0]; Smithy [own Smithy<=1, deck>=16]; Silver / play: Smithy` |
| First Game | 2 | `Province [own Gold>=3]; Gold; Smithy [own Smithy<=0]; Market [own Market<=1]; Smithy [own Smithy<=1]; Silver; Copper [own Smithy<=0] / play: Market, Smithy` |
| First Game | 3 | `Remodel; Village; Estate; Curse [deck>=19] / play: Village, Cellar, Remodel` |
| Size Distortion | 1 | `Province; Gold; Sentry [own Witch<=0]; Silver / play: Sentry` |
| Size Distortion | 2 | `Gold [own Gold<=4]; Province; Gold; Sentry [own Sentry<=4]; Festival; Silver / play: Festival, Sentry` |
| Size Distortion | 3 | `Workshop; Estate; Curse / play: Workshop` |
| Deck Top | 1 | `Province; Gold; Council Room [own Council Room<=2]; Silver [own Silver<=5]; Village / play: Village, Council Room` |
| Deck Top | 2 | `Sentry [own Sentry<=3, own Sentry<=0]; Province; Gold; Laboratory; Silver / play: Sentry, Laboratory` |
| Deck Top | 3 | `Festival; Vassal; Curse [deck>=19]; Harbinger / play: Festival, Harbinger, Vassal` |
| Sleight of Hand | 1 | `Province [deck>=14]; Gold; Council Room [own Smithy<=1]; Smithy [own Smithy<=0, deck>=12]; Silver [own Smithy<=1, deck>=16]; Smithy [own Smithy<=0]; Smithy [own Smithy<=1, deck>=15]; Silver / play: Council Room, Smithy` |
| Sleight of Hand | 2 | `Province [own Gold>=4]; Gold; Council Room [own Smithy<=2]; Silver / play: Council Room` |
| Sleight of Hand | 3 | `Estate [deck>=18, deck>=24]; Festival [own Council Room<=1]; Cellar; Estate [deck>=16]; Curse / play: Festival, Cellar` |
| Improvements | 1 | `Province; Gold; Market; Poacher; Silver [own Silver<=5]; Cellar [deck>=19] / play: Poacher, Cellar, Market` |
| Improvements | 2 | `Province; Gold; Market [deck>=11]; Silver [Province pile<=3]; Mine; Moneylender [own Moneylender<=0]; Poacher; Silver; Moat [deck>=20] / play: Poacher, Market, Moat, Moneylender, Mine` |
| Improvements | 3 | `Remodel; Estate; Curse [deck>=22]; Cellar [own Estate>=1]; Copper [Estate pile<=8] / play: Remodel, Cellar` |
| Silver & Gold | 1 | `Province; Gold; Laboratory; Chapel [own Chapel<=0]; Silver / play: Laboratory, Chapel` |
| Silver & Gold | 2 | `Province; Gold; Laboratory; Merchant [deck>=27]; Silver; Chapel / play: Merchant, Laboratory, Chapel` |
| Silver & Gold | 3 | `Chapel [deck>=12]; Estate; Curse; Copper / play: Chapel` |

### 手で書いた規則にないもの

- どの課題の規則も王国の札を使う。First Game の目標 1 だけは `smithy` と同じ値で、探索はそれを超える規則を見つけなかった。
- First Game の目標 2 は、Gold を 3 枚持ってから Province を買い、Smithy に Market 1 枚を足す。Remodel は買わない。
- Size Distortion と Deck Top の目標 2 は Sentry を、Silver & Gold は Laboratory と Chapel を使い、Estate、Curse、余った Copper を廃棄して山札を薄くする。
- Sleight of Hand の目標 2 は、Smithy を買わず Council Room を使い、Gold を 4 枚持ってから Province を買う。
- 目標 3 は、Workshop、Remodel、Festival などで安い山と呪いを早く空にする。手で書いた `piles` は王国の札を出さない。

## 探し方

- 個体: 買い方則の並び（`dominion.bots.Rule`。条件は `PileAtMost`、`OwnAtMost`、`OwnTotalAtLeast` と、`dominion.evolved.OwnAtLeast`）と、出す Action の順。どの並びも bot として正しい。
- 初めの世代は、手で書いた固定の規則の全部と無作為の個体で 40。次の世代は上位 10 を残し、3 個の中の勝者 2 つの交叉（確率 0.6、残りは 1 つ目のまま）に変異をかけた 30 を足す。変異は、規則の追加、削除、移動、札の差し替え、条件の追加、削除、しきい値の上下、出す順の変更である。
- 適合度: 種 1 の 200 局（世代の全部の個体が同じ局）の min(T, C) の平均を、`dominion.evaluate` で測る。
- 予算: どの課題も評価 1,000 回。
- 選び直し: 適合度の上位 10 と手で書いた規則の中から、種 2 の 2,000 局で一番を選ぶ。そこから、除いても種 2 のどの局の値も変わらない規則と出す札を除く。種 10001 は、選んだ後の表を出すのにだけ使う。
- 学習の種は 1 つにした。選んだ規則の種 2 の値から種 1 の値を引くと、18 課題で -0.13 から +0.34 だった。表の値は、探索にも選び直しにも使っていない種 10001 のものである。学習の種を増やした探索は試していない。

命令（`python/` で、`UV_PYTHON_DOWNLOADS=never` の下）:

```sh
uv run --locked python examples/evolve_rules.py search --processes 4 --out found.json --log search.log
uv run --locked python examples/evolve_rules.py report found.json
uv run --locked python examples/evolve_rules.py search --random --kingdom "First Game" --kingdom "Size Distortion" --goal 2 --out control.json
```

`search` は世代ごとの一番良い適合度を印字する。結果は `--seed` と予算で決まり、`--processes` と行の数には依らない。First Game の目標 2 をもう一度探すと同じ規則になった。

### 時間

1課題を 1 プロセスで 9 分から 44 分かかった。`nice -n 15` で、目標 1 と 2 は 6 プロセス、目標 3 は 4 プロセスを並べた。1 分の load average は目標 1 と 2 が 40 前後、目標 3 が 17 から 68 だった。`total` は選び直しを含む。

| kingdom | goal | search seconds | total seconds |
|---|---:|---:|---:|
| First Game | 1 | 664 | 795 |
| First Game | 2 | 882 | 1170 |
| First Game | 3 | 938 | 1130 |
| Size Distortion | 1 | 832 | 1364 |
| Size Distortion | 2 | 2396 | 2643 |
| Size Distortion | 3 | 459 | 542 |
| Deck Top | 1 | 832 | 1025 |
| Deck Top | 2 | 2432 | 2606 |
| Deck Top | 3 | 597 | 670 |
| Sleight of Hand | 1 | 685 | 883 |
| Sleight of Hand | 2 | 1037 | 1252 |
| Sleight of Hand | 3 | 724 | 903 |
| Improvements | 1 | 797 | 1011 |
| Improvements | 2 | 1192 | 1553 |
| Improvements | 3 | 778 | 902 |
| Silver & Gold | 1 | 851 | 1092 |
| Silver & Gold | 2 | 1281 | 1540 |
| Silver & Gold | 3 | 532 | 633 |

## 探索は止まっていたか

評価の回数ごと（8、16、24、32 世代目）の、その時点で一番良い適合度（種 1 の 200 局）。

18 課題のうち 12 課題が、750 回を超えてからも良くなった。探索は止まっておらず、予算を増やせばさらに速い規則が出る見込みである（推定）。

| kingdom | goal | 280 | 520 | 760 | 1000 | last improvement at |
|---|---:|---:|---:|---:|---:|---:|
| First Game | 1 | 14.80 | 14.80 | 14.78 | 14.78 | 640 |
| First Game | 2 | 23.44 | 23.44 | 23.36 | 23.18 | 970 |
| First Game | 3 | 21.30 | 18.22 | 18.11 | 18.11 | 670 |
| Size Distortion | 1 | 16.80 | 16.37 | 16.37 | 15.72 | 850 |
| Size Distortion | 2 | 25.36 | 23.85 | 23.70 | 23.68 | 850 |
| Size Distortion | 3 | 17.45 | 17.25 | 16.93 | 16.20 | 1000 |
| Deck Top | 1 | 15.68 | 14.29 | 14.26 | 14.24 | 910 |
| Deck Top | 2 | 24.32 | 23.81 | 23.39 | 23.36 | 970 |
| Deck Top | 3 | 17.71 | 17.03 | 17.03 | 16.77 | 970 |
| Sleight of Hand | 1 | 14.80 | 14.72 | 14.29 | 14.23 | 850 |
| Sleight of Hand | 2 | 23.48 | 23.43 | 22.09 | 21.93 | 1000 |
| Sleight of Hand | 3 | 28.00 | 28.00 | 27.11 | 26.23 | 970 |
| Improvements | 1 | 16.12 | 15.39 | 15.39 | 15.35 | 940 |
| Improvements | 2 | 25.64 | 24.75 | 23.39 | 23.34 | 790 |
| Improvements | 3 | 21.21 | 20.65 | 19.71 | 19.71 | 580 |
| Silver & Gold | 1 | 16.74 | 15.87 | 14.68 | 14.68 | 730 |
| Silver & Gold | 2 | 25.77 | 24.41 | 24.05 | 24.05 | 730 |
| Silver & Gold | 3 | 29.23 | 28.03 | 28.03 | 28.03 | 520 |

## 対照: 無作為の探索

同じ初めの世代と同じ回数の評価で、交叉と変異の代わりに毎回無作為の個体を作る（`--random`）。選び直しも同じである。

| 課題 | 進化、種 1 | 進化、種 2 | 無作為、種 1 | 無作為、種 2 |
|---|---:|---:|---:|---:|
| First Game、目標 2 | 23.20 | 23.51 | 23.48 | 23.62 |
| Size Distortion、目標 2 | 23.69 | 23.79 | 25.87 | 25.95 |

無作為の探索は、2 課題とも初めの世代にあった手で書いた規則（`smithy-pure` と `money`）を超えなかった。進化は超えた。

## 札の中の決定の固定の答え

`dominion.bots.FixedBot` は、札が尋ねる決定に行と合法手の印だけから答える。乱数を使わないので、結果は行の数に依らない（テスト `test_a_result_does_not_depend_on_the_number_of_rows` が 64 行と 256 行で確かめる）。下の「死に札」は Curse、Estate、Duchy、Province、Gardens である。どの目標も点を数えないので、山札にあるこれらは引きを遅らせる。ただし目標 1 と 2 は持っている Province を数えるので、廃棄では Province を死に札に含めない。

| 札 | 答え |
|---|---|
| Cellar | 死に札を全部捨てる |
| Chapel | Province 以外の死に札を廃棄する（4 枚まで）。Silver と Gold が合わせて 3 コイン以上なら Copper も廃棄する |
| Sentry | 一番上が Province 以外の死に札か、上の条件を満たす Copper なら廃棄し、ほかは戻す。順は変えない |
| Moneylender | Copper があれば廃棄する |
| Mine | Silver を廃棄して Gold、なければ Copper を廃棄して Silver。どちらもなければ何もしない |
| Remodel | Province が残っていれば、手札の Gold を廃棄して Province を得る。次に Duchy、Curse、Estate、Copper、Province（廃棄して Province を得直す）、一番安い札の順に廃棄し、買い方則で得る |
| Workshop、Artisan の獲得 | 買い方則の選ぶ札。選ばなければ Silver、それもなければ一番少ない山の札 |
| Artisan の戻し | 出す順の先の Action、Copper、Silver、Gold の順 |
| Harbinger | 捨て札の Gold、出す順の Action、Silver の順に山札の上に置く。どれもなければ置かない |
| Throne Room | 出す順の一番先の Action を選ぶ |
| Vassal | 捨てた Action を使う |
| Library | 引いた Action を脇に置く |
| Poacher | 死に札、Copper、安い札の順に捨てる |

王国の残りの札には、自分に尋ねる決定がない。Militia の捨て（死に札、Copper、安い札の順）の答えもある。1人用の形では学習者が Attack を受けないので、Militia の捨てと Moat の反応は通らない。Moat の反応はターンの構造が尋ねる決定で、既定の Stop（公開しない）になる。

次の 2 つは行が持つものの限りから来る。

- 集合を選ぶ途中の行は選ぶ前と同じなので、Poacher が同じ札を 2 枚以上持つ時に、捨てる組が上の順と 1 枚ずれることがある。
- Sentry の 1 枚目を戻した後の行は前と同じなので、2 枚目も戻す。2 枚目だけが死に札の時は廃棄を逃す。

## 限り

- 探索の種は 1 つで、予算は 1課題 1,000 回である。多くの課題は予算の終わりでもまだ良くなっていた。
- 規則の条件が読むのは自分の山札の札の枚数と山の残りだけで、行にあるターンのコインと残りの Buy は読まない。
- 死に札の廃棄は、点を数えない 1人用の目標に合わせた答えである。2人の対局の強さは測っていない。
- 速さは、ほかの仕事が動いている Apple M4 Max（16 コア、48 GiB）の予備の値である。
