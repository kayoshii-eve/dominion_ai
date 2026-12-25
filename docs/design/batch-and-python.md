# まとめて進める環境と Python パッケージ（M1）

学習側は Python で書く（[docs/brief.md](../brief.md)、[ADR 0008](../adr/0008-engine-language.md)）。この文書は、多くの対局を1回の呼び出しで進める環境（`engine/src/batch.rs`）、観測の数値の符号化（`engine/src/encode.rs`）、その上の Python パッケージ `dominion`（`python/`）の設計と、確かめていることと、測った速さを書く。エンジンの型と観測の意味は [engine-architecture.md](engine-architecture.md) にある。

ここに書く振る舞いはどれも動かしたもので、速さの数には測ったコマンドを添える。速さは共有のマシンで測った暫定の値である。

## 使い方

```python
import dominion as dm

env = dm.VecEnv(n=512, seed=1)            # 王国は対局ごとに、準備が受け入れるカードから10枚
batch = env.reset()
a, b = dm.policies.BigMoney(seed=2), dm.policies.Uniform(seed=3)
while True:
    actions = dm.act(batch, a, b)          # 各エージェントは自分が決める行だけを受け取る
    batch = env.step(actions, out=batch)   # 全部の対局を1手ずつ進め、同じ配列に書く
    ...                                    # batch.done の行で対局が終わり、新しい対局が入った

s = env.sample_game(0, seed=7)             # 0 行目の決める人が知ることから配った対局。探索はここから
s.step(int(s.legal_mask().argmax()))
```

方策は `policy(obs, mask) -> actions` の形の関数である。`obs` は決めるプレイヤーの観測（`int16`、1行の長さは `encode::LEN`）、`mask` は 792 個の行動のうち合法なもの（`bool`）で、答えは行動の番号である。方策がエンジンから受け取るのは、この2つだけである。

## 1人で打つ形（`dominion.solitaire`）

1段目の学習は1人で打つ。形と課題の組は [one-player-form.md](one-player-form.md) にある。`dominion.solitaire` は `VecEnv` の片方の席（エージェント B）を何もしない空席にして、学習者（エージェント A）の行だけを方策に渡す。

```python
from dominion import VecEnv, policies, solitaire

env = VecEnv(n=64, seed=1, kingdom=solitaire.SETS["First Game"])
result = solitaire.run(env, policies.BigMoney(seed=1), games=200, province_points=True)
print(result.summary())
```

受け渡すものは3つ。

- 方策が受け取るもの: 学習者が決める行の `obs` と `mask` の写し。行の数は呼び出しごとに違い、1 から `env.n` である。
- 方策が返すもの: 受け取った行ごとの行動の番号。
- 終わった対局が出すもの: `Ended`。対局の番号、上限で切れたか、得た枚数（`taken`）と同時に持った枚数（`held`）の Province の目標ごとの学習者のターン、3山の終わりのターン、学習者と空席の点を持つ。上限で切れた対局は点を持たず、3山の終わりには届かない。

自分で回すなら `Driver` を使う。`rows`、`obs`、`mask`、`game` が学習者の分で、`step(actions)` は全部の対局を1手進めて、終わった対局の一覧を返す。空席だけが決める時は `rows` が空で、`step` には空の整数の配列を渡す。対局の番号 k の `Ended` は、答えがその行だけで決まる方策なら、並べる数によらない。

`run` は、終わった順の最初の `games` 局を集める。どの対局が入るかは並べる数で変わり、短い対局に偏る。First Game の `piles`、2,000 局の3山の平均は、64、256、1,024 行で 34.82、34.73、34.59 だった（`python/` で `uv run --locked python examples/solitaire.py --games 2000 --rows <行の数> --seed 1 --learner piles`）。決まった対局の組を測るには、`Driver` で番号が N 未満の対局を全部終わらせて集める。

学習者のターンの数は追加ターンのない王国でだけ正しい。6組はそうだが、`Driver` は王国を確かめない。テストは `python/tests/test_solitaire.py` にある。

## 学習の環境（`dominion.solitaire_env`）

`SolitaireEnv(n, seed, kingdom, goal, limit)` は、`dominion.solitaire` の1つの目標を課題にして、PPO の経験を集める。上限 `limit` は自分のターンの数（既定 100）で、エンジンの `turn_limit` はその 2 倍にする。

```python
from dominion import policies, solitaire
from dominion.solitaire_env import Resolved, SolitaireEnv, advantages

env = SolitaireEnv(n=64, seed=1, kingdom=solitaire.SETS["First Game"], goal=2)
policy = policies.BigMoney(seed=1)
window = Resolved.concat([env.step(policy(env.obs, env.mask)) for _ in range(128)])
```

データの形は、決定に通し番号 `id` を付けた平らな配列である。`env.ids`、`env.game`、`env.obs`、`env.mask` は今答える決定（学習者のものだけ、1 から `n` 個）で、`step` は前の決定のうち結果が分かったものを `Resolved` で返す。`Resolved` は `id`、`game`、`reward`、`terminated`、`truncated`、`next`（同じ対局の次の決定の番号、課題の終わりなら -1）を持ち、各 `id` は1回だけ現れる。空席が打つ間の決定は結果が出ていないので、回しは対局ごとに多くて1つを次の区切りへ持ち越す。`advantages(resolved, values, gamma, lam, first_id)` は番号で引いた価値の配列から GAE と λ 収益を出し、区切りで後ろが切れた決定は次の決定の価値で継ぐ。

報酬の付く決定、課題の終わりと打ち切り、目標 1 の後の扱いは、モジュールの docstring にある。テストは `python/tests/test_solitaire_env.py` にある。

## 統括の決めたこと

### 1. 方策が受け取るものは観測だけから作る

- 符号化 `encode::encode` は `&Observation` を受け取り、`&State` を受け取らない。読むのは観測の公開の読み手（`viewer`、`decision`、`legal`、`result`、`phase`、`turn_player`、`turn_number`、`size`、`known`、`discard_top`、`deck_position`、`unknown`、`debt`、`landscapes`、`mouse`、`inherited`、`picked`、`answered`、`plays_owed`、`hand_shown`、`discard_shown`、`deck_shown` など、「符号化の表」の読み手の列にあるもの）だけである。`encode.rs` は `crate::kernel` の外に置いたので、`pub(in crate::kernel)` のものは見えない。
- `VecEnv` が書く行は全部、`batch::actor_row` を通る。1局の取っ手の `Game.legal_mask` も通る。`actor_row` は止まった決定の `actor`（選ぶ人）を読み、その人の観測を符号化し、合法手の印と `VecEnv` が答えを確かめる写し（`Offered`）を、その観測が並べた合法手から作る。相手のための観測は作らない。`Game.observe(viewer)` は `actor_row` を通らず、呼び出し側が渡す見る人の観測を符号化する（下の 9）。
- 行の種類の表（`Kinds`）も観測から作る（下の「種類の欄」）。

### 2. ログは方策に渡さない

`GameLog` も、その一部も、Python に渡らない。完全な記録を開発者が読む関数は作っていない。本当の状態を Python から読む道は、名前が `debug_` で始まる `VecEnv.debug_true_state(i)` と `Game.debug_true_state()`（Rust の `Debug` の文字列）、`VecEnv.debug_true_game(i, seed)`（本当の状態を持つ取っ手）と、王国と種から作る `Game(kingdom, seed)` である。後の2つは審判の持ち物で、持つ人は各エージェントにそのエージェント自身の席の `observe` だけを渡す（下の 9）。`debug_true_game` の古い名前 `VecEnv.game` はない（テスト `test_the_true_state_handle_has_a_debug_name_only`）。README、docstring、型の stub にも同じことを書いている。

### 3. 符号化（版 8）

- 版は定数 `encode::VERSION`（Python では `dominion.ENCODING_VERSION`）で、どの行も先頭に持つ。欄を動かすか、意味か大きさを変える時に上げる。版 3 の行（2,090 個）を版 8 の読み手に渡すと、`encode::Decoded::new` は先頭の版を読む前に、行の長さの検査（「an encoded row holds encode::LEN entries」）で止まる（テスト `a_row_of_another_length_is_refused`）。版 8 と同じ長さで版の数だけが違う行は、次の版の検査（「a row of another encoding version」）で止まる（テスト `a_row_of_another_version_is_refused`）。
- 1行は `int16` の 3,458 個（6,916 バイト）である。数はどれも整数のまま持つ。正規化、埋め込み、欄を落とすことは学習側の仕事である。
- カードは、全カードの表（783 種）ではなく、その対局の種類ごとの欄（最大 63）で持つ。欄 `j` は対局の種類をカード番号の小さい順に並べた `j` 番目で、`card` の欄がそのカード番号を持つ。同じカードの組の王国は、どの順で王国を作っても同じ並びになる。Way of the Mouse が脇に置くカードは王国の山を持たないので、種類の欄に入らない。そのカード番号は `mouse` の欄が直接持つ。
- 欠けのなさは、公開の読み手が返す値についてである。`encode::difference` は、行だけから全部の読み手の値を作り直し（`encode::Decoded`）、観測と比べて最初に違う読み手の名前を返す。比べるのは、どの区画、どのカード番号（0 から 782 の全部）、どの山札の位置（0 から 832）についても全部である。合法手は順まで比べる。

### 4. 行動

