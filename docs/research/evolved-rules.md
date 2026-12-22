# 進化させた買い方則（候補 (d)）

[1人用の形](../design/one-player-form.md) の課題の組（6組 × 目標。目標 1 から 3 と、下の「同時に持つ目標」の 4 と 5）で、種を固定した進化の探索が見つけた買い方則と、[固定の規則の基準](solitaire-baselines.md) の一番強い規則を並べる。[1段目の学習者](../design/stage1-learner.md) の対照（候補 (d)）で、学習者の相手になる。

規則は `python/src/dominion/evolved_rules.json` にあり、`dominion.evolved.bot_of("First Game", 2)` が課題の bot を返す。パッケージの中に置くのは、学習者を評価するコードが、入れてある `dominion` から課題の名前で相手を読めるようにするためである。

## 結果

値は種 10001 の 2,000 局の min(T, C) の平均（C は 100、小さいほど速い）。`difference` は進化させた規則の平均から手で書いた規則の平均を引いた値で、`dominion.evaluate.compare` の 95% 区間を付ける。手で書いた規則は、種 1 の 2,000 局で一番のものである。

| kingdom | goal | best hand-written | mean | evolved | difference, 95% interval | kingdom cards bought |
|---|---:|---|---:|---:|---|---|
| First Game | 1 | `smithy` | 14.79 | 14.79 | +0.00 [-0.11, +0.11] | Smithy |
| First Game | 2 | `smithy-pure` | 23.64 | 22.44 | -1.19 [-1.33, -1.05] | Remodel, Smithy |
| First Game | 3 | `piles` | 34.86 | 18.02 | -16.84 [-17.10, -16.57] | Remodel, Village |
| Size Distortion | 1 | `money` | 16.73 | 15.19 | -1.54 [-1.64, -1.43] | Sentry |
| Size Distortion | 2 | `money` | 25.89 | 20.23 | -5.65 [-5.79, -5.52] | Sentry |
| Size Distortion | 3 | `piles` | 34.79 | 16.18 | -18.61 [-18.87, -18.35] | Workshop |
| Deck Top | 1 | `money` | 16.73 | 14.46 | -2.27 [-2.38, -2.15] | Council Room |
| Deck Top | 2 | `money` | 25.89 | 20.67 | -5.22 [-5.36, -5.08] | Sentry |
| Deck Top | 3 | `money-greening` | 90.66 | 16.75 | -73.91 [-74.80, -73.02] | Festival, Harbinger, Vassal |
| Sleight of Hand | 1 | `smithy` | 14.79 | 14.52 | -0.27 [-0.39, -0.14] | Council Room, Smithy |
| Sleight of Hand | 2 | `smithy-pure` | 23.64 | 22.02 | -1.61 [-1.74, -1.49] | Council Room |
| Sleight of Hand | 3 | `piles` | 34.79 | 26.42 | -8.37 [-8.66, -8.08] | Cellar, Festival |
| Improvements | 1 | `money` | 16.73 | 13.69 | -3.04 [-3.15, -2.93] | Market, Poacher, Remodel |
| Improvements | 2 | `money` | 25.89 | 23.83 | -2.06 [-2.18, -1.94] | Cellar, Market, Poacher |
| Improvements | 3 | `piles` | 34.86 | 19.69 | -15.17 [-15.45, -14.89] | Cellar, Remodel |
| Silver & Gold | 1 | `money` | 16.73 | 13.63 | -3.09 [-3.20, -2.99] | Chapel, Laboratory |
| Silver & Gold | 2 | `money` | 25.89 | 19.01 | -6.88 [-7.02, -6.74] | Chapel, Laboratory |
| Silver & Gold | 3 | `piles` | 34.79 | 28.04 | -6.75 [-7.01, -6.49] | Chapel |

### 規則

