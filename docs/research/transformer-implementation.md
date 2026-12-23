# Transformer の本体はどの実装に乗るか（開発機 M4 Max の MPS）

対象は `dominion.selfplay.net.EntityTransformer`。自作の `Block`（`scaled_dot_product_attention` を呼ぶ pre-norm の層）を、同じ重みと同じ入力のまま差し替えて測った。測ったスクリプトは `python/bench/transformer_implementation.py`。下の値は、場の行が 4 つで、手を種類ごとの 2 層の頭で読み、m の注意の頭が 8 本の網で取った。`Block` の計算は今の `net.py` と同じで、スクリプトは今の網を測る。

## 結論

- この機械では自作の `Block` のままでよい。`net.py` は変えない。
- 同じ関数のままで1割を超えて安定して速くなったのは `torch.compile` で、はっきり出たのは 21 トークンである（前向きで 1.1 から 1.3 倍、1歩で最大 1.24 倍）。40 トークンでは効果がはっきりせず（0.94 から 1.37 倍）、新しい形が来るたびに数秒の作り直しがかかる。今は入れない。
- `torch.nn.TransformerEncoder` に替える利点はない（0.93 から 1.05 倍）。MPS では前向きの fast path が使われない。
- 学習側で `AdamW(fused=True)` を指定しても損はないが、効果は1歩で 0.99 から 1.06 倍にとどまる。
- m（幅 256、5 層）は GPU の行列積で時間が決まる（1歩の約半分が feed-forward）。速くしたい時に効くのは、実装よりもトークン数と `feed` の幅である。
- クラウド（CUDA）に移る時は、bf16 と mask なしの組を最初に測る。今のマスクを渡すと FlashAttention は選ばれない。

## MPS の実測

同じグループ内の `ours` に対する速さの倍率。範囲は、大きさ xs と m、21 と 40 トークン、前向き 1,024 行と 256 行、学習の1歩 1,024 行の全部を2回ずつ測った値の最小と最大である。

| 変えたもの | 同じ関数か | 前向き | 学習の1歩 |
|---|---|--:|--:|
| `TransformerEncoder`（`norm_first=True`） | 同じ | 0.94 - 1.05 | 0.93 - 1.04 |
| SDPA を math に固定 | 同じ | 0.81 - 0.96 | 0.91 - 1.04 |
| SDPA を efficient に固定 | 同じ（既定と同じ演算） | 0.95 - 1.13 | 0.89 - 1.13 |
| mask を渡さない（21 トークンのみ） | 全トークンがある時は同じ | 1.00 - 1.13 | 0.94 - 1.04 |
| `torch.compile`（モデル） | 同じ | 0.95 - 1.37 | 0.94 - 1.17 |
| `torch.compile`（モデルと optimizer） | 同じ | - | 0.94 - 1.24 |
| AdamW foreach | 同じ | - | 0.92 - 1.02 |
| AdamW fused | 同じ | - | 0.99 - 1.06 |
| float16（autocast） | 精度が下がる | 0.90 - 1.22 | 0.99 - 1.10 |
| bfloat16（autocast） | 精度が下がる | 0.78 - 1.21 | 0.98 - 1.11 |
| float16 と fused | 精度が下がる | 0.78 - 1.22 | 1.03 - 1.12 |
| RMSNorm | 違う | 0.78 - 1.05 | 0.89 - 0.94 |
| ReLU | 違う | 0.68 - 1.10 | 0.95 - 1.01 |
| SiLU | 違う | 0.68 - 1.07 | 0.91 - 1.03 |

SDPA を efficient に固定した行は既定と同じ演算なので、その範囲（0.89 から 1.13 倍）がおおよその揺れの幅である。

`ours` の速さ（行/秒、1回目）。

| 大きさ | トークン | 前向き 1,024 行 | 前向き 256 行 | 学習の1歩 1,024 行 |
|---|--:|--:|--:|--:|
| xs | 21 | 166,071 | 48,037 | 64,118 |
| xs | 40 | 77,325 | 53,774 | 31,697 |
| m | 21 | 37,731 | 26,091 | 8,444 |
| m | 40 | 15,858 | 15,670 | 3,953 |

## 同じ関数かの確認

64 行、40 トークン（padding あり）で、同じ重みから出力、1回の逆向きの勾配、3歩ぶんの重みの変化を `ours` と比べた（`--check`）。mask なしだけは 21 トークンで比べた。

- `TransformerEncoder`、efficient 固定、mask なしの出力は `ours` と一致した（差 0）。foreach と fused は更新の差で見て、`ours` 同士の差と同じ程度だった。
- math 固定と `torch.compile` の出力の差は最大 4.3e-6（float32 の丸め）。勾配の差は、同じ関数の全部で、`ours` の勾配の最大値に対して 6.4e-7 以下。
- 3歩ぶんの更新の差（ノルム比）は 1% 未満。`ours` を2回走らせた時の差は 0.04% から 0.24%。
- float16 の出力の差は最大 5.3e-3、bfloat16 は最大 4.0e-2。更新の差は float16 が最大 4%、bfloat16 が最大 7%。float16 で学習が安定するかは測っていない。

## 学習の1歩の内訳（`ours`、1,024 行）

部品を同じ形で単独に回して、前向きと逆向きを測った（`--profile`）。

| 部品 | xs、21 トークン（ms） | m、40 トークン（ms） |
|---|--:|--:|
| 1歩の全体 | 14.0 | 292.2 |
| q、k、v と出力の射影 | 2.5 | 73.2 |
| `scaled_dot_product_attention` | 2.8 | 34.4 |
| feed-forward | 3.7 | 148.3 |
| LayerNorm | 1.2 | 8.3 |
| 入力と頭と損失（層を抜いた1歩） | 4.8 | 21.1 |
| AdamW（全部の重み、既定） | 1.6 | 3.3 |
| バッチの装置への移動 | 1.7 | 2.4 |

