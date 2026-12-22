# 1人用の固定の規則の基準

[1人用の形](../design/one-player-form.md) の課題の組（6組 × 3目標）で、手で書いた固定の規則が何ターンかかるかを測った。学習者と、進化させる規則（[1段目の学習者](../design/stage1-learner.md) の候補 (d)）は、この表の一番強い規則と比べる。

## 測り方

`dominion.evaluate`（`python/src/dominion/evaluate.py`、NumPy だけ）で測る。王国と種ごとに、番号 0 から 1,999 の 2,000 局を遊ぶ。先に終わった 2,000 局を数えると短い対局に偏るので、番号で決める。局の値は min(T, C) で、T は目標に届いた自分のターン、C は 100 である。ターン C までに届かなかった局は、上限で切れた局も、目標なしで決まりにより終わった局も、C と数えて「届かなかった」とする。目標 1 は 4 枚目の Province、目標 2 は 8 枚目の Province、目標 3 は空の山が3つになった終わりである。

命令（`python/` で、`UV_PYTHON_DOWNLOADS=never` の下）:

```sh
uv run --locked python bench/solitaire_table.py
```

表（標準出力）は `--rows`（同時に遊ぶ局の数）に依らない。`--rows 64`（既定）と `--rows 257` の出力は一致した。時間と load は標準エラーに出る。

種 1 は学習の種、種 10001 は評価の種である。規則は種 10001 の結果を見て選んでいない。一番強い規則と二番目の順位は種 1 で決め、差は種 10001 で出す。差は一番目の平均から二番目の平均を引いた値（負なら一番目が速い）で、2つの独立な標本の正規近似の 95% 区間である。両方の種のどの局でも値が同じになった規則は `=` でまとめて1つと数える。

## 規則

| 名前 | 買う順（上から、買えるもの） | 出す Action |
|---|---|---|
| `money` | Province、Gold、Silver | なし |
| `money-greening` | `money` に、Province の山が 4 枚以下で Duchy、2 枚以下で Estate を足す | なし |
| `smithy` | `money-greening` に Smithy を足す（1 枚目はいつでも、2 枚目は山札 16 枚から） | Smithy |
| `smithy-plain` | `smithy` から Duchy と Estate を除く | Smithy |
| `smithy-pure` | Province は Gold を 3 枚持ってから、Gold、Smithy（`smithy` と同じ条件）、Silver | Smithy |
| `militia`、`militia-plain` | `smithy`、`smithy-plain` の Smithy を Militia に替える | Militia |
| `militia-every`、`witch-every` | Province、Gold、その札、Silver（Gold が買えない度にその札を買う） | その札 |
| `piles` | Estate、一番安い王国の札（コスト 2、次に 3）、Curse | なし |

王国の札を買う規則は、その札がある組だけで走らせる。`money`、`money-greening`、`smithy`、`militia` は `dominion.policies` と `dominion.bots` の規則、`smithy-plain`、`militia-plain`、`smithy-pure` は [learner_budget.py](../../python/bench/learner_budget.py)、`militia-every`、`witch-every`、`piles` は [examples/solitaire.py](../../python/examples/solitaire.py) の `militia`、`witch`、`piles` である。

## 一番強い固定の規則

`reached` と `mean min(T, C)` は種 10001 の 2,000 局の値である。

