# 1人用の形（ソリティア）

AI の学習の1段目は、1人が決まった Supply で一人で遊び、目標に届くまでのターンの数を測る。エンジンは2人戦だけを持つ（[ADR 0001](../adr/0001-target-format-and-full-mechanics.md)）。この文書は、1人用の形を何にし、どう作るかを決める。1人用の形は学習のための形で、2つ目の対戦形式ではない。ADR 0001 の2人戦はそのままである。

推す形は候補 (a)、エンジンの外から動かす何もしない2つ目の席である。エンジンのコードを変えずに今動き、行の形も2人戦と同じである。測った値は「候補 (a) を測った結果」に、基本セットの課題の組の提案は「基本セットの課題の組」にある。

## 学習側が要るもの

- 測るもの: 目標に届いた時の、学習する席（以下「学習者」）の普通のターンの数。追加ターンは数えない（同点の判定と同じ数え方、[engine-architecture.md](engine-architecture.md) の「同点の判定」）。
- 目標: パラメータにする。基本セットでは「基本セットの課題の組」の3つ（4枚目と8枚目の Province を得たターン、3つの山が空になって終わったターン）を提案する。
- 山の大きさ: 2人戦の大きさ（Province と勝利点の王国の山は 8、Curse は 10、Copper は 60 から2人の初めの山札の 14 を引いた 46）。1段目で覚えたこと（いつ Province に移るか、山が尽きる速さ）を2段目に移すためである。
- Attack と相手に効く札: 1人では相手がいない。学習者の数に返ってくるのは山の枚数だけ（Curse の山が空になると、3つの山が空になる終わりの1つに数える）。
- 観測の行: 2段目と同じ版、同じ配置（版 3、`int16` の 2,090 個）。相手の欄は、何も得ない相手の札を持つ。網の入力の形は2段目と同じになる。

## 候補

### (a) 外から動かす何もしない席

エンジンは2人戦のまま動き、呼び出し側が2つ目の席（以下「空席」）の決定に、Stop があれば Stop、なければ合法手のうち番号の一番小さいものを答える。例 `python/examples/solitaire.py` がこの形で、エンジンのコードを変えない。

断れる決定と断れない決定は、答えの型で決まる（`engine/src/decision.rs`）。

| 答えの型 | Stop | 空席に来る場面 |
|---|---|---|
| 任意の札（`Option<Slot>`）、任意のモード（`Option<M>`） | ある | 自分のターンの Action、財宝、購入の決定 |
| 窓の源（`Option<Source>`） | 待つ効果が全部任意の時だけある | Attack への反応（空席は Moat を持たないので源がなく、決定にならない） |
| 必ず選ぶ札（`Slot`）、必ず選ぶモード（`M`）、Boon、下限のある札の組 | ない | Militia で手札を捨てる、Bureaucrat で勝利点の札を山札に置く（空席は Estate だけなので1択で、エンジンが答える） |

断れない決定にも、空席は合法手の1つで答えられる。答えに困って止まる決定はない。

歪めるもの:

- 山の大きさ: 2人戦と同じで、1段目の目的に合う。空席の初めの Copper 7 枚も山から引いてある。
- 空席のターン: ターンの番号（`turn_number`）は両方の席のターンを数える。学習者のターンは、追加ターンのない王国で `(turn_number + 1 - seat) // 2` である。ターンの上限（既定 1,000）も両方の席を数えるので、学習者には 500 ターンほどである。
- 席: `seat_a` は対局ごとに入れ替わるので、学習者は半分の対局で後手になる。1人用の測り方では先手か後手かは数に入らない。
- Attack: 空席に当たる。Witch の Curse は空席に入り、Curse の山を減らす（測った値は下）。Militia は空席に断れない決定を出す。Bandit、Bureaucrat、Council Room の効果も空席に入る。どれも学習者の札を変えず、学習者に返るのは Curse の山の枚数だけである。
- Possession: 学習者が空席の山札でターンを1つ多く行い、そのターンに得る札は学習者に入る。1人用の形の意味を壊すので、1段目の王国から外す。
- Outpost: 空席のターンが間にあるので2人戦と同じに働く。ただし上のターンの式が外れる。
- 終わり方と同点の判定: 2人戦と同じ。勝ち負けは意味を持たず、学習者の点（`score` の学習者の席）だけを読む。
- 行: 変わらない。空席の欄は、何も得ない札が山札、手札、捨て札を回るのを見せる。

