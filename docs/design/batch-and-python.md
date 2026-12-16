# まとめて進める環境と Python パッケージ（M1）

学習側は Python で書く（[docs/brief.md](../brief.md)、[ADR 0008](../adr/0008-engine-language.md)）。この文書は、多くの対局を1回の呼び出しで進める環境（`engine/src/batch.rs`）、観測の数値の符号化（`engine/src/encode.rs`）、その上の Python パッケージ `dominion`（`python/`）の設計と、確かめたことと、測った速さを書く。エンジンの型と観測の意味は [engine-architecture.md](engine-architecture.md) にある。

ここに書く振る舞いはどれも動かしたもので、数には出したコマンドを添える。速さは共有のマシンで測った暫定の値である。

## 使い方

```python
import dominion as dm
from dominion.policies import BigMoney, Uniform

env = dm.VecEnv(n=512, seed=1)            # 王国は対局ごとに、準備が受け入れるカードから10枚
batch = env.reset()
a, b = BigMoney(seed=2), Uniform(seed=3)
while True:
    actions = dm.act(batch, a, b)          # 各エージェントは自分が決める行だけを受け取る
    batch = env.step(actions, out=batch)   # 全部の対局を1手ずつ進め、同じ配列に書く
    ...                                    # batch.done の行で対局が終わり、新しい対局が入った

g = env.game(0, seed=7)                    # 0 行目の対局の写し。探索に使う
s = g.determinize(viewer=g.decision[0], seed=8)  # 見えない札を配り直した写し
s.step(int(s.legal_mask().argmax()))
```

方策は `policy(obs, mask) -> actions` の形の関数である。`obs` は決めるプレイヤーの観測（`int16`、1行 1,811 個）、`mask` は 792 個の行動のうち合法なもの（`bool`）で、答えは行動の番号である。方策がエンジンから受け取るのは、この2つだけである。

## 統括の決めたこと

### 1. 方策が受け取るものは観測だけから作る

- 符号化 `encode::encode` は `&Observation` を受け取り、`&State` を受け取らない。読むのは観測の公開の読み手（`viewer`、`decision`、`legal`、`result`、`phase`、`turn_player`、`turn_number`、`size`、`known`、`discard_top`、`deck_position`、`unknown`）だけである。`encode.rs` は `crate::kernel` の外に置いたので、`pub(in crate::kernel)` のものは見えない。
- 行を書く関数は `batch::actor_row` の1つだけで、`VecEnv` も1局の取っ手（`Game.legal_mask`）もこれを通る。止まった決定の `actor`（選ぶ人）を読み、その人の観測を符号化し、合法手の印はその行が並べた合法手から作る。相手のための観測は作らない。
- 行の種類の表（`Kinds`）も観測から作る（下の「種類の欄」）。

### 2. ログは方策に渡さない

`GameLog` も、その一部も、Python に渡らない。完全な記録を開発者が読む関数は、この単位では作っていない。本当の状態を Python から読む道は、名前が `debug_` で始まる `VecEnv.debug_true_state(i)` と `Game.debug_true_state()`（Rust の `Debug` の文字列）だけである。

### 3. 符号化（版 1）

- 版は定数 `encode::VERSION`（Python では `dominion.ENCODING_VERSION`）で、どの行も先頭に持つ。欄を動かすか、意味か大きさを変える時に上げる。
- 1行は `int16` の 1,811 個（3,622 バイト）である。数はどれも整数のまま持つ。正規化、埋め込み、欄を落とすことは学習側の仕事である。
- カードは、全カードの表（783 種）ではなく、その対局の種類ごとの欄（最大 63）で持つ。欄 `j` は対局の種類をカード番号の小さい順に並べた `j` 番目で、`card` の欄がそのカード番号を持つ。同じカードの組の王国は、どの順で王国を作っても同じ並びになる。
- 欠けのなさは、公開の読み手が返す値についてである。`encode::difference` は、行だけから全部の読み手の値を作り直し（`encode::Decoded`）、観測と比べて最初に違う読み手の名前を返す。比べるのは、どの区画、どのカード番号（0 から 782 の全部）、どの山札の位置（0 から 320）についても全部である。合法手は順まで比べる。

### 4. 行動

行動はエンジンの行動空間（モード 8、Stop、カード番号の順で 792 個、ADR 0010）の番号で渡す。合法手の印は毎回の行と一緒に渡す。合法でない行動は、行の番号と対局の番号を挙げたエラー（Python では `IllegalActionError`、`ValueError` の下位）になり、黙って飛ばさない。`step` は全部の行動を先に確かめてから対局を動かすので、エラーの時はどの対局も動かない。確かめる相手は、最後に書いた行が並べた合法手を `VecEnv` が別に持つ写しで、呼び出し側が自分の `mask` を書き換えても影響しない。

### 5. 席