| kingdom | goal | strongest | reached | mean min(T, C) | second | mean min(T, C) | difference, 95% interval |
|---|---:|---|---:|---:|---|---:|---|
| First Game | 1 | `smithy` = `smithy-plain` | 2000 | 14.79 | `smithy-pure` | 15.10 | -0.31 [-0.42, -0.20] |
| First Game | 2 | `smithy-pure` | 2000 | 23.64 | `smithy-plain` | 23.97 | -0.33 [-0.46, -0.20] |
| First Game | 3 | `piles` | 2000 | 34.86 | `smithy` | 87.48 | -52.62 [-53.65, -51.60] |
| Size Distortion | 1 | `money` = `money-greening` | 2000 | 16.73 | `witch-every` | 17.26 | -0.53 [-0.68, -0.39] |
| Size Distortion | 2 | `money` | 2000 | 25.89 | `witch-every` | 26.78 | -0.89 [-1.06, -0.71] |
| Size Distortion | 3 | `piles` | 2000 | 34.79 | `money-greening` | 90.66 | -55.87 [-56.80, -54.94] |
| Deck Top | 1 | `money` = `money-greening` | 2000 | 16.73 | `piles` | 100.00 | -83.28 [-83.35, -83.20] |
| Deck Top | 2 | `money` | 2000 | 25.89 | `money-greening` | 31.83 | -5.94 [-6.33, -5.55] |
| Deck Top | 3 | `money-greening` | 354 | 90.66 | `piles` | 99.69 | -9.03 [-9.93, -8.14] |
| Sleight of Hand | 1 | `smithy` = `smithy-plain` | 2000 | 14.79 | `smithy-pure` | 15.10 | -0.31 [-0.42, -0.20] |
| Sleight of Hand | 2 | `smithy-pure` | 2000 | 23.64 | `smithy-plain` | 23.97 | -0.33 [-0.46, -0.20] |
| Sleight of Hand | 3 | `piles` | 2000 | 34.79 | `smithy` | 87.48 | -52.69 [-53.72, -51.66] |
| Improvements | 1 | `money` = `money-greening` | 2000 | 16.73 | `witch-every` | 17.26 | -0.53 [-0.68, -0.39] |
| Improvements | 2 | `money` | 2000 | 25.89 | `witch-every` | 26.78 | -0.89 [-1.06, -0.71] |
| Improvements | 3 | `piles` | 2000 | 34.86 | `money-greening` | 90.66 | -55.80 [-56.73, -54.87] |
| Silver & Gold | 1 | `money` = `money-greening` | 2000 | 16.73 | `piles` | 100.00 | -83.28 [-83.35, -83.20] |
| Silver & Gold | 2 | `money` | 2000 | 25.89 | `money-greening` | 31.83 | -5.94 [-6.33, -5.55] |
| Silver & Gold | 3 | `piles` | 2000 | 34.79 | `money-greening` | 90.66 | -55.87 [-56.80, -54.94] |

読み方:

- どの目標でも、種 1 で決めた一番目は種 10001 でも二番目より速く、区間は 0 を含まない。
- 目標 2 を狙って選んだ規則は `smithy-pure` だけで、Smithy のある First Game と Sleight of Hand で一番強い（23.64）。
- 目標 1 を狙った規則はない。一番強いのは目標 2 や勝負のために書いた規則で、`smithy-pure` は Gold を 3 枚待つ分、`smithy` より遅い。目標 1 の値は基準として弱い。
- 目標 3 を狙う規則は `piles` だけで、Action を出さず Estate から順に買う素朴なものである。Deck Top はコスト 2 の王国の札がなく、`piles` は 2,000 局のうち 61 局しか届かない。この組の一番目は `money-greening` で、届くのは 354 局、平均は上限に近い 90.66 である。Deck Top の目標 3 の基準は無いに等しく、これを超えても学習者の強さは分からない。
- Deck Top と Silver & Gold には、王国の札を買う規則が `piles` しかなく、目標 1 と 2 の基準は BigMoney である。Size Distortion と Improvements も、目標 1 と 2 では `money` が `witch-every` より速い。この4組の基準は王国の札を使わないので弱い。
- どの組のどの目標にも、Chapel、Throne Room、村と引く札の連鎖などを使う規則はない。固定の規則の一番は、その王国で出せる最良の値ではない。

## 速さ

Apple M4 Max（16 コア、48 GiB）の値で、計測中の 1 分の load average は 59 から 91 だった（ほかの仕事が動いていた）。混んだ機械の予備の値である。`VecEnv` と方策は 1 スレッドで動く。

| 測った仕事 | 時間 | 速さ |
|---|---|---|
| 表の全部（64 回の評価、各 2,000 局） | 150.2 秒 | 0.43 回/秒、852 局/秒 |
| `smithy`、First Game、2,000 局、64 行（5 回の中央値） | 2.38 秒（2.33 から 2.52） | 0.42 回/秒 |
| `smithy`、First Game、200 局、64 行（5 回の中央値） | 0.32 秒（0.31 から 0.34） | 3.1 回/秒 |

- 2,000 局では 64、128、256 行の中央値が 2.31 から 2.38 秒で差はなく、32 行は 2.84 秒、512 行は 3.09 秒だった。
- 限りは 1 スレッドである（CPU 時間は壁時計とほぼ同じ）。`smithy` の 2,000 局 × 5 回の内訳は、方策 36%、`VecEnv.step` 51%（うちエンジン 18%）、`Driver` と `evaluate` の Python 13% だった。

## この道具が持つ限り

- 結果が行の数に依らないのは、方策の答えが行だけで決まる場合である。`dominion.bots.RuleBot` は、カードが尋ねる決定に自分の乱数の列から一様に答える。表の規則はその決定に当たらないが、Cellar や Chapel を出す規則を進化させるなら、行だけで決まる答えが要る。
- 目標 3 の終わりの読みは [1人用の形](../design/one-player-form.md) の「候補 (a) を測った結果」の限りを持つ。最後の答えが買い以外で Supply を変える対局では `AssertionError` で止まる。一様に選ぶ学習者の 2,400 局（6組 × 2 種 × 200 局）では止まらなかった。