費用: 空席の決定は学習者の決定とほぼ同じ数ある（下の表で 107,038 と 109,026）。空席の行は NumPy で答えるので網は通らないが、1回の `step` の行のうち網に渡るのは半分ほどになる。

### (a') 空席をエンジンの外枠で答える

(a) と同じ答え方を `engine/src/batch.rs` の `VecEnv` が持ち、空席の決定を呼び出し側に返さずに進める。ターンの手順、区画、観測、フレームの積みは触らない。歪めるものは (a) と同じで、行は全部学習者のものになる。

### (b) 準備の印で2つ目の席にターンを渡さない

席の数は 2 のまま、`Rules`（`engine/src/state.rs`）に1人用の印を足し、P1 にターンを与えない。P1 は初めの札を持ったままいる。触る所:

- `start_turn`（`engine/src/turn.rs`）の普通のターンを選ぶ `normal` を、印があれば P0 にする。ターンの番号は学習者のターンの数になる。
- `other()` のうちエンジンの本体のものは、次のように不在の P1 に当たる。
  - `card.rs` の Attack の犠牲者の列（`attack_others` の `left`、`resume` の輪）: 印があれば犠牲者を持たない。Witch は Curse を配らず、Militia の決定も出ない。
  - `turn.rs` の `AttackPlayed` の窓（P1 の反応）: P1 は反応の札を持たないので、源がなく閉じる。変えない。
  - `council_room.rs`: P1 が1枚引く。学習者に返らないので変えない。
  - `turn.rs` の Possession の追加ターン（`ExtraTurns::end_turn`、`controller`、`whose`）と `possession.rs`: P1 の操られるターンを作る。準備が印のある王国で Possession を断る。
  - `ExtraTurns::take` と `previous_was_mine`: 全部のターンが学習者のものになるので、Outpost の追加ターンは「3回続けてのターン」としていつも外れる（コードからの推論、測っていない）。準備が印のある王国で Outpost を断るか、1人用の Outpost の意味を決める。
  - `observe.rs`、`zones.rs`、`obscheck.rs`、`view.rs` の見る人と相手: P1 の札を隠すだけなので、そのまま働く。
- `score` は P1 の点（3）も数える。勝ち負けは読まない。
- `batch.rs` は学習者をいつも P0 に座らせる（`seat_a` を 0 に固定）。Python の `VecEnv` と `_core.pyi` に引数を足す。

行は変わらない。P1 の欄は初めの5枚の手札と5枚の山札のまま止まる。

### (c) 本当にプレイヤーを 1 人にする

`Player::COUNT` を 1 にできる形（実行時の数か、型の引数）にする。

- 定数になるもの: 準備の山の大きさ（Copper と Estate の式）、`score` の比べ、`outcome`。
- 決めることになるもの: `other()` の意味（相手がいない時の値）、Attack の犠牲者の列、Possession と Outpost、隠した情報の検査（`obscheck.rs` は見る人と相手の組で作ってある）。
- 行: 2人分の欄（`vp`、`discard_top`、`debt`、`inherited_bought`、`inherited_card`、`size` と `known` の区画のうち P1 の7つ）が半分になり、版が上がる。2段目と同じ形にするには P1 の欄を埋めることになり、それは (b) の行と同じである。
- Python: `Batch.score` と `Batch.outcome` の `(n, 2)`、`1 - seat_a`、`Tally`、`viewer_arg` の 0 か 1。
- ADR 0001 の2人戦の決定と食い違う形を、エンジンの型に持ち込む。