- m の部品の和は全体とほぼ一致する。xs の和は全体の 131% になる。部品ごとに同期と固定の手間が入るためで、xs の値は割合の目安にとどめる。
- m の feed-forward の 148 ms は、重みの数から数えると毎秒約 4.4 兆演算にあたる（計算値）。プロセスの CPU 時間は壁の時間の約 0.1 倍なので、GPU の行列積で頭打ちと推定する。活性化や norm を替えても速くならないことと合う。
- xs は CPU 時間が壁の時間の 0.4 から 0.8 倍あり、演算の発行の手間も効いている。
- MPS の SDPA の既定は memory-efficient の演算だった（`--ops`）。`TransformerEncoder` も同じ演算を呼ぶ。fast path の演算は CPU の前向きには出て、MPS には出ない。PyTorch 2.16 の `transformer.py` は、fast path の装置の一覧に MPS を入れていない。

## `torch.compile` の手間（`--compile-cost`、21 トークン、秒）

| 大きさ | 場合 | 1,024 行の初回 | 2回目 | 768 行の初回 | その後の 512 行の初回 |
|---|---|--:|--:|--:|--:|
| xs | 前向き | 0.54 | 0.01 | 2.58 | 0.04 |
| xs | 学習の1歩 | 1.56 | 0.02 | 3.89 | 0.35 |
| m | 前向き | 0.31 | 0.02 | 2.69 | 0.05 |
| m | 学習の1歩 | 1.40 | 0.09 | 5.19 | 0.08 |

行の数のほか、トークン数と合法手の数（`Tokens.action` の列数）もバッチごとに変わる。そちらを変えた時の手間は測っていない。

## トークン数でまとめるか

- 今の基本セットは、どの行も 21 トークン（`GLOBALS` 4 と、サプライの 17 種）で、padding はない。
- MPS では mask の有無で速さがほぼ変わらない。まとめて得られるのは、padding のトークンを計算しない分だけである。
- 参考に、21 と 40 トークンの速さの比は、m の前向き 2.4 倍、m の1歩 2.1 倍（上の表）。サプライの種類が混ざる拡張を入れたら、長さでまとめる価値が出る。種類が 17 から 36 に一様に散るバッチなら、節約は最大でも 1.3 倍前後と見積もる（測っていない）。

## クラウド（CUDA）。実測なし

PyTorch 2.16.0 の公開ソース（`aten/src/ATen/native/transformers/` の `sdp_utils_cpp.h` と `cuda/sdp_utils.cpp`）から読んだこと。

- FlashAttention は `attn_mask` を渡すと使えない。型は float16 か bfloat16 に限る。
- memory-efficient と cuDNN は mask を受ける。cuDNN が優先されるのは、compute capability の major が 9 か 10 で、cuDNN が 9.15.1 より新しい時である（CUDA 13 未満では minor にも条件がある）。
- したがって今のマスク（行ごとに長さ方向だけ）では、条件に合う GPU は cuDNN、それ以外は memory-efficient になると読める（既定の優先順の定義は読んでいない）。float32 では mask がなくても FlashAttention は使われない。
- 21 から 45 トークンで FlashAttention がほかより速いかは、公式の資料からは分からない。
- `TransformerEncoderLayer` の fast path は CUDA では使える（eval かつ勾配なしの前向きだけ）。
- foreach と fused の AdamW はどちらも CUDA に対応する（導入済みの `torch/utils/_foreach_utils.py`）。
- `torch.compile` の CUDA での効果は、公式の資料で確かめていない。
- `python/pyproject.toml` は Linux の torch を CPU 版の index に固定している。クラウドではここを変える必要がある。

移る時の `net.py` の最小の変更は、`Block.forward` が `seen=None` を受けて `attn_mask=None` を渡すことである。全部そろっているかは、装置に送る前のトークン数で判断する（装置上の `seen.all()` は同期を起こす）。bf16 で速くなると測れてから入れる。

## 測り方と限り

- 2026-12-23 の 22:27 から 22:35、torch 2.16.0、`cores.py 2` の下。load average は 12 から 29 だった。
- 同じグループの変種を1回ずつ順に呼び、順番を毎回ずらした。暖め3回の後の7回から9回の中央値で、時計を読む前に GPU の完了を待った。時間は装置への移動と結果の戻しを含む。
- 順番はずらすだけなので、各変種の直前に走る変種はいつも同じである。
- m、40 トークン、前向き 1,024 行の「違う関数と精度」の組は揺れが大きい。`ours` の中央値が3回で 82、92、116 ms になり、ReLU の倍率は 0.99、0.68、0.94 だった。原因は切り分けていない（3回目は表の範囲に含めていない）。ReLU、SiLU の下限 0.68 はこの組の2回目の値で、この組を除くと前向きの下限は ReLU 0.89、SiLU 0.76 になる。
- 別々のグループの `ours` は、同じ条件でも2割ほど違うことがある。倍率はグループの中でだけ取った。
- 入力は乱数で、エンジンと観測の行を作る時間は含まない。

コマンド（`python/` で、順に測定、表、確認、演算の一覧、内訳、compile の手間）。測定は `groups left: 0` が出るまで繰り返す。

```
python bench/transformer_implementation.py --out run1.jsonl
python bench/transformer_implementation.py --table run1.jsonl run2.jsonl
python bench/transformer_implementation.py --check
python bench/transformer_implementation.py --ops
python bench/transformer_implementation.py --profile --warmup 3 --repeats 7
python bench/transformer_implementation.py --compile-cost
```
