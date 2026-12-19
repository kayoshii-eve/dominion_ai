# まとめて進める環境と Python パッケージ（M1）

学習側は Python で書く（[docs/brief.md](../brief.md)、[ADR 0008](../adr/0008-engine-language.md)）。この文書は、多くの対局を1回の呼び出しで進める環境（`engine/src/batch.rs`）、観測の数値の符号化（`engine/src/encode.rs`）、その上の Python パッケージ `dominion`（`python/`）の設計と、確かめたことと、測った速さを書く。エンジンの型と観測の意味は [engine-architecture.md](engine-architecture.md) にある。

ここに書く振る舞いはどれも動かしたもので、数には出したコマンドを添える。速さは共有のマシンで測った暫定の値である。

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

方策は `policy(obs, mask) -> actions` の形の関数である。`obs` は決めるプレイヤーの観測（`int16`、1行 1,952 個）、`mask` は 792 個の行動のうち合法なもの（`bool`）で、答えは行動の番号である。方策がエンジンから受け取るのは、この2つだけである。

## 統括の決めたこと

### 1. 方策が受け取るものは観測だけから作る

- 符号化 `encode::encode` は `&Observation` を受け取り、`&State` を受け取らない。読むのは観測の公開の読み手（`viewer`、`decision`、`legal`、`result`、`phase`、`turn_player`、`turn_number`、`size`、`known`、`discard_top`、`deck_position`、`unknown`、版 2 で足した `debt`、`landscapes`、`mouse`、`inherited`）だけである。`encode.rs` は `crate::kernel` の外に置いたので、`pub(in crate::kernel)` のものは見えない。
- `VecEnv` が書く行は全部、`batch::actor_row` を通る。1局の取っ手の `Game.legal_mask` も通る。`actor_row` は止まった決定の `actor`（選ぶ人）を読み、その人の観測を符号化し、合法手の印と `VecEnv` が答えを確かめる写し（`Offered`）を、その観測が並べた合法手から作る。相手のための観測は作らない。`Game.observe(viewer)` は `actor_row` を通らず、呼び出し側が渡す見る人の観測を符号化する（下の 9）。
- 行の種類の表（`Kinds`）も観測から作る（下の「種類の欄」）。

### 2. ログは方策に渡さない

`GameLog` も、その一部も、Python に渡らない。完全な記録を開発者が読む関数は、この単位では作っていない。本当の状態を Python から読む道は、名前が `debug_` で始まる `VecEnv.debug_true_state(i)` と `Game.debug_true_state()`（Rust の `Debug` の文字列）、`VecEnv.debug_true_game(i, seed)`（本当の状態を持つ取っ手）と、王国と種から作る `Game(kingdom, seed)` である。後の2つは審判の持ち物で、持つ人は各エージェントにそのエージェント自身の席の `observe` だけを渡す（下の 9）。

### 3. 符号化（版 2）

- 版は定数 `encode::VERSION`（Python では `dominion.ENCODING_VERSION`）で、どの行も先頭に持つ。欄を動かすか、意味か大きさを変える時に上げる。版 1 の行（1,811 個）を版 2 の読み手に渡すと、`encode::Decoded::new` は先頭の版を読む前に、行の長さの検査（「an encoded row holds encode::LEN entries」）で止まる（テスト `a_row_of_another_length_is_refused`）。版 2 と同じ長さで版の数だけが違う行は、次の版の検査（「a row of another encoding version」）で止まる（テスト `a_row_of_another_version_is_refused`）。
- 1行は `int16` の 1,952 個（3,904 バイト）である（版 1 は 1,811 個）。数はどれも整数のまま持つ。正規化、埋め込み、欄を落とすことは学習側の仕事である。
- カードは、全カードの表（783 種）ではなく、その対局の種類ごとの欄（最大 63）で持つ。欄 `j` は対局の種類をカード番号の小さい順に並べた `j` 番目で、`card` の欄がそのカード番号を持つ。同じカードの組の王国は、どの順で王国を作っても同じ並びになる。Way of the Mouse が脇に置くカードは王国の山を持たないので、種類の欄に入らない。そのカード番号は `mouse` の欄が直接持つ。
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
- ターンの上限で終わった対局（`ended_limit` が真）は結果を持たない。その行の `score` と `outcome` の 0 は「結果なし」の意味で、引き分けでも 0 点でもない。足す、平均する、勝ち負けとして比べる、のどれにも使わない。`dominion.Tally` は、勝ち、引き分け、点、勝率、平均の点を点のついた対局（`games - limited`）だけで数え、上限で終わった対局は専用の行にだけ出す。点のついた対局がなければ、勝率と平均の点は 0 でなく `-` と出す。README のプレイヤーごとの遷移の例は、上限で終わった対局の最後の遷移（報酬 0、次の観測なし。引き分けの終わりと見分けがつかなくなる）を作らない。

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
- `step(action)`: 合法でなければ、または行動の空間の外の整数なら `IllegalActionError`（`VecEnv.step` も、空間の外の行動に同じ型を返す。メッセージは行の番号を挙げる）、整数でないもの（`bool` を含む）は `TypeError`、終わった対局なら `GameOverError`（`RuntimeError` の下位）。どの時も状態は変わらない。進めた後でターンの番号が `turn_limit` を超えたら、取っ手はそこで終わる（下の「第1回のレビューの直し」）。
- `result`: 終わった後は `((席ごとの点), (席ごとの勝ち負け), ターン, ended_limit)`。上限で終わった対局は `((0, 0), (0, 0), 上限を超えたターンの番号, True)` で、点を持たない。
- `determinize(viewer, seed)`: `viewer` の観測から見えない札を一様に配った新しい取っ手。進められる。その偶然の源は、配った後の `seed` の列の続きである。`viewer` が決める人でない時、写しの合法手は本当の対局と違うことがある。探索は写し自身の `legal_mask()` で進める（第2のレビューの計数では、決めない見る人の写し 600 のうち 419 で本当の合法手と等しく、本当の合法手で写しを進めると 40,112 回のうち 1,430 回が合法でなかった）。
- 本当の状態の見えない札は、`debug_true_state()` のほか、本当の状態を持つ取っ手の `observe` でも読める。どちらの `viewer` の観測も作れるからである。ある見る人のための探索は、`sample_game` か `determinize` した取っ手の上で行う。

### 10. スレッド

- `VecEnv.reset` と `VecEnv.step` は、配列を借りた後で GIL を外して進める（`Python::detach`）。スレッドのプールは作らない。速さは1スレッドで測った。1局の取っ手の呼び出しは短いので GIL を外さない。
- テスト `test_step_releases_the_gil` がすること（第3回の直しで作り直した）: 別の Python のスレッド（`Ticker`）が時刻を数え続け、主スレッドが `step` を1回呼ぶ。`step` の壁の時間 `[start, end]` は使わない。エンジンが自分で数えた時間（`env.timing()` の `engine_ns`、`start_ns`、`write_ns` の増え、`native`）を使う。`native` は、呼び出しの中で GIL を外している部分の長さの下限である。呼び出しのそれ以外の時間 `slack = (end - start) - native`（写し、確かめ、GIL を取り戻す待ち、主スレッドが呼び出しの前後で止まった時間）を両端から引いた窓 `[start + slack, end - slack]` は、主スレッドがどこで止まっても、GIL を外している部分の中に入る。GIL を持ったままの実装では、この窓に別のスレッドの印は1つも打てない。窓の前半と後半の両方に印があれば、GIL を外している証拠で、最初にそういう `step` があれば通る。印がなく、直後に主スレッドが同じ長さだけ眠るだけの対照（同じ窓の幅）では同じスレッドが前半と後半の両方に印を打った時は「空振り」で、4回空振りして通る `step` がなければ落ちる。窓が 0.02 秒より短い `step`（主スレッドが呼び出しの前後で止まった）と、対照でもスレッドが走らなかった `step`（機械がスレッドを動かさなかった）は決める材料にならず、10回で決まらなければ、種類を数えて 出す skip になる。このテストが示すのは、窓の前半と後半のそれぞれで GIL を外していたことで、窓の全体で外していたことではない（第4のレビュー）。適用のループの間は GIL を持ち、行を書く間だけ外す誤りは、後半と前半の一部に印が打たれれば通りうる。大きさは `sized_rows` が、1つの環境の3回の `step` の中央値が 0.15 秒以上になる行数まで 2 倍にして決める（1回の止まりでは決まらない）。65,536 行でも届かない速いマシンは、中央値が 0.05 秒以上ならそのまま測り、それ未満なら skip する。落とさない。
- 使い方の決まり: 1つの環境は1つのスレッドから使う。呼び出しに渡す配列（`actions` と `out` の全部）は、呼び出しが返るまで別のスレッドから書いてはいけない。書くことは、このパッケージの対応の外である。エンジンは出力の配列を可変のスライスとして持つので、2つめの書き手は Rust のメモリモデルではデータ競合で、結果を約束しない。測ったこと（約束ではない）: テストで、別のスレッドが `actions` や `obs` の列を `step` の間ずっと書いても、落ちることも、対局が食い違うことも見なかった（`step` は、答えを確かめる前に層ごとに写した `actions`、つまり Python の層で1回、ネイティブの層でもう1回（1回の `VecEnv.step` で2回）と、`VecEnv` が自分で持つ合法手の写し（`Offered`）だけから進めるので、確かめた答えと進めた答えは同じだった。`obs` と `mask` を書かれても、次の `step` が受け入れる答えは変わらなかった）。保証しないもの: 書かれた後の `out` の中身（エンジンの行が上書きするか、書かれた値が残るか）、写す最中に書かれた `actions` がどの値の組になるか（合法でない行があれば `IllegalActionError` で何も動かさず、全部が合法ならその写しで進める）。「何も安全でないことは起きない」とは書かない（第3のレビュー、提案 6）。
- `actions` を呼び出しの中で書く別のスレッドの再現: 第2のレビューは、確かめた後で呼び出し側の配列を読み直して進めていた（`PanicException`、6回中6回）。直しは、`NativeVecEnv.step` が最初に答えを `Vec` に写し、Python の層も `np.array` で写してから確かめる。写しが呼び出し側の配列と別であることは、Python の層では競合なしで示せる（`test_the_checked_actions_are_a_private_copy_of_the_callers_array`）。ネイティブの層では競合なしに示せない。写しと適用の間は GIL を外した Rust の中で、Python からそこに挟める場所がない（`python/rust/lib.rs` に呼び出しの間に走るものを足せば示せるが、足さない）。呼び出しが返った後に配列を書き換えても、写しが先にあったことは見えない。だから、2つの競合のテスト `test_a_thread_writing_actions_during_a_step_cannot_make_it_apply_what_it_did_not_check[python|native]` は、書き込みが効く時間に着いたかを、その回に測ったもので決める。(1) `step` が `IllegalActionError` を返した: 書き込みが写しより前に着き、写しが半分書き換わった。正しいコードの正しい挙動で、書くスレッドが `step` の終わりまでに書き始めていたことを確かめた上で skip する（書いていないのに断ったなら、落ちる）。(2) `step` が返った: 書くスレッドの最初の1周が終わった時刻 `landed` が `start` にエンジンが適用に使った秒（`engine_ns` の増え）を足した時刻以下なら、最後の行はその後で適用された。呼び出し側の配列を読み直す実装は、その行に書かれた答えを適用して panic する。この時だけ、全部の配列が誰も書かない `step` と等しいことを確かめて通る。それより遅い書き込みは skip し、時刻を出す。
- `obs` を書く競合のテスト `test_a_thread_writing_obs_during_a_step_cannot_change_what_the_next_step_accepts`: 「`Offered` を符号化の直後に行から読み直す」誤りは、書き込みが行ごとの短い間（符号化してから読み直すまで）に当たった時だけ現れる。書くスレッドが行の書き込みの間に終えた完全な1周の数が `OBS_PASSES`（60）に届いた時だけ、次の `step` が受け入れる答えを確かめる。行の書き込みの間は、`end` からエンジンの書き込みの秒を引いた時刻と、`start` に適用と書き込みの秒を足した時刻の間で、呼び出しの中の書き込みの段階に必ず入る。それより周が少なければ skip し、数を出す。植えた誤りの上で同じ本体を12回繰り返すと（`scratch/calibrate_obs.py 12`、追跡しない）、行の書き込みの間の周は 1,712 から 2,830 で、12回中12回、次の `step` が行 0 から 579 のどれかで断った（周の数と断った行の番号の関係は、周ごとには測っていない）。60 周は、その 2% から 4% である。このテストが示すのは、その段階の間ずっと書いていたスレッドが次の `step` の答えを変えなかったことで、あらゆる瞬間に書いたことではない。それはどのテストにも示せない。`step` が返った後で書いても `Offered` が変わらないことは、競合のない `test_answers_are_checked_against_what_the_engine_offered_not_the_caller_s_arrays` が示す。
- skip が意味すること: この3種のテストは、別のスレッドが正しい時に動くことを要る。機械がそれを与えなかった時（止まったプロセス、動かなかったスレッド、短すぎる `step`）は、決めずに skip し、測ったものを理由に出す。skip は「正しい」でも「誤り」でもない。CI の Python の確かめは `pytest -q` で、`pyproject.toml` の `addopts = "-rfEs"` が skip の理由を行ごとに印字し、落ちたテストと誤りの出たテストも短い要約に並べる（main を合わせた回で `-rs` から変えた）。静かなマシンで1回の実行に skip が出たら、そのテストは役目を果たしていない。直す。

## 種類の欄

`Kinds::of(&Observation)` は、観測がどこかに置くか数えるカード番号を集める。対局の札はどれも、どこかの区画にあるか、相手の `unknown` に入るので、対局の種類は必ず見つかる。0 から 782 の全部のカード番号を、空でない区画の `known` と `unknown` で調べるので、1回に約 57 µs かかる（下の速さの `Kinds::of`）。種類は対局の途中で変わらないので、`VecEnv` と `Game` は対局の始めに1回だけ求めて持ち、写しにも渡す。`Observation` に種類の一覧を返す読み手があれば、この調べは要らない（下の「エンジンに足りない読み手」）。

## 符号化の表

型はどれも `int16` である。位置は行の中の先頭からの番号で、形は Python の `dominion.layout.get(obs, name)` が返す形である。

| 名前 | 位置 | 形 | 意味 | 読み手 |
|---|---|---|---|---|
| `version` | 0 | () | 符号化の版。今は 2 | `encode::VERSION` |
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
| `deck_position` | 1184 | (2, 320) | 各プレイヤーの山札の上からの位置。分かればカード番号、分からなければ -1、山札の長さより後は -2 | `deck_position` |
| `legal` | 1824 | (128,) | 合法手の行動の番号を、エンジンが並べた順に。`legal_len` より後は -1 | `legal` |