## 候補 (a) を測った結果

命令（`python/` で、`UV_PYTHON_DOWNLOADS=never UV_OFFLINE=1`）は `uv run --locked python examples/solitaire.py --games 2000 --rows 256 --seed 1 --kingdom <組> --learner <買い方>`。ターンの上限は 1,000、2,000 局、Apple M1 の1スレッド（`VecEnv` の `step` は1スレッドで動く）。買い方は4つ。

- `money`: `dominion.policies.BigMoney`。
- `militia`、`witch`: BigMoney に、Gold が買えずその札が買える時にその札を買い、使えれば使う規則を足したもの。
- `piles`: Estate、買える一番安い王国の札（コスト 2、次にコスト 3）、Curse の順に買う。3つの山を空にするための素朴な規則で、強さを狙っていない。

| 組 | 買い方 | 4枚目の Province（平均、中央、10 から 90 パーセンタイル） | 8枚目の Province | 3山の終わり | 上限で切った対局 | 空席の決定（うち断れない） | 空席の終わりの点 | 秒（うちエンジン） |
|---|---|---|---|---|---|---|---|---|
| First Game | money | 16.86、17、14 から 19 | 25.93、26、23 から 29 | 0 局 | 0 | 107,038（0） | 平均 3.00 | 1.5（0.4） |
| First Game | militia | 21.79、21、16 から 29 | 32.06、32、26 から 39 | 0 局 | 0 | 198,256（66,764） | 平均 3.00 | 2.5（0.6） |
| Improvements | witch | 17.06、17、14 から 20 | 26.47、26、23 から 31 | 48 局（35.92、35、33 から 40） | 0 | 109,189（0） | 平均 -4.57、最低 -7 | 1.8（0.5） |
| First Game | piles | 0 局 | 0 局 | 34.73、34、28 から 43 | 0 | 146,445（0） | 平均 3.00 | 2.2（0.5） |

読み方:

- 例は、Province の数と空の山の数を行の Supply の欄から読み、Province の数が空席の決定の後に減ったら止まる。決まりで終わった対局の最後の `step` が空席の決定に答えていても止まる。
- 対局が終わった時の Province と空の山は、最後の位置が返らないので、最後の `step` の前の位置に、その `step` の答えが買いならその買いを足して読む（`after_answer`）。最後の答えが買い以外で Supply を変える対局（Workshop で獲得する答えが最後、など）は、Supply が変わらないと読むので、読んだ終わりが決まりに合わない（Province が尽きたのでも空の山が3つ以上でもない）時に止まる。それより外れた読みは拾えない。この4つの買い方と6組の実行では止まらなかった。
- `money`、`militia`、`witch` では、学習者の終わりの点が「Province × 6 + 初めの Estate 3」の形で、読んだ Province の数と合わなければ止まる。どの実行も止まらなかった。
- `money` が3山の終わりに届かないのは、いつも Province が先に尽き、空の山が Province の1つだけで終わるからである。
- Witch の行の空席の点は、空席が平均で Curse を 7.57 枚、多い対局で 10 枚（山の全部）受け取ったことを示す。Curse の山が空になる対局がある。Witch の行で3山の終わりに届く 48 局は、Province の山を含めて空の山が3つになった対局で、目標 2 にも届いている（下の「目標」）。
- Militia の行は、断れない決定が空席に実際に来ることを示す。空席は番号の一番小さい合法手で答え、対局は止まらない。
- 2,000 局は 2 秒ほどで、エンジンの時間はその 3 分の 1 ほどである。残りは Python の方策と行の受け渡しである。学習の速さは網の評価が決め、空席の行の費用はその前で小さいと見込む（推定。網を入れて測っていない）。
- `militia` と `witch` が `money` より遅いのは、その札を $4 か $5 のたびに買うからで、Attack の強さを測ったものではない。

## 基本セットの課題の組（提案。持ち主のレビュー待ち）

この節は提案である。持ち主がレビューして採るまで、1段目の課題の組は決まっていない。

### 王国