- エンジンは最初のターンをいつもプレイヤー 0 に与える（[engine-architecture.md](engine-architecture.md) の「実行のループの単位で決めたこと」）。各行の `seat` は決める人（0 が先手）である。
- 対局 `g` でエージェント A が座る席 `seat_a` は `game_seeds(seed, g)` が決める。対局の番号が1つ進むごとに入れ替わり、始まりの席は種の1ビットで決まる。呼び出し側が何もしなくても、A は1局おきに先手になる。
- `dominion.split` は行を A と B に分け、`dominion.join` は2つの答えを1つの行動の列に戻す。どの行もちょうど1回答えないと `ValueError` になる。`dominion.act` は、各エージェントにその行の `obs` と `mask` の写しだけを渡す。`dominion.play` は指定した局数が終わるまで進め、エージェントごとの結果を数える。

### 6. 結果

- 対局を終えた `step` の行は `done` が真で、`score`（席ごとの勝利点）と `outcome`（席ごとに勝ち 1、引き分け 0、負け -1）、`ended_game`（終わった対局の番号）、`ended_seat_a` を持つ。`done` でない行では、これらは 0 である。
- 勝ち負けはエンジンの `GameResult::winner` から作る。勝利点が多い方が勝ち、同点ならターンの少ない方が勝ち、ターンも同じなら引き分けである（Dominion2nd の PDF 6 ページ目）。2人戦では先手のターンが後手より少なくなることはないので、同点で先手が勝つことはない。
- 終わった対局の行には、種の列の次の対局がすぐに入る。行が新しい対局を取る順は、行の番号の小さい順である。

### 7. `auto_single`

呼び出し側が作る時に選ぶ（`VecEnv(..., auto_single=True)`、既定は真）。真の時も、合法手が1つの決定が返ることがある（[docs/rules/turn-structure.md](../rules/turn-structure.md) の A1。前のターンが決定を1つも返さなかったターンの最初の決定）。パッケージはそれをそのまま渡す。偽の時は、合法手が1つの決定も全部返る。

### 8. 再現

約束すること:

- 同じ種、同じ行の数、同じ答えなら、`reset` と毎回の `step` が書く配列は、全部がバイト単位で同じになる。
- 対局 `g` の王国、偶然の結果、席は `game_seeds(seed, g)` だけから来る。対局 `g` に同じ答えを返せば、行の数がいくつでも、どの行に入っても、対局 `g` の行の並びと結果は同じになる。答えがその対局の行だけで決まる方策（対局ごとの乱数で選ぶものなど）なら、この条件を満たす。

約束しないこと: 行の数が違う時の、ある呼び出しの配列全体（どの対局がどの行にいるかが違う）。行の数をまたいで1つの乱数を使う方策の答え。

### 9. 1局の取っ手

`dominion.Game` は、状態、自分の偶然の源、種類の表を持つ。

- 作る: `Game(kingdom, seed, auto_single=True)`、または `VecEnv.game(i, seed)`（`i` 行目の対局の写し）。
- `clone(seed)`: 写し。偶然の源は `seed` から新しく作る。本当の対局の偶然の源を写さないので、写しを進めても本当の対局の未来の引きは読めない。`VecEnv.game` も同じ理由で種を取る。
- `observe(viewer)`: 行と同じ配列 `(obs, mask)`。`mask` は `viewer` が決める人の時だけ印を持つ。
- `legal_mask()`: 決める人の合法手。決める人自身の観測が並べるものである。
- `step(action)`: 合法でなければ `IllegalActionError`、終わった対局なら `GameOverError`（`RuntimeError` の下位）。どちらの時も状態は変わらない。
- `determinize(viewer, seed)`: `viewer` の観測から見えない札を一様に配った新しい取っ手。進められる。その偶然の源は、配った後の `seed` の列の続きである。
- 本当の状態の見えない札を Python に出すのは `debug_true_state()` だけである。ただし、本当の状態を持つ取っ手は、どちらの `viewer` の観測も作れる。ある見る人のための探索は、`determinize` した取っ手の上で行う。

### 10. スレッド

`VecEnv.reset` と `VecEnv.step` は、配列を借りた後で GIL を外して進める（`Python::detach`）。テスト `test_step_releases_the_gil` は、8,192 局の `step` の間、別の Python のスレッドが `step` の半分より長く止まらないことを確かめる（GIL を持ったままなら、`step` の間ずっと止まる）。スレッドのプールは作らない。速さは1スレッドで測った。1局の取っ手の呼び出しは短いので GIL を外さない。`step` の間に、同じ配列を別のスレッドから書き換えてはいけない。

## 種類の欄