- 行動はエンジンの行動空間（モード 8、Stop、カード番号の順で 792 個、ADR 0010）の番号で渡す。合法手の印は毎回の行と一緒に渡す。合法でない行動は、行の番号と対局の番号を挙げたエラー（Python では `IllegalActionError`、`ValueError` の下位）になり、黙って飛ばさない。`step` は全部の行動を先に確かめてから対局を動かすので、エラーの時はどの対局も動かない。確かめる相手は、最後に書いた行が並べた合法手を `VecEnv` が別に持つ写しで、呼び出し側が自分の `mask` を書き換えても影響しない。
- `Offered` は観測の合法手の並び（`Observation::legal`）から作り、呼び出し側の `obs` を読み直さない。`actor_row` が `Written` として返す。
- エラーの後の一貫性: `Illegal`、`Shape`、`NotReset` は何も動かす前に返り、状態も配列も変わらない（テスト `an_illegal_action_names_its_row_and_game_and_moves_nothing` が状態と全配列の FNV を前後で比べる）。`Setup` と `Encode` は対局が動いた後に起きうるので、その時 `VecEnv` は全部の対局を捨て、`reset` まで `NotReset` を返す。古い `Offered` で答えを確かめる道はない（`a_step_that_fails_after_games_moved_leaves_no_game_until_reset`）。失敗した `reset` は走っている対局を捨てない（`a_reset_that_fails_to_set_up_a_game_leaves_the_running_games_alone`）。
- `reset` の前: `step`、`debug_true_game`、`sample_game`、`debug_true_state` は `RuntimeError`（「no games are running: call reset first」）を返す。`n`、`turn_limit`、`timing` は `reset` の前も働く（テスト `test_every_call_before_reset_works_or_raises_runtime_error`）。
- 例外の型: 範囲の外の整数は、`Game.step` と `VecEnv.step` では `IllegalActionError`（`i128` に入らない大きさの整数も）、`Game.observe`、`Game.determinize`、`card_name`、`game_seeds`、作る時の `n`、`seed`、`turn_limit` では `ValueError` である。整数でないもの（`bool` を含む）は `TypeError` である。型や形の違う配列は Python の層が `TypeError` か `ValueError` で断り、`dominion._core` を直接呼んでも Rust の側が型の違いを `TypeError`、長さの違いを `ValueError` で断る。
- 王国は10枚を名前で挙げる。ほかの枚数は `ValueError` で断る（`test_a_kingdom_names_ten_cards`）。準備の誤りは、Rust の `Debug` の文字列でなく、カードの名前と文で書く。
- `dominion.join` は整数でない答えを `TypeError` で断る。`dominion.act(..., with_ids=True)` は方策に行の番号と対局の番号も渡す（記憶の鍵であり、モデルの入力ではない）。`Batch.agent_outcome` と `Batch.agent_score` はエージェントの順の結果である。`import dominion as dm` で `dm.layout` と `dm.policies` が使える。

### 5. 席

- エンジンは最初のターンをいつもプレイヤー 0 に与える（[engine-architecture.md](engine-architecture.md) の「実行のループの単位で決めたこと」）。各行の `seat` は決める人（0 が先手）である。
- Possession のターンでは、操る人がどの決定もする（[docs/rules/turn-structure.md](../rules/turn-structure.md) の手順 1.5）ので、行は操る人の観測で、`seat` と `viewer` は操る人、`subject` と `turn_player` は操られる人である。`actor` が `turn_player` と違い、`subject` が `turn_player` と等しい行が、操られたターンの決定である。操る人が自分への Attack に答える決定は、ふつうの Attack と同じに見える。Outpost のターンの決める人はターンのプレイヤーである。
- 対局 `g` でエージェント A が座る席 `seat_a` は `game_seeds(seed, g)` が決める。対局の番号が1つ進むごとに入れ替わり、始まりの席は種の1ビットで決まる。呼び出し側が何もしなくても、A は1局おきに先手になる。
- `dominion.split` は行を `seat` で A と B に分け、`dominion.join` は2つの答えを1つの行動の列に戻す。どの行もちょうど1回答えないと `ValueError` になる。`dominion.act` は、各エージェントにその行の `obs` と `mask` の写しだけを渡す（操られるターンの行は操る人のエージェントが受け取る）。`dominion.play` は指定した局数が終わるまで進め、エージェントごとの結果を席で数える（誰が最後に決めたかは読まない）。
- README のプレイヤーごとの遷移の例は、行を `(game, seat)` で鍵にする。操る人の遷移は、自分のターンの最後の行から操られるターンの最初の行へ、その中で、外へ続き、報酬は 0 である。同じエージェントが2つ続けて決めるターン（自分のターンと、自分が操るターンまたは Outpost のターン）は1本の列になる。操られる人はそのターンに何も決めないので、その人の遷移の1本がそのターンをまたぐ。

### 6. 結果

- 対局を終えた `step` の行は `done` が真で、`score`（席ごとの勝利点）と `outcome`（席ごとに勝ち 1、引き分け 0、負け -1）、`ended_game`（終わった対局の番号）、`ended_seat_a` を持つ。`done` でない行では、これらは 0 である。
- 終わった対局の最後の位置は返さない。両方のプレイヤーに見える最後の Supply と廃棄置き場だけを、`ended_card`、`ended_supply`、`ended_trash`（どれも行ごとに 63 個）で返す。`ended_card` は終わった対局の種類のカード番号で、その対局の行の `card` の欄と同じ並びである。`ended_supply` は同じ添字の種類が Supply に残した枚数である。Supply に山のない種類（Pooka の対局の Cursed Gold など）も 0 で、尽きた山と区別が付かない。空の山を数える時は、対局の初めの行で Supply に札があった種類だけを数える。行はすでに次の対局を見せるので、`card` の欄とは対応しない。`ended_trash` は同じ添字の種類が廃棄置き場にある枚数である。どれもターンの上限で終わった対局でも返す。`done` でない行では、`ended_card` は -1、`ended_supply` と `ended_trash` は 0 である。
- 勝ち負けはエンジンの `GameResult::winner` から作る。勝利点が多い方が勝ち、同点ならターンの少ない方が勝ち、ターンも同じなら引き分けである（Dominion2nd の PDF 6 ページ目）。2人戦では先手のターンが後手より少なくなることはないので、同点で先手が勝つことはない。
- 終わった対局の行には、種の列の次の対局がすぐに入る。行が新しい対局を取る順は、行の番号の小さい順である。
- ターンの上限で終わった対局（`ended_limit` が真）の `score` と `outcome` は、打ち切った時の点とその勝ち負けである（下の 11）。規則で終わった対局ではないので、結果として数えるかは呼び出し側が決める。`dominion.Tally` は数えない。勝ち、引き分け、点、勝率、平均の点を点のついた対局（`games - limited`）だけで数え、上限で終わった対局は専用の行にだけ出す。点のついた対局がなければ、勝率と平均の点は 0 でなく `-` と出す。表の行は、点のついた対局で数えるか（`scored games going first`、`Tally.scored_first`）、見出しの `games N, S scored` と専用の行でそうでないと言うか、のどちらかである。`Tally.add` の `limited` は必須で、名前でしか渡せない。README のプレイヤーごとの遷移の例は、上限で終わった対局の最後の遷移を作らない。

### 7. `auto_single`

呼び出し側が作る時に選ぶ（`VecEnv(..., auto_single=True)`、既定は真）。真の時も、合法手が1つの決定が返ることがある（[docs/rules/turn-structure.md](../rules/turn-structure.md) の A1。前のターンが決定を1つも返さなかったターンの最初の決定）。パッケージはそれをそのまま渡す。偽の時は、合法手が1つの決定も全部返る。

### 8. 再現

約束すること:

- 同じ種、同じ行の数、同じ答えなら、`reset` と毎回の `step` が書く配列は、全部がバイト単位で同じになる。
- 対局 `g` の王国、偶然の結果、席は `game_seeds(seed, g)` だけから来る。対局 `g` に同じ答えを返せば、行の数がいくつでも、どの行に入っても、対局 `g` の行の並びと結果は同じになる。答えがその対局の行だけで決まる方策（対局ごとの乱数で選ぶものなど）なら、この条件を満たす。

約束しないこと: 行の数が違う時の、ある呼び出しの配列全体（どの対局がどの行にいるかが違う）。行の数をまたいで1つの乱数を使う方策の答え。

### 9. 1局の取っ手

`dominion.Game` は、状態、自分の偶然の源、種類の表を持つ。

- 作る: `Game(kingdom, seed, auto_single=True, turn_limit=1000)`、`VecEnv.debug_true_game(i, seed)`（`i` 行目の対局の本当の状態の写し）、`VecEnv.sample_game(i, seed)`（`i` 行目の決める人が知ることから見えない札を配った対局。`determinize` と同じ配り方）。探索は `sample_game` から始める。
- 王国と種から作った取っ手と `debug_true_game` の取っ手は本当の状態を持つ。審判の持ち物で、持つ人は各エージェントにそのエージェント自身の席の `observe` だけを渡す。
- `clone(seed)`: 写し。偶然の源は `seed` から新しく作る。本当の対局の偶然の源を写さないので、写しを進めても本当の対局の未来の引きは読めない。`debug_true_game` と `sample_game` も同じ理由で種を取る。
- `observe(viewer)`: 行と同じ配列 `(obs, mask)`。`mask` は `viewer` が決める人の時だけ印を持つ。
- `legal_mask()`: 決める人の合法手。決める人自身の観測が並べるものである。
- `step(action)`: 合法でなければ、または行動の空間の外の整数なら `IllegalActionError`（メッセージは行の番号を挙げる）、整数でないもの（`bool` を含む）は `TypeError`、終わった対局なら `GameOverError`（`RuntimeError` の下位）。どの時も状態は変わらない。進めた後でターンの番号が `turn_limit` を超えたら、取っ手はそこで終わる（下の 11）。
- `result`: 終わった後は `((席ごとの点), (席ごとの勝ち負け), ターン, ended_limit)`。上限で終わった対局では、打ち切った時の点、その勝ち負け、上限を超えたターンの番号、`True` である。
- `determinize(viewer, seed)`: `viewer` の観測から見えない札を一様に配った新しい取っ手。進められる。その偶然の源は、配った後の `seed` の列の続きである。`viewer` が決める人でない時、写しの合法手は本当の対局と違うことがある。探索は写し自身の `legal_mask()` で進める。
- 本当の状態の見えない札は、`debug_true_state()` のほか、本当の状態を持つ取っ手の `observe` でも読める。どちらの `viewer` の観測も作れるからである。ある見る人のための探索は、`sample_game` か `determinize` した取っ手の上で行う。

### 10. スレッド

