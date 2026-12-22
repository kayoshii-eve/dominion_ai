# コンボ作りを促す信号は学習者を早くするか

[1段目の学習者](../design/stage1-learner.md) の PPO は、本来の目標だけでは手で書いた規則に届かないことがある（[solitaire-training.md](solitaire-training.md)）。同じ決定の数で、どの追加の信号が本来の目標への到達を早くするかを測る。本来の目標は「Province を同時に 8 枚持つ」（`--goal 5`）で、小さいターン数ほどよい。追加の信号は学習にだけ入り、評価はターン数だけで比べる。

この文書の表と値は、コミット fcb1f57 の版で回した走りのものである。その版は、8 枚持つ目標の番号が 2 で、比べた進化させた規則はコミット b9522e2 の `evolved_rules.json` のもので、特徴は残りの Action やコインを読まない。今の版は番号、規則、特徴が違うので、下の命令を今の版で回した値は変わりうる（測っていない）。

結果は、約 220 万決定ではどの追加の信号も本来の目標を確かには早くしなかった。腕の差より学習の種の差がはるかに大きい。種 2 はどの腕も両方の王国で、学習の終わりの評価の 500 局が 1 局も目標に届かず、種 3 は A、B1、D がそろって速かった。買った枚数を数えた 4 つの届かない走りは、Province をまったく買わないか、1局に 0.31 枚しか買わない。D は First Game では、事前の学習が 4 つの種のうち 3 つで 16 コインに 1 局も届かなかったので、そこでの D はほとんど試せていない。

## 腕

どの腕も、`train_solitaire.py` の既定の加算（持っている Province 1枚で 2 ターン、Silver と Gold のコイン 1 で 0.25 ターン。最適な方策を変えない形）と `value_scale` 10 で、PPO を約 2,200,000 決定回す。

| 腕 | 追加の信号 |
|---|---|
| A | なし |
| B1、B3 | 使った Action の札 1枚につき 0.1、0.3 ターン。重みは直線で下がり 1,300,000 決定で 0（`--action-bonus`、`--action-bonus-decisions`） |
| C、C25 | 「平均のターンのコイン」を φ に足す。重みは 1.0 と 0.25 ターン（`--money-potential`） |
| D | 先に「1ターンに使えるコインが 16」を約 700,000 決定学び（`--goal 6`、Province の加算なし）、その重みから本来の目標を約 1,500,000 決定学ぶ（`--init-from`） |

C の φ は、持っている札の枚数だけから計算する。カードが引く枚数の合計を d、山札全体を N 枚とすると、1ターンに山札の 5 / (N − d) を見る。コインの合計にこれを掛ける。Action を使う札は、そのターンに使える Action がある分だけ数える（`dominion.solitaire_env.average_turn_coins`）。終わりの φ は 0 で、γ = 1 なので、局の加算の和は −φ(最初) である。どの局も最初は 3.5 コインで同じである。C の φ は札を廃棄する効果をすでに数えている。山札の枚数が式に入るためである。

`dominion.solitaire_env.TurnMeter` がターンごとの量を行から数える。使った Action の札、使えるコイン、Action フェイズの後の手札と場の札の数、同じ時の山札の残りである。行には引いた札の数そのものはないので、手札と場の札の数で代える。Copper と Estate を廃棄した枚数（1局あたり、`junk_trashed`）と、自分の札のうち Action フェイズの後に手札か場にある割合（`deck_seen`。それより前に捨てた札は入らない）も数え、`compare_arms.py` が 1ターンの Action の枚数と並べて出す。この 2 つは下の表を出した後に足したので、表にない。

## 王国の選び

First Game はお金の規則が強い王国である。もう一つは Deck Top で、Village、Council Room、Laboratory のように Action と札を与える Action がある。固定の規則で、Action を重ねる打ち方が得になることを確かめた。

```sh
uv run --locked python -c 'from dominion import evolved; from dominion.evaluate import evaluate; from dominion.policies import BigMoney; from dominion.solitaire import SETS; [print(n, round(evaluate(p, SETS["Deck Top"], 5, 10002, 500).summary().mean, 2)) for n, p in (("money", BigMoney(10002)), ("village-council", evolved.bot_of("Deck Top", 4)), ("sentry-laboratory", evolved.bot_of("Deck Top", 5)))]'
```

この命令を fcb1f57 で（番号を 5 から 2、4 から 1 にして）回すと、種 10002 の 500 局で、お金だけは 25.86 ターン、Village と Council Room の規則は 22.91、Sentry と Laboratory の規則は 23.35 だった。