`Kinds::of(&Observation)` は、観測がどこかに置くか数えるカード番号を集める。対局の札はどれも、どこかの区画にあるか、相手の `unknown` に入るので、対局の種類は必ず見つかる。0 から 782 の全部のカード番号を、空でない区画の `known` と `unknown` で調べるので、1回に約 57 µs かかる（下の速さの `Kinds::of`）。種類は対局の途中で変わらないので、`VecEnv` と `Game` は対局の始めに1回だけ求めて持ち、写しにも渡す。`Observation` に種類の一覧を返す読み手があれば、この調べは要らない（下の「エンジンに足りない読み手」）。

## 符号化の表

型はどれも `int16` である。位置は行の中の先頭からの番号で、形は Python の `dominion.layout.get(obs, name)` が返す形である。

| 名前 | 位置 | 形 | 意味 | 読み手 |
|---|---|---|---|---|
| `version` | 0 | () | 符号化の版。今は 1 | `encode::VERSION` |
| `viewer` | 1 | () | 観測しているプレイヤー（0 か 1） | `viewer` |
| `deciding` | 2 | () | 止まった決定があれば 1、対局が終わっていれば 0 | `decision` |
| `actor` | 3 | () | 選ぶプレイヤー。なければ -1 | `decision` |
| `subject` | 4 | () | ルール上その決定を持つプレイヤー（Possession のターンでは操られる人）。なければ -1 | `decision` |
| `asker_kind` | 5 | () | ターンの構造が尋ねるなら 0、カードが尋ねるなら 1。なければ -1 | `decision` |
| `asker` | 6 | () | ターンの構造ならフェイズの番号、カードならカード番号。なければ -1 | `decision` |
| `step` | 7 | () | 尋ねる側の何番目の決定か（`DecisionKind::step`）。なければ -1 | `decision` |
| `listed` | 8 | () | 見る人が選ぶ人で、合法手を並べていれば 1。そうでなければ 0 | `legal` |
| `legal_len` | 9 | () | 並べた合法手の数 | `legal` |
| `over` | 10 | () | 対局が終わっていれば 1 | `result` |
| `vp` | 11 | (2,) | 終わった時の勝利点（プレイヤーの順）。終わる前は 0 | `result` |
| `winner` | 13 | () | 勝者。引き分けと終わる前は -1 | `result` |
| `turns` | 14 | () | 終わった時のターンの番号。終わる前は 0 | `result` |
| `phase` | 15 | () | 進行中のターンのフェイズの番号 | `phase` |
| `turn_player` | 16 | () | 進行中のターンのプレイヤー | `turn_player` |
| `turn_number` | 17 | () | ターンの番号（最初のターンが 1） | `turn_number` |
| `discard_top` | 18 | (2,) | 各プレイヤーの捨て札の一番上のカード番号。なければ -1 | `discard_top` |
| `kinds` | 20 | () | 対局の種類の数 | `known`、`unknown` |
| `size` | 21 | (14,) | 区画ごとの枚数 | `size` |
| `card` | 35 | (63,) | 種類の欄ごとのカード番号（小さい順）。`kinds` より後は -1 | `known`、`unknown` |
| `known` | 98 | (14, 63) | 区画ごと、種類の欄ごとに、見る人がそこにあると知っている枚数 | `known` |
| `unknown` | 980 | (63,) | 相手の札のうち、手札、捨て札、山札のどこにあるかが見る人に分からない枚数 | `unknown` |
| `deck_position` | 1043 | (2, 320) | 各プレイヤーの山札の上からの位置。分かればカード番号、分からなければ -1、山札の長さより後は -2 | `deck_position` |
| `legal` | 1683 | (128,) | 合法手の行動の番号を、エンジンが並べた順に。`legal_len` より後は -1 | `legal` |

区画の順（`size` と `known` の1つ目の軸）: 手札 P0、手札 P1、山札 P0、山札 P1、捨て札 P0、捨て札 P1、場 P0、場 P1、酒場マット P0、酒場マット P1、脇 P0、脇 P1、Supply、廃棄置き場（`dominion.layout.ZONES`）。フェイズの番号: 0 Start、1 Action、2 Treasure、3 Buy、4 Night、5 Cleanup（`dominion.layout.PHASES`）。行動の番号: モード `m` は `m`、Stop は 8、カード番号 `c` は `9 + c`（`dominion.FIRST_CARD`）。財宝の決定のモード 0 は、自動で出してよい財宝をまとめて出す（Q-0006、テスト `test_play_all_is_mode_zero_of_the_treasure_decision`）。

行と別に渡す配列:

| 名前 | 形 | 型 | 意味 |
|---|---|---|---|
| `mask` | (n, 792) | bool | 決める人の合法手 |
| `seat` | (n,) | uint8 | 決める人（0 が先手） |
| `seat_a` | (n,) | uint8 | この対局でエージェント A が座る席 |
| `game` | (n,) | uint64 | 行が見せる対局の、種の列の中の番号 |
| `done` | (n,) | bool | この `step` で行の対局が終わり、新しい対局が入った |
| `score` | (n, 2) | int16 | 終わった対局の席ごとの勝利点 |
| `outcome` | (n, 2) | int8 | 終わった対局の席ごとの勝ち 1、引き分け 0、負け -1 |
| `ended_game` | (n,) | uint64 | 終わった対局の番号 |
| `ended_seat_a` | (n,) | uint8 | 終わった対局で A が座った席 |