区画の順（`size` と `known` の1つ目の軸）: 手札 P0、手札 P1、山札 P0、山札 P1、捨て札 P0、捨て札 P1、場 P0、場 P1、酒場マット P0、酒場マット P1、脇 P0、脇 P1、Supply、廃棄置き場、Possession廃棄置き場 P0、Possession廃棄置き場 P1（`dominion.layout.ZONES`）。フェイズの番号: 0 Start、1 Action、2 Treasure、3 Buy、4 Night、5 Cleanup（`dominion.layout.PHASES`）。行動の番号: モード `m` は `m`、Stop は 8、カード番号 `c` は `9 + c`（`dominion.FIRST_CARD`）。財宝の決定のモード 0 は、自動で出してよい財宝をまとめて出す（Q-0006、テスト `test_play_all_is_mode_zero_of_the_treasure_decision`）。

行と別に渡す配列:

| 名前 | 形 | 型 | 意味 |
|---|---|---|---|
| `mask` | (n, 792) | bool | 決める人の合法手 |
| `seat` | (n,) | uint8 | 決める人（0 が先手） |
| `seat_a` | (n,) | uint8 | この対局でエージェント A が座る席 |
| `game` | (n,) | uint64 | 行が見せる対局の、種の列の中の番号 |
| `done` | (n,) | bool | この `step` で行の対局が終わり、新しい対局が入った |
| `score` | (n, 2) | int16 | 終わった対局の席ごとの勝利点。`ended_limit` が真の行では 0 で、結果なしの意味 |
| `outcome` | (n, 2) | int8 | 終わった対局の席ごとの勝ち 1、引き分け 0、負け -1。`ended_limit` が真の行では 0 で、結果なしの意味（引き分けではない） |
| `ended_game` | (n,) | uint64 | 終わった対局の番号 |
| `ended_seat_a` | (n,) | uint8 | 終わった対局で A が座った席 |
| `ended_limit` | (n,) | bool | 終わった対局はターンの上限を超えて終わった。結果を持たない（`score` と `outcome` の 0 は引き分けでも 0 点でもない） |

`Batch.agent_outcome` と `Batch.agent_score`（どちらも (n, 2)）は、`outcome` と `score` をエージェントの順（列 0 が A）に並べ直したものである。

## 版 2（m1-encoding-v2）

版 1 を決めたあとで、エンジンは Debt（Overlord）、脇に札を置く Way（Way of the Mouse）、買った人ごとにトークンを持つ Event（Inheritance）を持った。版 1 の行はこれらを持たず、準備は `encode::check_setup` で Way と Event のある対局を拒んでいた。版 2 は、今の準備が受け入れる王国の全部を、学習側が遊べる行にする。以前の回の記述にある「版 1 が持たないもの」は、後ろの節「版 2 が持たないもの」の前の名前である。

### 観測が読めるものと、版 1 の行にあったもの

コードから起こした表である（`Observation` の公開の読み手と、版 1 の欄）。

| 観測が読めるもの | 版 1 の欄 | 版 2 |
|---|---|---|
| `mouse()`: Way of the Mouse が脇に置いたカード | なし | 欄 `mouse` |
| `inherited(p)`: プレイヤー `p` が Inheritance を買ったか、トークンの下のカード | なし | 欄 `inherited_bought`、`inherited_card` |
| ランドスケープの一覧（`has_way`、`has_inheritance` は `pub(crate)` で、準備が拒むのに使うだけだった） | なし | 読み手 `landscapes()` を足し、欄 `landscapes` |
| 各プレイヤーの Debt（`Tokens::debt` は kernel の中にあり、観測の読み手がなかった） | なし | 読み手 `debt(p)` を足し、欄 `debt` |
| `size(Zone::PossessedTrash(p))`、`known(Zone::PossessedTrash(p), c)` | なし（区画は 14） | `size`、`known` の区画に 2 つ足す（15、16 番目） |
| Way の選択（`decision`、`legal`） | あり: 尋ねるのはターンの構造（フェイズ）、`step` は 2、合法手は Stop（札自身の手順）と Way のカード番号 | 変えない。テスト `a_game_with_a_way_is_accepted_at_setup_and_its_row_carries_the_way` が合法手の2つを確かめる |
| Event を買う答え（`legal`） | あり: Buy の決定の合法手に Event のカード番号 | 変えない。テスト `the_event_is_a_buy_answer_in_the_legal_list` |
| 観測の公開の読み手がないもの | ない | 版 2 にもない（下の「版 2 が持たないもの」と、後の作業） |

足した欄は 5 つ（`debt`、`landscapes`、`mouse`、`inherited_bought`、`inherited_card`）と、区画の軸の 2 つである。行は 141 個増えた（欄 13、`size` 2、`known` 126）。見込みの「10 欄より多い」には入らなかった。

### 版 2 の欄の決め方

- 版 1 の決め方をそのまま使う。数は整数のまま持つ。プレイヤーごとの欄は、見る人を先にせず席の順（P0、P1）に並べる（`vp`、`discard_top`、`deck_position`、`size` と同じ）。「ない」は -1 である。
- どの新しい欄も公開である。Debt、ランドスケープ、脇に置いたカード、トークンの下のカードは、どちらのプレイヤーにも見えるので（`observe.rs` の読み手の説明）、行の持つ情報は見る人の観測が持つものを超えない。足した読み手 `debt` と `landscapes` は、観測の持つ公開の状態をそのまま返す。`State` は触らない。
- 位置: 新しい欄は `discard_top` の直後、`kinds` の前に置く（席ごとの公開の値を、種類ごとの区画の前にまとめる）。区画は末尾に足すので、版 1 の区画の番号 0 から 13 は同じ順のまま残る。欄の位置は動くので、行は `dominion.layout` で名前から読む。
- `landscapes` は、対局のランドスケープのカード番号を小さい順に並べ、残りは -1 である（種類の欄と同じ規則。王国を作った順に依らない）。長さは 6 で、エンジンの一覧の容量と同じである。今の準備が受け入れるのは Way of the Mouse と Inheritance の 2 つで、どちらも持てる。
- `inherited_bought` は 1 か 0、`inherited_card` はトークンの下のカード番号で、買っていない時と、置ける札がなかった時は -1 である。2 つに分けたのは、「買った、札はまだない」と「買っていない」を 1 つの欄の符号で分けると、版 1 の -1 と -2 の意味（「位置が知られていない」「山札の先」）に、3 つ目の意味を重ねることになるからである。買った人が札を選ぶのは、買ったあとの次の決定で、その間の行は `inherited_bought` が 1、`inherited_card` が -1 である（テスト `a_game_with_inheritance_is_accepted_at_setup_and_its_row_carries_the_purchase`）。
- Estate がどのターンに Action の札になるかは、行から読める。`inherited_bought[turn_player]` が 1 のターンだけである。
- `check_setup` は Way も Event も拒まない。残る拒否は、1局の札が 320 枚を超える対局と、種類が 63 を超える王国（準備が拒む）である。「容量の最大が 0」と言うメッセージはもうない。Python の準備の失敗のメッセージは、足りない数と収まる数に、呼び出し側ができること（もっと少ない王国を名指す）を足した。

### 比べ方（往復の確かめ）

`Decoded` が、足した欄の全部を行だけから読み戻し（`debt`、`landscapes`、`mouse`、`inherited`）、`difference` が観測の読み手と比べる。区画が 16 になったので、`size` と `known` の比べも Possession の廃棄置き場の 2 区画を含む（版 1 では `lossless` が `possessed_trash_not_carried` を数えていた。欄を足したので、数えるのは「札のある観測の数」だけになり、`possessed_trash=` と出す）。バッチの検査 `lossless` の王国は、`selfcheck::pool` の 35 で Overlord、Way、Event を含む（`pool_kingdoms` と `WithCards` も、プールがランドスケープを持てば `random_kingdom_of` と同じに Way と Event を引く。ランドスケープのないプールは、前と同じ王国を引く）。`lossless` は対局を `par` で分けて走らせ、数は足し合わせるので、出力はスレッド数に依らない。例 `batch check` は、対局が 200 以上で、プールが Overlord、Way、Event を持つ時、`lossless_landscapes debt= mouse= inherited=` の 3 つの数が 0 でないことを要る。

### 行に入れないもの（版 2）

- 見る人のログ（`engine/src/view.rs`）は、版 2 の行に入れない。形が学習側の作りに依り、まだ決まっていない。
- 行動空間（792）は変えない。山札の位置（`DECK`、320）も変えない。今の王国で 320 を超えるものはなかった（`batch check` の 35 で `capped=0` と `differences=0`）。
- 観測が読み手を持たないものは、版 2 にもない。ターンの Action、Buy、コイン、Potion、勝利点トークン、State、保留効果、追加ターンの列、ターンの種類と操る人、Boon と Hex の山、選んでいる途中、見た印、フレーム、そして Way の選択がどのカードのプレイについてかである。次の節「版 2 が持たないもの」が一覧で、必要なら観測の単位が読み手を足し、版 3 で欄を足す。

### 後の版の足し方

欄は `encode.rs` の `field` の表に 1 つずつ書き、次の欄は前の欄の終わりから始まる（`Field::after`）。欄を足す、動かす、意味か大きさを変える時は、`VERSION` を 1 つ上げ、`FIELDS` の個数と `ALL` の並びを合わせ、`Decoded` に読み手を、`difference` に比べを足す。Python の欄の表は `encode::FIELDS` から作るので手で直さない。この文書の表は、`test_design_document.py` が位置、形、読み手を `layout` と比べる。区画を足す時は `ZONES` の末尾に足す。`dominion.layout` で名前から読む学習側は、位置が動いても読める。版が違う行は、読み手が先頭の版で断る。

### Python

`VecEnv(n, seed, kingdom, ..., landscapes=(), mouse=None)` と `Game(kingdom, seed, ..., landscapes=(), mouse=None)` は、ランドスケープの名前の並び（"Way of the Mouse"、"Inheritance"）と、Way が脇に置く王国のカードの名前を取る。名前のない王国（ランダム）に渡すと `ValueError` である。エンジンか符号化が断る王国は、`ValueError` で、メッセージにエンジンの文を含む（`kingdom: ...`）。`VecEnv` は作る時に1局を準備して確かめるので、断られた王国は最初の `reset` を待たずに分かる。欄の表（名前、位置、形）は `_core.fields()` が `encode::FIELDS` から作る。手で書いた別の表はない。

### 版 2 で確かめたこと

- Rust のテスト 621 件（main は 617）、Python のテスト 108 件（足したのは `test_landscapes.py` の 9 件）。書き間違い 117 行のうち、新しい 5 行（`check_setup_refuses_a_landscape`、`debt_of_the_other_player`、`heir_card_off_by_one`、`way_card_missing_from_the_row`、`landscapes_not_ascending`）のうち 4 行を含む 116 行が拒まれた。残る 1 行は `landscapes_not_ascending` で、最初の実行では正規表現が何も変えなかった。直した編集を手で当てると、テスト `a_changed_entry_of_a_landscape_field_is_a_difference` が落ちた。全体の再実行はしていない。
- 植えた誤りを 1 つずつ入れ、名前のあるテストとバッチの検査（`batch check 60 2 2 2 2 1 35`）の両方が落ちた。席の違う Debt（見る人の欄に相手の Debt）は `a_row_carries_each_players_debt` と `lossless`（`differences=30518`、最初は `debt of Player(0)`）、トークンの下の札が 1 ずれた行は `a_game_with_inheritance_is_accepted_at_setup_and_its_row_carries_the_purchase` と `differences=12936`（`inherited of Player(1)`）、Way の札が欠けた行は `a_game_with_a_way_is_accepted_at_setup_and_its_row_carries_the_way` と `differences=39776`（`mouse None against Some(...)`）。植えた誤りは残していない。
- `batch check 20000 2000 200 200 20 1 35`（35 種、`CHECK_THREADS=6`）: `lossless games=20000 differences=0`、`debt`、`mouse`、`inherited` の数はどれも 0 でなく、`unreached=0`。ただし `capped=51` で、この検査は失敗する。終わらない対局（ターンの番号が 32,768 に届く。最初は 1050 番）で、`DECISION_CAP` の前に符号化の限りに当たる。main の `lossless` も同じ対局で同じ誤りになる（main で `batch check 1100 2 2 2 2 1 35` が止まった）ので、この単位が起こしたものではない。原因は調べていない。検査は、この誤りで止まる代わりに `capped` に数えて失敗にする。
- 速さ（`speed state 33 5000 40 20261219` の `actor_row` の中央値）: 静かな時（1 分の load 3 前後）、main が 1,732 から 1,738 ns、枝が `landscapes` の欄の書き方を直す前は 1,833 から 1,844 ns（+6 パーセント）。原因は `landscapes` の欄を `Err` を返す形で書いたこと（`assert!` に変えると 1,745 ns）。直した枝は区画 2 つを足して 1,771 から 1,779 ns（+2.4 パーセント）。最後に交互に 3 回測った時は、他の仕事で load が 9 から 10 あり、main が 1,875 から 1,895 ns、枝が 1,888 から 1,896 ns（+0.4 パーセント）で、静かな時の値ではない。`python/bench/speed.py` は測っていない。

## 配列の受け渡しと写し

- `VecEnv.step` と `VecEnv.reset` は、呼び出し側の NumPy の配列を Rust が借り（`PyReadwriteArray`）、エンジンがそこへ直接書く。写しはない。`out` を渡さなければ、毎回新しい配列を NumPy で確保する（確保の分だけ遅い）。`out` を渡すと同じ配列に書くので、前の呼び出しの配列を後で読むなら、呼び出し側が写す。
- `actions` は、確かめる前に1回写す。Python の層は `np.array` で写してから型、形、範囲を確かめ、`uint16` に揃える（`np.ascontiguousarray`）。ネイティブの層も、借りた配列を `Vec` に写してから確かめて進める。呼び出し側の配列を別のスレッドが書いても、確かめた値と進める値は同じになる（上の 10）。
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
- 誤った使い方（受け入れ 9）: `test_misuse.py` の8つのテストが、合法でない行動（`IllegalActionError`、行と対局の番号）、長さと形と範囲の違う行動（`ValueError`。ただし 77480b3 より後は、`VecEnv.step` の範囲外の行動は `IllegalActionError` で、`Game.step` と同じである。長さと形の違いは今も `ValueError`。さらに第3回の直しの後は、`i128` に入らない大きさの整数も `Game.step` で `IllegalActionError` になる）、整数でない行動と型の違う出力の配列（`TypeError`）、`reset` の前の `step`（`RuntimeError`）、終わった取っ手の `step`（`GameOverError`）を確かめ、どの時も後で正しい呼び出しが通ることを確かめる。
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

## 第1回のレビューの直し

プルリクエスト 19 の2つのレビュー（1b307a4 を見たもの）が求めた直しである。方策に渡すものは変えていない（統括の決定 1 と 2）。