## 命令

`python/` で、`UV_PYTHON_DOWNLOADS=never` の下で動かす。王国は `"First Game"` か `"Deck Top"`、種 S は 1 から 4 である。どの走りも torch は 1 スレッドで、約 10 分までである（一番長い走りは 618 秒）。開発機（M4 Max、16 コア）は他の仕事で混んでいて、時間は測っていない。

```sh
T="uv run --locked --group learn python examples/train_solitaire.py --kingdom KINGDOM --seed S --restart-every 10 --eval-games 500 --minutes 9.7"
# A
$T --goal 5 --decisions 2200000 --eval-every 750000 --out runs/A
# B1、B3（0.3 は --action-bonus 0.3）
$T --goal 5 --decisions 2200000 --eval-every 750000 --action-bonus 0.1 --action-bonus-decisions 1300000 --out runs/B1
# C、C25（0.25 は --money-potential 0.25）
$T --goal 5 --decisions 2200000 --eval-every 750000 --money-potential 1.0 --out runs/C
# D
$T --goal 6 --decisions 700000 --eval-every 750000 --province-bonus 0 --out runs/D-pre
$T --goal 5 --decisions 1500000 --eval-every 500000 --init-from runs/D-pre/checkpoint.pt --out runs/D
# 価値の頭の目盛りの確かめ（種 2 の A に足す）
$T --goal 5 --decisions 2200000 --eval-every 750000 --value-scale 100 --out runs/A100
# 比較。腕ごとに学習の種の走りを並べる
uv run --locked --group learn python examples/compare_arms.py --kingdom KINGDOM --seed 10006 --games 2000 --arm A=runs/A-s1,runs/A-s2 --arm B1=...
```

走りの記録の目標の番号は回した時のもので、D の種 1 と 2 の事前の学習は番号 4 で回した（課題の中身は `--goal 6` と同じである）。

## 結果

設定を選ぶのに使ったのは種 10002 で、表は、それまで使っていない種 10006 の 2,000 局である。`turns by run` は学習の種ごとの min(T, C)（C は 100）の平均で、`turns` はその平均である。差は腕 A との局ごとの対の差で、95% 区間は対局の揺れだけを持つ。学習の種の揺れは持たない。ほかの列は、到達までのターンの平均である（`chained` は Action を 2枚以上使ったターンの割合、`rich` は 16 コイン以上のターンの割合、`whole_deck` は山札を引き切ったことのある局の割合）。
これらは、届かない走りの局も含めて、走りごとの値を平均したものである。`evolved rule` は学習をしない、進化させた規則（[evolved-rules.md](evolved-rules.md)）である。

腕の平均は、種 2 の 100.00 が大きく占める。届いた走りを見ると、Deck Top の種 3 は A と B1 が 22.73、D が 22.76 で、規則の 23.38 より速い。First Game の種 3 は A が 24.26、B1 が 24.61、D が 24.51 で、規則の 23.39 に届かない。

平均の差で腕 A より良い値が出たのは、First Game の B3（−0.41）と D（−0.08）だけである。B3 の差は種 1（31.47 と A の 32.75）から来ていて、種 3 は 24.31 と 24.26 で差がない。学習の種が 3 つでは、これを信号の効果とは言えない。Deck Top では B1（+0.87）と C25（+2.95）が A より悪く、B3 と D は A とほぼ同じである。

### First Game

| arm | decisions | turns by run | turns | minus first arm [95%] | actions | coins | cards | deck_left | chained | rich | whole_deck |
|---|---|---|---|---|---|---|---|---|---|---|---|
| A | 2.30e6, 2.36e6, 2.38e6 | 32.75, 100.00, 24.26 | 52.34 | +0.00 [+0.00, +0.00] | 0.437 | 5.453 | 5.410 | 14.089 | 0.045 | 0.000 | 0.000 |
| B1 | 2.32e6, 2.28e6, 2.20e6 | 33.01, 100.00, 24.61 | 52.54 | +0.20 [+0.15, +0.26] | 0.990 | 5.399 | 5.685 | 14.331 | 0.224 | 0.000 | 0.000 |
| B3 | 2.33e6, 2.46e6, 2.21e6 | 31.47, 100.00, 24.31 | 51.92 | -0.41 [-0.47, -0.35] | 2.519 | 5.068 | 7.120 | 12.126 | 0.277 | 0.000 | 0.000 |
| C25 | 2.21e6, 2.40e6, 2.35e6 | 32.30, 100.00, 25.57 | 52.62 | +0.29 [+0.22, +0.35] | 0.835 | 5.230 | 5.567 | 10.920 | 0.177 | 0.000 | 0.000 |
| D | 1.61e6, 1.65e6, 1.58e6 | 32.27, 100.00, 24.51 | 52.26 | -0.08 [-0.13, -0.02] | 0.471 | 5.050 | 5.233 | 13.512 | 0.035 | 0.000 | 0.000 |
| evolved rule | - | 23.39 | 23.39 | -28.95 [-29.05, -28.85] | 0.628 | 6.872 | 6.397 | 8.664 | 0.104 | 0.002 | 0.000 |