## 全部の表

`reached (1)` と `mean min(T, C) (1)` は種 1、ほかの列は種 10001 の値である。`mean of reached`、`median`、`10th to 90th` は届いた局だけのもの、`standard error` は min(T, C) の平均の標準誤差である。

### First Game, goal 1

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `money-greening` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `smithy` | 2000 | 14.81 | 2000 | 14.79 | 15 | 13 to 17 | 14.79 | 0.04 |
| `smithy-plain` | 2000 | 14.81 | 2000 | 14.79 | 15 | 13 to 17 | 14.79 | 0.04 |
| `smithy-pure` | 2000 | 15.15 | 2000 | 15.10 | 15 | 13 to 17 | 15.10 | 0.04 |
| `militia` | 2000 | 17.01 | 2000 | 17.01 | 17 | 15 to 20 | 17.01 | 0.04 |
| `militia-plain` | 2000 | 17.01 | 2000 | 17.01 | 17 | 15 to 20 | 17.01 | 0.04 |
| `militia-every` | 2000 | 21.90 | 2000 | 21.83 | 21 | 16 to 29 | 21.83 | 0.11 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### First Game, goal 2

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 25.97 | 2000 | 25.89 | 26 | 23 to 29 | 25.89 | 0.05 |
| `money-greening` | 2000 | 31.85 | 2000 | 31.83 | 29 | 24 to 45 | 31.83 | 0.19 |
| `smithy` | 2000 | 31.78 | 2000 | 31.90 | 28 | 22 to 48 | 31.90 | 0.23 |
| `smithy-plain` | 2000 | 23.85 | 2000 | 23.97 | 24 | 21 to 27 | 23.97 | 0.05 |
| `smithy-pure` | 2000 | 23.54 | 2000 | 23.64 | 24 | 21 to 26 | 23.64 | 0.05 |
| `militia` | 2000 | 32.27 | 2000 | 32.09 | 29 | 24 to 46 | 32.09 | 0.20 |
| `militia-plain` | 2000 | 26.21 | 2000 | 26.11 | 26 | 23 to 29 | 26.11 | 0.05 |
| `militia-every` | 2000 | 32.20 | 2000 | 32.09 | 32 | 26 to 39 | 32.09 | 0.11 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### First Game, goal 3

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `money-greening` | 363 | 90.42 | 354 | 47.22 | 46 | 39 to 57 | 90.66 | 0.46 |
| `smithy` | 475 | 87.60 | 474 | 47.18 | 47 | 38 to 56 | 87.48 | 0.51 |
| `smithy-plain` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `smithy-pure` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `militia` | 361 | 90.71 | 363 | 47.77 | 47 | 40 to 57 | 90.52 | 0.45 |
| `militia-plain` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `militia-every` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `piles` | 2000 | 34.85 | 2000 | 34.86 | 34 | 28 to 43 | 34.86 | 0.13 |

### Size Distortion, goal 1

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `money-greening` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `witch-every` | 2000 | 17.10 | 2000 | 17.26 | 17 | 14 to 21 | 17.26 | 0.06 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Size Distortion, goal 2

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 25.97 | 2000 | 25.89 | 26 | 23 to 29 | 25.89 | 0.05 |
| `money-greening` | 2000 | 31.85 | 2000 | 31.83 | 29 | 24 to 45 | 31.83 | 0.19 |
| `witch-every` | 2000 | 26.54 | 2000 | 26.78 | 26 | 23 to 31 | 26.78 | 0.07 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Size Distortion, goal 3

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `money-greening` | 363 | 90.42 | 354 | 47.22 | 46 | 39 to 57 | 90.66 | 0.46 |
| `witch-every` | 51 | 98.36 | 61 | 35.75 | 36 | 32 to 40 | 98.04 | 0.25 |
| `piles` | 2000 | 34.80 | 2000 | 34.79 | 34 | 28 to 43 | 34.79 | 0.13 |

### Deck Top, goal 1

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `money-greening` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Deck Top, goal 2

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 25.97 | 2000 | 25.89 | 26 | 23 to 29 | 25.89 | 0.05 |
| `money-greening` | 2000 | 31.85 | 2000 | 31.83 | 29 | 24 to 45 | 31.83 | 0.19 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Deck Top, goal 3

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `money-greening` | 363 | 90.42 | 354 | 47.22 | 46 | 39 to 57 | 90.66 | 0.46 |
| `piles` | 65 | 99.70 | 61 | 89.90 | 93 | 74 to 100 | 99.69 | 0.06 |