### 統括の決定 11: ターンの上限

- `VecEnv` と `Game` は `turn_limit` を取る。両方のプレイヤーのターンを合わせた番号の上限で、既定は 1,000（`dominion.DEFAULT_TURN_LIMIT`）、取れる範囲は 1 から `MAX_TURN_LIMIT` = 32,765 である。範囲の外は作る時に断る（Rust は `BatchError::TurnLimit`、Python は `ValueError`）。
- 上限の導き方: 行の `turn_number` と `turns` は `int16` で、32,767（`encode::MAX_TURN`）まで持てる。行を書くのはターンの番号が上限以下の対局だけである。1回の `step` はターンを多くて2つ進めて返る（規則 A1）ので、上限を確かめる時の対局はターン「上限 + 2」以下にいる。上限 + 2 ≤ 32,767 から、上限は 32,765 までである。この導き方は2つの仮定に立つ（`MAX_TURN_LIMIT` の docstring にも書いた）。(1) どの種類のターン（普通のターン、追加ターン、ほかのプレイヤーが操るターン）も、ターンの番号を1つだけ使い、2つ使うターンはない。(2) 規則 A1 がどの種類のターンにも成り立ち、1回の `step` が決定を返さないターンを通るのは1つまでで、2ターンを超えて進まない。基本セットでは、2つとも `probe-turns` の 5192f7c の `turn.rs`（1159 行目）と `turn-structure.md` の A1 が示し、テスト `a_step_runs_at_most_two_turns_with_auto_single_on_and_off` が `auto_single` の真と偽で、1回の呼び出しが進めるターンが 2（偽なら 1）を超えないことを確かめる。このテストは2ターン進む `step` を強いてはおらず、Possession と追加ターンも動かさない。ターンの種類を足す単位は、2つの仮定を確かめ直し、最大の上限のテストを木に入れて動かす。Caravan、Outpost、Possession を足した main を合わせた回で確かめ直した（下の「main を合わせた回」の「ターンの上限」）。テスト `a_game_at_the_largest_limit_ends_before_the_encoding_overflows`（Rust）と `test_a_handle_at_the_largest_limit_ends_before_the_encoding_overflows`（Python）が、上限 32,765 で何も買わない対局を上限まで進め、符号化の誤りなしに上限で終わることを確かめる。それでも、符号化があふれた時は panic でなく値（`encode::EncodeError`）を返す（`a_turn_number_past_the_encoding_is_an_error`）。
- 終わり方: `step` で進めた後、対局がエンジンの決まりで終わっていなければ、決める人の観測のターンの番号を読み、上限を超えていればそこで終える。その行は `done` が真、`ended_limit` が真で、次の対局の最初の決定を持つ。`Ended::limit` も真になる。上限を確かめるのは進めた後だけで、新しい対局の最初の決定はそのまま書く。
- 点: 決定は「終わった対局と同じ決まり（点、それから同点の決まり）で付ける」だった。この単位は付けていない。進行中の対局の点を返す公開の読み手がエンジンにない（`turn::score` は `pub(crate)` で、`turn.rs` は別のプルリクエストの範囲）からである。`pub(crate)` に手を伸ばさない約束（統括の指示）に従い、上限で終えた対局の `score` と `outcome` は 0 とし、`ended_limit` で印を付けた。この 0 は引き分けではない。`dominion.Tally` は上限で終わった対局を `limited` に数え、勝ち、引き分け、点に入れない。`Game.result` は `((0, 0), (0, 0), 上限を超えたターンの番号, True)` を返す。
- 置き換え方: エンジンに `State` の今の点を返す公開の読み手（例えば `GameResult` を返すもの）ができれば、`batch.rs` の `write_stepped` の上限の枝と、取っ手の `result` の2か所でそれを呼ぶ。Python の形（`turn_limit`、`ended_limit`、`score`、`outcome`、`agent_outcome`、`result` の4つ組）は変わらず、値が入るだけである。エンジンの `Rules` に上限が入れば、上限を超えた対局はエンジンが終わった対局として返す。その時 `VecEnv` と `Game` は自分の確かめをやめ、`turn_limit` を `Rules` に渡し、`ended_limit` はエンジンが返す印から書く。変わりようのない対局を証明して終える決まりも、同じ `done` の行で返せる。印を分けるなら `Batch` に欄を足す（名前の追加で、今ある名前は変わらない）。
- 1局の取っ手: `Game.step` も進めた後に同じ確かめをする。上限で終わった取っ手は `over` が真、`decision` が `None` で、`step`、`legal_mask`、`observe` は `GameOverError` を返す。`clone` と `determinize` は印を写す。この確かめのため、取っ手の `step` は毎回、決める人の観測を1つ作る（下の数）。

### 統括の決定 12: 本当の状態の名前

`VecEnv.game(i, seed)` は `VecEnv.debug_true_game(i, seed)` になった。古い名前はない（`test_the_true_state_handle_has_a_debug_name_only`）。`VecEnv.sample_game(i, seed)` を足した。`i` 行目の決める人の観測から `determinize` と同じ配り方で見えない札を配った取っ手で、探索はここから始める。王国と種から作る `Game` は審判の持ち物で、持つ人は各エージェントにそのエージェント自身の席の `observe` だけを渡す。README、docstring、型の stub に同じことを書いた。

### 直したこと

1. `reset` の前: `debug_true_game`、`sample_game`、`debug_true_state` は `step` と同じ `RuntimeError`（「no games are running: call reset first」）を返す。前は Rust の panic（`PanicException`、`BaseException` の下位）だった。`VecEnv::state` と `VecEnv::kinds` は対局のない行で `None` を返す。`n`、`turn_limit`、`timing` は `reset` の前も働く（`test_every_call_before_reset_works_or_raises_runtime_error`）。終わった取っ手は、前のとおり `step` と `legal_mask` が `GameOverError`、`observe`、`clone`、`determinize`、`result` は値を返す。
2. エラーの後の一貫性: `Illegal`、`Shape`、`NotReset` は何も動かす前に返り、状態も配列も変わらない（`an_illegal_action_names_its_row_and_game_and_moves_nothing` が状態と全配列の FNV を前後で比べる）。`Setup` と `Encode` は対局が動いた後に起きうるので、その時 `VecEnv` は全部の対局を捨て、`reset` まで `NotReset` を返す。古い `Offered` で答えを確かめる道はない（`a_step_that_fails_after_games_moved_leaves_no_game_until_reset`。3局目の準備で失敗する王国の決め方を使う）。
3. `Offered` は観測の合法手の並び（`Observation::legal`）から作り、呼び出し側の `obs` を読み直さない。`actor_row` が `Written` として返す。`step` の間に別のスレッドが `obs` を書いても、次の `step` が受け入れる答えは変わらない（`test_a_thread_writing_obs_during_a_step_cannot_change_what_the_next_step_accepts`）。
4. 例外: 範囲の外の整数は、`Game.step` では `IllegalActionError`、`Game.observe`、`Game.determinize`、`card_name`、`game_seeds`、作る時の `n`、`seed`、`turn_limit` では `ValueError` になる（前は `OverflowError` が混ざった）。整数でないものは `TypeError` のままである。準備の誤りは、Rust の `Debug` の文字列でなく、カードの名前と文で書く（例「kingdom: the engine does not run Ratcatcher yet」。この回の時点の例は Possession だったが、main を合わせた後は準備が Possession を受け入れる）。
5. 王国は10枚を名前で挙げる。ほかの枚数は `ValueError` で断る（`test_a_kingdom_names_ten_cards`）。
6. `dominion.join` は整数でない答えを `TypeError` で断る。`dominion.act(..., with_ids=True)` は方策に行の番号と対局の番号も渡す。`Batch.agent_outcome` と `Batch.agent_score` はエージェントの順の結果である。`import dominion as dm` で `dm.layout` と `dm.policies` が使える。
7. README: `out=` が前の配列を上書きすること、`done` の行が次の対局を持つこと、プレイヤーごとの遷移の作り方（例はテスト `test_readme.py` が実行する）、`reset` と `play` が同じ対局を始め直すこと、記憶を持つ方策の例、版 1 が持たないもの、方策に渡してはいけないもの、Rust の最小の版、別のプロジェクトへの入れ方。
8. Rust の最小の版: 依存の木の `rust-version` は 1.85（`cargo metadata --format-version 1 --locked --offline` を `python/` で読んだ。pyo3-macros、toml など）。`rustup toolchain install 1.85` の後、`cargo +1.85 check --locked --all-targets` が `engine/` と `python/` の両方で通った（`rustc 1.85.1`）。`python/Cargo.toml` に `rust-version = "1.85"` を書いた。`engine/Cargo.toml` はこの単位の範囲の外なので書いていない。
9. テスト: 設計文書の表の位置、形、読み手と区画の順の文（`test_design_document.py`）、`game_seeds` の返す順（`test_game_seeds_gives_the_chance_seed_second`）、GIL のテストは `step` が 0.05 秒以上かかる行の数まで行を増やす。

### この回の数

どれも1回の実行の出力で、コマンドを添える。エンジンの検査は 256c723 で動かした（この後のエンジンの変更は `lib.rs` の公開の名前を2つ減らしただけで、CI がもう一度動かす）。