### Deck Top

| arm | decisions | turns by run | turns | minus first arm [95%] | actions | coins | cards | deck_left | chained | rich | whole_deck |
|---|---|---|---|---|---|---|---|---|---|---|---|
| A | 2.27e6, 2.39e6, 2.36e6 | 23.66, 100.00, 22.73 | 48.80 | +0.00 [+0.00, +0.00] | 0.680 | 6.806 | 6.107 | 14.641 | 0.121 | 0.003 | 0.000 |
| B1 | 2.28e6, 2.34e6, 2.42e6 | 26.27, 100.00, 22.73 | 49.67 | +0.87 [+0.81, +0.93] | 1.200 | 6.797 | 6.646 | 7.639 | 0.193 | 0.002 | 0.325 |
| B3 | 2.28e6, 2.47e6, 2.35e6 | 23.70, 100.00, 22.76 | 48.82 | +0.02 [+0.00, +0.04] | 1.969 | 6.409 | 7.724 | 11.039 | 0.226 | 0.008 | 0.001 |
| C25 | 2.23e6, 2.24e6, 2.20e6 | 32.50, 100.00, 22.76 | 51.75 | +2.95 [+2.89, +3.02] | 0.515 | 7.598 | 7.028 | 16.365 | 0.003 | 0.036 | 0.000 |
| D | 1.68e6, 1.56e6, 1.52e6 | 23.66, 100.00, 22.76 | 48.81 | +0.01 [-0.01, +0.03] | 0.874 | 7.566 | 6.785 | 13.936 | 0.158 | 0.032 | 0.003 |
| evolved rule | - | 23.38 | 23.38 | -25.41 [-25.52, -25.31] | 0.694 | 6.579 | 6.119 | 7.500 | 0.166 | 0.001 | 0.011 |

## 学習の種で起きること

次の表は、各走りの学習の終わりの評価（種 10002、500 局）の min(T, C) の平均である。100.00 は 500 局のどれも届かなかったことを表す。C と A100 はこの表だけにある。上の 2 つの表の D の決定の数は、事前の学習の後の分だけである。事前の学習は 0.71e6 から 0.93e6 決定で止まったので、D の合計は 2.34e6 から 2.61e6 になり、A の 2.27e6 から 2.39e6 より多い。

**First Game**

| 腕 | 種 1 | 種 2 | 種 3 | 種 4 |
|---|---:|---:|---:|---:|
| A | 32.79 | 100.00 | 24.40 | 32.30 |
| B1 | 33.06 | 100.00 | 24.57 | - |
| B3 | 31.60 | 100.00 | 24.46 | - |
| C | 31.03 | 100.00 | - | - |
| C25 | 32.29 | 100.00 | 25.93 | - |
| D | 32.24 | 100.00 | 24.62 | 32.29 |
| A100 | - | 50.55 | - | - |

**Deck Top**

| 腕 | 種 1 | 種 2 | 種 3 | 種 4 |
|---|---:|---:|---:|---:|
| A | 23.59 | 100.00 | 22.85 | 26.60 |
| B1 | 26.41 | 100.00 | 22.85 | - |
| B3 | 23.64 | 100.00 | 22.89 | - |
| C | 100.00 | 100.00 | - | - |
| C25 | 32.51 | 100.00 | 22.87 | - |
| D | 23.65 | 100.00 | 22.89 | 25.91 |
| A100 | - | 26.11 | - | - |