買う順は上から読み、札が買えて条件が全部成り立つ最初の行を買う。`[]` は条件で、`own X<=n` は自分の山札の X の枚数、`pile<=n` は山の残り、`deck>=n` は自分の山札の枚数である。

| kingdom | goal | rules (buy, top down) / play |
|---|---:|---|
| First Game | 1 | `Province; Gold; Smithy [own Smithy<=0]; Smithy [own Smithy<=1, deck>=16]; Silver / play: Smithy` |
| First Game | 2 | `Province [own Gold>=2]; Gold [own Gold<=4]; Smithy [own Smithy<=0, own Smithy<=5]; Remodel [own Gold>=2]; Silver / play: Smithy, Remodel` |
| First Game | 3 | `Remodel; Village; Estate; Curse [deck>=19] / play: Village, Cellar, Remodel` |
| Size Distortion | 1 | `Province; Gold; Sentry; Silver / play: Sentry` |
| Size Distortion | 2 | `Province; Sentry [deck>=11]; Gold; Silver / play: Sentry` |
| Size Distortion | 3 | `Workshop; Estate; Curse / play: Workshop` |
| Deck Top | 1 | `Province; Gold; Council Room; Silver / play: Council Room` |
| Deck Top | 2 | `Province; Sentry [own Sentry<=4]; Silver [own Silver<=4] / play: Sentry` |
| Deck Top | 3 | `Festival; Vassal; Curse [deck>=19]; Harbinger / play: Festival, Harbinger, Vassal` |
| Sleight of Hand | 1 | `Province [deck>=14]; Gold; Council Room [own Smithy<=1]; Smithy [own Smithy<=0, deck>=12]; Silver [own Smithy<=1, deck>=16]; Smithy [own Smithy<=0]; Smithy [own Smithy<=1, deck>=15]; Silver / play: Council Room, Smithy` |
| Sleight of Hand | 2 | `Province [own Gold>=4]; Gold; Council Room [own Smithy<=2]; Silver / play: Council Room` |
| Sleight of Hand | 3 | `Estate [deck>=18, deck>=24]; Festival [own Council Room<=1]; Cellar; Estate [deck>=16]; Curse / play: Festival, Cellar` |
| Improvements | 1 | `Province [own Province<=5]; Remodel [own Remodel<=0]; Gold; Market; Poacher; Silver; Copper [own Copper<=6] / play: Poacher, Market, Remodel` |
| Improvements | 2 | `Province [deck>=19]; Gold; Market; Cellar [Province pile<=3]; Poacher; Silver [own Silver<=3] / play: Poacher, Market, Cellar` |
| Improvements | 3 | `Remodel; Estate; Curse [deck>=22]; Cellar [own Estate>=1]; Copper [Estate pile<=8] / play: Remodel, Cellar` |
| Silver & Gold | 1 | `Province [own Province<=7]; Laboratory [deck>=11]; Gold; Laboratory; Chapel [own Chapel<=0]; Silver / play: Laboratory, Chapel` |
| Silver & Gold | 2 | `Province; Gold; Laboratory; Chapel [own Chapel<=0]; Silver / play: Laboratory, Chapel` |
| Silver & Gold | 3 | `Chapel [deck>=12]; Estate; Curse; Copper / play: Chapel` |

### 手で書いた規則にないもの

- どの課題の規則も王国の札を使う。First Game の目標 1 だけは `smithy` と同じ値で、探索はそれを超える規則を見つけなかった。
- First Game の目標 2 は、Gold を 2 枚持ってから Province を買い、Remodel で Gold や Province を Province にする。種 2 の 2,000 局（番号 0 から 1999、`auto_single` を切って 1 択の廃棄も数える）で Remodel が廃棄した 8,860 枚のうち 4,238 枚が Province だった（下の `provinces`）。
- Size Distortion と Deck Top の目標 2 は Sentry を、Silver & Gold は Laboratory と Chapel 1 枚を使い、死に札を廃棄して山札を薄くする。
- Sleight of Hand の目標 2 は、Smithy を買わず Council Room を使い、Gold を 4 枚持ってから Province を買う。
- 目標 3 は、Workshop、Remodel、Festival などで安い山と呪いを早く空にする。手で書いた `piles` は王国の札を出さない。