- `cd engine && cargo clean && RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` も 0、`cargo test --locked` は `test result: ok. 295 passed; 0 failed`（前は 290。足したテストは `batch` に4つ、`encode` に1つ）、`./check_mutations.sh` は `mutations: 33 of 33 rejected for the stated reason` と `unit tests: 295 passed` を出した。
- 対局が変わっていないこと: `./target/release/examples/selfcheck 100000 2000 20261216 1000`、`selfcheck 50000 1000 4242 1000`、`obscheck 3000 5 60000 20261216 1000` の出力は、`seconds` の行を除いた 11 行、11 行、20 行が、第1のレビューが 1b307a4 で記録した出力と `diff` で同じだった。最初の行は `selfcheck agent=Uniform games=100000 steps=51550664 decisions=39629238 turns=11871586 capped=0 panics=0 census_failures=0 invariant_failures=0` である。`./target/release/examples/batch check 220 25000 2000 10000 300 20261216` は終了コード 0 で、`seconds` の行を除いて前の作業の記録と同じ7行（`lossless games=220 capped=0 own=114881 other=114881 over=440 differences=0` から `seats_alternate games=1000000 true` まで）を出した。load average は前が `{ 3.60 3.52 3.74 }`、後が `{ 12.63 13.13 12.01 }` だった。
- 新しく `git archive` した写し（`target` も `.venv` もない）で README のとおり `cd python && uv sync --locked && uv run --locked pytest -q` を実行し、`58 passed in 9.42s` を出した（前は 34）。続く `uv run --locked python examples/match.py --games 10000 --rows 512 --seed 1` は前と同じ表（Uniform `wins 0`、BigMoney `wins 10000`、引き分け 0、先手 4,994 と 5,006、平均の点 -0.35 と 50.95）と `ended at the turn limit  0  0` を出した。同じ写しの `python/` で `cargo fmt --check` と `RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は通った。
- 上限 20: `uv run --locked python examples/match.py --games 2000 --rows 256 --seed 1 --turn-limit 20` は `ended at the turn limit  2000  2000` を出した。20 ターンでは BigMoney も対局を終えないので、2,000 局の全部が上限で終わり、点を持たない。
- レビューの再現（`scratch/after_repro.py`、追跡しない）: 何も買わない2人の `dm.play(dm.VecEnv(2, 1), never_buy, never_buy, 1)` は 0.1 秒で返り、上限で終わった1局を数えた（前は 2.0 秒後に `PanicException`）。`VecEnv(3, 1)` を何も買わずに進めると、2,000 回の呼び出しで3局が上限で終わり、次の `step` も通った（前は 65,533 回目から毎回 panic）。Stop を答え続ける取っ手は 2,000 回の `step` で終わり、`result` は `((0, 0), (0, 0), 1001, True)`、その後の `step` と `observe` は `GameOverError` だった（前は 65,534 回の `step` の後に panic）。`reset` の前の `debug_true_game`、`sample_game`、`debug_true_state` は `RuntimeError: no games are running: call reset first` だった（前は `game` と `debug_true_state` が panic）。`Game.step(-1)` と `step(65536)` は `IllegalActionError`、`observe(256)`、`card_name(-1)`、`VecEnv(-1, 1)`、`VecEnv(2, 2**64)` は `ValueError` だった（前は `OverflowError`）。
- 別のプロジェクトへの入れ方: `uv venv --python 3.12 .venv` の後 `uv pip install --python .venv/bin/python -e <clone>/python` が 5.6 秒で終わり、`import dominion as dm` で `dm.layout` と `dm.policies` が読めた。
- 1局の取っ手の速さ（暫定、共有のマシン、前の load average `{ 13.13 9.85 6.67 }`）: `uv run --locked python bench/speed.py --sizes 64 --decisions 640000 --handle 400000 --seed 1` は `ns_per_step=1827.4`、`ns_per_observe=2979.8`、`ns_per_determinize=1375.1` を出した。`step` が上の表の 1,389.7 ns より長いのは、上限を確かめるために毎回観測を1つ作るからと読むが、部分を分けて測ってはいない。同じ実行の 64 行の `VecEnv` は1秒あたり 95,930 決定だった。
- CI: f859d34 の実行 49844536732 は `gh pr checks 19` で `ci pass 4m9s` だった。ログの時刻で `30-engine.sh` は 16:21:01 から 16:23:50 の 169 秒（`295 passed ... finished in 60.73s`）、`40-python.sh` は 16:23:50 から 16:24:16 の 26 秒（`58 passed in 5.05s`）である。前の頭 1b307a4 の実行は 5m2s で、`40-python.sh` は 33 秒だった（第2のレビューの記録）。この文書の後の頭の実行は、プルリクエストの本文に書く。

### この回の植えた誤り

19 の誤りを、この回で足したテストでない行に1つずつ植えた。`scratch/plants.py`（追跡しない）が `git archive` した写しに入れ、エンジンの誤りは `cargo test --locked --lib -- batch:: encode::`、Python とバインディングの誤りは `uv sync` で組み直して `pytest -q -x` を動かした（両方に効く誤りは、Rust で捕まらなければ Python も動かした）。1つは最初は捕まらず、テストを足して捕まった。

| 誤り | 落ちたテスト |
|---|---|
| 上限を1つ早く確かめる（上限のターンで終える） | `a_game_past_the_turn_limit_ends_there_with_the_mark_and_no_result`、`a_game_at_the_largest_limit_ends_before_the_encoding_overflows` |
| 終わった行のどれにも `ended_limit` を立てる | `every_row_is_the_deciding_player_s_observation_and_done_rows_carry_results` |
| 対局が動いた後の誤りで行を捨てない | `a_step_that_fails_after_games_moved_leaves_no_game_until_reset` |
| 上限の範囲を1つ広げる | `the_turn_limit_is_checked_at_construction` |
| 答えを呼び出し側の `obs` の合法手で確かめる | `test_every_row_is_the_deciding_player_s_own_observation` |
| `Offered` を符号化の後に呼び出し側の `obs` から読み直す | 最初は捕まらなかった（ほかのスレッドが書かなければ同じ値になる）。`test_a_thread_writing_obs_during_a_step_cannot_change_what_the_next_step_accepts` を足し、捕まった。この誤りの上で10回動かして10回落ち、直した木で10回動かして10回通った |
| 符号化のあふれを panic にする | `a_turn_number_past_the_encoding_is_an_error` |
| `sample_game` が本当の状態を返す | `test_a_sample_of_a_row_observes_as_the_row_steps_on_its_legal_actions_and_rarely_is_the_truth` |
| `sample_game` が相手の観測から配る | 同上 |
| `debug_true_game` を古い名前 `game` でも呼べる | `test_the_true_state_handle_has_a_debug_name_only` |
| 取っ手が上限を確かめない | `test_a_handle_past_its_limit_is_over_and_says_why` |
| `reset` の前の呼び出しが `ValueError` になる | `test_every_call_before_reset_works_or_raises_runtime_error` |
| 範囲の外の行動が `ValueError` になる | `test_a_handle_refuses_an_illegal_action_and_stays_where_it_was` |
| 何枚の王国でも受け入れる（11枚以上だけ断る） | `test_a_kingdom_names_ten_cards` |
| 準備の誤りを Rust の `Debug` の文字列で書く | `test_step_before_reset_and_bad_construction` |
| エージェントごとの結果を席の順のまま返す | `test_the_per_agent_result_follows_each_agent_across_seats` |
| `Tally` が上限で終わった対局を引き分けに数える | `test_play_ends_games_that_nobody_buys_in_and_counts_them` |
| `join` が小数の答えを受け入れる | `test_join_refuses_answers_that_are_not_integers` |
| `with_ids` が全部の行の対局の番号を渡す | `test_act_can_pass_each_policy_its_rows_and_game_numbers` |

統括が挙げた「上限で終えた対局をいつも引き分けにする」は、この回の作りでは上限で終えた対局が点を持たないので、植える場所がない。代わりに `Tally` が引き分けに数える誤りを植えた。

## 第2回のレビューの直し

プルリクエスト 19 の第2のレビュー（77480b3 を見たもの）が求めた7つの直しと、提案である。方策に渡すものは変えていない（統括の決定 1 と 2、11 と 12 も変えていない）。

### 直したこと

1. 上限で終わった対局を引き分けや点のついた対局と読ませない。README のプレイヤーごとの遷移の例は、上限で終わった対局の最後の遷移を作らない。以前は `(obs, action, 0, None)` を作り、引き分けの終わりと同じ形だった（上限 20 で `final=414 final with reward 0=414`）。`Tally.table` は勝率と平均の点を点のついた対局で割り、上限で終わった対局は専用の行にだけ出し、点のついた対局がなければ `-` と出す（上限 40 の 2,000 局で以前は `win rate 0.0020`、`mean points 0.10 0.00`、今は点のついた4局で `1.0000`、`51.00 0.75`）。`Game.result` の stub と、`Batch`、`Tally`、`play`、`caller.rs` の文言も直した。
2. `actions` を読むのは1回だけ。`NativeVecEnv.step` は答えを `Vec` に写してから確かめて進める。Python の層も `np.array` で写してから確かめる。前は、確かめた後で呼び出し側の配列を読み直して進めたので、別のスレッドが書くと `PanicException: an offered choice is legal` になった（`py_actions_race.py 65536 6` で6回中6回）。今は同じ呼び出しが6回とも返る。
3. README の `rust-version` の行を、本当のことに直した（`python/Cargo.toml` が書く。`engine/Cargo.toml` は書かないが、build 依存の `toml` が 1.85 を宣言する）。
4. GIL のテストは、測る `step` そのものを 0.15 秒以上に大きさを決める（前は最初の `step` と方策の時間で決め、測る `step` は 0.027 から 0.047 秒だった）。節 10 に、テストがすることを書いた。
5. README の「What encoding version 1 does not carry」を、7群の全部の一覧にした。この文書の「版 1 が持たないもの」と、括弧の型の名前が等しいことをテストが確かめる。
6. 提案: `reset(out=)` が `ended_limit` を消すテスト、サンプルの偶然の源が配った後も続くテスト、`VecEnv.turn_limit` と `n` をネイティブの環境から読む、到達できない経路の2つの誤った文（`reset` の文書、`Setup` の文）、`Game.step(True)` を断る、`VecEnv.step` の範囲外の行動を `IllegalActionError` にそろえる、`with_ids` の対局の番号が記憶の鍵でありモデルの入力でないことの README の1文、`MAX_TURN_LIMIT` の2つの仮定（コードとこの文書）。
7. この節と、プルリクエストの本文。

### 上限で終わった対局の 0 を結果と読みうる場所（調べたところ）

`git diff origin/main...HEAD` の足した行から、`score`、`outcome`、`vp`、`wins`、`ties`、`points` を読む場所を全部調べた。結果と読ませない直しを入れたのは次である。README のプレイヤーごとの遷移の例、`Tally.table`（勝率と平均の点）、`Game.result` の stub、`Batch` と `Batch.agent_outcome`、`agent_score` の docstring、`Tally` と `play` の docstring、`engine/examples/caller.rs`（上限で終わった対局を「終わった対局」と「Aが勝った」に数えていたので、別に数える）。変えなくてよかったのは次である。`Tally.add`（上限で終わった対局は点にも勝ちにも引き分けにも足さない）、`batch::check` の各検査（既定の上限では上限で終わる対局がなく、`actor_rows` は `ended_limit` の行が結果を持たないことを確かめる）、`bench/speed.py`（結果を読まない）、`examples/match.py`（`Tally.table` を印字する）、`policies.py`（結果を読まない）、符号化の欄 `over`、`vp`、`winner`、`turns`（上限で終わった対局の観測は返さないので、この欄に 0 は入らない）。

### この回の数

どれも1回の実行の出力で、コマンドを添える。load average は共有のマシンの値である。

- `cd engine && cargo clean`（`Removed 1219 files, 313.5MiB total`）の後、`RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo fmt --check` は 0、`cargo test --locked` は `test result: ok. 297 passed; 0 failed`（前は 295。足したテストは `a_step_runs_at_most_two_turns_with_auto_single_on_and_off` と `a_reset_that_fails_to_set_up_a_game_leaves_the_running_games_alone`）、`./check_mutations.sh` は `mutations: 33 of 33 rejected for the stated reason` と `unit tests: 297 passed` を出した。`python/` の `cargo fmt --check` と `RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は 0 だった。
- 対局が変わっていないこと: `selfcheck 100000 2000 20261216 1000`、`selfcheck 50000 1000 4242 1000`、`obscheck 3000 5 60000 20261216 1000` の出力は、`seconds` の行を除いた 11 行、11 行、20 行が、第2のレビューの記録と `diff` で空だった。`batch check 220 25000 2000 10000 300 20261216` は終了コード 0 で、`seconds` の行を除いて前の作業の記録と同じだった（`lossless games=220 capped=0 own=114881 other=114881 over=440 differences=0` から `seats_alternate games=1000000 true`）。load average は前が `{ 10.42 9.28 10.72 }`、後が `{ 15.38 13.49 10.73 }` だった。
- 新しく `git archive` した写し（`target` も `.venv` もない）で README のとおり `uv sync --locked`、`uv run --locked pytest -q`（`70 passed in 33.33s`。前は 58。この後に1つ足して、最後の頭は 71）、`uv run --locked python examples/match.py --games 10000 --rows 512 --seed 1` を実行した。表は前と同じ（Uniform `wins 0`、BigMoney `wins 10000`、先手 4,994 と 5,006、`mean points -0.35 50.95`）で、`ended at the turn limit  0  0` だった。
- 直しの再現（第2のレビューの手順を前と後で）:
  - 上限 20 の README の遷移の例（`scratch/repro_readme.py`）: 前は `final=414 final with reward 0=414 rewards=[0]`、後は `final=0 final with reward 0=0 rewards=[]`。
  - 上限 40 の 2,000 局の表（BigMoney 対 Uniform、256 行、種 1）: 前は `win rate 0.0020`、`mean points 0.10 0.00`、後は `games 2000, 4 scored`、`win rate 1.0000 0.0000`、`mean points 51.00 0.75`、`ended at the turn limit  1996  1996`。
  - `py_actions_race.py 65536 6`: 前は 6 回中 6 回 `PanicException (Exception: False): an offered choice is legal`、後は 6 回中 6 回 `returned`（0.325 から 0.329 秒）。
- 競合のテスト（`test_a_thread_writing_actions_during_a_step_cannot_make_it_apply_what_it_did_not_check`）: 頭で 10 回動かして 10 回通った。古い作り（Python の層も写さず、ネイティブの層も借りる）に戻して 10 回動かすと、`[python]` と `[native]` の両方が 10 回とも落ちた。ネイティブの層だけを古くすると `[native]` が 10 回落ち、`[python]` は 10 回通った（Python の層の写しが先に守る）。書き込みが `step` の間に着いたことは、書くスレッドの最初の1周が終わった時刻（`step` の開始から約 0.02 秒、`step` は約 0.16 秒）で示した。
- GIL のテスト（`test_step_releases_the_gil`）: 頭で 10 回動かして 10 回通った。`step` は 0.164 から 0.513 秒（32,768 局）、最長の停止は 0.0001 から 0.0428 秒だった。`py.detach` を外して GIL を持ったまま進める誤りでは 10 回とも落ち、`step` は 0.164 から 0.171 秒、最長の停止は 0.156 から 0.159 秒だった。
- obs を書く競合のテスト（`test_a_thread_writing_obs_...`）は、「`Offered` を符号化の後に呼び出し側の `obs` から読み直す」誤りの上で 10 回落ち（`IllegalActionError: row 2 (game 2): action 0 is not legal there`）、頭で 10 回通った。前の版の `scribbled > 0` の確かめは、書くスレッドが `step` の後も書き続けるので、いつも真だった。今は最初の1周が終わった時刻が `step` の中にあることを確かめる。

### この回の植えた誤り

直した行に1つずつ植えた（`scratch/plants.py`、追跡しない）。`git archive` した写しに入れ、Rust を変える誤りは `uv sync --locked` で組み直して `uv run --locked pytest -q` を、エンジンの Rust の誤りは `cargo test --locked --lib batch::` を動かした。20 を植え、18 が捕まり、2 は捕まらなかった。捕まらなかった1つ（Python の層が写さない）にはテスト `test_the_checked_actions_are_a_private_copy_of_the_callers_array` を足し、足した後で入れ直すと捕まった。残る1つは Python から届かない道の文言で、捕まらない。

| 誤り | 落ちたテスト |
|---|---|
| `Tally` が全部の局で割る | `test_the_table_divides_by_the_scored_games_only` |
| 点のついた対局がない時に `0` と出す | `test_a_table_of_limited_games_only_prints_no_rate` |
| `Tally` が上限で終わった対局を勝ちと引き分けに数える（`return` を消す） | 同上 |
| README の例が上限で終わった対局の最後の遷移を報酬 0 で作る | `test_the_transition_example_makes_no_final_transition_for_a_game_cut_off_by_the_turn_limit` |
| m13: `VecEnv.turn_limit` がいつも既定の値 | `test_the_turn_limit_and_the_row_count_are_read_from_the_native_environment` と上の README のテスト |
| `VecEnv.step` の範囲外の行動が `ValueError` | `test_an_action_outside_the_action_space_raises_what_a_handle_raises` |
| Python の層が呼び出し側の配列を写さない | 最初は捕まらず（ネイティブの層が写す）、`test_the_checked_actions_are_a_private_copy_of_the_callers_array` を足して捕まる |
| README が「両方の manifest に `rust-version`」と書く | `test_the_readme_says_which_manifest_states_rust_version` |
| `engine/Cargo.toml` に `rust-version` を足す | 同上 |
| README の一覧の1群の型の名前が変わる | `test_the_list_of_what_version_2_does_not_carry_is_the_readmes` |
| この文書の一覧の型の名前が変わる | 同上 |
| m4: `reset` が `ended_limit` を消さない | `test_reset_into_out_clears_every_result_array_including_ended_limit` |
| m11: `sample_game` の偶然の源が配った後に始めに戻る | `test_a_sample_s_chance_stream_continues_after_the_deal` |
| 確かめた後で呼び出し側の `actions` を読み直す（ネイティブの層だけ） | `...cannot_make_it_apply_what_it_did_not_check[native]`（10 回中 10 回） |
| 同上、Python の層も（前の作り） | 同上の `[python]` と `[native]`（10 回中 10 回） |
| `bool` を整数として受け入れる | `test_a_bool_is_not_an_integer_argument` |
| `step` が GIL を持ったまま進める | `test_step_releases_the_gil`（10 回中 10 回） |
| `Offered` を符号化の後に行から読み直す | `test_a_thread_writing_obs_during_a_step_cannot_change_what_the_next_step_accepts`（10 回中 10 回） |
| 失敗した `reset` が走っている対局を捨てる | `a_reset_that_fails_to_set_up_a_game_leaves_the_running_games_alone` |
| 失敗した `reset` の文言が「対局は走っていない」と言う（呼び出し側の旗の誤り） | 捕まらない。Python から届かない道で、文言を作る純粋な関数 `setup_text` はテストする（`a_set_up_error_names_the_games_that_run_only_after_a_step_moved_them`）が、呼び出しの側の旗は試せない |

## 第3回のレビューの直し

プルリクエスト 19 の第3のレビュー（d7d6b0d を見たもの）は、対局が変わっていないこと、方策に何も新しく渡らないこと、第2回の7つの直しを認めた。直すよう求めたのは、スレッドの時刻に頼る3種のテスト（GIL、`actions` を書く2つ、`obs` を書く1つ）だけである。負荷の下で正しいコードで落ち（GIL のテストが 12 並列と 48 の busy loop で 36 回中 6 回、主スレッドの 20 ms の止まりで競合の2つ、2.1 倍速いマシンで大きさ決め）、誤ったコードで通った（GIL を持ったままが 12 回中 1 回、ネイティブの層だけの `actions` の読み直しが 12 回中 2 回）。テストが正しいコードで落ちると、本当に壊れた日に無視される。この回は3種のテストを作り直し、提案を直した。`engine/` は変えない。

### 3種のテストの決め方

