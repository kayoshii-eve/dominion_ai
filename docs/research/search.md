# 先を読んで打つ: 1人用の課題の探索

学習した網を基の打ち手にして、決定のたびに先まで打ってから手を選ぶ。王国は First Game と Silver & Gold、目標は 4 枚目の Province を得るターンである。値はそのターンの平均で、小さいほど速く、括弧は標準誤差である。コードは `dominion.learn.search` と `python/examples/search_solitaire.py` にある。

310 万決定の網では、探索は 0.7 から 1.2 ターン縮める。約 2,950 万決定の網では 0.1 ターン台で、標準誤差と区別できない。

## 打ち方

- 合法手が 2 つ以上ある決定で、打ち手に見える情報から対局を配り直す（`sample_game`）。本当の山札の順は読まない。
- 配った対局のそれぞれで全部の合法手を打ち、後は全部基の打ち手が目標まで打つ。同じ番号の配りと基の打ち手の乱数は、手の間で同じである。
- 1手あたり 16 回から始め、回を追うごとに倍にして 128 回まで打つ。各回の後に悪い半分の手を落とし、2 つは残す。平均ターンが一番小さい手を打つ。
- 財宝を全部まとめて出せる時は、探索の中でも実際の対局でも、まとめて出す。この決定は探索しない。
- 形は 2 つある。`buy` は Buy フェイズの決定だけ、`all` はすべての決定を探索する。
- 基の打ち手は `greedy`（一番確率の高い手）か `sampled`（方策から引く）である。

## 310 万決定の網

[何もないところからの学習](training-from-scratch.md) の基準の学習者（`--own-output`、学習の種 1）である。種 10002 の局で、基の打ち手だけの列は 500 局、探索の列は 200 局である。

| 王国 | 基の打ち手 | 基の打ち手だけ | `buy` | `all` | `all` と基の打ち手の差（同じ 200 局） | 秒/局（`all`） |
|---|---|---:|---:|---:|---:|---:|
| First Game | greedy | 16.34 (0.08) | 15.29 (0.14) | 15.13 (0.13) | -1.24 (0.17) | 3.3 |
| First Game | sampled | 15.58 (0.10) | 測っていない | 14.88 (0.12) | -0.73 (0.20) | 3.7 |
| Silver & Gold | greedy | 15.78 (0.07) | 14.73 (0.09) | 14.69 (0.09) | -1.14 (0.14) | 7.5 |
| Silver & Gold | sampled | 15.80 (0.07) | 測っていない | 14.79 (0.09) | -1.03 (0.14) | 7.6 |

## 約 2,950 万決定の網

別の作業で長く学習した網で、学習の命令はこのブランチにない。First Game は 29,536,818 決定、Silver & Gold は 29,500,443 決定である。「網だけ」の列は学習の記録にある種 10002 の 500 局の値で、約 50 万決定前の同じ学習のものである。探索は `all`、種 10002 の 200 局である。

| 王国 | 基の打ち手 | 網だけ | 探索 | 差 | 秒/局 |
|---|---|---:|---:|---:|---:|
| First Game | greedy | 14.80 (0.08) | 14.66 (0.13) | -0.14 (0.15) | 2.7 |
| Silver & Gold | greedy | 15.02 (0.07) | 14.87 (0.10) | -0.15 (0.12) | 8.9 |
| Silver & Gold | sampled | 15.02 (0.07) | 14.91 (0.10) | -0.11 (0.12) | 6.7 |

差は局を対にしていない。比べる相手は、固定の規則の一番が First Game 14.79、Silver & Gold 13.63（[進化させた規則](evolved-rules.md)、種 10001 の 2,000 局）、上位の人間のプレイヤー 1 人が First Game 13.6（10 局、95% 12.3 から 14.9）である。First Game は固定の規則と並ぶ程度で、Silver & Gold は 1.2 ターン遅い。

## 探索と網が違う手を打つ所

探索が打った対局の、探索した決定の行で、網の一番確率の高い手と比べた（`differ`）。下は `greedy` の網、`all` である。