- `VecEnv.reset` と `VecEnv.step` は、配列を借りた後で GIL を外して進める（`Python::detach`）。スレッドのプールは作らない。速さは1スレッドで測った。1局の取っ手の呼び出しは短いので GIL を外さない。
- テスト `test_step_releases_the_gil` がすること: 別の Python のスレッド（`Ticker`）が時刻を数え続け、主スレッドが `step` を1回呼ぶ。`step` の壁の時間 `[start, end]` は使わない。エンジンが自分で数えた時間（`env.timing()` の `engine_ns`、`start_ns`、`write_ns` の増え、`native`）を使う。`native` は、呼び出しの中で GIL を外している部分の長さの下限である。呼び出しのそれ以外の時間 `slack = (end - start) - native`（写し、確かめ、GIL を取り戻す待ち、主スレッドが呼び出しの前後で止まった時間）を両端から引いた窓 `[start + slack, end - slack]` は、主スレッドがどこで止まっても、GIL を外している部分の中に入る。GIL を持ったままの実装では、この窓に別のスレッドの印は1つも打てない。窓の前半と後半の両方に印があれば、GIL を外している証拠で、最初にそういう `step` があれば通る。印がなく、直後に主スレッドが同じ長さだけ眠るだけの対照（同じ窓の幅）では同じスレッドが前半と後半の両方に印を打った時は「空振り」で、4回空振りして通る `step` がなければ落ちる。窓が 0.02 秒より短い `step`（主スレッドが呼び出しの前後で止まった）と、対照でもスレッドが走らなかった `step`（機械がスレッドを動かさなかった）は決める材料にならず、10回で決まらなければ、種類を数えて出す skip になる。このテストが示すのは、窓の前半と後半のそれぞれで GIL を外していたことで、窓の全体で外していたことではない。適用のループの間は GIL を持ち、行を書く間だけ外す誤りは、後半と前半の一部に印が打たれれば通りうる。大きさは `sized_rows` が、1つの環境の3回の `step` の中央値が 0.15 秒以上になる行数まで 2 倍にして決める（1回の止まりでは決まらない）。65,536 行でも届かない速いマシンは、中央値が 0.05 秒以上ならそのまま測り、それ未満なら skip する。落とさない。
- 使い方の決まり: 1つの環境は1つのスレッドから使う。呼び出しに渡す配列（`actions` と `out` の全部）は、呼び出しが返るまで別のスレッドから書いてはいけない。書くことは、このパッケージの対応の外である。エンジンは出力の配列を可変のスライスとして持つので、2つめの書き手は Rust のメモリモデルではデータ競合で、結果を約束しない。測ったこと（約束ではない）: テストで、別のスレッドが `actions` や `obs` の列を `step` の間ずっと書いても、落ちることも、対局が食い違うことも見なかった（`step` は、答えを確かめる前に層ごとに写した `actions`、つまり Python の層で1回、ネイティブの層でもう1回（1回の `VecEnv.step` で2回）と、`VecEnv` が自分で持つ合法手の写し（`Offered`）だけから進めるので、確かめた答えと進めた答えは同じだった。`obs` と `mask` を書かれても、次の `step` が受け入れる答えは変わらなかった）。保証しないもの: 書かれた後の `out` の中身（エンジンの行が上書きするか、書かれた値が残るか）、写す最中に書かれた `actions` がどの値の組になるか（合法でない行があれば `IllegalActionError` で何も動かさず、全部が合法ならその写しで進める）。「何も安全でないことは起きない」とは書かない。
- `actions` を呼び出しの中で書く別のスレッド: `NativeVecEnv.step` は最初に答えを `Vec` に写し、Python の層も `np.array` で写してから確かめる。確かめた後で呼び出し側の配列を読み直す実装は、書かれた答えを適用して panic する（`PanicException`）。写しが呼び出し側の配列と別であることは、Python の層では競合なしで示せる（`test_the_checked_actions_are_a_private_copy_of_the_callers_array`）。ネイティブの層では競合なしに示せない。写しと適用の間は GIL を外した Rust の中で、Python からそこに挟める場所がない（`python/rust/lib.rs` に呼び出しの間に走るものを足せば示せるが、足さない）。呼び出しが返った後に配列を書き換えても、写しが先にあったことは見えない。だから、2つの競合のテスト `test_a_thread_writing_actions_during_a_step_cannot_make_it_apply_what_it_did_not_check[python|native]` は、書き込みが効く時間に着いたかを、その回に測ったもので決める。(1) `step` が `IllegalActionError` を返した: 書き込みが写しより前に着き、写しが半分書き換わった。正しいコードの正しい挙動で、書くスレッドが `step` の終わりまでに書き始めていたことを確かめた上で skip する（書いていないのに断ったなら、落ちる）。(2) `step` が返った: 書くスレッドの最初の1周が終わった時刻 `landed` が `start` にエンジンが適用に使った秒（`engine_ns` の増え）を足した時刻以下なら、最後の行はその後で適用された。呼び出し側の配列を読み直す実装は、その行に書かれた答えを適用して panic する。この時だけ、全部の配列が誰も書かない `step` と等しいことを確かめて通る。それより遅い書き込みは skip し、時刻を出す。
- `obs` を書く競合のテスト `test_a_thread_writing_obs_during_a_step_cannot_change_what_the_next_step_accepts`: 「`Offered` を符号化の直後に行から読み直す」誤りは、書き込みが行ごとの短い間（符号化してから読み直すまで）に当たった時だけ現れる。書くスレッドが行の書き込みの間に終えた完全な1周の数が `OBS_PASSES`（60）に届いた時だけ、次の `step` が受け入れる答えを確かめる。行の書き込みの間は、`end` からエンジンの書き込みの秒を引いた時刻と、`start` に適用と書き込みの秒を足した時刻の間で、呼び出しの中の書き込みの段階に必ず入る。それより周が少なければ skip し、数を出す。このテストが示すのは、その段階の間ずっと書いていたスレッドが次の `step` の答えを変えなかったことで、あらゆる瞬間に書いたことではない。それはどのテストにも示せない。`step` が返った後で書いても `Offered` が変わらないことは、競合のない `test_answers_are_checked_against_what_the_engine_offered_not_the_caller_s_arrays` が示す。
- skip が意味すること: この3種のテストは、別のスレッドが正しい時に動くことを要る。その回に測ったもので「効く状況が作れたか」を決める。通るのは、状況を見て、コードが正しく振る舞った時だけ。落ちるのは、状況を見て、コードが誤って振る舞った時だけ。機械が状況を与えなかった時（止まったプロセス、動かなかったスレッド、短すぎる `step`）は、決めずに skip し、測ったものを理由に出す。skip は「正しい」でも「誤り」でもない。CI の Python の確かめは `pytest -q` で、`pyproject.toml` の `addopts = "-rfEs"` が skip の理由を行ごとに印字し、落ちたテストと誤りの出たテストも短い要約に並べる。静かなマシンで1回の実行に skip が出たら、そのテストは役目を果たしていない。直す。

### 11. ターンの上限

- `VecEnv` と `Game` は `turn_limit` を取る。両方のプレイヤーのターンを合わせた番号の上限で、既定は 1,000（`dominion.DEFAULT_TURN_LIMIT`）、取れる範囲は 1 から `MAX_TURN_LIMIT` = 32,765 である。範囲の外は作る時に断る（Rust は `BatchError::TurnLimit`、Python は `ValueError`）。エンジンにはターンの上限がなく、両方が何も買わなければ、エンジンの決まりでは対局は終わらない。
- 上限の導き方: 行の `turn_number` と `turns` は `int16` で、32,767（`encode::MAX_TURN`）まで持てる。行を書くのはターンの番号が上限以下の対局だけである。1回の `step` はターンを多くて2つ進めて返る（規則 A1）ので、上限を確かめる時の対局はターン「上限 + 2」以下にいる。上限 + 2 ≤ 32,767 から、上限は 32,765 までである。この導き方は2つの仮定に立つ（`MAX_TURN_LIMIT` の docstring にも書いた）。(1) どの種類のターン（普通のターン、追加ターン、ほかのプレイヤーが操るターン）も、ターンの番号を1つだけ使い、2つ使うターンはない。行われずに列を出る追加ターン（2023 年のエラッタの制限）は番号を使わない。(2) 規則 A1 がどの種類のターンにも成り立ち、1回の `step` が決定を返さないターンを通るのは1つまでで、2ターンを超えて進まない。2つとも `turn.rs` と turn-structure.md の A1 から成り立ち、テストが確かめる。`a_step_runs_at_most_two_turns_with_auto_single_on_and_off` は、`auto_single` の真と偽で1回の呼び出しが進めるターンが 2（偽なら 1）を超えないこと、`a_step_through_an_outpost_turn_a_lapsed_turn_and_a_possessed_turn_starts_two_turns` は、手で作った最悪の場合（Copper と Curse の山を空にし、P1 の札をなくし、どの決定も Stop だけにした盤面で、Outpost のターンと Possession のターンを1回の `step` で通る場合と、予約した Outpost のターンが行われずに列を出て Possession のターンを通る場合）でも始めるターンが 2 であることである。`batch turns <局数> <行の数> <種> [候補の数]` は、1回の `step` が始めたターンの数の分布を数え、`widest` が最大を出す（2 を超えると失敗する）。ターンの種類を足す単位は、2つの仮定を確かめ直し、最大の上限のテストを木に入れて動かす。
- 最大の上限のテスト `a_game_at_the_largest_limit_ends_before_the_encoding_overflows` と `a_game_with_extra_turns_at_the_largest_limit_ends_before_the_encoding_overflows`（Rust。後者は Possession と Outpost を入れた王国）、`test_a_handle_at_the_largest_limit_ends_before_the_encoding_overflows`（Python）は、上限 32,765 で対局を上限まで進め、符号化の誤りなしに上限で終わることを確かめる。それでも、符号化があふれた時は panic でなく値（`encode::EncodeError`）を返す（`a_turn_number_past_the_encoding_is_an_error`）。
- 終わり方: `step` で進めた後、対局がエンジンの決まりで終わっていなければ、決める人の観測のターンの番号を読み、上限を超えていればそこで終える。その行は `done` が真、`ended_limit` が真で、次の対局の最初の決定を持つ。`Ended::limit` も真になる。上限を確かめるのは進めた後だけで、新しい対局の最初の決定はそのまま書く。
- 点: 上限で終えた対局の `score` は、打ち切った局面にエンジンの採点（`turn::score`）をかけた値である。`outcome` はその点だけで決める（`batch::cut_result`）。打ち切った対局は規則で終わっていないので、手番の少ない方が勝つという同点の決め手は使わない。同点は、上限がいくつでも、どのターンで打ち切っても、引き分けである。`dominion.Tally` は上限で終わった対局を `limited` に数え、勝ち、引き分け、点に入れない。
- 1局の取っ手: `Game.step` も進めた後に同じ確かめをする。上限で終わった取っ手は `over` が真、`decision` が `None` で、`step`、`legal_mask`、`observe` は `GameOverError` を返す。`clone` と `determinize` は印を写す。`observe`、`clone`、`determinize`、`result` は値を返す。この確かめのため、取っ手の `step` は毎回、決める人の観測を1つ作る。
- `dominion.play` は、決まった回数の呼び出しのあいだどの対局も終わらなければ `RuntimeError` にする（テスト `test_play_stops_when_no_game_ends`）。上限があるので、この誤りは `patience` が上限に比べて小さい時だけ起きる。