どれも、別のスレッドが正しい時に動くことを要る。作る前の決め方（壁の時間に対する割合）は、機械が止まるとそれだけで落ち、または通った。今は、その回に測ったもので「効く状況が作れたか」を決め、作れなければ理由を出して skip する。決まりは3つである。通るのは、状況を見て、コードが正しく振る舞った時だけ。落ちるのは、状況を見て、コードが誤って振る舞った時だけ。状況が作れなかった時は skip し、測ったものを理由に出す。skip は通ったことにならず、落ちたことにもならない。CI は `pytest -q` を動かし、`python/pyproject.toml` の `addopts = "-rs"` が skip の行を理由付きで印字する。

| テスト | 状況 | 通る | 落ちる | skip |
|---|---|---|---|---|
| `test_step_releases_the_gil` | エンジン自身の時間（`env.timing()` の差）の中に、呼び出しの外の時間を両端から引いた窓を取る。窓は主スレッドがどこで止まっても GIL を外した部分の中に入る | 窓の前半と後半に別のスレッドの印がある（GIL を持ったままなら印は打てない） | 窓に印がなく、直後に主スレッドが眠るだけの対照では同じスレッドが前半と後半に印を打つ step が4回 | 窓が 0.02 秒未満、対照でもスレッドが動かなかった、10回で決まらない |
| `...cannot_make_it_apply_what_it_did_not_check[python\|native]` | 書くスレッドの最初の1周の終わりが、`start` にエンジンの適用の秒を足した時刻以下（最後の行はその後で適用された） | `step` が返り、全部の配列が誰も書かない `step` と等しい | `step` が返らない（`PanicException`）、配列が違う、書いていないのに断った | 書き込みが写しより前に着いた（`step` が `IllegalActionError`）、書き込みが遅れた、書かなかった |
| `...writing_obs_during_a_step...` | 書くスレッドの完全な1周が、行の書き込みの段階に 60 以上入った | 次の `step` が `obs` を書かれる前の答えを受け入れる | 次の `step` が `IllegalActionError`（`Offered` を行から読み直している） | 周が 60 未満 |

各テストの説明は節 10 にある。GIL のテストの窓は、エンジンが数えた時間の中に入ることだけを根拠にし、印を打つスレッドがいつ動いたかには依らない。

競合なしに示せること、示せないこと。(1) Python の層の写しは競合なしに示せる（`test_the_checked_actions_are_a_private_copy_of_the_callers_array`）。(2) ネイティブの層の写しは競合なしに示せない。写しと適用の間は GIL を外した Rust の中で、Python からそこに挟める処理がない。呼び出しが返った後に配列を書き換えても、写しが先にあったことは見えない。`python/rust/lib.rs` に呼び出しの間に走る処理を足せば示せるが、足さない。(3) `Offered` を符号化の直後に行から読み直す誤りは、行ごとの短い間に当たる書き込みでしか現れず、競合なしには示せない。呼び出しの後で `obs` と `mask` を書いても `Offered` が変わらないことは、競合なしの `test_answers_are_checked_against_what_the_engine_offered_not_the_caller_s_arrays` が示す。示せないものは、書くスレッドが段階の間ずっと書いていたことを数えて、その上で示す。

### 直したこと（提案を含む）

1. 3種のテスト: 上の表。大きさは `sized_rows` が、1つの環境の3回の `step` の中央値で決める。速いマシンで 65,536 行でも 0.15 秒に届かない時は、中央値が 0.05 秒以上ならそのまま測り、それ未満なら skip する。落とさない。
2. `Tally.add` の `limited` は必須の引数で、名前でしか渡せず、既定の値がない。呼ぶ側は `play` と2つのテストで、直した。
3. `Tally.table` の行「games going first」は、点のついた対局を数える「scored games going first」にした（`Tally.scored_first`）。`Tally.first` は今も全部の対局を数える。表の行は、点のついた対局で数えるか、見出しの `games N, S scored` と専用の行でそうでないと言うか、のどちらかである。点のついた対局がない見出し（`games N`）のテストを足した。
4. `Game.step` に `i128` に入らない整数を渡すと、`IllegalActionError`（以前は `ValueError`）。`2**127`、`-(2**127) - 1`、`2**200`、`-(2**200)`、`10**5000` を `test_out_of_range_integers_raise_the_batch_calls_exceptions` に足した。変えたのは `python/rust/lib.rs` の `action_arg` だけである。
5. README と `VecEnv` の docstring: 「何も安全でないことは起きない」と書くのをやめ、測ったこと（落ちず、対局が食い違うことも見なかった）と、渡した配列を書くことは対応の外であることを書いた。`actions` は層ごとに写す（`VecEnv.step` で2回）と書いた。
6. この節の前の「誤った使い方」の項（`test_misuse.py` の説明）に、`VecEnv.step` の範囲外の行動が 77480b3 より後は `IllegalActionError` であることを足した。
7. プルリクエストの本文を頭に合わせた。

### この回の数

コマンドは `scratch/`（追跡しない）の台本である。`scripts/runs.sh <python のディレクトリ> <名前> <回数> <並列> <-k の式>` は、回ごとに `.venv/bin/python -m pytest -v -s -rs --junitxml=... tests/test_agents.py -k "releases_the_gil or writing"` を1つの処理で動かし、前後に `sysctl -n vm.loadavg` を読む。`scripts/burn.sh start 48` は `yes > /dev/null` を 48 本起こし、`scripts/burn.sh stop` はその処理番号で止める。`scripts/stall_runs.sh <ディレクトリ> <名前> <回数> <並列> <止まりの種類>` は、第3のレビューの `inject.py` を新しいテストに合わせた `scripts/inject.py` を動かす。数は `scripts/parse_runs.py` と `scripts/parse_stalls.py` が junit の XML と出力から数えた。テストは 115434a（これ以後はテストの変更なし）。load は `sysctl -n vm.loadavg` の1分値で、共有のマシンの値である（重い条件の最小は、busy loop を起こす前に読んだ値）。

正しいコード（頭、各テスト）:

| 条件 | テスト | 回数 | 通る | skip | 落ちる | 1分の load（最小 / 中央 / 最大） |
|---|---|---|---|---|---|---|
| 順に1回ずつ（`runs.sh head/python correct_quiet 30 1`） | GIL | 30 | 30 | 0 | 0 | 4.0 / 4.9 / 24.2 |
| 順に1回ずつ（`runs.sh head/python correct_quiet 30 1`） | actions[python] | 30 | 30 | 0 | 0 | 4.0 / 4.9 / 24.2 |
| 順に1回ずつ（`runs.sh head/python correct_quiet 30 1`） | actions[native] | 30 | 30 | 0 | 0 | 4.0 / 4.9 / 24.2 |
| 順に1回ずつ（`runs.sh head/python correct_quiet 30 1`） | obs | 30 | 30 | 0 | 0 | 4.0 / 4.9 / 24.2 |
| 12 並列と `yes` 48 本（`runs.sh head/python correct_heavy 72 12` の前に `burn.sh start 48`） | GIL | 72 | 69 | 3 | 0 | 4.3 / 81.3 / 134.8 |
| 12 並列と `yes` 48 本（`runs.sh head/python correct_heavy 72 12` の前に `burn.sh start 48`） | actions[python] | 72 | 53 | 19 | 0 | 4.3 / 81.3 / 134.8 |
| 12 並列と `yes` 48 本（`runs.sh head/python correct_heavy 72 12` の前に `burn.sh start 48`） | actions[native] | 72 | 56 | 16 | 0 | 4.3 / 81.3 / 134.8 |
| 12 並列と `yes` 48 本（`runs.sh head/python correct_heavy 72 12` の前に `burn.sh start 48`） | obs | 72 | 68 | 4 | 0 | 4.3 / 81.3 / 134.8 |

止まりを入れた正しいコード（`scripts/stall_runs.sh head/python <名前> 12 6 <種類>`、`fast_machine` は並列 4）:

| 入れた止まり | テスト | 回数 | 通る | skip | 落ちる |
|---|---|---|---|---|---|
| `sizing_stall`（大きさ決めの 1 回の `step` に 0.2 秒） | gil | 12 | 12 | 0 | 0 |
| `sizing_stall`（大きさ決めの 1 回の `step` に 0.2 秒） | obs | 12 | 12 | 0 | 0 |
| `sizing_stall`（大きさ決めの 1 回の `step` に 0.2 秒） | race[native] | 12 | 12 | 0 | 0 |
| `sizing_stall`（大きさ決めの 1 回の `step` に 0.2 秒） | race[python] | 12 | 11 | 1 | 0 |
| `call_stall 0.0` | race[native] | 12 | 10 | 2 | 0 |
| `call_stall 0.0` | race[python] | 12 | 11 | 1 | 0 |
| `call_stall 0.01` | race[native] | 12 | 12 | 0 | 0 |
| `call_stall 0.01` | race[python] | 12 | 12 | 0 | 0 |
| `call_stall 0.02` | race[native] | 12 | 10 | 2 | 0 |
| `call_stall 0.02` | race[python] | 12 | 9 | 3 | 0 |
| `call_stall 0.05` | race[native] | 12 | 0 | 12 | 0 |
| `call_stall 0.05` | race[python] | 12 | 0 | 12 | 0 |
| `fast_machine`（目標 0.5 秒） | gil | 12 | 12 | 0 | 0 |
| `fast_machine`（目標 0.5 秒） | obs | 12 | 12 | 0 | 0 |
| `fast_machine`（目標 0.5 秒） | race[native] | 12 | 12 | 0 | 0 |
| `fast_machine`（目標 0.5 秒） | race[python] | 12 | 12 | 0 | 0 |
| `pre_stall 0.05`（呼び出しの中、ネイティブの前） | gil | 12 | 12 | 0 | 0 |
| `pre_stall 0.05`（呼び出しの中、ネイティブの前） | race[python] | 12 | 0 | 12 | 0 |
| `post_stall 0.05`（呼び出しの中、ネイティブの後） | gil | 12 | 12 | 0 | 0 |
| `post_stall 0.05`（呼び出しの中、ネイティブの後） | race[python] | 12 | 12 | 0 | 0 |
| GIL を持ったままの誤りに `pre_stall 0.05` | gil | 12 | 0 | 0 | 12 |
| GIL を持ったままの誤りに `pre_stall 0.05` | race[python] | 12 | 0 | 12 | 0 |

skip の理由は、止まりのない `call_stall 0.0` と `sizing_stall` では、書き込みが適用の終わりより遅れたか（5件）、写しより前に着いたか（1件）のどちらかだった。`call_stall 0.05` と `pre_stall 0.05` の競合は、書き込みが写しより前に着き、`step` が `IllegalActionError` を返し、書くスレッドが書き始めていたことを確かめた上で、12回とも skip した。

### この回の植えた誤り

どれも `git archive` した写しに1つずつ入れた（`scratch/make_plants.sh`、追跡しない）。各行は、その誤りに効くテストだけを動かした（`-k` の式は `writing_actions`、`releases_the_gil`、`writing_obs`）。

| 誤り | 条件 | テスト | 回数 | 通る | skip | 落ちる | 1分の load（最小 / 中央 / 最大） |
|---|---|---|---|---|---|---|---|
| `actions` を確かめた後で読み直す（Python の層もネイティブの層も） | 2 並列 | actions[python] | 12 | 0 | 0 | 12 | 13.3 / 39.2 / 46.3 |
| `actions` を確かめた後で読み直す（Python の層もネイティブの層も） | 2 並列 | actions[native] | 12 | 0 | 0 | 12 | 13.3 / 39.2 / 46.3 |
| `actions` を確かめた後で読み直す（Python の層もネイティブの層も） | 12 並列と `yes` 48 本 | actions[python] | 12 | 0 | 1 | 11 | 41.7 / 47.6 / 53.6 |
| `actions` を確かめた後で読み直す（Python の層もネイティブの層も） | 12 並列と `yes` 48 本 | actions[native] | 12 | 0 | 2 | 10 | 41.7 / 47.6 / 53.6 |
| 同じ、ネイティブの層だけ | 2 並列 | actions[python] | 12 | 11 | 1 | 0 | 41.8 / 50.9 / 59.7 |
| 同じ、ネイティブの層だけ | 2 並列 | actions[native] | 12 | 0 | 2 | 10 | 41.8 / 50.9 / 59.7 |
| 同じ、ネイティブの層だけ | 12 並列と `yes` 48 本 | actions[python] | 12 | 12 | 0 | 0 | 53.6 / 56.8 / 60.1 |
| 同じ、ネイティブの層だけ | 12 並列と `yes` 48 本 | actions[native] | 12 | 0 | 1 | 11 | 53.6 / 56.8 / 60.1 |
| `step` が GIL を持ったまま進める | 2 並列 | GIL | 12 | 0 | 0 | 12 | 47.1 / 54.4 / 62.4 |
| `step` が GIL を持ったまま進める | 12 並列と `yes` 48 本 | GIL | 12 | 0 | 0 | 12 | 60.1 / 62.2 / 66.3 |
| `Offered` を符号化の後に `obs` から読み直す | 2 並列 | obs | 12 | 0 | 0 | 12 | 42.4 / 43.8 / 54.2 |
| `Offered` を符号化の後に `obs` から読み直す | 12 並列と `yes` 48 本 | obs | 12 | 0 | 0 | 12 | 66.3 / 67.9 / 69.4 |

`actions` の誤りでネイティブの層だけを古くした行の `[python]` は、通るのが正しい。Python の層の写しが守るからで、その層のコードは誤っていない（`[native]` が落ちる）。`scratch/scripts/runs.sh plants/<名前>/python plant_<名前>_<条件> 12 <並列> <-k の式>`。誤りの入れ方: `scratch/make_plants.sh`（`lib.rs` の `to_vec()` を消す、`py.detach` を外す、`batch.rs` の `Offered::of` を `obs` から作る、`batch.py` の `np.array` を `np.asarray` にする）。2 並列の行も、その時の機械は静かでなく（1分の load は右の欄）、静かな条件は作れなかった。

提案の誤りを、`git archive` した別の写し（`scratch/scripts/plant2.py <名前>`、`pytest -q -rf`）に1つずつ入れた。

| 誤り | 落ちたテスト |
|---|---|
| `Tally.add` の `limited` に既定の値 `False` を戻す | `test_limited_is_required_and_keyword_only` |
| 表の行が全部の対局（`first`）を数える | `test_the_table_divides_by_the_scored_games_only`、`test_a_table_of_limited_games_only_prints_no_rate` |
| `scored_first` が上限で終わった対局も数える | 同じ2つと `test_the_header_of_a_table_with_no_limited_game_names_no_scored_count` |
| 見出しがいつも `games N, S scored` | `test_the_header_of_a_table_with_no_limited_game_names_no_scored_count`（第3のレビューが捕まらないとした誤り） |
| 大きすぎる整数が `ValueError` | `test_out_of_range_integers_raise_the_batch_calls_exceptions` |

### 確かめきれていないこと