### Sleight of Hand, goal 1

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `money-greening` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `smithy` | 2000 | 14.81 | 2000 | 14.79 | 15 | 13 to 17 | 14.79 | 0.04 |
| `smithy-plain` | 2000 | 14.81 | 2000 | 14.79 | 15 | 13 to 17 | 14.79 | 0.04 |
| `smithy-pure` | 2000 | 15.15 | 2000 | 15.10 | 15 | 13 to 17 | 15.10 | 0.04 |
| `militia` | 2000 | 17.01 | 2000 | 17.01 | 17 | 15 to 20 | 17.01 | 0.04 |
| `militia-plain` | 2000 | 17.01 | 2000 | 17.01 | 17 | 15 to 20 | 17.01 | 0.04 |
| `militia-every` | 2000 | 21.90 | 2000 | 21.83 | 21 | 16 to 29 | 21.83 | 0.11 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Sleight of Hand, goal 2

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 25.97 | 2000 | 25.89 | 26 | 23 to 29 | 25.89 | 0.05 |
| `money-greening` | 2000 | 31.85 | 2000 | 31.83 | 29 | 24 to 45 | 31.83 | 0.19 |
| `smithy` | 2000 | 31.78 | 2000 | 31.90 | 28 | 22 to 48 | 31.90 | 0.23 |
| `smithy-plain` | 2000 | 23.85 | 2000 | 23.97 | 24 | 21 to 27 | 23.97 | 0.05 |
| `smithy-pure` | 2000 | 23.54 | 2000 | 23.64 | 24 | 21 to 26 | 23.64 | 0.05 |
| `militia` | 2000 | 32.27 | 2000 | 32.09 | 29 | 24 to 46 | 32.09 | 0.20 |
| `militia-plain` | 2000 | 26.21 | 2000 | 26.11 | 26 | 23 to 29 | 26.11 | 0.05 |
| `militia-every` | 2000 | 32.20 | 2000 | 32.09 | 32 | 26 to 39 | 32.09 | 0.11 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Sleight of Hand, goal 3

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `money-greening` | 363 | 90.42 | 354 | 47.22 | 46 | 39 to 57 | 90.66 | 0.46 |
| `smithy` | 475 | 87.60 | 474 | 47.18 | 47 | 38 to 56 | 87.48 | 0.51 |
| `smithy-plain` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `smithy-pure` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `militia` | 361 | 90.71 | 363 | 47.77 | 47 | 40 to 57 | 90.52 | 0.45 |
| `militia-plain` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `militia-every` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `piles` | 2000 | 34.80 | 2000 | 34.79 | 34 | 28 to 43 | 34.79 | 0.13 |

### Improvements, goal 1

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `money-greening` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `witch-every` | 2000 | 17.10 | 2000 | 17.26 | 17 | 14 to 21 | 17.26 | 0.06 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Improvements, goal 2

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 25.97 | 2000 | 25.89 | 26 | 23 to 29 | 25.89 | 0.05 |
| `money-greening` | 2000 | 31.85 | 2000 | 31.83 | 29 | 24 to 45 | 31.83 | 0.19 |
| `witch-every` | 2000 | 26.54 | 2000 | 26.78 | 26 | 23 to 31 | 26.78 | 0.07 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Improvements, goal 3

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `money-greening` | 363 | 90.42 | 354 | 47.22 | 46 | 39 to 57 | 90.66 | 0.46 |
| `witch-every` | 51 | 98.36 | 61 | 35.75 | 36 | 32 to 40 | 98.04 | 0.25 |
| `piles` | 2000 | 34.85 | 2000 | 34.86 | 34 | 28 to 43 | 34.86 | 0.13 |

### Silver & Gold, goal 1

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `money-greening` | 2000 | 16.87 | 2000 | 16.73 | 17 | 14 to 19 | 16.73 | 0.04 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Silver & Gold, goal 2

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 2000 | 25.97 | 2000 | 25.89 | 26 | 23 to 29 | 25.89 | 0.05 |
| `money-greening` | 2000 | 31.85 | 2000 | 31.83 | 29 | 24 to 45 | 31.83 | 0.19 |
| `piles` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |

### Silver & Gold, goal 3

| rule | reached (1) | mean min(T, C) (1) | reached (10001) | mean of reached | median | 10th to 90th | mean min(T, C) | standard error |
|---|---:|---:|---:|---:|---:|---|---:|---:|
| `money` | 0 | 100.00 | 0 | - | - | - | 100.00 | 0.00 |
| `money-greening` | 363 | 90.42 | 354 | 47.22 | 46 | 39 to 57 | 90.66 | 0.46 |
| `piles` | 2000 | 34.80 | 2000 | 34.79 | 34 | 28 to 43 | 34.79 | 0.13 |