下の 4 課題の規則は、点を数えないことに頼る。Province の廃棄と、廃棄して Province を得る Remodel が得になる。同じ規則で、Chapel、Sentry、Remodel がほかに選べる時は Province を廃棄しないことにすると、種 2 の 2,000 局の値は次のように遅くなる（下の `provinces`）。規則はこの答えの下で探したので、廃棄しない条件で探した規則の値ではない。ほかの課題でこの影響は測っていない。

| kingdom | goal | そのまま | Province を廃棄しない |
|---|---:|---:|---:|
| First Game | 2 | 22.42 | 26.98 |
| Size Distortion | 2 | 20.32 | 29.77 |
| Deck Top | 2 | 20.67 | 78.48 |
| Silver & Gold | 2 | 19.02 | 22.25 |

## 同時に持つ目標（4 と 5）

目標 4（held 4）と 5（held 8）は、Province を同時に 4 枚、8 枚持ったターンである。個体には「Province を手放すか」の欄（`gives_up_provinces`）があり、この 2 目標の探索だけがこの欄を変える（無作為の個体は半々、変異は確率 0.1 で反転）。欄が偽の規則は Chapel と Sentry で Province を廃棄せず、Remodel では手札にほかの札がない時だけ廃棄する。欄が真の規則の答えは目標 1 から 3 と同じである。どちらの目標も合法な手は禁じない。初めの世代には、手で書いた規則に、同じ王国の目標 1 と 2 の規則を、そのままと欄を偽にしたものの両方で加える。選び直しの候補にも入れる。予算と種はほかの目標と同じである。

6 組の目標 4 と 5 を全部探した。`python/` で次の命令で探す（目標 4 も `--goal 4` で同じ）。

```sh
cp src/dominion/evolved_rules.json found.json
python3 -I ../.orchestrate/tools/cores.py 2 uv run --locked python examples/evolve_rules.py search --goal 5 --processes 2 --out found.json --log search.log
cp found.json src/dominion/evolved_rules.json
uv run --locked python examples/evolve_rules.py report --goal 5
```

値は上の「結果」と同じく種 10001 の 2,000 局である。

| kingdom | goal | best hand-written | mean | evolved | difference, 95% interval | kingdom cards bought |
|---|---:|---|---:|---:|---|---|
| First Game | 4 (held 4) | `smithy` | 14.79 | 14.79 | +0.00 [-0.11, +0.11] | Smithy |
| Size Distortion | 4 (held 4) | `money` | 16.73 | 15.65 | -1.07 [-1.18, -0.96] | Sentry |
| Deck Top | 4 (held 4) | `money` | 16.73 | 14.30 | -2.42 [-2.53, -2.31] | Council Room |
| Sleight of Hand | 4 (held 4) | `smithy` | 14.79 | 14.47 | -0.32 [-0.44, -0.20] | Council Room, Smithy |
| Improvements | 4 (held 4) | `money` | 16.73 | 14.60 | -2.12 [-2.23, -2.01] | Market, Poacher, Remodel |
| Silver & Gold | 4 (held 4) | `money` | 16.73 | 14.40 | -2.32 [-2.43, -2.22] | Chapel, Laboratory |
| First Game | 5 (held 8) | `smithy-pure` | 23.64 | 23.64 | +0.00 [-0.13, +0.13] | Smithy |
| Size Distortion | 5 (held 8) | `money` | 25.89 | 24.09 | -1.80 [-1.94, -1.66] | Festival, Sentry |
| Deck Top | 5 (held 8) | `money` | 25.89 | 22.01 | -3.88 [-4.01, -3.75] | Council Room |
| Sleight of Hand | 5 (held 8) | `smithy-pure` | 23.64 | 21.97 | -1.67 [-1.79, -1.54] | Council Room |
| Improvements | 5 (held 8) | `money` | 25.89 | 23.79 | -2.10 [-2.22, -1.98] | Cellar, Market, Poacher |
| Silver & Gold | 5 (held 8) | `money` | 25.89 | 22.19 | -3.70 [-3.83, -3.58] | Chapel, Laboratory |