- GIL のテストの窓の根拠は、エンジンの `timing()` の3つの秒が呼び出しの中で GIL を外した部分に入ることである。`timing()` が実際より長く数える誤りは、このテストでは見えない（窓が実際の GIL を外した部分からはみ出し、誤った通りが出うる。推測で、測っていない）。
- GitHub の実行機の上での skip の率は測っていない。CI は 1 回通った（下のプルリクエストの記録）。
- `obs` の競合は、段階の間に何周書いたかを数えるが、周ごとの当たり率は測っていない。

## main を合わせた回（Caravan、Outpost、Possession、Potion）

main（6f26ff7）は、準備が受け入れるカードに Caravan、Outpost、Possession と、Possession が要る Potion を足した。追加ターン（Outpost のターン）、ほかのプレイヤーが決めるターン（Possession のターン）、場に残る札、コストの Potion の部分である。この回は main をこのブランチに合わせ（合わせたコミット e843e91、rebase でなく合わせるコミット）、バッチの層と Python のパッケージがこれらの札の対局でも正しいかを確かめた。main が持つファイル（`turn.rs`、`observe.rs`、`zones.rs`、カード、`selfcheck.rs`、`obscheck.rs`、規則の文書）は変えていない。数はどれも1回の実行の出力で、コマンドを添える。マシンは共有の Apple M4 Max（16 コア）である。

### 合わせた時の結果（何も変える前）

- `cd engine` で `cargo fmt --check` と `RUSTFLAGS="-D warnings" cargo check --locked --all-targets` は終了コード 0、`cargo test --locked` は `test result: ok. 407 passed; 0 failed`（文書テストは `2 passed`）、`./check_mutations.sh` は `mutations: 34 of 34 rejected for the stated reason` と `unit tests: 407 passed` を出した。main は 386、このブランチが足したテストは 21 で、386 + 21 = 407 である。`cargo test --locked -- --list` の名前を3つの木で比べ、main の名前で合わせた木にないものは 0、d6361bd の名前で合わせた木にないものは 7 で、7 つとも main にもない（main が base の後で消すか名前を変えたテスト）。
- Python のパッケージは組み立てられなかった。`uv sync --locked` が `error[E0004]: non-exhaustive patterns: &Zone::PossessedTrash(_) not covered`（`python/rust/lib.rs` の区画の名前の一覧）で止まった。main が `Zone` に `PossessedTrash` を足し、文字の衝突はないが、網羅の `match` が通らなくなった。統括の試しは `engine/` の `cargo check` だけで、`python/` を組み立てていなかった。直しは名前を1つ足すだけで（deaac58）、`ZONES` にこの区画はないので、出力は変わらない。直した後、`python/` の `cargo fmt --check` と warnings を拒む `cargo check` は 0、`cargo test --locked` は `1 passed`、`uv run --locked pytest -q -rs` は `73 passed in 35.82s`、`examples/match.py --games 10000 --rows 512 --seed 1` は下の表の値を出した。
- 対局が変わっていないこと: main と合わせた木の release で `selfcheck 100000 2000 20261216 1000`、`selfcheck 50000 1000 4242 1000`、`obscheck 3000 5 60000 20261216 1000` を動かし、`seconds` の行と load の行を除いた出力が `diff` で同じだった（57 行。3つとも終了コード 0。load average は前が `{ 3.18 4.35 10.75 }`）。最初の行は `selfcheck agent=Uniform games=100000 steps=51544895 decisions=39472985 turns=11960754 capped=0 panics=0 census_failures=0 invariant_failures=0` である。
- `batch check 220 25000 2000 10000 300 20261216` は終了コード 0 で、`lossless games=220 capped=0 own=114756 other=114756 over=440 differences=0`、`two_worlds sampled=25000 opening=2000 states_differ=25609 rows_equal=27000`、`actor_rows rows=64064 done=133 mismatches=0`、両方の `equivalence games=10000 equal=10000`、`reproducible calls=601 calls_equal=601 games=300 games_equal=300`、`seats_alternate games=1000000 true` を出した（load average は前が `{ 3.25 4.34 10.71 }`）。

### 動いた数

ランダムな王国は 29 枚から引くようになった（`accepted_kingdom_cards`、`selfcheck::KINGDOM_CARDS`）。同じ種でも対局が変わるので、種に決まる数は動く。前の節にある数は、それぞれの節が名指す頭の記録として残し、この回の値をここに書く。この回、`batch::check` の各検査と `examples/batch.rs` が王国カードの候補（`pool`、26 か 29）を取るようにした。26 枚（`selfcheck::BASE_SET`）では、カードを足す前と同じ王国を種ごとに引く。

| 数（書いてある所） | 前（d6361bd） | 合わせた木、29 枚 | 26 枚で前の値になるか | 動いた理由 |
|---|---|---|---|---|
| `lossless` の `own`（確かめたこと、第1回と第2回の数） | 114,881 | 合わせた時 114,756、この回の検査で 105,078 | なる（`batch check 220 25000 2000 10000 300 20261216 26` が `own=114881`） | 29 枚から王国を引く。この回の検査は、4局のうち2局を Possession を入れた王国で欲張りの方策が打つ |
| `two_worlds` の `states_differ` | 25,612 | 25,609 | なる（同じ実行が `states_differ=25612 rows_equal=27000`） | 29 枚から王国を引く |
| `actor_rows` の `done` | 130 | 133 | なる（同じ実行が `actor_rows rows=64064 done=130 mismatches=0`） | 29 枚から王国を引く |
| `equivalence`、`reproducible`、`seats_alternate` | 全部等しい | 全部等しい | 全部等しい | 動いていない |
| `match.py` の表（確かめたこと、各回の数） | 先手 4,994 と 5,006、平均の点 -0.35 と 50.95 | 先手 5,002 と 4,998、平均の点 -0.37 と 50.95。勝ちは 0 と 10,000 のまま | Python の `VecEnv` は候補を選べないので、Python では測れない。同じ `VecEnv` を 26 枚で動かす Rust の検査（上の3行）は前の値を出す | どの対局の王国も 29 枚の一覧から引く |
| `samples=` の行（確かめたこと） | `steps_from_samples=32482 differ_from_truth=9248` | `samples=10000 positions=1000 steps_from_samples=31582 differ_from_truth=9246`（`uv run --locked pytest -q -s -k samples`） | テストが `dm.kingdom_cards()`（29 枚）から王国を引くので、測れない | 同上 |
| `selfcheck 100000 2000 20261216 1000` の最初の行（第1回と第2回の数） | `steps=51550664` | `steps=51544895` | なる（`selfcheck 100000 2000 20261216 1000 26` が `selfcheck agent=Uniform games=100000 steps=51550664 decisions=39629238 turns=11871586 capped=0 ...`） | main の `selfcheck` が既定で 29 枚から引く |

### Possession のターンと追加ターン

行が持つべきこと: どの決定でも、行は決める人（`actor`）の観測で、`seat` と `viewer` がその人である。Possession のターンでは、操る人がどの決定もする（turn-structure.md の手順 1.5）ので、行は操る人の観測、`seat` は操る人、`subject` と `turn_player` は操られる人である。

数（29 枚）:

- `batch check ... 20261216`（29 枚、この回の検査）の `actor_rows`（一様な方策、64 行を 1,000 回）は `actor_rows_turns possessed=0 outpost=122 actor_not_turn_player=292` だった。一様な方策は Possession をほとんど買わないので、この検査は Possession のターンを見ていない。そこで同じ検査を、どの対局にも Possession と Outpost を入れた王国（`WithCards`）と欲張りの方策（8 回に 1 回は印から一様）で動かし、`with Possession and Outpost, greedy: actor_rows rows=64064 done=190 mismatches=0` と `actor_rows_turns possessed=471 outpost=2789 actor_not_turn_player=1606` を出した。
- 王国を 29 枚から引くだけの対局（ターンの上限の計測、下）では、20 万局の `auto_single` 真で Outpost のターンの行 509,521、Possession のターンの行 94,688 だった。
- `lossless`（220 局）は `lossless_turns possessed_turn=1066 outpost_turn=1314 possessed_trash_not_carried=48 unreached=0` を出した。

確かめる検査（どれも `batch::check` にあり、`examples/batch.rs check` が全部の大きさで、単体テストが小さく動かす）:

- 決める人の観測であること: `actor_rows` は、毎回の全部の行について、`viewer`、`seat`、決定（`actor` を含む）が状態の決める人と等しいこと、行がその状態の `actor_row` と等しいこと、行がその人の観測を `encode` で符号化したものと等しいこと（`actor_row` の中の誤りも見える）、印が状態の合法手と等しいことを確かめる。答えは印の中から選ぶので、合法な答えで panic しないことも確かめる。単体テスト `every_row_of_a_possessed_or_outpost_turn_is_the_deciding_player_s_observation`。
- 見えないものが行に入らないこと: `possessed_worlds` は、Possession を入れた王国を欲張りの方策で打ち、Possession のターンの決定（操る人が決める）の約 2 回に 1 回と、それより前に操られたプレイヤーの後の決定の約 4 回に 1 回で、本物の状態と、決める人の観測から `determinize` した状態の2つの `actor_row` を比べる。操る人は操られる人の手札を見るが、捨て札と見ていない山札は見ないので、2つの世界はそこで違う。`batch check ... 20261216` で `possessed_worlds games=2698 possessor=6250 possessed_later=6250 states_differ=10390 rows_equal=12500` だった。main の `obscheck::possessed_worlds` は観測が等しいことを示す。こちらは、その観測から書いた行と印が等しいことを示す。単体テスト `a_row_of_a_possessed_turn_or_after_one_holds_the_same_bytes_in_worlds_its_player_cannot_tell_apart`。
- Python の記帳: `test_possession.py` の3つのテストと `test_readme.py` の1つのテスト（下）。

植えた誤り（`scratch/plants/plant.py`、追跡しない。`git archive` した写しに1つずつ入れ、`cargo test --locked --lib batch::` と、`uv sync` の後の `pytest` の3つのファイルを動かした）:

| 誤り | 落ちたテスト |
|---|---|
| 行を決める人でなくターンのプレイヤーの観測から書く（印は状態の合法手） | Rust 5（`every_row_is_...`、`every_row_of_a_possessed_or_outpost_turn_...`、`a_row_holds_the_same_bytes_...`、`a_row_of_a_possessed_turn_or_after_one_...`、`a_game_with_extra_turns_at_the_largest_limit_...`）、Python 4（`test_every_row_is_the_deciding_player_s_own_observation` ほか） |
| Action の決定の印から、決める人自身の手札にない札を消す（Possession のターンで操られる人の手札が操る人の印から消える） | `every_row_of_a_possessed_or_outpost_turn_...`（`mismatches=19`、`the mask is not the game's legal choices`） |
| Possession のターンで、操る人の行の `known` の操られる人の捨て札の欄に、本当の枚数を書く | `a_row_of_a_possessed_turn_or_after_one_...`（`rows_equal=148` of 200）と `every_row_of_a_possessed_or_outpost_turn_...`（`the row is not the deciding player's observation`） |
| README の遷移の例が、行をターンのプレイヤーで鍵にする | `test_the_transition_example_gives_a_possessed_turn_s_decisions_to_the_possessor`、`test_the_transition_example_links_each_player_to_its_own_next_row` |

2つ目と3つ目は、一様な方策の検査（`actor_rows` の一様、`two_worlds`）では捕まらなかった。Possession のターンをほとんど見ないからである。

### 学習側の遷移

README の例は、行を `(game, seat)` で鍵にし、`seat` は決める人である。Possession のターンでは操る人が決めるので、操る人の行が操る人の遷移になる。Possession を入れた王国と、それを買って使う方策（`tests/possession.py`）で例を動かすと、`transitions=11992 possessor: into=418 inside=692 out of=404; possessed: spanning=423` だった（`uv run --locked pytest -q -s tests/test_readme.py -k possessor`）。操る人の遷移は、自分のターンの最後の行から操られるターンの最初の行へ（418）、その中で（692）、外へ（404）続き、報酬は 0 である。同じエージェントが2つ続けて決めるターン（自分のターンと、自分が操るターン、または Outpost のターン）は、そのまま1本の列になる。操られる人はそのターンに何も決めないので、その人の遷移の1本が、そのターンをまたぐ（423）。例は直さなくてよかった。`dm.split` と `dm.act` は `seat` で行を分けるので、操るエージェントが操られるターンの行を受け取る（`test_split_and_act_give_a_possessed_turn_s_rows_to_the_possessor` が `possessed rows shown=3656 answered by agent={'a': 1855, 'b': 1801}` を出した）。`dm.play` と `dm.Tally` は終わった対局の結果を席で数え、誰が最後に決めたかを読まない（`test_play_and_tally_count_games_with_possessed_turns_by_seat_and_result`、`test_a_game_with_possessed_turns_pays_each_agent_by_its_seat_not_by_who_decided_last`）。行から Possession のターンと分かるのは、`actor` が `turn_player` と違い、`subject` が `turn_player` と等しい行である。操る人が自分への Attack に答える決定は、ふつうの Attack と同じに見える。

### ターンの上限

`MAX_TURN_LIMIT` = 32,765 は、1回の `step` が始めるターンが 2 以下であることから導いた（上の「統括の決定 11」）。追加ターンと、行われずに列を出る追加ターン（2023 年のエラッタの制限）が新しい。

- 測った最大: `batch turns 200000 512 20261217`（29 枚、偶数番の対局は一様、奇数番は欲張り）は、終了コード 0 で、`auto_single` 真で `turns_per_step games=200000 steps=69840384 started_0=49898860 started_1=19941517 started_2=7 started_more=0 widest=2 outpost_rows=509521 possessed_rows=94688 limited=0`、偽で `turns_per_step games=200000 steps=119070720 started_0=99143539 started_1=19927181 started_2=0 started_more=0 widest=1 outpost_rows=982716 possessed_rows=170221 limited=0` を出した（1行1回の `step` を1つと数え、始めたターンは `step` の後のターンの番号、終わった対局では最後の状態の番号から、前の番号を引いた数）。2ターンを始めた `step` は真で 7 回、3 以上は 0 回だった。偽では 2 にならない（どの決定も返るので、決定を返さないターンがない）。load average は前が `{ 3.95 4.30 8.32 }`、後が `{ 2.74 5.41 8.66 }` で、ほかの計測と同時に動いた。
- 手で作った最悪の場合（`a_step_through_an_outpost_turn_a_lapsed_turn_and_a_possessed_turn_starts_two_turns`）: Copper と Curse の山を空にし、P1 の札をなくし、どの決定も Stop だけにする。(1) P0 のターン 1 で Village、Possession、Outpost を使う `step` は、P0 の Outpost のターン（Estate 3枚で、決定を返さない）を通り、P1 の Possession のターン（ターン 3）の最初の決定で戻る（A1）。(2) Outpost のターン（3 枚の手札）でもう一度 Outpost を使う `step` は、そのターンが予約した Outpost のターンが P0 の3回続けてのターンになって行われずに列を出て、P1 の Possession のターン（ターン 3、決定を返さない）を通り、P1 自身のターン 4 の最初の決定で戻る。どちらも始めたターンは 2 で、行われなかったターンは番号を使わない。
- 最大の上限のテストに追加ターンを入れた: `a_game_with_extra_turns_at_the_largest_limit_ends_before_the_encoding_overflows` は、Possession と Outpost を入れた王国で、Possession、Outpost、Potion、Silver だけを決まった数まで買い、それ以外を買わない方策（山が空にならず、対局がエンジンの決まりでは終わらない）を、上限 32,765 まで進める。`calls to the largest limit with extra turns: 83221 widest step 1 rows by turn kind [51682, 13317, 18221]`（ふつう、Outpost、Possession のターンの行）を出し、符号化の誤りなしに上限で終わった。
- 定数は変えない。2つの仮定（どのターンも番号を1つ使う、A1 がどの種類のターンにも成り立つ）は、この木の `turn.rs` と turn-structure.md の A1 の下の項（追加ターンも1つのターンに数える）で成り立つ。docstring の「Possession と追加ターンを動かすテストはない」は、上の2つのテストと `batch turns` を指す文にした。