## 配列の受け渡しと写し

- `VecEnv.step` と `VecEnv.reset` は、呼び出し側の NumPy の配列を Rust が借り（`PyReadwriteArray`）、エンジンがそこへ直接書く。写しはない。`out` を渡さなければ、毎回新しい配列を NumPy で確保する（確保の分だけ遅い）。`out` を渡すと同じ配列に書くので、前の呼び出しの配列を後で読むなら、呼び出し側が写す。
- `actions` は `uint16` の連続した配列ならそのまま借りる。ほかの整数型なら、範囲を確かめてから `uint16` へ写す（`np.ascontiguousarray`）。
- `dominion.act` は、各エージェントの行を `batch.obs[rows]` と `batch.mask[rows]` で取り出す。NumPy の添字の配列による取り出しなので、ここで写す。方策がほかの行を読めないようにするためである。
- `Game.observe` と `Game.legal_mask` は、NumPy で確保した配列に Rust が直接書く。
- 型や形の違う配列は、Python の層が `TypeError` か `ValueError` で断る。Python の層を通らずに `dominion._core` を直接呼んでも、Rust の側が型の違いを `TypeError`、長さの違いを `ValueError` で断る。

## 止まった決定が相手に教えること（引き継いだ問いへの答え）

[engine-architecture.md](engine-architecture.md) の「止まった決定が相手に教えること」の表は、相手の決定があること自体が、相手の手札について卓の相手より多くを教えると書く（Action/1 の反応の窓、Library/2、Bureaucrat/1、集合を選ぶ回数、`auto_single` が真の時の多くの決定）。申し送りは、相手の決定点で観測を作らない、`auto_single` を切る、決定の種類を伏せる、のどれかを選ぶことだった。

この単位は、相手の決定点で観測を作らない方を取った（統括の決定 1）。行は決める人の、その決定での観測だけである。第3回のレビューの計数では、見る人の次の自分の決定の観測には、相手の決定から何も残らない（engine-architecture.md の「レビューが測ったこと」）。

残る道: ある対局で、エージェントの行が来る呼び出しの間隔は、その間に相手が答えた決定の数を示す。呼び出しの回数を対局ごとに数える方策は、表の知識をそこから得られる。配列はこの数を持たないが、呼び出しの並びからは消せない。方策は呼び出しの間隔を使ってはいけない。この規則は型でも検査でも守っていない（「限界」）。

## 確かめたこと

数はどれも1回の実行の出力で、コマンドを添える。コードの最後のコミットは 6b3d310 である（この後は文書と文書のテストだけ）。