| kingdom | goal | rules (buy, top down) / play |
|---|---:|---|
| First Game | 4 (held 4) | `Province; Gold; Smithy [own Smithy<=0]; Smithy [own Smithy<=1, deck>=16]; Silver / play: Smithy` |
| Size Distortion | 4 (held 4) | `Province; Gold; Sentry [own Sentry<=3]; Silver / play: Sentry / keeps Provinces` |
| Deck Top | 4 (held 4) | `Province [deck>=14]; Gold [own Gold<=3]; Council Room [own Council Room<=2]; Gold; Silver / play: Council Room` |
| Sleight of Hand | 4 (held 4) | `Province [deck>=14]; Gold; Silver [deck>=24]; Council Room [own Smithy<=4, own Council Room<=5]; Smithy [own Smithy<=0]; Silver / play: Council Room, Smithy` |
| Improvements | 4 (held 4) | `Province [own Province<=5]; Remodel [own Remodel<=0]; Gold; Market; Poacher; Silver; Copper [own Copper<=6] / play: Poacher, Market, Remodel / keeps Provinces` |
| Silver & Gold | 4 (held 4) | `Province [own Province<=7]; Laboratory [deck>=10]; Gold; Laboratory; Chapel [own Chapel<=0]; Silver / play: Laboratory, Chapel / keeps Provinces` |
| First Game | 5 (held 8) | `Province [own Gold>=3]; Gold; Smithy [own Smithy<=0]; Smithy [own Smithy<=1, deck>=16]; Silver / play: Smithy` |
| Size Distortion | 5 (held 8) | `Province [deck>=12]; Gold; Sentry [own Sentry<=5]; Festival; Silver / play: Sentry, Festival / keeps Provinces` |
| Deck Top | 5 (held 8) | `Province [deck>=15, deck>=18]; Gold; Council Room [own Council Room<=2]; Silver / play: Council Room` |
| Sleight of Hand | 5 (held 8) | `Province [own Gold>=4]; Gold; Council Room [own Smithy<=2, own Council Room<=2]; Silver [own Estate>=3] / play: Council Room` |
| Improvements | 5 (held 8) | `Province [deck>=19]; Gold; Market [own Market<=5]; Poacher [own Poacher>=2]; Cellar [Province pile<=3]; Poacher; Silver [own Silver<=3] / play: Market, Poacher, Cellar` |
| Silver & Gold | 5 (held 8) | `Province; Gold; Laboratory; Chapel [own Chapel<=0]; Silver / play: Laboratory, Chapel / keeps Provinces` |

時間（ほかの仕事が動いている機械の予備の値。目標 4 は 2 課題を並べ、目標 5 は 1 課題 1 プロセスで 4 課題までを並べた）:

| kingdom | goal | search seconds | total seconds |
|---|---:|---:|---:|
| First Game | 4 (held 4) | 338 | 400 |
| Size Distortion | 4 (held 4) | 973 | 1116 |
| Deck Top | 4 (held 4) | 359 | 445 |
| Sleight of Hand | 4 (held 4) | 316 | 400 |
| Improvements | 4 (held 4) | 876 | 1029 |
| Silver & Gold | 4 (held 4) | 654 | 789 |
| First Game | 5 (held 8) | 287 | 340 |
| Size Distortion | 5 (held 8) | 733 | 862 |
| Deck Top | 5 (held 8) | 301 | 377 |
| Sleight of Hand | 5 (held 8) | 316 | 372 |
| Improvements | 5 (held 8) | 397 | 474 |
| Silver & Gold | 5 (held 8) | 531 | 605 |

