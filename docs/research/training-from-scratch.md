# 何もないところからの学習: 属州 4 枚

[1段目の学習者](../design/stage1-learner.md) を、手本の規則なしの PPO だけで学ばせる。課題は目標 1（4 枚目の Province を得る）で、値は届いた自分のターン T と 100 の小さい方の平均である。王国は First Game と Silver & Gold（Chapel と Laboratory がある）である。

## 既定の網では、種によって Province を一度も買わない

`train_solitaire.py` の既定の設定では、First Game の種 1 は約 210 万決定で 500 局の 1 局も目標に届かない。原因は、合法になったことのないカードを買う確率が、学習の初めに 0 の近くまで下がることである。

- 方策のカードの logit は、文脈のベクトルとそのカードの埋め込みの内積である。埋め込みは入力と共有していて、Province は買えない局面でも Supply の欄として読まれる。埋め込みは入力の側の勾配で動く。
- 合法でない行動には方策の勾配が来ない。一方で、文脈のベクトルは他のカードの勾配で、埋め込みは価値の損失の勾配でも動く（種 1 の初めの約 30 万決定では、共有する層の勾配のノルムの 85 から 92% が価値の損失から来る）。Province の logit は、方策に直されないまま動く。
- 種 1 では、Province が買える局面が現れる前に、その確率が 1万分の 3 から 100万分の 8 まで下がる。買える局面が現れた後は一度も引かれないので、その行動の advantage が測られず、上がることもない。エントロピー加算の勾配も確率とともに 0 に近づくので、戻す力がほとんどない。

下の表は 10 万決定ごとの値である。`p_shadow` は、すべての Buy の決定で Province が合法だったとした時の平均の確率、`offered` は Province を買えた Buy の決定の数、`taken` はそのうち買った割合である。種 3 は届く種である。

| 決定（万） | 種 1 の p_shadow | offered | taken | 種 3 の p_shadow | offered | taken |
|---:|---:|---:|---:|---:|---:|---:|
| 12 | 2.7e-4 | 0 | | 4.3e-2 | 360 | 0.017 |
| 21 | 3.2e-5 | 0 | | 3.2e-2 | 1536 | 0.006 |
| 41 | 1.6e-6 | 2 | 0 | 4.1e-2 | 14757 | 0.012 |
| 61 | 1.4e-6 | 60 | 0 | 2.6e-1 | 11379 | 0.104 |
| 101 | 1.2e-8 | 836 | 0 | | | |

価値の頭の目盛り、critic の当てはまり、エントロピーの全体の値は、失敗の説明にならない。種 1 の critic の explained variance は約 40 万決定から 0.94 以上、方策のエントロピーは約 160 万決定まで 0.3 以上ある。

## 直し方

`--own-output` は、方策の頭のカードのベクトルを入力の埋め込みと別の表にし、初めを 0 にする。合法になったことのないカードの logit は 0 のまま動かない。同じ種 1 で `p_shadow` は、11 万決定と 22 万決定のどちらでも 0.19 である。

下は First Game の目標 1、約 210 万決定、種 10002 の 500 局である。各欄は「届いた局の数、値の平均」である。

| 設定 | 種 1 | 種 2 | 種 3 | 種 4 |
|---|---|---|---|---|
| 既定 | 0、100 | 500、15.39 | 500、15.21 | 500、15.30 |
| `--value-scale 100` | 0、100 | 500、42.14 | 500、16.34 | 500、15.89 |
| `--entropy 0.03` | 0、100 | 500、15.23 | 500、15.23 | 500、15.42 |
| 合法な行動への一様な引き 0.01 | 0、100 | 500、16.34 | 500、15.31 | 500、15.52 |
| `--own-output` | 500、16.34 | 500、16.34 | 500、16.34 | 500、16.34 |

4 つの種が全部届くのは `--own-output` だけである。合法な行動への一様な引き（合法手にわたる −log π の平均に 0.01 を掛けて損失に足す）は、合法になる前の logit に働かないので種 1 を救わない。この行の版はコミット b6e2ce7 の `--uniform-coef 0.01` で、今の版にはない。