### 12. 王国の一覧

- `VecEnv(..., kingdoms=[[10枚の名前], ...])` は、対局ごとに一覧から1つを引く（Rust は `ListedKingdoms`）。どの項目も同じ確率で、同じ王国を2回書けば2倍出る。一覧にない王国は引かない。学習に使う王国と、評価のために取っておく王国を分けるためのものである。`kingdom`、ランドスケープ、Trait とは一緒に渡せない。
- 引く王国は `game_seeds(seed, g)` の王国の種だけで決まるので、「再現」の約束はそのまま成り立つ。
- 一覧の王国は、環境を作る時に全部を1回ずつ準備して確かめる。断る時は `ValueError` が何番目の王国かを言う。

### 13. 局面を置く

- `VecEnv.place(rows, games, seeds, out)` は、`rows[j]` の行の対局を、`games[j]` の局面に替える。前の対局は結果なしに捨てる。取っ手は読むだけで、動かさない。
- 隠れた札は、決める人の観測から配り直す。`games[j].determinize(決める人, seeds[j])` と同じ状態と同じ偶然の源になる。決める人が知っている札（見た山札の位置、手札に入るのを見た札）はその場所に残る。だから行は、種が何でも、元の局面で決める人が見る行とバイト単位で等しく、取っ手が本当の状態を持っていても、相手の手札は漏れない。
- 書くのは、置いた行の `obs`、`mask`、`seat`、`seat_a`、`game` だけである。`done`、`score` などは、直前の `step` でその行の対局が終わった記録なので残す。`place` の前に読んでも後に読んでもよい。ほかの行は配列も対局も動かない。
- 置いた対局の番号は `dominion.FIRST_PLACED_GAME` から、渡した順に付ける。`reset` で最初に戻る。種の列の番号と重ならないので、番号を記憶の鍵にしている方策は混ざらない。`seat_a` は `game_seeds` がその番号に返す席で、1つおきに入れ替わる。置いた対局が終わると、その行には種の列の次の対局が入る。
- 断るもの: ない行、2回書いた行、長さの違い、環境の `turn_limit` を超えた局面、`auto_single` の違う対局は `ValueError`、終わった対局は `GameOverError`、`reset` の前は `RuntimeError`。どの時も何も変わらない。王国の一覧（上の 12）は、置く局面を制限しない。

## 種類の欄

`Kinds::of(&Observation)` は、対局の種類の一覧（`Observation::kinds`）のうち、観測がどこかに置くか数えるものを、カード番号の順に並べる。対局の札はどれも、どこかの区画にあるか、相手の `unknown` に入るので、外れるのは Way of the Mouse の脇の札だけである。種類は対局の途中で変わらないので、`VecEnv` と `Game` は対局の始めに1回だけ求めて持ち、写しにも渡す。

## 符号化の表

型はどれも `int16` である。位置は行の中の先頭からの番号で、形は Python の `dominion.layout.get(obs, name)` が返す形である。

| 名前 | 位置 | 形 | 意味 | 読み手 |
|---|---|---|---|---|
| `version` | 0 | () | 符号化の版。今は 8 | `encode::VERSION` |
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
| `turn_number` | 17 | () | ターンの番号（最初のターンが 1）。Outpost の追加ターンと、ほかのプレイヤーが操るターンも、1つずつ番号を使う。番号の偶奇は誰のターンかを示さない | `turn_number` |
| `discard_top` | 18 | (2,) | 各プレイヤーの捨て札の一番上のカード番号。なければ -1 | `discard_top` |
| `debt` | 20 | (2,) | 各プレイヤーの Debt トークンの数（プレイヤーの順） | `debt` |
| `landscapes` | 22 | (6,) | 対局のランドスケープ（Event と Way）のカード番号をカード番号の小さい順に。最後の次から -1 | `landscapes` |
| `mouse` | 28 | () | Way of the Mouse が脇に置いたカードのカード番号。Way のない対局は -1 | `mouse` |
| `inherited_bought` | 29 | (2,) | プレイヤーが Inheritance を買っていれば 1（プレイヤーの順） | `inherited` |
| `inherited_card` | 31 | (2,) | 買ったプレイヤーの Estate のトークンの下のカード番号。買っていない時と、置ける札がなかった時は -1（プレイヤーの順） | `inherited` |
| `kinds` | 33 | () | 対局の種類の数 | `known`、`unknown` |
| `size` | 34 | (16,) | 区画ごとの枚数 | `size` |
| `card` | 50 | (63,) | 種類の欄ごとのカード番号（小さい順）。`kinds` より後は -1 | `known`、`unknown` |
| `known` | 113 | (16, 63) | 区画ごと、種類の欄ごとに、見る人がそこにあると知っている枚数 | `known` |
| `unknown` | 1121 | (63,) | 相手の札のうち、手札、捨て札、山札のどこにあるかが見る人に分からない枚数 | `unknown` |
| `deck_position` | 1184 | (2, 832) | 各プレイヤーの山札の上からの位置。分かればカード番号、分からなければ -1、山札の長さより後は -2 | `deck_position` |
| `legal` | 2848 | (128,) | 合法手の行動の番号を、エンジンが並べた順に。`legal_len` より後は -1 | `legal` |
| `turn_actions` | 2976 | () | 進行中のターンに残る Action の数（255 まで） | `actions` |
| `turn_buys` | 2977 | () | 残る Buy の数（255 まで） | `buys` |
| `turn_coins` | 2978 | () | 使えるコイン | `coins` |
| `turn_potions` | 2979 | () | 使える Potion の数（255 まで） | `potions` |
| `turn_bought` | 2980 | () | このターンに何か買っていれば 1（もう財宝を出せない） | `bought` |
| `turn_kind` | 2981 | () | 0 はふつうのターン、1 は Outpost の追加ターン、2 は Possession のターン | `outpost_turn`、`possessed_turn` |
| `previous_turn_same_player` | 2982 | () | 1つ前のターンも手番のプレイヤーのものなら 1 | `previous_turn_same_player` |
| `outpost_played` | 2983 | () | このターンに Outpost 自身の指示を実行していれば 1。Outpost を Way として使っただけなら 0 | `outpost_played` |
| `no_action_buys` | 2984 | () | Deluded がこの Buy フェイズに効いていれば 1（Action を買えない） | `no_action_buys` |
| `envious_treasure` | 2985 | () | Envious がこの Buy フェイズに効いていれば 1（Silver と Gold が 1 コイン） | `envious_treasure` |
| `cleanup_draw` | 2986 | () | このターンの Clean-up で引く枚数 | `cleanup_draw` |
| `turn_played` | 2987 | (63,) | このターンに種類ごとの欄の札を使った回数（255 まで） | `plays` |
| `mouse_played` | 3050 | () | このターンに Way of the Mouse の脇の札を使った回数。Way のない対局は 0 | `mouse`、`plays` |
| `pile_trait` | 3051 | (63,) | 種類の欄の山に付いた Trait のカード番号。なければ -1 | `traits` |
| `coffers` | 3114 | (2,) | 各プレイヤーの Coffers の数（プレイヤーの順） | `coffers` |
| `villagers` | 3116 | (2,) | 各プレイヤーの Villagers の数 | `villagers` |
| `favors` | 3118 | (2,) | 各プレイヤーの Favors の数 | `favors` |
| `minus_card` | 3120 | (2,) | -1 Card のトークンを持っていれば 1 | `minus_card` |
| `minus_coin` | 3122 | (2,) | -1 コインのトークンを持っていれば 1 | `minus_coin` |
| `journey_face_down` | 3124 | (2,) | 旅トークンが裏なら 1 | `journey_face_down` |
| `projects` | 3126 | (2,2) | 各プレイヤーがキューブを置いた Project のカード番号（昇順）。余りは -1 | `projects` |
| `artifacts` | 3130 | (5,) | Flag、Horn、Key、Lantern、Treasure Chest の持ち主。いなければ -1 | `holder` |
| `picked` | 3135 | (63,) | 集合を1枚ずつ選ぶ決定で、決める人が種類の欄の札をすでに選んだ枚数。選んだ札はまだ元の区画に数える | `picked` |
| `answered` | 3198 | (6,) | 決める人が、尋ねている効果の中で、モード 0 から 5 をそれぞれ何回選んだか（Sentry の1枚目の行き先）。決める人でない方の行では 0 | `answered` |
| `plays_owed` | 3204 | (63,) | 途中の効果が、種類の欄の札をこの後にもう何回使うか（Throne Room の2回目） | `plays_owed` |
| `owed_at` | 3267 | (63,) | 残っている使用のうち次の 15 回の、どれが種類の欄の札か。前に `i` 回の使用がある使用が `i` 番目のビット | `plays_owed` |
| `hand_shown` | 3330 | (63,) | 見る人の手札のうち、そこにあると相手が知っている枚数 | `hand_shown` |
| `discard_shown` | 3393 | (63,) | 見る人の捨て札のうち、そこにあると相手が知っている枚数 | `discard_shown` |
| `deck_shown` | 3456 | (2,) | 各プレイヤーの山札の上から 15 枚のうち、見る人でない方が見た位置。上から `i` 番目（0 から）が `i` 番目のビット | `deck_shown` |

区画の順（`size` と `known` の1つ目の軸）: 手札 P0、手札 P1、山札 P0、山札 P1、捨て札 P0、捨て札 P1、場 P0、場 P1、酒場マット P0、酒場マット P1、脇 P0、脇 P1、Supply、廃棄置き場、Possession廃棄置き場 P0、Possession廃棄置き場 P1（`dominion.layout.ZONES`）。フェイズの番号: 0 Start、1 Action、2 Treasure、3 Buy、4 Night、5 Cleanup（`dominion.layout.PHASES`）。行動の番号: モード `m` は `m`、Stop は 8、カード番号 `c` は `9 + c`（`dominion.FIRST_CARD`）。財宝の決定のモード 0 は、自動で出してよい財宝をまとめて出す（Q-0006、テスト `test_play_all_is_mode_zero_of_the_treasure_decision`）。