## 探し方

- 個体: 買い方則の並び（`dominion.bots.Rule`。条件は `PileAtMost`、`OwnAtMost`、`OwnTotalAtLeast` と、`dominion.evolved.OwnAtLeast`）と、出す Action の順。どの並びも bot として正しい。
- 初めの世代は、手で書いた固定の規則の全部と無作為の個体で 40。次の世代は上位 10 を残し、3 個の中の勝者 2 つの交叉（確率 0.6、残りは 1 つ目のまま）に変異をかけた 30 を足す。変異は、規則の追加、削除、移動、札の差し替え、条件の追加、削除、しきい値の上下、出す順の変更である。
- 適合度: 種 1 の 200 局（世代の全部の個体が同じ局）の min(T, C) の平均を、`dominion.evaluate` で測る。
- 予算: どの課題も評価 1,000 回。
- 選び直し: 適合度の上位 10 と手で書いた規則の中から、種 2 の 2,000 局で一番を選ぶ。そこから、除いても種 2 のどの局の値も変わらない規則と出す札を除く。種 10001 は、選んだ後の表を出すのにだけ使う。
- 学習の種は 1 つにした。選んだ規則の種 2 の値から種 1 の値を引くと、18 課題で -0.15 から +0.39 だった。表の値は、探索にも選び直しにも使っていない種 10001 のものである。学習の種を増やした探索は試していない。

命令（`python/` で、`UV_PYTHON_DOWNLOADS=never` の下）:

```sh
uv run --locked python examples/evolve_rules.py search --processes 4 --out found.json --log search.log
uv run --locked python examples/evolve_rules.py report found.json
uv run --locked python examples/evolve_rules.py provinces
uv run --locked python examples/evolve_rules.py search --random --kingdom "First Game" --kingdom "Size Distortion" --goal 2 --out control.json
```

`search` は世代ごとの一番良い適合度を印字する。結果は `--seed` と予算で決まり、`--processes` と行の数には依らない。First Game の目標 2 をもう一度探すと同じ規則になった。

### 時間

1課題を 1 プロセスで 8 分から 43 分かかった。4 プロセスを `nice -n 15` で並べ、1 分の load average は 17 から 68 だった。`total` は選び直しを含む。

| kingdom | goal | search seconds | total seconds |
|---|---:|---:|---:|
| First Game | 1 | 450 | 506 |
| First Game | 2 | 475 | 559 |
| First Game | 3 | 938 | 1130 |
| Size Distortion | 1 | 720 | 907 |
| Size Distortion | 2 | 1356 | 1608 |
| Size Distortion | 3 | 459 | 542 |
| Deck Top | 1 | 827 | 917 |
| Deck Top | 2 | 2296 | 2558 |
| Deck Top | 3 | 597 | 670 |
| Sleight of Hand | 1 | 409 | 504 |
| Sleight of Hand | 2 | 457 | 525 |
| Sleight of Hand | 3 | 724 | 903 |
| Improvements | 1 | 650 | 760 |
| Improvements | 2 | 556 | 659 |
| Improvements | 3 | 778 | 902 |
| Silver & Gold | 1 | 458 | 583 |
| Silver & Gold | 2 | 618 | 722 |
| Silver & Gold | 3 | 532 | 633 |

## 探索は止まっていたか

評価の回数ごと（8、16、24、32 世代目）の、その時点で一番良い適合度（種 1 の 200 局）。

18 課題のうち 14 課題が、750 回を超えてからも良くなった。探索は止まっておらず、予算を増やせばさらに速い規則が出る見込みである（推定）。