基本セットのルールブックの推奨セットのうち、基本セットだけで組む6組を使う。エンジンは基本セットの王国の札 26 種を全部動かし、テスト `test_every_recommended_set_is_a_kingdom_the_engine_plays` が6組を準備できることを確かめる。

| 組 | 王国の札 |
|---|---|
| First Game | Cellar、Market、Merchant、Militia、Mine、Moat、Remodel、Smithy、Village、Workshop |
| Size Distortion | Artisan、Bandit、Bureaucrat、Chapel、Festival、Gardens、Sentry、Throne Room、Witch、Workshop |
| Deck Top | Artisan、Bureaucrat、Council Room、Festival、Harbinger、Laboratory、Moneylender、Sentry、Vassal、Village |
| Sleight of Hand | Cellar、Council Room、Festival、Gardens、Library、Harbinger、Militia、Poacher、Smithy、Throne Room |
| Improvements | Artisan、Cellar、Market、Merchant、Mine、Moat、Moneylender、Poacher、Remodel、Witch |
| Silver & Gold | Bandit、Bureaucrat、Chapel、Harbinger、Laboratory、Merchant、Mine、Moneylender、Throne Room、Vassal |

ルールブックの残りの推奨セットは、基本セットの5枚と拡張の5枚で組む。エンジンが動かす拡張の札は、1つの拡張から多くて2種（Seaside の Caravan と Outpost、Adventures の Ratcatcher と Royal Carriage）なので、どの組も準備できない。

### 目標

どれも小さいほど良いターンの数である。

1. 4枚目の Province を得たターン。
2. 8枚目の Province を得たターン。
3. 空の Supply の山が3つ以上になって対局が終わったターン。Province の山も山の1つに数える（エンジンの終わりの決まりと同じ）。

数え方:

- ターン: 学習者の普通のターンだけを、学習者の最初のターンを 1 として数える。相手の席のターンと追加ターンは数えない。6組には追加ターンを与える札がない。
- 得る: 買うことに限らない（Remodel で Gold を Province にするのも得る）。Supply の Province の山が減ったことで数える。
- ターンの上限が先に来た対局: 上限で切れた対局の数を別に出し（例の出力の「ended at the turn limit」）、切れる前に届いた Province の目標だけを数える。目標 3 は、決まりで終わった対局だけに数える。届かなかった目標はターンの平均に入れない。届いた対局の数は目標ごとに別に出す（「reached in N games」）。
- 8枚目に届くか: 2人戦の Province の山は 8 枚である。(a) と (b) では相手の席が Province を得ないので、学習者は 8 枚全部を得られる。8枚目を得たターンの終わりに対局が終わるので、目標 2 は Province で対局が終わったターンと同じである。
- 3山: 対局が終わった時に空の Supply の山が3つ以上あれば、目標 3 に届いたとする。「Province が尽きていない終わりは3山の終わり」という推定ではなく、空の山の数を読む。Province が尽きたターンに空の山が3つ以上にもなる対局（Province の山が3つのうちの1つになる。例は (a) の Improvements の witch で、2,000 局のうち 48 局）は、目標 2 と目標 3 の両方に届いたとし、それぞれを同じターンで数える。目標 1 と 2 は同じ対局で測り、目標 3 は3山を狙う別の対局でも測る。この同時の終わりは、実際の対局のテスト（`test_an_ending_with_the_provinces_gone_and_three_empty_piles_reaches_both_goals`）と、合成した位置のテスト（`test_the_last_buy_is_applied_to_the_position_before_the_last_step`）で確かめてある。

候補ごとに数が受けるもの:

- (a) 外の空席: 空席のターンはターンの番号を倍にするが、数えるのは学習者のターンなので、数は変わらない。空席は山から札を取らない（初めの Copper 7 枚は2人戦と同じに山から引いてある）。Witch の Curse は空席に入り、Curse の山を減らす。学習者は自分で Curse を得ずに3山の1つを作れるので、目標 3 に効く（6組では Size Distortion と Improvements）。ほかの Attack と Council Room の効果は空席に入り、数に返らない。上限 1,000 は両方の席を数えるので、学習者には 500 ターンほどである。
- (a') 外枠の空席: (a) と同じ。
- (b) 準備の印: ターンの番号がそのまま学習者のターンの数になり、上限も学習者のターンで数える。Attack は犠牲者を持たないので、Curse の山は学習者が自分で得た分だけ減る。
- (c) 1人: 山の大きさを1人用に決め直せば目標 2 の 8 も変わる。2人戦の大きさを保てば (b) と同じである。

### 6組で測った値

命令は「候補 (a) を測った結果」と同じ（`--kingdom` に組の名前）。

| 組 | money の4枚目（平均） | money の8枚目（平均） | piles の3山（平均、中央、10 から 90 パーセンタイル） |
|---|---|---|---|
| First Game | 16.86 | 25.93 | 34.73、34、28 から 43 |
| Size Distortion | 16.86 | 25.93 | 34.67、34、28 から 43 |
| Deck Top | 16.86 | 25.93 | 180.83、174、120 から 249 |
| Sleight of Hand | 16.86 | 25.93 | 34.67、34、28 から 43 |
| Improvements | 16.86 | 25.93 | 34.73、34、28 から 43 |
| Silver & Gold | 16.86 | 25.93 | 34.67、34、28 から 43 |

どの実行も 2,000 局が上限の前に終わった。`money` の値が6組で同じなのは、BigMoney が王国の札を買わず使わず、シャッフルが同じ種の列から来るからで、王国は Supply に並ぶだけである。Deck Top にはコスト 2 の王国の札がなく、`piles` は Estate と Curse で山札が弱ったままコスト 3 を待つので遅い。`piles` は目標 3 に届くことを示す下の基準で、学習の目標値ではない。

### レビューで決めてほしいこと

- 6組 × 3目標を1段目の課題の組にするか。
- 上限で届かなかった対局の扱い（届いた対局の数を別に出し、平均に入れない、を既定とする）。
- (a) で Witch の Curse が空席に入って Curse の山を空にすることを、目標 3 で認めるか（2人戦でも Curse は相手に入るので、認めるのを既定とする）。
- Province が尽きたターンに空の山が3つ以上にもなる対局を、目標 2 と目標 3 の両方に数えるか（既定: 数える。それぞれを同じターンで読む）。

## 比べた表

行の数は次の命令で数えた（リポジトリの根で）。「本体の2人の行」は、`engine/src` の各ファイルで、先頭が `#[cfg(test)]` の最初の行より前（テスト専用の項目が出る前）にある、`Player::COUNT`、`[Player::P0, Player::P1]`、`.other()`、`Player::P1` を書く行である。テストのモジュールで切るのではなく、ファイルの中の最初の `#[cfg(test)]` で切る。

```sh
cd engine/src && for f in $(rg --files -g '*.rs' | sort); do
  awk '/^#\[cfg\(test\)\]/{exit} {print}' "$f" |
    rg -c -e 'Player::COUNT' -e '\[Player::P0, Player::P1\]' -e '\.other\(\)' -e 'Player::P1' | sed "s|^|$f |"
done | awk '{n+=$2; f++} END {print n, "lines in", f, "files"}'
```

これは `74 lines in 16 files` を出す（ファイルごとの行は `awk` の前の出力で、検査のモジュール `obscheck.rs`、`selfcheck.rs`、`verify_turns.rs`、`verify_natural.rs` の 33 行を含む）。切り方で数は変わるので、数はこの命令の出力に従う。ほかに `encode.rs` が2人分の欄と区画を 18 行で書く。単位の数は推定である。

| | (a) 外の空席 | (a') 外枠の空席 | (b) 準備の印 | (c) 1人 |
|---|---|---|---|---|
| 触るファイルと行 | `engine/src` は 0。Python の例とテスト（この単位で足した） | `batch.rs`、`python/rust/lib.rs`、`batch.py`、`_core.pyi` の 4 ファイル、50 行ほど（推定） | `state.rs`、`turn.rs`、`card.rs`、`setup.rs`、`batch.rs`、`lib.rs`、`batch.py`、`_core.pyi` の 8 ファイル、40 行ほどとテスト（推定） | 本体の 74 行と `encode.rs` の 18 行の大半、Python の 9 行、テストの多く |
| 本体の危険 | なし | ない（外枠だけ） | ターンの手順（`start_turn`）、Attack の輪、追加ターンの列の意味 | ターンの手順、区画、観測、フレームの積みの全部 |
| 歪めるもの | 空席のターンがターンの番号と上限に入る。Attack と Council Room が空席に効き、Curse の山が減る。Possession は外す | (a) と同じ | Outpost が働かない。Possession は外す。P1 の欄が止まる | 決め方による |
| 行の形 | 変わらない | 変わらない | 変わらない | 変わる（版が上がる） |
| 動かし直す検査 | `ci/checks/40-python.sh` | 40-python、`batch check`、`cargo test --locked` | selfcheck、obscheck、変異の一覧（31、34）、Kani、ターンの検査（verify-turn-sequence）、32-engine-games | 全部 |
| 単位 | 1 | 1 | 2 | 6 から 10 |

## 推す形と単位

(a) を1段目の形にする。理由は3つ。エンジンのコードを変えずに今動き、測った値がある。行の形が2段目と同じで、相手の欄も動く札を見せる。歪めるものは学習者の点とターンに返らず、返るのは Curse の山だけで、課題の決め方で扱える。(b) はターンの番号がそのまま学習者のターンになるが、ターンの手順と追加ターンの意味を変え、検査の全部を動かし直すことになり、得るものに比べて高い。(c) は ADR 0001 と食い違い、行も変わる。

単位（各 100 回の道具の呼び出しより少なく、この順）:

1. **solitaire モジュール**: `python/src/dominion/solitaire.py` を作り、例の `decline`、推奨セットの表、3つの目標の数え方（終わりの読み `after_answer` を含む。最後の答えが買い以外で Supply を変える対局は読めないので、エンジンが終わった時の Supply か終わりの理由を返すようになれば、その読みに替える）、学習者のターンの数え方、空席を答えて学習者の行だけを方策に渡す回し方を移す。`python/src/dominion/__init__.py`、`python/tests/test_solitaire.py`、`python/examples/solitaire.py`（モジュールを呼ぶだけにする）、`README.md` の使い方、`docs/design/batch-and-python.md` に1人用の節。検査は 40-python。課題の組の提案が採られてから始める。
2. **王国の集まり**: `VecEnv` が対局ごとに名指した集まりから王国を引けるようにし、6組の後の既定の集まり（エンジンが受け入れる札から Possession と Outpost を除く）を置く。`batch.rs` には検査が使う集まりからの引き方（`pool_kingdoms`）があり、`python/rust/lib.rs`、`batch.py`、`_core.pyi` がそれを渡す。検査は 40-python と `batch check`。
3. **(a') 外枠の空席**（測ってから）: 1段目の学習の回しで網の1回の評価に渡る行の数を測り、空席の行が費用の目立つ部分なら `batch.rs` に移す。

## 持ち主への問い

1. 「基本セットの課題の組」の提案を採るか。既定: 6組 × 3目標で、上限で届かなかった対局は届いた数を別に出して平均に入れない。
2. ターンの数え方は学習者の普通のターンだけか。既定: そうする（同点の判定と同じ）。そのため1段目の王国から Outpost を外し、ターンの式がそのまま正しい王国にする。
3. Attack を1段目の王国に残すか。既定: 残す。効果は空席に入り、学習者に返るのは Curse の山の枚数だけである。
4. 山の大きさは2人戦の大きさか。既定: そうする。
5. 6組の後の王国は対局ごとに無作為か。既定: 単位 2 の集まり（Possession と Outpost を除く）から対局ごとに無作為。