- 欠けのなさ（統括の受け入れ 3）: `cd engine && cargo run --release --locked --example batch -- check 220 25000 2000 10000 300 20261216` は終了コード 0 で、`lossless games=220 capped=0 own=114881 other=114881 over=440 differences=0` を出した。基本セットの王国の乱数の対局 220 局で、決める人の自分の決定での観測 114,881 個、同じ決定での相手の観測 114,881 個、終わった後の観測 440 個の全部について、全部の読み手が行から作り直した値と等しかった。`auto_single` は偶数番の対局で真、奇数番で偽である。
- 隠れた情報がないこと（受け入れ 4）: 同じ実行が `two_worlds sampled=25000 opening=2000 states_differ=25612 rows_equal=27000` を出した。27,000 組のうち状態が違う組は 25,612 で、全部の組で `actor_row` が書いた行と印がバイト単位で等しかった。`sampled` の組は、本物の状態と、決める人の観測から `determinize` した状態である。`opening` の組は、先手の引く札を共通の乱数、後手の引く札を世界ごとの乱数から取った2つの対局の最初の決定である。
- 選ばない人の行がないこと: 同じ実行が `actor_rows rows=64064 done=130 mismatches=0` を出した。64 局を 1,000 回進め、毎回の全部の行について、`viewer` と `seat` が状態の決める人と等しいこと、行がその状態の `actor_row` と等しいこと、印が状態の合法手と等しいこと、`done` の行が終わった対局の結果と席を持ち、ほかの行が結果を持たないことを確かめた。
- `State::step` との等しさ（受け入れ 5）: 同じ実行が `auto_single=true equivalence games=10000 equal=10000` と `auto_single=false equivalence games=10000 equal=10000` を出した。256 局を並べて進め、対局ごとに記録した答えで、`game_seeds` から1局ずつ `State::step` で進めた最後の状態と比べた。
- 再現（受け入れ 6 の Rust 側）: 同じ実行が `reproducible calls=601 calls_equal=601 games=300 games_equal=300` と `seats_alternate games=1000000 true` を出した。64 局の2回の実行で 601 回の呼び出しの配列が全部同じで、対局 0 から 299 の行の並びと結果が、行の数 1、7、64、256 で同じだった。Python 側は `test_the_same_seed_writes_the_same_bytes_at_every_call`（16 局、400 回）と `test_each_game_plays_the_same_at_every_batch_size`（行の数 1、5、16 で対局 0 から 11）である。
- 1局の取っ手（受け入れ 8）: `test_samples_observe_back_to_the_source_and_step_on_every_legal_action` は、1,000 の局面で両方の見る人について5回ずつ、合わせて 10,000 回 `determinize` し、どの写しも見る人の配列が元とバイト単位で等しく、写しの全部の合法手で `step` できることを確かめる（`uv run --locked pytest -q -s -k samples` が `samples=10000 positions=1000 steps_from_samples=32482 differ_from_truth=9248` を出した）。写しの複製が元を動かさないことは `test_a_clone_steps_without_moving_the_original` が確かめる。
- 誤った使い方（受け入れ 9）: `test_misuse.py` の8つのテストが、合法でない行動（`IllegalActionError`、行と対局の番号）、長さと形と範囲の違う行動（`ValueError`）、整数でない行動と型の違う出力の配列（`TypeError`）、`reset` の前の `step`（`RuntimeError`）、終わった取っ手の `step`（`GameOverError`）を確かめ、どの時も後で正しい呼び出しが通ることを確かめる。
- Python の例（受け入れ 7）: 新しく clone した木で `cd python && uv run --locked python examples/match.py --games 10000 --rows 512 --seed 1` を1回実行した。Uniform は `wins 0`、BigMoney は `wins 10000`、引き分けは 0、先手の局数は Uniform 4,994 と BigMoney 5,006 だった（終わった順に 10,000 局を数えるので、対局の番号どおりの半々にはならない）。平均の点は -0.35 と 50.95 である。
- エンジンの検査（受け入れ 1）: `cd engine && cargo clean && RUSTFLAGS="-D warnings" cargo check --locked --all-targets`、`cargo fmt --check`、`cargo test --locked`、`./check_mutations.sh` を 6b3d310 で続けて実行し、どれも終了コード 0 で、`test result: ok. 290 passed; 0 failed`（文書テストは `2 passed`）、`mutations: 33 of 33 rejected for the stated reason`、`unit tests: 290 passed` を出した。足したテストは 14 で、`batch` に 11、`encode` に 3 である。main（306fd6a）では `276 passed` と `33 of 33` だった（engine-architecture.md の第3回の直しの数）。`python/` の crate でも `cargo fmt --check` と `RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo test --locked` は `test result: ok. 0 passed` だった（テストは Python の側にある）。
- Python のテスト（受け入れ 2）: 新しく clone した木（92d3a63。`python/` に `target` も `.venv` もない）で README のとおり `cd python && uv sync --locked && uv run --locked pytest -q` を実行し、`34 passed in 6.16s` を出した。
- CI: 92d3a63 の実行 49829404027 は `gh pr checks 19` で 4m41s、そのうち `40-python.sh` はログの時刻で 15:16:13 から 15:16:39 の 26 秒だった。最初の実行 49819072819（fa683db）は 3m35s で、`40-python.sh` は 33 秒だった。2回の差の大半は `30-engine.sh` のエンジンのテストで、ログの `finished in` は 65.05 秒と 98.01 秒だった。2回目のログでは、この単位のものでない `two_worlds_the_viewer_cannot_tell_apart_observe_the_same` と `conservation_holds_under_any_verb_with_any_argument` が 60 秒を超えたと出た（1回目のログにはこの知らせがない）。2回の間に足した Rust のテストは1つ（`the_kinds_include_a_kind_the_viewer_can_only_count_as_unknown`、手元の debug で約 2 秒）なので、差は実行するマシンの揺れと読むが、確かめていない。main（306fd6a）の実行は 3m21s で、エンジンのテストは `finished in 72.07s` だった。

### 植えた誤り

24 の誤りを植えた。`scratch/plants.py`（追跡しない）が、`git archive` した写しに1つずつ入れ、エンジンの誤りは `cargo test --locked --lib -- batch encode`、Python とバインディングの誤りは `uv sync` で組み直して `pytest` を1回ずつ動かした。エンジンの誤りで単体テストが1つも落ちなかったものは、`examples/batch.rs check 5 2000 200 200 20 1` と `pytest` も動かした。HEAD a17ca42 で 21 が捕まり、3 は捕まらなかった。その3つにテストを足し（9cbd904 と 30173ae）、30173ae で入れ直すと3つとも捕まった。