行と別に渡す配列:

| 名前 | 形 | 型 | 意味 |
|---|---|---|---|
| `mask` | (n, 792) | bool | 決める人の合法手 |
| `seat` | (n,) | uint8 | 決める人（0 が先手） |
| `seat_a` | (n,) | uint8 | この対局でエージェント A が座る席 |
| `game` | (n,) | uint64 | 行が見せる対局の、種の列の中の番号。`place` で置いた対局は `FIRST_PLACED_GAME`（2 の 62 乗）からの番号 |
| `done` | (n,) | bool | この `step` で行の対局が終わり、新しい対局が入った |
| `score` | (n, 2) | int16 | 終わった対局の席ごとの勝利点。`ended_limit` が真の行では、打ち切った時の点 |
| `outcome` | (n, 2) | int8 | 終わった対局の席ごとの勝ち 1、引き分け 0、負け -1。`ended_limit` が真の行では、打ち切った時の点での勝ち負け |
| `ended_game` | (n,) | uint64 | 終わった対局の番号 |
| `ended_seat_a` | (n,) | uint8 | 終わった対局で A が座った席 |
| `ended_limit` | (n,) | bool | 終わった対局はターンの上限を超えて打ち切られた |
| `ended_card` | (n, 63) | int16 | 終わった対局の種類のカード番号。種類がない添字と `done` でない行は -1 |
| `ended_supply` | (n, 63) | int16 | 終わった対局の最後の Supply の枚数。添字は `ended_card` と同じ |
| `ended_trash` | (n, 63) | int16 | 終わった対局の廃棄置き場の枚数。添字は `ended_card` と同じ |

`Batch.agent_outcome` と `Batch.agent_score`（どちらも (n, 2)）は、`outcome` と `score` をエージェントの順（列 0 が A）に並べ直したものである。

## 版 8

版 8 の行は、`encode::check_setup` が通す王国（Debt の Overlord、脇に札を置く Way of the Mouse、買った人ごとにトークンを持つ Event の Inheritance、山に付く Trait、持ち主のある Project と Artifact）を学習側が遊べる形で持ち、進行中のターンの残りと種類、各プレイヤーのトークンを持つ。基本セットの王国では、決定に要る事実で行に欠けるものは見つかっていない。同じ行で観測が違う決定は、[decisions.md](decisions.md) の 4 節がわざと残すと書くものだけである。

### 観測が読めるものと、行の欄

| 観測が読めるもの | 行の欄 |
|---|---|
| `mouse()`: Way of the Mouse が脇に置いたカード | `mouse` |
| `inherited(p)`: プレイヤー `p` が Inheritance を買ったか、トークンの下のカード | `inherited_bought`、`inherited_card` |
| ランドスケープの一覧（`landscapes()`） | `landscapes` |
| `projects(p)`: `p` がキューブを置いた Project | `projects` |
| `holder(a)`: Artifact の持ち主 | `artifacts` |
| 各プレイヤーの Debt（`debt(p)`） | `debt` |
| 各プレイヤーのトークン（`coffers(p)`、`villagers(p)`、`favors(p)`、`minus_card(p)`、`minus_coin(p)`、`journey_face_down(p)`） | 同じ名前の欄 |
| `size(Zone::PossessedTrash(p))`、`known(Zone::PossessedTrash(p), c)` | `size`、`known` の区画の15、16番目 |
| `actions()`、`buys()`、`coins()`、`potions()`、`bought()`、`cleanup_draw()` | `turn_actions`、`turn_buys`、`turn_coins`、`turn_potions`、`turn_bought`、`cleanup_draw` |
| `outpost_turn()`、`possessed_turn()`、`previous_turn_same_player()` | `turn_kind`、`previous_turn_same_player` |
| `outpost_played()`、`no_action_buys()`、`envious_treasure()` | `outpost_played`、`no_action_buys`、`envious_treasure` |
| `plays()`: このターンに使ったカードと、その回数 | `turn_played`、`mouse_played` |
| `picked()`、`answered()`: 決定の途中 | 同じ名前の欄 |
| `plays_owed()`: 途中の効果が残している使用（次に来るものが先） | `plays_owed`、`owed_at` |
| `hand_shown()`、`discard_shown()`、`deck_shown(p)`: 見る人でない方が知っていること | 同じ名前の欄 |
| `traits()`: Trait と、それが付いた山 | `pile_trait`（Trait のカード番号は `landscapes` にも入る） |
| Way の選択（`decision`、`legal`） | 欄を足さない。尋ねるのはターンの構造（フェイズ）、`step` は 2、合法手は Stop（札自身の手順）と Way のカード番号。テスト `a_game_with_a_way_is_accepted_at_setup_and_its_row_carries_the_way` が合法手の2つを確かめる |
| Event を買う答え（`legal`） | 欄を足さない。Buy の決定の合法手に Event のカード番号。テスト `the_event_is_a_buy_answer_in_the_legal_list` |

### 版 8 の欄の決め方

- 決定の途中は4つの欄が持つ。どの札にも共通の仕組みから作り、札のファイルは何も言わない。どれも、決める人の行にだけ値が入るか、公開である。
  - `picked` は種類ごとの枚数である。Cellar、Chapel、Militia、Poacher の途中は、選んだ札だけが違う。選んだ枚数の合計は、欄を足せば出る。
  - `answered` はモードごとの回数である。エンジンの実行のループが、札の決定にモードで答えるたびに数える（`engine/src/answers.rs`）。効果とは、札1枚の手順の1回の実行で、使用、発動した誘発、買った Event、受けた Boon と Hex のそれぞれが1つである。中で始まった別の効果の答えは混ざらず、それが終わると外側の回数に戻る。その効果に札の手順が残らなくなれば消える。選んだモードは、効果が動くまで相手に告げられないので、決める人の観測だけが持つ。
    - 札を選んだ答えは数えない。Remodel と Mine で廃棄した札は廃棄置き場と獲得できる札の一覧に、Artisan が獲得した札は手札に、Vassal と Library が尋ねる札は合法手にある。
    - モードの順は持たない。1つの効果でモードを3回以上尋ねる札（Scrap、Courtier）は、選んだ集合だけを使うので、回数で足りる。
  - `plays_owed` は種類ごとの回数である。`turn_played` からは決まらない。Throne Room が使った Vassal から Cellar を使う途中と、Vassal から使った Throne Room が Cellar を使う途中は、ほかの欄が `owed_at` を除いて全部等しく、残っているのは前が Vassal、後が Cellar である（テスト `a_row_holds_the_plays_a_throne_room_still_owes`）。
  - `owed_at` は残っている使用の順で、`deck_shown` と同じビットの形である。Throne Room 3枚と Vassal と Artisan では、残りが同じ2つでも、次が Vassal か Throne Room かで、山札に戻すとよい札が違う（テスト `a_row_holds_the_order_of_the_plays_owed`）。最初に来る位置だけを数で持つ形は、2種類が2回ずつ入り混じると順が決まらない。残りが 15 回を超えると、超えた分は回数だけになる。
- 尋ねている効果にほかに残っていることは、欄を足さない。Artisan の2つ目の指示は `asker` と `step` から、Militia であと何枚捨てるかは手札の枚数と `picked` から、Library であと何枚引くかは手札の枚数から、Sentry が見ている札は `deck_position` から出る。
- 待っている Merchant の効果も、欄を足さない。基本セットの Merchant は Action フェイズにだけ使うので、待っている数は、`turn_played` の Silver が 0 なら Merchant の回数、1 以上なら 0 である。財宝のフェイズに Merchant を使える札が入れば、この式は成り立たない。
- 相手が知っている自分の札は `hand_shown`、`discard_shown`、`deck_shown` が持つ。エンジンは、両方のプレイヤーが見た出来事（獲得、公開、一番上に見える捨て札）で札が動く時に印を付け、相手に見えない動きで印を下げる（`Zones::apply`）。印は公開の出来事だけの関数なので、本人も卓で数えられる。相手が本当は何を推したかではなく、証明できる枚数の下の端である。
- `deck_shown` の自分の山札の側は、Bureaucrat で置いた札のように相手も知っている一番上の札を示す。相手の山札の側は、相手が Sentry や Artisan の後に自分の山札の何枚目を知っているかを示し、札の種類は示さない。無作為な対局では、見た位置は上から 6 枚目までだった（基本セットの 202 万の決定で 4 枚目まで、全部の札の 288 万の決定で 6 枚目まで）。15 枚より深い位置は持たない。