`--own-output` には別の欠点がある。約 210 万決定で 4 つの種が全部同じ 16.34 で止まり、終わりの方策のエントロピーは 0.16 から 0.28 である。既定の設定で届いた種の 15.21 から 15.39 より遅い。買う札も違う。既定の設定で届いた 3 つの種は、お金に加えて Smithy を 1局に 0.7 から 1.9 枚買い、種 2 は Market も買う。`--own-output` の学習者は Smithy を買わない（下の命令の `buys_of.py`）。

## 基準の学習者

`--own-output` を、種 1 から 8、約 310 万決定で、両方の王国で回した。16 本の全部が、評価した 500 局の全部で目標に届いた。列は種 10002 の 500 局で、学習者は 8 本の平均、固定の規則は[進化させた規則](evolved-rules.md)の目標 1 である。`山札を見た割合` は、Action フェイズの後に手札か場にある自分の札の割合である。人間の列は、上位の人間のプレイヤー 1 人の First Game の 10 局である。

| | First Game 学習者 | 同 固定の規則 | 同 人間 | Silver & Gold 学習者 | 同 固定の規則 |
|---|---:|---:|---:|---:|---:|
| 4 枚目の Province のターン | 16.34 | 14.70 | 13.6（95% 12.3 から 14.9） | 15.76 | 13.64 |
| 1ターンの Action の枚数 | 0.07 | 0.35 | 1.7 から 5.2 | 0.43 | 1.49 |
| 廃棄した Estate と Copper（1局） | 0 | 0 | 3.8 | 0 | 9.63 |
| 山札を見た割合 | 0.31 | 0.38 | | 0.36 | 0.60 |

1局に買う枚数は次のとおりである（種 10002 の 100 局）。

- First Game: Silver 6.9、Gold 5.3、Province 4、Moat 0.33。8 つの種が同じ値である。
- Silver & Gold: Gold 4.6、Silver 4.0、Province 4、Laboratory 2.75。7 つの種が同じ値で、種 4 だけ Gold 4.54、Laboratory 2.69 と少し違う。

約 310 万決定では、最も確率の高い合法手を打つ限り、種が違っても違う打ち方は見つからない（確率どおりに打った場合と長く回した場合は[お金の打ち方より先を探す](exploration.md)）。First Game は 8 本の全部が同じお金の打ち方で 16.34 ターン、Silver & Gold は 7 本が 15.78、1 本が 15.68 ターンである。Silver & Gold の固定の規則は Estate と Copper を廃棄するが、学習者は Chapel を買わない。

## 分かっていないこと

- `--own-output` が早く 1 つの打ち方に固まる理由は測っていない。
- `--own-output` にエントロピー加算を一定に強めた組み合わせは測っていない。0.03 から 0.003 へ下げる組み合わせは、約 310 万決定の最も確率の高い手では基準と同じだった（[exploration.md](exploration.md)）。
- 既定の設定は Silver & Gold で回していない。
- 目標 5 と他の王国では測っていない。

## 命令

`python/` で、`UV_PYTHON_DOWNLOADS=never` の下で動かす。S は学習の種、K は王国（`"First Game"` か `"Silver & Gold"`）である。torch は 1 スレッドである。

```sh
T="uv run --locked --group learn python examples/train_solitaire.py --goal 1 --seed S --restart-every 10"
# 失敗の様子（種 1 と 3。--own-output を足すと直した版）
uv run --locked --group learn python examples/diagnose_training.py --goal 1 --seed S --decisions 1000000 --restart-every 10 --out runs/why-S
# 直し方の表（S は 1 から 4。既定以外の行は --value-scale 100、--entropy 0.03、--own-output のどれかを足す）
$T --decisions 2000000 --eval-every 500000 --eval-games 500 --minutes 60 --out runs/rep-S
# 基準の学習者（S は 1 から 8）
$T --kingdom K --own-output --decisions 3000000 --eval-every 1000000 --eval-games 500 --minutes 90 --out runs/base-S
# 表
uv run --locked --group learn python examples/compare_arms.py --kingdom K --goal 1 --seed 10002 --games 500 --arm own=runs/base-1,...,runs/base-8
uv run --locked --group learn python examples/buys_of.py --kingdom K --goal 1 runs/base-1 ... runs/base-8
```