| 誤り | 落ちたテスト（1つ以上の時は代表） |
|---|---|
| 行を書く関数が `unknown` の1欄を本物の状態（相手自身の観測）から書く | `a_row_holds_the_same_bytes_in_worlds_its_player_cannot_tell_apart` |
| 対局が入れ替わった行だけ、選ばない人の観測を書く | `every_row_is_the_deciding_player_s_observation_and_done_rows_carry_results` ほか2つ |
| 終わった行の `done` を立てない | `every_row_is_...`、`one_seed_repeats_the_run_and_each_game_at_every_batch_size` |
| 種の列をどの対局も使い回す（対局 0 の種） | `each_game_has_its_own_seeds_and_seats_alternate` ほか2つ |
| 合法手の印が1つずれる | `an_illegal_action_names_its_row_and_game_and_moves_nothing` ほか3つ |
| 同点なら先手の勝ちにする（引き分けの決まりを逆に） | `the_outcome_is_the_rulebook_s_including_ties_broken_by_turns` |
| 同点ならターンを見ずに引き分けにする | 同上 |
| 終わっていない行の `score` と `outcome` を消さない | `every_row_is_...` |
| `ended_seat_a` を新しい対局から書く | a17ca42 では Python の2つ（`test_big_money_beats_uniform_and_seats_alternate`、`test_a_done_row_carries_the_ended_game_and_shows_the_next`）だけ。9cbd904 で `every_row_is_...` が `game_seeds` と比べるようにし、Rust でも捕まる |
| 席を対局ごとに入れ替えない | `each_game_has_its_own_seeds_and_seats_alternate` |
| 行動を先に確かめず、進めながら確かめる | `an_illegal_action_names_its_row_and_game_and_moves_nothing` |
| 合法手の写し（`Offered`）が1つずれる | `an_illegal_action_...` ほか3つ |
| 符号化が `vp` の2人を入れ替える | `a_row_gives_back_every_reader_of_both_players_observations` |
| 符号化が山札の位置を1つずらす | 同上 |
| 符号化が `listed` をいつも 1 にする | 同上 |
| 符号化が廃棄置き場の `known` を書かない | 同上 |
| `Kinds::of` が `unknown` を見ない | a17ca42 では捕まらない（単体テスト、例、`pytest` の全部が通った）。対局の始めには全部の種類が Supply にあるので、この項が効くのは途中の観測だけである。9cbd904 で `the_kinds_include_a_kind_the_viewer_can_only_count_as_unknown` を足し、捕まる |
| Python の `split` が A と B を入れ替える | `test_split_and_join_route_each_row_to_its_agent`、`test_big_money_beats_uniform_and_seats_alternate` |
| `Tally` が席でなくエージェントの番号で結果を読む | `test_big_money_beats_uniform_and_seats_alternate` |
| Python の層が行動の範囲を確かめない | `test_actions_of_the_wrong_length_shape_or_range_are_refused` |
| `Game.determinize` が本物の状態を返す | `test_samples_observe_back_to_the_source_and_step_on_every_legal_action` |
| `Game.clone` が元の偶然の源を写す | `test_a_copy_draws_from_its_own_seed_not_from_the_original_s_future` |
| `Game.observe` がどの見る人にも決める人の合法手を印す | `test_only_the_deciding_player_s_observation_lists_legal_choices` |
| `VecEnv.step` が GIL を持ったまま進める | a17ca42 では捕まらない。前のテストは呼び出しの間の時刻を数え、呼び出しの前後のスレッド切り替えで動いた分を数えていた。30173ae で、別のスレッドが `step` の半分より長く止まったら落ちる形に直し、捕まる |

このほか、植えた誤りを動かす途中で、確かめる道具の誤りを2つ見つけて直した。`done` を立てない誤りで、再現の検査は終わりを待ち続けて止まらなかった（1087295 で呼び出しの上限を足した）。その後、同じ誤りで再現の検査は通った。どの行の数でも記録のない対局を、等しいと数えていた（a17ca42 で、全部の行の数で終わった対局だけを数えるように直した）。

## 速さ（暫定）

共有のマシン（Apple M4 Max、16 コア）で、ほかのエージェントの仕事が動いている間に測った。`scratch/speed.sh`（追跡しない）が、Rust の駆動、行の部分、エンジンだけ、Python の順を3巡交互に回した。1巡目の前の load average は `{ 16.25 20.13 19.49 }`、3巡目の後は `{ 9.80 14.31 16.89 }` だった（`sysctl -n vm.loadavg`）。値は3回の中央値で、括弧は最小から最大である。1スレッドで、王国は準備が受け入れるカードから対局ごとに10枚、`auto_single` は真、方策は合法手から一様に選ぶ。

Rust の駆動（`cd engine && ./target/release/examples/batch speed <行の数> <2000000 / 行の数> <巡>`）。方策は Rust で印を読んで選ぶ。ns は1決定あたりで、エンジン、新しい対局、行を書く時間は `VecEnv` の計時（`Timing`）から読んだ。