- 数は整数のまま持つ。プレイヤーごとの欄は、見る人を先にせず席の順（P0、P1）に並べる（`vp`、`discard_top`、`deck_position`、`size` と同じ）。「ない」は -1 である。
- Debt、ランドスケープの欄も公開である。Debt、ランドスケープ、脇に置いたカード、トークンの下のカードは、どちらのプレイヤーにも見えるので（`observe.rs` の読み手の説明）、行の持つ情報は見る人の観測が持つものを超えない。読み手 `debt` と `landscapes` は、観測の持つ公開の状態をそのまま返す。`State` は触らない。
- 位置: ランドスケープと Debt の欄は `discard_top` の直後、`kinds` の前にある。ターンと Trait の欄は `legal` の後ろにあり、`deck_position` は両方の山札の 832 位置ずつを持つ。行は位置でなく `dominion.layout` の名前で読む。
- ターンの欄はどれも公開で、両方の席の行が同じ値を持つ（テスト `a_row_holds_each_field_of_the_turn_for_both_players` と `both_players_rows_hold_the_turn_at_every_decision_of_played_games` が、状態の値と比べる）。誰が決めるかは `turn_kind` と `turn_player` から出る（Possession のターンは、手番でない方が決める）。
- 上限: `turn_actions`、`turn_buys`、`turn_potions`、`turn_played`、`mouse_played` はエンジンが 255 で止める。`turn_coins` はエンジンが 65,535 まで数え、行は 32,767 まで持つ。超えた時は、折り返さずに `EncodeError`（「the turn's coins」）を返し、`VecEnv` は全部の対局を捨てる。そういうターンが起きるかは調べていない。
- `mouse_played` が別の欄なのは、Way の脇の札が王国の山を持たず、種類の欄に入らないからである。
- `pile_trait` が山ごとに1つの数で足りるのは、準備が1つの山に2つの Trait を付けることを拒むからである。
- 行に入れないターンの値は、A1 の印（`returned`、`return_first`）だけである。エンジンが次の決定を返すかを決める帳簿で、卓の事実ではない。
- `landscapes` は、対局のランドスケープのカード番号を小さい順に並べ、残りは -1 である（種類の欄と同じ規則。王国を作った順に依らない）。長さは 6 で、エンジンの一覧の容量と同じである。準備が受け入れるランドスケープは、`setup.rs` の `RUNS` に行があるものである。符号化は、そのうち勝利点トークンを与えるものを拒み、ほかは持てる。
- `inherited_bought` は 1 か 0、`inherited_card` はトークンの下のカード番号で、買っていない時と、置ける札がなかった時は -1 である。2 つに分けたのは、「買った、札はまだない」と「買っていない」を 1 つの欄の符号で分けると、`deck_position` の -1 と -2 の意味（「位置が知られていない」「山札の先」）に、3 つ目の意味を重ねることになるからである。買った人が札を選ぶのは、買ったあとの次の決定で、その間の行は `inherited_bought` が 1、`inherited_card` が -1 である（テスト `a_game_with_inheritance_is_accepted_at_setup_and_its_row_carries_the_purchase`）。
- Estate がどのターンに Action の札になるかは、行から読める。`inherited_bought[turn_player]` が 1 のターンだけである。
- `check_setup` はランドスケープ（Way、Event、Trait、Landmark）を拒まない。ただし、選んだ山の列がない Obelisk と、勝利点トークンを与える札のある対局（Tomb、Chariot Race、Sacrifice、Dominate、Ritual、Wedding、Salt the Earth、Monument、Bishop、Collection、Groundskeeper。Chariot Race は Way of the Mouse の脇の札でも）は、トークンの列がないので拒む（`SetupError::NotEncoded`）。Event の Asceticism のある対局は、払うと決めた数の列がないので拒む。Event の Desperation のある対局は、そのターンに買ったかを示す列がないので拒む。何種類かの札でできた山（Settlers と Bustling Village、Patrician と Emporium、Castle、Knights、Cultist が持ち込む Ruins）のある対局は、山の札について知られていることの列がないので拒む。Druid のある対局は3つの Boon の列、Werewolf、Skulk、Cursed Village、Fool のある対局は State の列がないので、同じく拒む。王国のカードも、行に場所がないものは拒む。Watchtower、Tunnel、Den of Sin と、Ally の Trappers' Lodge は、窓が扱う札と、その札がまだ置かれた所にあるかを示す列がないので拒む。ほかの Ally のある対局は通る。Island、Haven、Archive、Gear、Crypt、Native Village（Way の脇の札を含む）と、コストの下げ幅の列がない Highway、Bridge、Inventor と、ターンの間の獲得のたびに働く効果の列がない Galleria、Haggler、Hoard、Tracker、Tiara、Way of the Seal、Travelling Fair と、次の自分のターンまで続く効果の列がない Swamp Hag、Lighthouse、Enchantress、Monkey、Guardian、Haunted Woods、Corsair、Frigate と、ゲームの終わりや出来事まで続く効果の列がない Hireling、Samurai、Abundance、Secluded Shrine、Road Network と、使用の終わりを待つ廃棄と獲得の列がない Procession、質問がどの札についてかの列がない Specialist と、Buy フェイズに使う Action で行を確かめていない Crown と Crystal Ball である。待つ効果の列の案は [kernel-extensions.md](kernel-extensions.md) の「待つ効果の欄」、ほかの欄の一覧は [engine-architecture.md](engine-architecture.md) の「マット、待つ効果の脇の札、「この札」」にある。ほかの拒否は、1局の札が 832 枚を超える対局と、種類が 63 を超える王国（準備が拒む）である。Python の準備の失敗のメッセージは、足りない数と収まる数に、呼び出し側ができること（もっと少ない王国を名指す）を足している。

### 比べ方（往復の確かめ）

`Decoded` が、`debt`、`landscapes`、`mouse`、`inherited`、ターンの読み手、`traits` を行だけから読み戻し、`difference` が観測の読み手と比べる。区画は16で、`size` と `known` の比べも Possession の廃棄置き場の 2 区画を含む。バッチの検査 `lossless` の王国は、`full` の候補（下の「Rust の検査」）から引き、Overlord、Way、Event、Trait を含む（`pool_kingdoms` と `WithCards` も、プールがランドスケープを持てば `random_kingdom_of` と同じに Way、Event、Trait を引く。ランドスケープのないプールは、前と同じ王国を引く）。`lossless` は対局を `par` で分けて走らせ、数は足し合わせるので、出力はスレッド数に依らない。`lossless_turns` は札のある観測の数を `possessed_trash=` と出す。例 `batch check` は、対局が 200 以上で、プールが Overlord、Way、Event を持つ時、`lossless_landscapes debt= mouse= inherited=` の 3 つの数が 0 でないことを要る。

`lossless` は、環境と同じターンの上限（`DEFAULT_TURN_LIMIT`）で対局を止めて `limited` に数え、`limited` が対局の `MAX_LIMITED_PERCENT` を超える時に失敗にする。上限の中で `DECISION_CAP` に届く対局（終わらないターン）と符号化の誤りは `capped` に数え、1 局でも失敗にする（テスト `a_game_past_the_turn_limit_is_limited_in_the_lossless_tally`、`a_game_at_the_decision_cap_within_the_turn_limit_is_capped_and_fails`）。上限に届く対局がなぜ起きるかは [capped-games.md](../research/capped-games.md) にある。

### 行に入れないもの（版 8）

- 見る人のログ（`engine/src/view.rs`）は、行に入れない。形が学習側の作りに依り、まだ決まっていない。
- 行動空間は 792 である。山札の位置（`DECK`）は 832 で、全部の拡張の1局の上限 771 枚（[engine-architecture.md](engine-architecture.md) の「1局の札の総数」）を 64 の倍数に切り上げた値なので、拡張が増えても広げない。512 では足りない。832 枚を超える対局は準備が拒む。
- 観測が読み手を持たないものは、行にもない。次の節「版 8 が持たないもの」が一覧で、必要なら観測の単位が読み手を足し、後の版で欄を足す。

### 後の版の足し方

欄は `encode.rs` の `field` の表に 1 つずつ書き、次の欄は前の欄の終わりから始まる（`Field::after`）。欄を足す、動かす、意味か大きさを変える時は、`VERSION` を 1 つ上げ、`FIELDS` の個数と `ALL` の並びを合わせ、`Decoded` に読み手を、`difference` に比べを足す。Python の欄の表は `encode::FIELDS` から作るので手で直さない。この文書の表は、`test_design_document.py` が位置、形、読み手を `layout` と比べる。区画を足す時は `ZONES` の末尾に足す。`dominion.layout` で名前から読む学習側は、位置が動いても読める。版が違う行は、読み手が先頭の版で断る。

### Python

`VecEnv(n, seed, kingdom, ..., landscapes=(), mouse=None, traits=None)` と `Game(kingdom, seed, ..., landscapes=(), mouse=None, traits=None)` は、ランドスケープの名前の並び（"Way of the Mouse"、"Inheritance"）と、Way が脇に置く王国のカードの名前と、Trait の名前からそれが付く山の名前への辞書（`{"Cheap": "Village"}`）を取る。辞書にした理由は、1つの王国に同じ Trait は1つしかなく、Trait は2つまで付くからである。辞書に書いた Trait は `landscapes` に書かなくてよい。辞書でない値（組の並びなど）は、`VecEnv` も `Game` も同じ `TypeError` で断る。`landscapes` にだけ書いた Trait は、山がないので断る。行のどの山にどの Trait が付くかは、`pile_trait` の欄を `card` の欄と同じ添字で読む。名前のない王国（ランダム）に渡すと `ValueError` である。エンジンか符号化が断る王国は、`ValueError` で、メッセージにエンジンの文を含む（`kingdom: ...`）。`VecEnv` は作る時に1局を準備して確かめるので、断られた王国は最初の `reset` を待たずに分かる。欄の表（名前、位置、形）は `_core.fields()` が `encode::FIELDS` から作る。手で書いた別の表はない。

## 配列の受け渡しと写し

- `VecEnv.step` と `VecEnv.reset` は、呼び出し側の NumPy の配列を Rust が借り（`PyReadwriteArray`）、エンジンがそこへ直接書く。写しはない。`out` を渡さなければ、毎回新しい配列を NumPy で確保する（確保の分だけ遅い）。`out` を渡すと同じ配列に書くので、前の呼び出しの配列を後で読むなら、呼び出し側が写す。`reset(out=)` は `ended_limit` を含む結果の配列を全部消す（テスト `test_reset_into_out_clears_every_result_array_including_ended_limit`）。
- `actions` は、確かめる前に1回写す。Python の層は `np.array` で写してから型、形、範囲を確かめ、`uint16` に揃える（`np.ascontiguousarray`）。ネイティブの層も、借りた配列を `Vec` に写してから確かめて進める。呼び出し側の配列を別のスレッドが書いても、確かめた値と進める値は同じになる（上の 10）。
- `dominion.act` は、各エージェントの行を `batch.obs[rows]` と `batch.mask[rows]` で取り出す。NumPy の添字の配列による取り出しなので、ここで写す。方策がほかの行を読めないようにするためである。
- `Game.observe` と `Game.legal_mask` は、NumPy で確保した配列に Rust が直接書く。

## 止まった決定が相手に教えること

[engine-architecture.md](engine-architecture.md) の「止まった決定が相手に教えること」の表は、相手の決定があること自体が、相手の手札について卓の相手より多くを教えると書く（Action/1 の反応の窓、Library/2、Bureaucrat/1、集合を選ぶ回数、`auto_single` が真の時の多くの決定）。選べる道は、相手の決定点で観測を作らない、`auto_single` を切る、決定の種類を伏せる、の3つである。

このパッケージは、相手の決定点で観測を作らない道を取った（統括の決定 1）。行は決める人の、その決定での観測だけである。見る人の次の自分の決定の観測には、相手の決定から何も残らない（観測が忘れることとログが覚えることの違いは、engine-architecture.md の「ログと再生」と「止まった決定が相手に教えること」にある）。

残る道: ある対局で、エージェントの行が来る呼び出しの間隔は、その間に相手が答えた決定の数を示す。呼び出しの回数を対局ごとに数える方策は、表の知識をそこから得られる。配列はこの数を持たないが、呼び出しの並びからは消せない。方策は呼び出しの間隔を使ってはいけない。この規則は型でも検査でも守っていない（「限界」）。