| kingdom | goal | 280 | 520 | 760 | 1000 | last improvement at |
|---|---:|---:|---:|---:|---:|---:|
| First Game | 1 | 14.71 | 14.71 | 14.71 | 14.70 | 880 |
| First Game | 2 | 23.41 | 23.27 | 22.08 | 22.04 | 970 |
| First Game | 3 | 21.30 | 18.22 | 18.11 | 18.11 | 670 |
| Size Distortion | 1 | 16.91 | 16.88 | 15.28 | 15.21 | 970 |
| Size Distortion | 2 | 24.75 | 21.27 | 20.21 | 20.21 | 670 |
| Size Distortion | 3 | 17.45 | 17.25 | 16.93 | 16.20 | 1000 |
| Deck Top | 1 | 15.11 | 15.03 | 15.03 | 14.32 | 1000 |
| Deck Top | 2 | 21.38 | 21.27 | 21.27 | 20.82 | 1000 |
| Deck Top | 3 | 17.71 | 17.03 | 17.03 | 16.77 | 970 |
| Sleight of Hand | 1 | 14.80 | 14.72 | 14.29 | 14.23 | 850 |
| Sleight of Hand | 2 | 23.48 | 23.43 | 22.09 | 21.93 | 1000 |
| Sleight of Hand | 3 | 28.00 | 28.00 | 27.11 | 26.23 | 970 |
| Improvements | 1 | 15.90 | 14.06 | 13.79 | 13.70 | 1000 |
| Improvements | 2 | 24.54 | 24.23 | 23.61 | 23.51 | 850 |
| Improvements | 3 | 21.21 | 20.65 | 19.71 | 19.71 | 580 |
| Silver & Gold | 1 | 16.74 | 15.87 | 13.96 | 13.76 | 880 |
| Silver & Gold | 2 | 25.77 | 24.41 | 19.09 | 19.07 | 970 |
| Silver & Gold | 3 | 29.23 | 28.03 | 28.03 | 28.03 | 520 |

## 対照: 無作為の探索

同じ初めの世代と同じ回数の評価で、交叉と変異の代わりに毎回無作為の個体を作る（`--random`）。選び直しも同じである。

| 課題 | 進化、種 1 | 進化、種 2 | 無作為、種 1 | 無作為、種 2 |
|---|---:|---:|---:|---:|
| First Game、目標 2 | 22.04 | 22.42 | 23.48 | 23.62 |
| Size Distortion、目標 2 | 20.22 | 20.32 | 25.87 | 25.95 |

無作為の探索は、2 課題とも初めの世代にあった手で書いた規則（`smithy-pure` と `money`）を超えなかった。進化は超えた。

## 札の中の決定の固定の答え

`dominion.bots.FixedBot` は、札が尋ねる決定に行と合法手の印だけから答える。乱数を使わないので、結果は行の数に依らない（テスト `test_a_result_does_not_depend_on_the_number_of_rows` が 64 行と 256 行で確かめる）。下の「死に札」は Curse、Estate、Duchy、Province、Gardens である。どの目標も点を数えないので、山札にあるこれらは引きを遅らせるだけになる。

| 札 | 答え |
|---|---|
| Cellar | 死に札を全部捨てる |
| Chapel | 死に札を廃棄する（4 枚まで）。Silver と Gold が合わせて 3 コイン以上なら Copper も廃棄する |
| Sentry | 一番上が死に札か、上の条件を満たす Copper なら廃棄し、ほかは戻す。順は変えない |
| Moneylender | Copper があれば廃棄する |
| Mine | Silver を廃棄して Gold、なければ Copper を廃棄して Silver。どちらもなければ何もしない |
| Remodel | Province が残っていれば、手札の Province か Gold を廃棄して Province を得る。ほかは Duchy、Curse、Estate、Copper、一番安い札の順に廃棄し、買い方則で得る |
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
- 死に札の廃棄と、Province を廃棄して Province を得る Remodel は、点を数えない 1人用の目標に合わせた答えである。2人の対局の強さは測っていない。
- 速さは、ほかの仕事が動いている Apple M4 Max（16 コア、48 GiB）の予備の値である。