- D の事前の学習が 16 コインに届いた局（種 10002、500 局）は、種 1 から 4 の順に First Game で 0、0、500、0、Deck Top で 28、500、500、253 だった。
- 最初から学ばせる走りが学習の種によって失敗する間は、C について何も結論できない。
- 種 2 は、A から D のどの腕でも届かなかった。D の Deck Top では、事前の学習が 500 局すべてで 16 コインに届いた後でも、本来の目標に移ると届かなかった。
- 種 2 の A だけを `--value-scale 100` で回すと、Deck Top は 26.11、First Game は 50.55 になった（どちらも 500 局すべてが届いた。First Game は約 236 万決定の最後の評価で初めて届いた）。
- ここから、`value_scale` 10 では価値の頭が加算の φ を早く覚え、まだ一度も Province に届かないうちに加算の手がかりが打ち消されるためと読む（推定）。価値の頭が正しければ、方策を変えない形の加算は優位に何も残さない。

## 学習者の打ち方

種 10002 の 100 局で、学習の終わりの方策が 1局に買った枚数である。

```sh
uv run --locked --group learn python examples/buys_of.py --kingdom "Deck Top" runs/A-s1 runs/A-s2 ...
```

| 走り | 1局に買った枚数 |
|---|---|
| Deck Top、A、種 1 | Province 8.0、Silver 6.88、Gold 6.54、Copper 5.85、Council Room 3.21 |
| Deck Top、D、種 3 | Province 8.0、Gold 6.27、Silver 6.04、Council Room 3.73 |
| Deck Top、A、種 2（届かない） | Gold 29.76、Harbinger 10、Laboratory 8.71、Bureaucrat 5.59、Copper 1.9、Village 0.68 |
| Deck Top、B3、種 2（届かない） | Harbinger 10、Laboratory 10、Village 9.22、Bureaucrat 7.59、Copper 1.62 |
| Deck Top、C、種 1（届かない） | Gold 30、Silver 11.39、Copper 11.32、Council Room 10、Laboratory 10、Province 0.31 |
| First Game、D、種 3 | Province 8.0、Gold 7.3、Silver 7.14、Smithy 1.62、Moat 0.5 |
| First Game、A、種 1 | Silver 23.83、Province 8.0、Copper 0.55、Workshop 0.23 |
| First Game、A、種 2（届かない） | Copper 23.13、Workshop 9.98、Market 9.41、Merchant 3.6、Curse 2.73 |

- 最短の道の代わりにすることは 2 つあった。Province を一度も買わずに他の札を買い続ける（種 2）か、Gold を買わず Silver だけで Province を買う（First Game の A の種 1）。
- 速い学習者は、お金の札と引く札を 1 種類（Council Room か Smithy）買う打ち方で、Action を重ねるコンボは作らない。1ターンに使う Action は約 0.3 枚で、2 枚以上使うターンはほぼない。
- 使った Action の加算（B3）は、届かない走りでは Action を 1ターンに 5 から 7 枚使う山札を作ったが、Province は買わなかった。Action そのもののために打つ危険が実際に起きた。

## 長く回す命令

次の問いは、価値の頭の目盛りと追加の信号を分けることである。下の命令は、種 1 から 8 の A と D を `--value-scale 100` で 1,000 万決定まで回す。1本が 10 分を超えるので、統括が回す。

```sh
for K in "First Game" "Deck Top"; do for S in 1 2 3 4 5 6 7 8; do
  uv run --locked --group learn python examples/train_solitaire.py --kingdom "$K" --seed $S --goal 5 --value-scale 100 --decisions 10000000 --minutes 120 --eval-games 500 --out "runs/long/$K-A-s$S"
  uv run --locked --group learn python examples/train_solitaire.py --kingdom "$K" --seed $S --goal 6 --province-bonus 0 --value-scale 100 --decisions 3000000 --minutes 60 --eval-games 500 --out "runs/long/$K-D-pre-s$S"
  uv run --locked --group learn python examples/train_solitaire.py --kingdom "$K" --seed $S --goal 5 --value-scale 100 --decisions 7000000 --minutes 90 --eval-games 500 --init-from "runs/long/$K-D-pre-s$S/checkpoint.pt" --out "runs/long/$K-D-s$S"
done; done
```

## 測っていないこと

- 学習の種は 1 から 4 までで、腕の間の差を種の揺れから分けるには足りない。種 4 は A と D だけ、C は種 1 と 2 だけを回した。
- 220 万決定より長い学習。どの曲線が収束したかは確かめていない。
- D の事前の学習の「山札を引き切る」（`--goal 7`）。課題は入っているが、回していない。
- B の重みが 0 になる点と、D の事前の学習の長さ。それぞれ 1 通りだけである。
- `value_scale` 100 で腕 B、C、D を比べること。
- 表の走りの特徴はターンのコインや使った枚数を読まない（今の特徴は読む）。16 コインの課題への影響は測っていない。