## 確かめていること

どちらの層も CI の `ci/checks/40-python.sh` が動かす。数は王国の候補とコードで変わるので、ここには書かず、検査の言うことと動かすコマンドを書く。

Rust の検査（`cd engine && cargo run --release --locked --example batch -- check <lossless の局数> <sampled と opening の組> ... <seed> [候補の数]`、1つでも失敗すれば終了コード 1。候補の既定は `selfcheck::KINGDOM_CARDS`（Pooka より前に動いた王国カード 33 枚）。`full` は番号のある候補ではなく、準備が受け入れる全部の札（`selfcheck::EVERY_CARD`）から、その札を入れた対局を `encode::check_setup` が断るものを除いた候補で、実行のたびに計算する（`batchcheck::full_pool`）ので、足した札は一覧を直さずに入る。CI（`ci/checks/40-python.sh`）はこれを使う。除いた札は理由とともに出す。今の除外は Archive、Asceticism、Bishop、Bridge、Chariot Race、Collection、Crypt、Cursed Village、Den of Sin、Desperation、Dominate、Druid、Enchantress、Fool、Galleria、Gear、Groundskeeper、Haggler、Haven、Highway、Hoard、Inventor、Island、Lighthouse、Monument、Native Village、Obelisk、Priest、Ritual、Sacrifice、Salt the Earth、Skulk、Swamp Hag、Tiara、Tomb、Tracker、Trappers' Lodge、Travelling Fair、Tunnel、Watchtower、Way of the Seal、Wedding、Werewolf、Abundance、Corsair、Frigate、Guardian、Haunted Woods、Hireling、Monkey、Road Network、Samurai、Secluded Shrine、Crown、Crystal Ball、Procession、Specialist と、何種類かの札でできた山の名前の札 Settlers、Patrician、Humble Castle、Dame Anna と、Ruins の山を持ち込む Cultist である）:

- `lossless`: 乱数の対局の毎回の決定で、決める人の観測、同じ決定での相手の観測、終わった後の観測を符号化し、全部の読み手が行から作り直した値が観測と等しいこと。`auto_single` は偶数番の対局で真、奇数番で偽である。終わりの条件が場札の上で成り立った後に次のターンへ進んだ対局は `past_end` に数える。`differences`、`capped`、`unreached`、`past_end` のどれかが 0 でないか、`limited` が割合の線を超えれば失敗する。
- `two_worlds`: 隠れた情報が行に入らないこと。本物の状態と、決める人の観測から `determinize` した状態の組（`sampled`）、先手の引く札を共通の乱数、後手の引く札を世界ごとの乱数から取った2つの対局の最初の決定の組（`opening`）で、`actor_row` が書いた行と印がバイト単位で等しい。
- `actor_rows`: 選ばない人の行がないこと。毎回の全部の行について、`viewer` と `seat` が状態の決める人と等しいこと、行がその状態の `actor_row` と等しく、その人の観測を `encode` で符号化したものと等しいこと、印が状態の合法手と等しいこと、`done` の行が終わった対局の結果と席と最後の Supply と廃棄置き場（`ended_card`、`ended_supply`、`ended_trash`）を持ち（上限で打ち切った対局は `ended_limit` と、自己検査が札から数え直した点）、ほかの行が結果を持たず、上限を超えたターンの行がないことを確かめる。答えは印の中から選ぶので、合法な答えで panic しないことも確かめる。一様な方策は Possession をほとんど買わないので、同じ検査を、どの対局にも Possession と Outpost を入れた王国（`WithCards`）と欲張りの方策でも動かし、`actor_rows_turns possessed= outpost= actor_not_turn_player=` が Possession と Outpost のターンに届いたことを出す。
- `possessed_worlds`: Possession を入れた王国を欲張りの方策で打ち、Possession のターンの決定（操る人が決める）と、それより前に操られたプレイヤーの後の決定で、本物の状態と、決める人の観測から `determinize` した状態の `actor_row` を比べる。操る人は操られる人の手札を見るが、捨て札と見ていない山札は見ないので、2つの世界はそこで違う。main の `obscheck::possessed_worlds` は観測が等しいことを示し、こちらはその観測から書いた行と印が等しいことを示す。
- `equivalence`: `auto_single` の真と偽の両方で、並べて進めた対局の最後の状態が、`game_seeds` から1局ずつ `State::step` で進めた状態と等しい。
- `reproducible` と `seats_alternate`: 同じ種の2回の実行で呼び出しの配列が全部同じで、対局の行の並びと結果が行の数 1、7、64、256 で同じであること、席が1局おきに入れ替わること。
- `lossless_turns`: Possession のターン、Outpost のターン、Possession の廃棄置き場に札のある観測の数を出し、`unreached=0` を要る。

単体テスト（`cargo test --locked`）は同じ検査を小さい大きさで動かし、`engine/src/batch.rs` と `encode.rs` の名前のあるテストが各決まりを確かめる（`every_row_of_a_possessed_or_outpost_turn_is_the_deciding_player_s_observation`、`a_row_of_a_possessed_turn_or_after_one_holds_the_same_bytes_in_worlds_its_player_cannot_tell_apart` など）。

Python のテスト（`cd python && uv run --locked pytest -q`）:

- 1局の取っ手: `test_samples_observe_back_to_the_source_and_step_on_every_legal_action` は、局面ごとに両方の見る人について `determinize` し、どの写しも見る人の配列が元とバイト単位で等しく、写しの全部の合法手で `step` できることを確かめる。複製が元を動かさないこと（`test_a_clone_steps_without_moving_the_original`）、`sample_game` の偶然の源が配った後も続くこと（`test_a_sample_s_chance_stream_continues_after_the_deal`）も確かめる。
- 再現: `test_the_same_seed_writes_the_same_bytes_at_every_call`、`test_each_game_plays_the_same_at_every_batch_size`。
- 誤った使い方: `test_misuse.py` が、合法でない行動（`IllegalActionError`、行と対局の番号）、長さと形の違う行動（`ValueError`）、整数でない行動と型の違う出力の配列（`TypeError`）、`reset` の前の `step`（`RuntimeError`）、終わった取っ手の `step`（`GameOverError`）を確かめ、どの時も後で正しい呼び出しが通ることを確かめる。
- 例: `examples/match.py` は BigMoney と Uniform を戦わせる（CI は `--games 2000 --rows 256 --seed 1`）。結果はテスト `test_big_money_beats_uniform_and_seats_alternate` が確かめる。
- 王国の一覧と局面を置くこと: `test_place.py` が、一覧にない王国が 3,000 局で1度も出ないこと、置いた局面の行が元の `Game` の `observe` とバイト単位で等しく、置いた対局が同じ種の `determinize` と同じに進むこと、ほかの行が動かないこと、断られた `place` が何も変えないことを確かめる。Rust の `a_placed_position_shows_its_source_s_row_and_deals_only_what_its_player_cannot_know` は、両方が見た山札の上の2枚と、公開で手札に入った札が、200 の種のどの配り直しでもそこにあることを確かめる。
- README: 例の実行、`rust-version` の行、`actions` の写しの数、版 8 が持たないものの一覧（`test_readme.py`）。この文書の表と一覧は `test_design_document.py` が比べる。
- 操られるターンと Outpost のターン: 行はターンの種類を `turn_kind` に持つが、テストは符号化に依らない確かめにするために、`python/tests/possession.py` の `TurnKinds` が `VecEnv.debug_true_state` の文字列から、対局とターンの番号ごとに1回読む。`test_every_row_of_a_possessed_or_outpost_turn_is_what_its_decider_observes` は、操られるターンと Outpost のターンの全部の行と mask を、`sample_game(i, seed).observe(seat)` と `debug_true_game(i, 0).observe(seat)` とバイトで比べる。`test_act_split_and_join_give_every_row_to_the_agent_that_decides_it` は、`act(..., with_ids=True)` の方策に渡る行が `actor` の席のエージェントのものだけであることと、`split` と `join` が同じ行に戻すことを確かめる。`test_play_tallies_games_with_possessed_turns_as_an_independent_count_of_the_arrays` は、`play` の `Tally` を結果の配列と `game_seeds` の席だけから数えた `Tally` と比べる。王国 `attacks` は操る人が自分への攻撃に答える行を作り、`possessed` が見つけられないその行に届くのはここだけである。
- テストが行にどれだけ届くかは、`python/tests/reach_report.py`（pytest のプラグイン）が、各テストが見せられた行と `observe` の呼び出しをターンの種類ごとに数える（`cd python && PYTHONPATH=tests REACH_OUT=<file> uv run --locked pytest -q -p reach_report -p no:cacheprovider --deselect tests/test_agents.py::test_step_releases_the_gil`）。数えるのは見せられた行で、テストが調べる行の上限である。0 は正確である。

確かめきれていないこと:

- GIL のテストの窓の根拠は、エンジンの `timing()` の3つの秒が呼び出しの中で GIL を外した部分に入ることである。`timing()` が実際より長く数える誤りは、このテストでは見えない（窓が実際の GIL を外した部分からはみ出し、誤った通りが出うる。推測で、測っていない）。
- GitHub の実行機の上での、3種の時刻に頼るテストの skip の率は測っていない。`obs` の競合は、段階の間に何周書いたかを数えるが、周ごとの当たり率は測っていない。
- `possessed_worlds` は、1つの決定で本物と1つの写しを比べる。2つの世界を同じ答えで何手も進めて比べることはしていない。行は観測の関数なので、観測が等しいことは main の検査が示し、ここでは、その観測を書く関数（`actor_row`）が決める人の観測を書くことを示す。
- 行から Possession のターンと分からない決定（操る人が自分への Attack に答える）がある。方策がそれを要るかは測っていない。
- `TurnKinds` の既定は、行だけで普通のターンと決まる所を読まない。全部読む版（`checking=True`）と2つの王国の 12,800 行で食い違いがなかったが、ほかの方策で同じかは測っていない。
- 失敗した `reset` の文言が「対局は走っていない」と言う誤り（呼び出し側の旗 `games_moved` の誤り）は、どのテストも捕まえない。Python から届かない道である。文言を作る純粋な関数 `setup_text` はテストする（`a_set_up_error_names_the_games_that_run_only_after_a_step_moved_them`）が、呼び出しの側の旗は試せない。