| 網 | Buy の決定で違う割合 | 多い置き換え（網 -> 探索、回数） |
|---|---:|---|
| First Game 約 2,950 万 | 467 / 2,905 | Silver -> Smithy 129、Silver -> Remodel 73、Smithy -> Silver 59、Province -> Gold 36、Moat -> 買わない 30、Gold -> Remodel 26 |
| Silver & Gold 約 2,950 万 | 516 / 2,974 | Gold -> Laboratory 262、Copper -> 買わない 63、Silver -> Vassal 58、Laboratory -> Gold 27 |
| First Game 310 万 | 617 / 3,004 | Silver -> Smithy 363、Silver -> Moat 80、Silver -> Remodel 58 |
| Silver & Gold 310 万 | 890 / 2,938 | Gold -> Laboratory 328、Silver -> Merchant 232、Silver -> Moneylender 168 |

探索は、同じ行で網が一度も買わない札を買う。約 2,950 万の網では、First Game の Remodel（121 回、200 局のうち 87 局）、Market（9 回）、Village（5 回）、Silver & Gold の Vassal（60 回）と Merchant（19 回）である。このうち Remodel、Vassal、Merchant は、同じ行で持たせれば網も打っている。

網が打たない筋は見つからない。

- Village と Smithy を重ねる形は出ない。First Game の約 2,950 万の網で、Village を 1 枚と Smithy を 2 枚以上買った局は 200 局のうち 3 局である。
- 廃棄で山札を薄くする形は出ない。Chapel を買えた決定で買ったのは、約 2,950 万の網で `greedy` 2,963 回中 0 回、`sampled` 2,974 回中 1 回で、310 万の網で 2,926 回中 0 回である。Chapel を打った対局の平均は、一番良い手より順に 4.73、7.27、2.18 ターン遅い。Mine も買わない。
- 出る廃棄は、Moneylender の Copper と、Remodel の Gold と Province である。約 2,950 万の網の Remodel の中の選択 113 回（廃棄と獲得の両方）で、Province が 87 回、Gold が 21 回で、網と違うのは 4 回である。この目標は Supply から出た Province を数えるので、Province を廃棄して Province を得ても 1 枚進む。

理由は打ち方にある。探索は 1 手だけを変えた値を測り、後の手は全部網が打つ。網が使わない札や下手に使う札は、その札を打った対局が遅くなるので選ばれない。効き目が出るのに何手かを一緒に変える必要がある筋（Village と複数の Smithy、Chapel で薄くしてから買い方を変える）は、最初の 1 手が選ばれないので始まらない。後の決定を本番で探索しても、手前の手の値は網の打ち方で測ったものである。

Action フェイズの違いには、手札の Laboratory を使わないという置き換えが約 2,950 万の網で 56 回ある。使って損をすることはまずないので、平均が同じ手の間の雑音と読んでいる（推定）。

## 時間

310 万の網、First Game、`all`、200 局の探索 650 秒のうち、網が 137 秒、特徴量が 31 秒で、残りはエンジンと Python である。1 決定あたりの打ち切りの対局は 390 から 560 局である。秒はすべて、ほかの仕事が動いている機械の予備の値である。

## 測っていないこと

- 探索の手を網に教えること（交差エントロピーと値の当てはめ）。教えた網はない。教える版のコードはコミット 03c67f9 の `learn` にある。
- 基の打ち手を「Action は一様に引く」にした形。コードはコミット 03c67f9 の `random-actions` にある。
- 約 2,950 万の網の `buy`、First Game の `sampled`。約 2,950 万の網が Chapel を持った時の打ち方。
- 128 回より多い打ち切りの対局。種 10001 の 2,000 局。

## 命令

`python/` で、`UV_PYTHON_DOWNLOADS=never` の下で動かす。K は王国である。

```sh
T="uv run --locked --group learn python examples/train_solitaire.py --goal 1 --seed 1 --restart-every 10"
$T --kingdom K --own-output --decisions 3000000 --eval-every 500000 --eval-games 500 --minutes 60 --out runs/base
S="uv run --locked --group learn python examples/search_solitaire.py"
$S play --checkpoint runs/base/checkpoint.pt --kingdom K --form none --games 500 --out runs/none
$S play --checkpoint runs/base/checkpoint.pt --kingdom K --form all --games 200 --out runs/search
# 基の打ち手は --player sampled、Buy だけは --form buy
$S report runs/none runs/search
$S differ runs/search --line Village,Smithy,Smithy
```

`play` は止めても同じ命令で続きを打ち、同じ対局になる。