| 行の数 | 1秒あたりの決定 | 1秒あたりの対局 | エンジン ns | 新しい対局 ns | 行を書く ns | 方策 ns |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 215,919（209,523 から 222,799） | 544.1（528.3 から 563.8） | 1,434.3 | 117.3 | 2,835.4 | 90.2 |
| 64 | 211,025（208,614 から 211,343） | 527.5（519.9 から 530.9） | 1,400.6 | 114.2 | 3,132.4 | 88.5 |
| 1,024 | 183,324（181,826 から 183,656） | 415.3（413.0 から 416.6） | 1,427.7 | 103.9 | 3,834.9 | 86.9 |
| 8,192 | 127,486（123,229 から 134,268） | 10.9（10.7 から 11.2） | 2,374.7 | 6.2 | 5,339.1 | 120.8 |

8,192 行の 244 回の呼び出しでは、1局に約 400 回かかるので、対局がほとんど終わらない。1,500 回に延ばした1回（`batch speed 8192 1500 4`、前の load average `{ 10.69 14.02 16.66 }`）は `decisions_per_second=165108 games_per_second=361.3`、1決定あたりエンジン 1,680.9 ns、行を書く 4,173.2 ns だった。

行を書く時間の内訳（`batch parts 50000 <巡>`、5万の決定の状態を1回ずつ）: 観測 855.4 ns（621.7 から 1,045.6）、符号化 3,107.6 ns（2,749.1 から 3,999.9）、印 117.2 ns（33.6 から 127.3）。対局の始めの `Kinds::of` は1局あたり 57,099.8 ns（40,241.5 から 57,402.0）。エンジンだけ（`./target/release/examples/speed 10000 1000000 100000`、5種の王国、`legal()` と手の選びを含む）は1秒あたり 595,328 決定（560,231 から 616,932）、複製 84.8 ns、観測 452.4 ns（同じ状態を繰り返すので、上の 5 万の状態より速い）、`determinize` 638.4 ns だった。

Python（`cd python && uv run --locked python bench/speed.py --seed <巡>`）。方策は NumPy だけの一様（`dominion.policies.Uniform`）、配列は `out` で使い回す。「渡し」は `step` の呼び出しの時間からエンジンの3つの計時を引いたもので、Python の包み（行動の確かめ、配列の確かめ）、11 個の配列を借りること、GIL を外すことを含む。

| 行の数 | 1秒あたりの決定 | 1秒あたりの対局 | 計 ns | 方策 ns | エンジン ns | 新しい対局 ns | 行を書く ns | 渡し ns |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 43,438（42,991 から 43,828） | 109.2（107.3 から 110.2） | 23,021.1 | 6,981.9 | 1,561.6 | 117.8 | 2,949.8 | 10,228.7 |
| 64 | 86,377（86,015 から 87,453） | 216.7（214.9 から 220.1） | 11,577.1 | 5,627.6 | 1,689.9 | 136.4 | 3,820.3 | 233.2 |
| 1,024 | 96,775（94,860 から 97,473） | 220.4（213.4 から 220.8） | 10,333.2 | 4,866.5 | 1,466.0 | 104.4 | 3,869.0 | 21.9 |
| 8,192 | 80,986（80,525 から 95,596） | 6.4（5.5 から 7.7） | 12,347.8 | 5,736.9 | 1,963.2 | 4.2 | 4,549.0 | 14.0 |

8,192 行を 1,500 回（`bench/speed.py --sizes 8192 --decisions 12288000 --seed 4`、1回、前の load average `7.76 12.48 15.86`）は、1秒あたり 87,196 決定、190.6 局だった。

1局の取っ手を Python から呼ぶ時間（同じ `bench/speed.py`、記録した対局の手を再生する 40 万回の `step` と、対局の途中の状態での各 10 万回）:

| 呼び出し | ns |
|---|---:|
| `step` | 1,389.7（1,378.9 から 1,509.6） |
| `clone` | 420.9（399.2 から 426.8） |
| `observe` | 2,510.4（2,442.8 から 2,941.0） |
| `legal_mask` | 2,303.5（2,230.4 から 2,570.2） |
| `determinize` | 1,534.2（1,431.0 から 1,660.1） |
| 何もしない属性（`over`） | 40.6（40.4 から 41.5） |

何が上限か（測った部分から）:

- Rust の駆動では、行を書く時間が1決定の 61 から 70% で、その中では符号化が観測の約 3.6 倍である（部分の測定）。符号化は `known` を種類ごと区画ごとに呼ぶ。エンジンは 26 から 31%、新しい対局（準備と `Kinds::of`）は、対局のほとんど終わらない 8,192 行の短い実行を除いて約 2% である。8,192 行でエンジンと行を書く時間が延びる理由は測っていない。
- Python では、行の数が 64 以上なら NumPy の一様な方策が約半分（4.9 から 5.7 µs）で最も大きい。`rng.random` で1行 792 個の乱数を作るからである。次が行を書く時間（3.8 から 4.5 µs）、エンジン（1.5 から 2.0 µs）である。1行の時は渡しが 10.2 µs で最も大きい。1回の呼び出しの決まった費用で、64 行なら1決定あたり 233 ns、1,024 行なら 22 ns に薄まる。
- 取っ手の `step` 1,389.7 ns は、試作の 365.3 ns（Python から Rust の試作を1手進める費用、ADR 0008）の約 3.8 倍である。差はエンジンの1手の費用から来る。このエンジンの1決定は Rust の中で約 1.4 µs（上の表のエンジンの列）で、試作の 38.8 ns ではない。渡しの下限は、何もしない属性の 40.6 ns である。試作の値は別の日の別の負荷で、ここでは測り直していない。
- 1スレッドの値である。`step` は GIL を外すので、別のスレッドの Python は動けるが、このパッケージ自身は並べて進めない。

## エンジンに足りない読み手

この単位は `observe.rs` を書かない範囲にあり、`pub(crate)` のものを使わない約束なので、次のものは符号化に入っていない。学習側が要るなら、観測の単位が公開の読み手を足し、符号化の版を上げて欄を足す。

- ターンの数: Action、Buy、コイン、Potion の残り（`Turn::actions`、`buys`、`coins`、`potions`）。今の行からは、Buy の決定の合法手でどの山が買えるかが分かるだけである。
- プレイヤーのトークン（勝利点トークン、Debt、State、受け継いだカード）、保留効果、追加ターンの列、ランドスケープ、Boon と Hex の山。基本セットの対局では、どれも空か初期の値である。
- 対局の種類の一覧。今は全部のカード番号を調べる（上の「種類の欄」）。
- 区画ごとの全種類の枚数をまとめて返す読み手。今は種類ごと、区画ごとに `known` を呼ぶ。符号化は行を書く時間で最も大きい部分である（上の速さ）。そのうち `known` の呼び出しの分は、呼び出しが inline されて `sample` のプロファイル（1回、報告していない）でも分けられず、測っていない。
- 財宝の決定のまとめて出すモードの番号（`TreasureAnswer::PLAY_ALL_MODE`、今は `pub(crate)`）。Python の `dominion.policies.PLAY_ALL` は 0 を書き、テストが意味を確かめる。

## 限界と次の単位へ

- 呼び出しの間隔は、上の節のとおり方策が使ってはいけない情報である。守るのは方策を書く人で、型も検査も守らない。
- 行は、観測の公開の読み手が返すものだけを持つ。ターンの数、トークン、保留効果、ランドスケープは持たない（上の「エンジンに足りない読み手」）。
- 2人戦を前提にした形: `vp`、`discard_top`、`deck_position` の 2、区画の 14（プレイヤーごとの6区画の2人分と、Supply と廃棄置き場）、`seat`、`seat_a`、`score` と `outcome` の 2。エンジンも `Player::COUNT` が 2 である（ADR 0001）。3人以上を扱う時は、版を上げて形を変える。
- 試金石の単位が変えること: 準備が受け入れるカードが増えると、`random_kingdoms` の候補（`accepted_kingdom_cards`）は何もしなくても増え、Potion や Heirloom のような種類も `Kinds::of` が見つける。準備は種類が 63 を超える王国を拒む（ADR 0010）ので、行の欄は足りる。ランドスケープ、Boon、Hex、State は種類でないので、今の行に出ない。酒場マットと脇の区画の欄はすでにある。Possession のターンでは、行は選ぶ人（操る人）の観測で、`subject` が操られる人である。準備がまだ Possession を受け入れないので、この道は動かしていない。`batch::check` の `lossless` と `two_worlds` の対局は `selfcheck::random_kingdom`（基本セットの王国カード 26 種）から王国を作るので、二つの単位を合わせた木では、候補を試金石のカードまで広げて動かす必要がある。
- 終わらない対局: エンジンにターンの上限はない。両方が何も買わなければ対局は終わらない。`VecEnv` はそれを止めない。`dominion.play` は、決まった回数の呼び出しのあいだどの対局も終わらなければ `RuntimeError` にする（テスト `test_play_stops_when_no_game_ends`）。`turn_number` が `int16` に入らなくなると（32,767 を超えると）`encode` は panic する。
- 速さの単位へ: 行を書く時間の大半は、観測を作ることと、種類ごと区画ごとに `known` を呼ぶ符号化である（上の速さ）。区画ごとの枚数をまとめて返す読み手と、種類の一覧の読み手があれば縮む。`determinize` が見る人自身の決定でも合法手を確かめること（前の単位の申し送り）は、この単位でも変えていない。
- 一人のプレイヤーが見てよいログは、この単位でも定義していない。履歴をモデルに渡す単位が定義し、第3回のレビューの組で確かめる。