## 速さ

エンジンと `VecEnv` の速さの測定、時間の行き先、測り方は [speed.md](speed.md) にある（Python の `VecEnv` は M1 の木の値の要点だけが「履歴」にある）。この節は、そこにない2つの測定を書く。測った木は、`bench/speed.py` が入った 6b3d310 のコードである（`git log --diff-filter=A --format='%h %s' -- python/bench/speed.py` が `6b3d310 feat(python): time the package from Python by part` を出す。測った時の木は記録していないので、推した値である）。符号化は版 1 で、その後に版 3 になった。版 3 の行を書く時間は、ここでは測り直していない。共有のマシン（Apple M4 Max、16 コア）で、ほかの仕事が動いている間に3巡交互に測り、値は3回の中央値で、括弧は最小から最大である。1スレッドで、王国は準備が受け入れるカードから対局ごとに10枚、`auto_single` は真、方策は合法手から一様に選ぶ。

Rust の駆動（`cd engine && ./target/release/examples/batch speed <行の数> <2000000 / 行の数> <巡>`）。方策は Rust で印を読んで選ぶ。ns は1決定あたりで、エンジン、新しい対局、行を書く時間は `VecEnv` の計時（`Timing`）から読んだ。

| 行の数 | 1秒あたりの決定 | 1秒あたりの対局 | エンジン ns | 新しい対局 ns | 行を書く ns | 方策 ns |
|---:|---:|---:|---:|---:|---:|---:|
| 1 | 215,919（209,523 から 222,799） | 544.1（528.3 から 563.8） | 1,434.3 | 117.3 | 2,835.4 | 90.2 |
| 64 | 211,025（208,614 から 211,343） | 527.5（519.9 から 530.9） | 1,400.6 | 114.2 | 3,132.4 | 88.5 |
| 1,024 | 183,324（181,826 から 183,656） | 415.3（413.0 から 416.6） | 1,427.7 | 103.9 | 3,834.9 | 86.9 |
| 8,192 | 127,486（123,229 から 134,268） | 10.9（10.7 から 11.2） | 2,374.7 | 6.2 | 5,339.1 | 120.8 |

8,192 行の 244 回の呼び出しでは、1局に約 400 回かかるので、対局がほとんど終わらない。8,192 行でエンジンと行を書く時間が延びる理由は測っていない。行を書く時間は、1 から 1,024 行で1決定の 61 から 70% を占める。

1局の取っ手を Python から呼ぶ時間（`cd python && uv run --locked python bench/speed.py --sizes 64 --decisions 640000 --handle 400000 --seed <巡>`。記録した対局の手を再生する 40 万回の `step` と、対局の途中の状態での各 10 万回）:

| 呼び出し | ns |
|---|---:|
| `step` | 1,389.7（1,378.9 から 1,509.6） |
| `clone` | 420.9（399.2 から 426.8） |
| `observe` | 2,510.4（2,442.8 から 2,941.0） |
| `legal_mask` | 2,303.5（2,230.4 から 2,570.2） |
| `determinize` | 1,534.2（1,431.0 から 1,660.1） |
| 何もしない属性（`over`） | 40.6（40.4 から 41.5） |

取っ手の `step` 1,389.7 ns は、試作の 365.3 ns（Python から Rust の試作を1手進める費用、ADR 0008）の約 3.8 倍である。差はエンジンの1手の費用から来る。このエンジンの1決定は Rust の中で約 1.4 µs（上の表のエンジンの列）で、試作の 38.8 ns ではない。渡しの下限は、何もしない属性の 40.6 ns である。試作の値は別の日の別の負荷で、ここでは測り直していない。`step` は毎回、上限を確かめるために決める人の観測を1つ作る（上の 11）ので、その分が含まれる。部分を分けて測ってはいない。値は1スレッドで、`step` は GIL を外すので別のスレッドの Python は動けるが、このパッケージ自身は並べて進めない。

## エンジンに足りない読み手

観測の公開の読み手がないので、次のものは符号化に入っていない。学習側が要るなら、観測の単位が公開の読み手を足し、符号化の版を上げて欄を足す。行に入らないものの全部の一覧は、次の節「版 8 が持たないもの」にある。以下は、その一覧にない、読み手が足りないことで、速さと探索のためのものも含む。

- 財宝の決定のまとめて出すモードの番号（`TreasureAnswer::PLAY_ALL_MODE`、今は `pub(crate)`）。Python の `dominion.policies.PLAY_ALL` は 0 を書き、テストが意味を確かめる。

## 版 8 が持たないもの

README の「What encoding version 8 does not carry」と同じ一覧である。観測の公開の読み手が返さないので、行にない。各群の括弧は、エンジンの型の名前である。README の一覧と、この一覧の括弧の名前は、テスト `test_design_document.py::test_the_list_of_what_version_8_does_not_carry_is_the_readmes` が等しいことを確かめる（群の数は6）。

- ターン（`Turn`、`returned`、`return_first`）: 前のターンが決定を返さなかったかを示す A1 の印と、Highway、Bridge、Inventor がこのターンにコストを下げた幅（`cheaper`）。残る Action、Buy、コイン、Potion と、ターンの種類は行にある。
- トークンと待っている効果（`Tokens`、`Pending`）: 勝利点トークン、State、ターンの終わりまで持つ Boon、使った Event、同点の時に比べる各プレイヤーのふつうのターンの数、あとで動く効果。場の札は行にあるが、どれが Clean-up の後も場に残るか（Caravan、Outpost、それを使った Throne Room、King's Court、King's Cache）と、Caravan が持ち主の次のターンの始めに1枚引くことは行にない。方策は、次のターンの始めに効果が動くことを行から知れない。`check_setup` が通す王国カードでは、Cobbler、Raider、Merchant、Caravan、Outpost、Fishing Village、Merchant Ship、Wharf、Sea Witch、Tactician、Tide Pools、Astrolabe、Barge、Rope、Longship、Enlarge、Dungeon、Amulet、Ghost Town が待っている項目を作る。Bard、Idol、Pixie が持ち込む The River's Gift も、ターンの終わりの引きを待つ項目を作る。Way of the Squirrel も、ターンの終わりの引きを待つ項目を作る。
- 山札について知られていること（`Seen`、`own_unseen`）: 見る人自身の山札が、順の決まっていない札と、シャッフルで順が決まったが誰も見ていない位置にどう分かれるか。山札の上から 15 枚より深い位置を相手が見たか。
- フレーム（`Stack`、`unreached`）: 途中の効果が持つもののうち、`picked`、`answered`、`plays_owed`、`owed_at` の外のもの。獲得の上限の値（合法手には出る）、札を1枚ずつ処理する効果が何枚目まで進んだか、窓がどの札の使用や移動についてか。場の札のつながりと、済んだ Attack に影響されなかった人の印（`Played`）も行にない。観測が隠せなかったフレームの欄の数（`Observation::unreached`）は、準備が受け入れるカードのどの決定でも 0 で、バッチの検査は 0 でなければ落ちる。
- 待っている追加ターン（`ExtraTurns`）: 追加ターンの列と、このターンに Possession を使って次に操るターンが来るという印。Outpost と Possession がこれらを作る。今のターンの種類は `turn_kind` に、このターンに Outpost 自身の指示を実行したことは `outpost_played` にある。行から分からないのは、この後にどの追加ターンが待っているかである。
- ほかの種類の山（`FateDecks`）: Boon と Hex の山と、その捨て札の山。方策は、どの Boon と Hex が残っているかを数えられない。使うカードは、Boon が Bard、Druid、Idol、Pixie、Fool、Hex が Werewolf、Skulk、Cursed Village で、`check_setup` は Druid、Fool と Hex の 3 枚のある対局を拒む。Bard、Idol、Pixie の対局の行は、残りの Boon を持たない。Obelisk が準備で引いた山（`Observation::obelisk`）も持たない。Obelisk のある対局も `check_setup` が拒む。何種類かの札でできた山の札の順（`Observation::pile`）も持たない。Settlers、Patrician、Humble Castle、Dame Anna の山か、Ruins の山を持ち込む Cultist のある対局は `check_setup` が拒む。

方策にとっての意味は、待っている効果と追加ターンは場の札（場に残る Caravan と Outpost）と `turn_played` から推すしかないこと、同点の時にどちらが勝つかをふつうのターンの数から確かめられないことである。基本セットでは、どちらも `turn_played` と `turn_number` から決まる。後の版でこれらを足す時は、欄を末尾に足す。行は `dominion.layout` で名前から読み、決まった位置で読まない。

## 限界と次の単位へ

- 呼び出しの間隔は、上の節のとおり方策が使ってはいけない情報である。守るのは方策を書く人で、型も検査も守らない。
- 行は、観測の公開の読み手が返すものだけを持つ。持たないものの全部の一覧と、方策にとっての意味は「版 8 が持たないもの」にある。
- 2人戦を前提にした形: `vp`、`discard_top`、`deck_position` の 2、区画の 16（プレイヤーごとの7区画の2人分と、Supply と廃棄置き場）、`seat`、`seat_a`、`score` と `outcome` の 2。エンジンも `Player::COUNT` が 2 である（ADR 0001）。3人以上を扱う時は、版を上げて形を変える。
- `random_kingdoms` の候補（`accepted_kingdom_cards`）は、準備が受け入れ、`check_setup` も通すカードである。Liaison は入らない。Liaison のある対局には Ally が1枚要るのに、この候補は王国の山だけを選ぶからである。候補のカードが増えると何もしなくても増え、Potion や Heirloom のような種類も `Kinds::of` が見つける。準備は種類が 63 を超える王国を拒む（ADR 0010）ので、行の欄は足りる。Boon、Hex、State は種類でないので、今の行に出ない（State を持ちうる対局と Druid のある対局は `check_setup` が拒む）。ランドスケープは `landscapes` が持つ。
- 終わらない対局: `VecEnv` と `Game` はターンの上限（`turn_limit`、既定 1,000）でその対局を終える（上の 11）。上限で終わった対局の点は、打ち切った時の点である。
- 速さの単位へ: 行を書く時間の大半は、観測を作ることと符号化である（[speed.md](speed.md)）。`determinize` が見る人自身の決定でも合法手を確かめることは、まだ変えていない。
- 一人のプレイヤーが見てよいログは、定義していない。履歴をモデルに渡す単位が定義する。