### 符号化（この回に見直した）

観測が新しく持つものと、行との関係:

| 観測が持つもの | 版 1 の配列にあるか | 方策は合法に答えられるか、見分けられないもの |
|---|---|---|
| ターンの種類と操る人（`Turn::kind`、`Turn::controller`） | ない。`turn_player`、`actor`、`subject` から、Possession のターンのほとんどの決定は分かる | 印が合法手を持つので答えられる。Outpost のターンかどうか、操る人が自分への Attack に答える決定が操られたターンの中かどうか |
| 待っている追加ターン（`ExtraTurns`） | ない | 答えられる。この後にもう1ターンあるか |
| Possession のターンに脇に置いた札（`Zone::PossessedTrash`） | ない。公開の読み手はあるが、`size` と `known` の区画（14）に入っていない。`lossless` の `possessed_trash_not_carried=48` は、この区画に札がある観測の数で、その札は行のどの区画にもない | 答えられる。どの札が脇で待ち、ターンの後で捨て札に戻るか |
| 場に残る札（Caravan、Outpost、それを使った Throne Room） | 場の札（`in_play` の `size` と `known`）はある。どれが Clean-up の後も残るか、Caravan の次のターンの1枚は `Pending` にあり、ない | 答えられる。どの札が次のターンも場にあるか |
| コストの Potion の部分と使える Potion | ない（コストはカードの性質で、行は持たない。残りの Potion は `Turn::potions`） | Buy の決定の印が、Potion のコストを含めて買えるものを持つので答えられる。いくつ Potion が残っているか |
| `Observation::unreached` | ない | 準備が受け入れるカードのどの決定でも 0 で、`lossless` は 0 でなければ落ちる（`unreached=0`） |

一覧（README と「版 1 が持たないもの」）の「追加ターンと操られるターン」の群に `Turn::controller` を足し、群の文を書き直した。ほかの群も、29 枚の今に合わせた。群は7つのままで、`test_the_list_of_what_version_1_does_not_carry_is_the_readmes` が通る。

版は 1 のままである。どの欄も位置も意味も変えていない。`encode.rs` はこの回で変えていない（`git diff d6361bd HEAD -- engine/src/encode.rs` が空）。`dominion.layout` の欄（名前、位置、長さ、形、読み手、意味）、区画、フェイズ、版、行の長さ、行動の数を d6361bd と合わせた木の両方の組み立てで JSON に書き出し（`scratch/layout_dump.py`）、`diff` が空だった（249 行）。版の数のテストは `test_layout.py` と `encode::tests::the_fields_tile_the_row_in_order` で、どちらも通る。

### 第4のレビューの提案

1. `python/pyproject.toml` の `addopts` を `-rfEs` にした。落ちたテストが短い要約に並ぶ（植えた誤りの実行で `FAILED tests/test_readme.py::...` の行が出た）。
2. 節 10 に、GIL のテストが示すのは窓の前半と後半のそれぞれで外していたことで、全体でないことを書いた。
3. `test_the_readme_says_how_many_times_a_step_copies_actions` が、README の「The step copies `actions` in each layer, so twice per `VecEnv.step`」、`VecEnv` の docstring、Python の層の `np.array(actions)` が1回、ネイティブの `step` の GIL を外す前の `actions.as_slice()?.to_vec()` が1回であることを読む。

### 速さ（暫定）

`scratch/speed.sh`（追跡しない）が3巡、各巡で Rust の駆動（`batch speed <行の数> <2000000 / 行の数> <巡> [26|29]`）を d6361bd の release（26 枚しかない）、合わせた木の 26 枚と 29 枚の順に、続けて Python（`uv run --locked python bench/speed.py --seed <巡>`）を d6361bd と合わせた木（29 枚。Python の `VecEnv` は候補を選べないので、26 枚は測っていない）で動かした。値は3回の中央値で、括弧は最小から最大である。1分の load average は各巡の前が 2.60、6.89、3.96、終わりが 8.08 だった（`sysctl -n vm.loadavg`）。共有のマシンで、ほかの仕事が動いていた。

| 行の数 | Rust d6361bd（26 枚） | Rust 合わせた木 26 枚 | Rust 合わせた木 29 枚 | Python d6361bd | Python 合わせた木 29 枚 |
|---:|---:|---:|---:|---:|---:|
| 1 | 208,368（208,098 から 208,409） | 205,518（205,508 から 206,455） | 202,709（187,777 から 203,364） | 41,409（41,391 から 41,822） | 41,272（40,883 から 41,294） |
| 64 | 198,599（162,305 から 199,105） | 196,026（195,884 から 196,420） | 191,677（191,621 から 192,795） | 99,243（99,205 から 99,371） | 97,200（97,174 から 97,358） |
| 1,024 | 174,702（174,472 から 174,978） | 171,646（171,601 から 171,949） | 168,321（168,011 から 168,377） | 94,807（88,658 から 95,108） | 92,516（81,310 から 92,774） |
| 8,192 | 176,255（175,633 から 177,304） | 173,883（173,250 から 177,010） | 171,074（169,973 から 173,482） | 94,102（89,525 から 94,212） | 92,248（78,776 から 94,117） |

単位は1秒あたりの決定である。26 枚の同じ対局（1 行で `games=5043` が両方で等しい）で、合わせた木は d6361bd より 1 から 2% 遅く、29 枚はさらに 1 から 2% 遅い。差は巡ごとの揺れ（最小と最大の幅）と同じ大きさのところがあり、どこから来るか（main のエンジンの変更か、29 枚の対局の違いか）は分けて測っていない。

### 確かめきれていないこと

- `possessed_worlds` は、1つの決定で本物と1つの写しを比べる。main の `obscheck::possessed_worlds` のように2つの世界を同じ答えで何手も進めて比べることはしていない。行は観測の関数なので、観測が等しいことは main の検査が示し、ここでは、その観測を書く関数（`actor_row`）が決める人の観測を書くことを示す。
- 行から Possession のターンと分からない決定（操る人が自分への Attack に答える）がある。方策がそれを要るかは測っていない。
- Python の `VecEnv` は王国の候補を選べないので、Python の表の前の値は Rust の検査でしか示していない。

## 第5のレビューの直し（Python のテスト）

プルリクエスト 19 の第5のレビュー（ce44c54 を見たもの）は、エンジンとバッチの層を認め、Python のテストに穴があると指摘した。Rust の検査は束縛（`python/rust/lib.rs`）を動かさず、Python のテストは、操られるターンの行を1つも見ていなかった。Python の層だけに入れた4つの変更（束縛か純 Python の `VecEnv.step` が、操られる人の見え方を操る人の行に書く N1 と Y6。`act` が操られるターンの行を操られる人のエージェントに渡す Y2。`play` が操られる行のあとで `Tally` の席を入れ替える Y3）が、78 のテストを全部通った。この回はテストと文書だけを変える。`engine/`、`python/src/`、`python/rust/` は変えていない（`git diff --name-only ce44c54..HEAD`）。

### 足したテスト

どれも `python/tests/possession.py` の `TurnKinds` を使う。行は自分がどの種類のターンのものかを持たないので、`VecEnv.debug_true_state` の文字列から、対局とターンの番号ごとに1回読む（全部のターンを読む `checking=True` と、行だけで普通のターンと決まる所を読まない既定は、2つの王国の 12,800 行で食い違いが 0 だった。`scratch/verify_kinds.py`、追跡しない。既定は 1.04 秒と 0.83 秒、全部読む方は 3.12 秒と 2.74 秒）。`Reach` は見た行を種類ごとに数え、`need` で下限を決める。

| テスト | 比べるもの | 届いた行（この種で、`-s` で印字） | 下限と決め方 |
|---|---|---|---|
| `test_every_row_of_a_possessed_or_outpost_turn_is_what_its_decider_observes[possession, attacks]` | 操られるターンと Outpost のターンの全部の行と mask を、`sample_game(i, seed).observe(seat)` と `debug_true_game(i, 0).observe(seat)` とバイトで比べる。もう一人の人の観測が合法手を並べないことも見る | possession（16 行、400 回）: Outpost 1297、操られる人のための 417、操る人自身のための 0。attacks（32 行、300 回）: 1828、539、49 | Outpost 800、操られる人のための 250、操る人自身のための 30（attacks だけ）。届いた数に対する割合は、possession で 62 と 60 パーセント、attacks で 44、46、61 パーセント。種が同じなら対局は毎回同じなので、下限は「その種が届く数を割らない」ことを守る |
| `test_act_split_and_join_give_every_row_to_the_agent_that_decides_it[possession, attacks]` | `act(..., with_ids=True)` の方策の中で、渡された行が `actor` の席を持つエージェントのものだけ（操られるターンは操る人の方）であること、行番号、対局番号、配列。あとで返った行動が各エージェントの答えと同じ行に入っていること、`split` と `join` が同じであること | possession の A と B: Outpost 618 と 631、操られる人のための 226 と 253。attacks: 920 と 876、300 と 171、操る人自身のための 29 と 21 | 各エージェントで Outpost 300、操られる人のための 100、操る人自身のための 12（attacks） |
| `test_play_tallies_games_with_possessed_turns_as_an_independent_count_of_the_arrays` | `play` の `Tally` を、結果の配列と `game_seeds` の席だけから数えた `Tally` と比べる（勝ち、引き分け、先手、点、先手の勝ち） | 300 局のうち、操られる行で終わった対局 39、操られる行を持った対局 272、Outpost のターンを持った対局 299 | 20、150、150（届いた数のおよそ半分）。Outpost は行だけから推した（自分のターンの次が自分のターンで、どちらも操られていない） |

`attacks` の王国は Possession、Outpost、Militia、Moat、Bureaucrat、Bandit、Witch、Sentry、Library、Harbinger で、方策 `AttackBuyer` は攻撃のカードを買って使う。操る人が操られるターンの中で自分への攻撃に答える行（`possessed` が見つけられない行）はここでしか届かない。

### ほかのテストの届き

`scratch/reach_plugin.py` と同じ働きの `python/tests/reach_report.py`（pytest のプラグイン）が、各テストが見せられた行と `observe` の呼び出しを、ターンの種類ごとに数える（`cd python && PYTHONPATH=tests REACH_OUT=<file> uv run --locked pytest -q -p reach_report -p no:cacheprovider --deselect tests/test_agents.py::test_step_releases_the_gil`）。数えるのは「見せられた」行で、テストが調べる行の上限である（4回に1回だけ調べるテストは、調べる行の4倍を見せられる）。0 は正確である。足す前（ce44c54 の木に同じ働きの scratch 版を入れた）は `77 passed, 1 deselected in 439.95s`、足した後（2608c8c の木）は `94 passed, 1 deselected in 771.43s` だった。足す前に、行や観測や配線や結果を調べると名乗るテストで、操られるターンの行に届くものはなかった（Outpost は偶然の 5 から 316 行）。

| テスト | 足す前の行（Outpost、操られる） | 足した後 |
|---|---|---|
| `test_env.py::test_every_row_is_the_deciding_player_s_own_observation` | 9632（6、0） | 王国を足した2つで 4816（935、348）と（936、213）。もとの1つは 9632（6、0）のまま |
| `test_env.py::test_a_done_row_carries_the_ended_game_and_shows_the_next` | 24032（21、0） | possession で 9632（1810、874）、終わった 32 局のうち 29 局が両方のターンを通った |
| `test_env.py::test_a_decision_with_one_legal_choice_passes_through` | 6416（0 か 7、0） | possession で `auto_single` の真 6416（1173、563）、偽 6416（1244、449） |
| `test_env.py::test_game_seeds_gives_the_chance_seed_second`（取っ手が行を再生する） | 246（0、0）、観測 240 | possession で 1458（285、149）、観測 1452（284、149） |
| `test_handle.py::test_a_sample_of_a_row_observes_as_the_row_steps_...` | 1936（5、0）、観測 1440（0、0） | possession で 3856（800、263）、観測 2880（585、186） |
| `test_handle.py::test_a_sample_s_chance_stream_continues_after_the_deal` | 488（0、0） | possession で 1208（217、59） |
| `test_handle.py::test_samples_of_a_possessed_or_an_outpost_turn_observe_back_to_the_source`（新） | なし | 観測 3980（3040、940）。操られるターンでは、操られる人の見る人からも標本を作る |
| `test_reproducible.py` の2つ（同じ種は同じバイト、対局ごとの再現） | 12832（0、0）、17590（0、0） | 操られるターンと Outpost のターンの版を足した（9632（1822、828）、12294（2458、903）） |
| `test_turn_limit.py::test_games_with_possessed_and_outpost_turns_end_at_the_limit_and_are_counted`（新） | なし | 2312（448、87） |
| `test_possession.py::test_a_game_with_possessed_turns_pays_each_agent_by_its_seat_...` | 48016（9412、4033）、`agent_outcome` だけ | 16016（3139、1327）、`agent_score` も見る。Outpost も通った対局が下限 10 を超える |
| `test_readme.py::test_the_transition_example_continues_a_player_s_rows_after_an_outpost_turn`（新） | なし | 12008（2314、1110）。自分のターンの次が自分のターンへの遷移 990 |

変えなかったテストのうち、行、観測、配線、結果の主張を持つものの docstring に、届かないことと、その主張を操られるターンと Outpost のターンで調べるテストの名前を書いた。`test_handle.py` の取っ手のテスト（`Possession` と `Outpost` のない王国）、`test_agents.py` の先頭の行だけを見るテスト、`test_the_table_divides_by_the_scored_games_only`（行 416,256、Outpost 316、操られる 0）、`test_env.py` の座席と対局番号のテスト、`test_turn_limit.py` の買わない対局のテスト、`test_readme.py` のランダムな王国の例が該当する。`test_misuse.py` は拒む道を調べ、行の中身を調べると名乗らない。

### 植えた誤り

どれも `git archive ce44c54` の別の写しに、第5のレビューの定義（`scratch/plants.py`、追跡しない）で1つずつ入れ、そこに足したテストを入れて `uv run --locked pytest -q -p no:cacheprovider` を動かした。P1 と P2 はこの回の自分の誤りである。

| 誤り | 落ちたテスト |
|---|---|
| N1 束縛が操られる行の `known` と `deck_position` に操られる人の見え方を書く | `test_every_row_of_a_possessed_or_outpost_turn_is_...[possession, attacks]`、`test_a_sample_of_a_row_...[possession]`、`test_game_seeds_gives_the_chance_seed_second[possession]`（4つ） |
| Y6 純 Python の `VecEnv.step` が同じことを書く | 同じ4つ |
| Y2 `act` だけが操られる行を操られる人のエージェントへ渡す | `test_act_split_and_join_give_every_row_to_the_agent_that_decides_it[possession, attacks]`（2つ） |
| Y3 `play` が操られる行で終わった対局の席を入れ替える | `test_play_tallies_games_with_possessed_turns_as_an_independent_count_of_the_arrays`（1つ） |
| P1 `split` がターンの番号の偶奇で席を決める（Outpost と Possession で誤る） | `test_act_split_and_join_give_every_row_...[possession, attacks]`、`test_split_and_act_give_a_possessed_turn_s_rows_to_the_possessor`（3つ） |
| P2 `VecEnv.step` が `seat` にそのターンのプレイヤーを書く | 15 のテスト。ce44c54 のテストだけでは 5 つ（`test_env.py::test_every_row_is_the_deciding_player_s_own_observation`、`test_handle.py::test_a_sample_of_a_row_...`、`test_possession.py::test_split_and_act_give_...`、README の2つ。`HEAD_TESTS=1` で足す前のテストだけを入れて動かした） |
| Y1 `split` が操られる行を操られる人のエージェントへ | `test_act_split_and_join_...[possession, attacks]`、`test_split_and_act_give_a_possessed_turn_s_rows_to_the_possessor`（3つ） |
| Y4 `agent_outcome` が新しい対局の `seat_a` を使う | `test_the_per_agent_result_follows_each_agent_across_seats`、`test_the_table_divides_by_the_scored_games_only`、`test_a_game_with_possessed_turns_pays_each_agent_by_its_seat_...`（3つ） |
| Y5 README の例が行をターンのプレイヤーで引く | README の3つ（`test_the_transition_example_*`） |
| B1 エンジンの行がターンのプレイヤーの観測から作られる | 14 のテスト。ce44c54 のテストだけでは P2 と同じ 5 つ（第5のレビューも 5 つと書いた） |

### 確かめきれていないこと

- 行は、操る人が自分への攻撃に答える行（操られるターンの中）を `possessed` で見つけられない。`TurnKinds` は真の状態を読んで見つけるが、`attacks` の王国の 49 行（`possession` では 0 行）にしか届かない。
- `TurnKinds` の既定は、行だけで普通と決まる所を読まない。2つの王国の 12,800 行で全部読む版と同じだったが、ほかの方策で同じかは測っていない。
- 足す前の `reach` の数は、同じ働きの scratch 版（追跡しない）で測った。追跡する `reach_report.py` で足す前の木を測り直してはいない。
- 追加のテストの時間は、下の「この回の数」にある。

### この回の数

`git archive` した写しで `cd python && uv sync --locked && uv run --locked pytest -q -rs -p no:cacheprovider` を動かした。

- ce44c54（足す前）: `78 passed in 42.02s`、skip の行なし。前後の load average は `{ 9.71 13.96 12.12 }` と `{ 14.44 14.36 12.38 }`。
- 2608c8c（足した後）: `95 passed in 79.01s (0:01:19)`、skip の行なし。前後の load average は `{ 14.49 14.38 12.39 }` と `{ 14.09 13.79 12.33 }`。
- d440508（この回の最後の木）: `95 passed in 68.38s (0:01:08)`、skip の行なし。前後の load average は `{ 9.48 12.58 11.97 }` と `{ 10.80 12.66 12.08 }`。
- 足したのは 17 のテスト（`pytest --collect-only -q` が 78 から 95）で、同じ負荷のもとで約 37 秒である。足したテストは、真の状態を読んで行の種類を決める `TurnKinds`、行ごとに 2 つの取っ手を作る比べ、操られるターンまで対局を進めること、の3つで時間を使う。足す前の 41.39 秒（第5のレビュー、ローカル）と GitHub の実行機の 27.6 秒に対し、実行機の値は足した後で測っていない（CI の記録はプルリクエストの本文）。
- どのテストが時間を使うかは `uv run --locked pytest -q --durations=25` が示す。足したテストは、長いものでも数秒である。

## 速さ（暫定）

この節の数が測った木は、6b3d310 のコードである（推した値で、測った時の木は元の文書に書いていない）。根拠は2つ。`git log --diff-filter=A --format='%h %s' -- python/bench/speed.py` が `6b3d310 feat(python): time the package from Python by part` を出し、Python の表を測った `bench/speed.py` はそこで入った。この節を足したコミット 92d3a63 は、`git diff --stat 92d3a63~1 92d3a63` が README、この文書、`test_design_document.py` の3つだけを示し、コードを変えていない。main を合わせた後の木（ce44c54）で測り直した値は、上の「main を合わせた回」の「速さ（暫定）」にある。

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

この単位は `observe.rs` を書かない範囲にあり、`pub(crate)` のものを使わない約束なので、次のものは符号化に入っていない。学習側が要るなら、観測の単位が公開の読み手を足し、符号化の版を上げて欄を足す。行に入らないものの全部の一覧は、次の節「版 2 が持たないもの」にある。以下は、読み手が足りないことの一覧で、速さと探索のためのものも含む。版 2（m1-encoding-v2）は、Debt と対局のランドスケープの読み手（`Observation::debt`、`Observation::landscapes`）を足し、欄にした。

- ターンの数: Action、Buy、コイン、Potion の残り（`Turn::actions`、`buys`、`coins`、`potions`）。今の行からは、Buy の決定の合法手でどの山が買えるかが分かるだけである。
- プレイヤーのトークン（勝利点トークン、State）、保留効果、追加ターンの列、使った Event、Boon と Hex の山。準備が受け入れる 33 枚の王国カードの対局では、保留効果（Merchant、Caravan、Outpost）と追加ターンの列が空でなくなる。
- 今のターンの種類と、それを操る人（`Turn::kind`、`Turn::controller`）。今は `turn_player` と決定の `actor`、`subject` から一部を推せるだけである。
- 対局の種類の一覧。今は全部のカード番号を調べる（上の「種類の欄」）。
- 区画ごとの全種類の枚数をまとめて返す読み手。今は種類ごと、区画ごとに `known` を呼ぶ。符号化は行を書く時間で最も大きい部分である（上の速さ）。そのうち `known` の呼び出しの分は、呼び出しが inline されて `sample` のプロファイル（1回、報告していない）でも分けられず、測っていない。
- 財宝の決定のまとめて出すモードの番号（`TreasureAnswer::PLAY_ALL_MODE`、今は `pub(crate)`）。Python の `dominion.policies.PLAY_ALL` は 0 を書き、テストが意味を確かめる。
- 集合を選ぶ決定で、決める人がすでに選んだもの（`Own::selected`）。第1のレビューは、Cellar と Chapel の選び直しの 14,215 回のうち 7,055 回で、選ぶ前と後の行がバイト単位で等しいことを測った。記憶のない方策は、何を選んだかを行から知れない。
- フレームの公開の欄、山札の位置を相手が見たかどうか、見る人自身の手札と捨て札のうち相手が知っているもの（印）。
- 進行中の対局の点（`turn::score` は `pub(crate)`）。ターンの上限で終えた対局に点を付けるのに要る（下の「第1回のレビューの直し」）。

## 版 2 が持たないもの

README の「What encoding version 2 does not carry」と同じ一覧である。観測の公開の読み手が返さないので、行にない（版 2 で、Debt、ランドスケープ、Way が脇に置く札、Inheritance の買った印とトークンの下の札、Possession の廃棄置き場は、読み手が足されて行に入った）。各群の括弧は、エンジンの型の名前である。README の一覧と、この一覧の括弧の名前は、テスト `test_design_document.py::test_the_list_of_what_version_2_does_not_carry_is_the_readmes` が等しいことを確かめる（群の数は7）。

- ターン（`Turn`、`returned`、`return_first`）: そのターンに残る Action、Buy、コイン、Potion と、前のターンが決定を返さなかったかを示す A1 の印。Buy の決定の印だけが、買えるものを示す。Potion のコストも同じで、行はカードのコストも使える Potion の数も持たない。方策は、場の札と答えた決定から残りを推すしかない。
- トークンと待っている効果（`Tokens`、`Pending`）: 勝利点トークン、State、ターンの終わりまで持つ Boon、使った Event、あとで動く効果。場の札は行にあるが、どれが Clean-up の後も場に残るか（Caravan、Outpost、それを使った Throne Room）と、Caravan が持ち主の次のターンの始めに1枚引くことは行にない。方策は、次のターンの始めに効果が動くことを行から知れない。準備が受け入れる 33 枚の王国カードでは、Merchant、Caravan、Outpost が待っている項目を作る。Debt の数は行にある（版 2 の `debt`）が、ターンのコインは行にないので、方策は借りている数を知り、返せる数は知れない。Debt を返す手（`dominion.policies.PAY_DEBT`、モード 7）の印は、手番のプレイヤーの決定で、その人の Debt とターンのコインがどちらも 1 以上の時だけ立つ。
- 選んでいる途中（`Own::selected`）: Cellar や Chapel のような集合を選ぶ決定で、決める人がすでに選んだ札。選んだ後の行が選ぶ前の行とバイト単位で等しいことがあり（第1のレビューは、選び直しの 14,215 回のうち 7,055 回を測った）、記憶のない方策は何を選んだかを知れない。
- 山札と自分の札について知られていること（`Seen`、`own_unseen`）: 山札のどの位置を誰が見たか、見る人自身の手札と捨て札のうち相手が知っているもの（印）、見る人自身の山札が、順の決まっていない札と、シャッフルで順が決まったが誰も見ていない位置にどう分かれるか。方策は、相手が自分の手札について何を推せるかを知れない。
- フレーム（`Stack`、`unreached`）: 止まっているカードの効果の公開の欄と、観測が隠せなかったフレームの欄の数（`Observation::unreached`。準備が受け入れるカードのどの決定でも 0 で、バッチの検査は 0 でなければ落ちる）。方策は尋ねられている決定（`asker`、`step`）は見えるが、尋ねた効果が持っているものは見えない。
- 追加ターンと操られるターン（`ExtraTurns`、`TurnKind`、`Turn::controller`）: 待っている追加ターンの列、今のターンの種類と操る人（操られた人が Possession のターンに廃棄して Clean-up の後まで脇に置いた札は、版 2 で行に入った。区画 `possessed_trash0` と `possessed_trash1`）。Outpost と Possession がこれらを作る。どの行の印も合法手を過不足なく持つので、方策は合法に答えられる。1つの行から分からないのは、この後もう1ターン取るか、今のターンが Outpost のターンか、そして操る人が自分への Attack に答える決定では、そのターンが操られたターンかどうかである。`actor` が `turn_player` と違い、`subject` が `turn_player` と等しい行は、操られたターンの決定である。
- ほかの種類の山（`FateDecks`）: Boon と Hex の山と、その捨て札の山。方策は、どの Boon と Hex が残っているかを数えられない。準備が今受け入れる 33 枚の王国カードは使わない。

方策にとっての意味は、残りの Action、Buy、コインを場の札と Buy の決定の合法手から推すしかないこと、集合を選ぶ途中で何を選んだかを覚えておく必要があること、待っている効果と追加ターンは場の札（場に残る Caravan と Outpost）と答えた決定から推すしかないこと、ターンのコインが行にないので借りた Debt を返せるか知れないことである。後の版でこれらを足し、欄が動く。行は `dominion.layout` で名前から読み、決まった位置で読まない。

## 限界と次の単位へ

- 呼び出しの間隔は、上の節のとおり方策が使ってはいけない情報である。守るのは方策を書く人で、型も検査も守らない。
- 行は、観測の公開の読み手が返すものだけを持つ。持たないものの全部の一覧と、方策にとっての意味は「版 2 が持たないもの」にある。後の版でこれらを足し、欄が動く。行は `dominion.layout` で名前から読み、決まった位置で読まない。
- 2人戦を前提にした形: `vp`、`discard_top`、`deck_position` の 2、区画の 14（プレイヤーごとの6区画の2人分と、Supply と廃棄置き場）、`seat`、`seat_a`、`score` と `outcome` の 2。エンジンも `Player::COUNT` が 2 である（ADR 0001）。3人以上を扱う時は、版を上げて形を変える。
- 試金石の単位が変えること: 準備が受け入れるカードが増えると、`random_kingdoms` の候補（`accepted_kingdom_cards`）は何もしなくても増え、Potion や Heirloom のような種類も `Kinds::of` が見つける。準備は種類が 63 を超える王国を拒む（ADR 0010）ので、行の欄は足りる。ランドスケープ、Boon、Hex、State は種類でないので、今の行に出ない。酒場マットと脇の区画の欄はすでにある。Possession のターンでは、行は選ぶ人（操る人）の観測で、`subject` が操られる人である。main を合わせた回で、この道を Possession と Outpost の対局で動かし、`batch::check` の全部の検査が王国カードの候補（`pool`）を取るようにした（下の「main を合わせた回」）。
- 終わらない対局: エンジンにターンの上限はない。両方が何も買わなければ、エンジンの決まりでは対局は終わらない。`VecEnv` と `Game` はターンの上限（`turn_limit`、既定 1,000）でその対局を終える（下の「第1回のレビューの直し」）。上限で終わった対局は点を持たない。`dominion.play` は、決まった回数の呼び出しのあいだどの対局も終わらなければ `RuntimeError` にする（テスト `test_play_stops_when_no_game_ends`）。上限があるので、この誤りは `patience` が上限に比べて小さい時だけ起きる。
- 速さの単位へ: 行を書く時間の大半は、観測を作ることと、種類ごと区画ごとに `known` を呼ぶ符号化である（上の速さ）。区画ごとの枚数をまとめて返す読み手と、種類の一覧の読み手があれば縮む。`determinize` が見る人自身の決定でも合法手を確かめること（前の単位の申し送り）は、この単位でも変えていない。
- 一人のプレイヤーが見てよいログは、この単位でも定義していない。履歴をモデルに渡す単位が定義し、第3回のレビューの組で確かめる。
