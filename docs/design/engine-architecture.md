# エンジンの設計（M1）

M1 で作るエンジンの型と骨格の設計を記録する。型、関数の形、モジュールの割り当ては `engine/` にあり、中身は `todo!()` である。決定の要点は [ADR 0010](../adr/0010-engine-architecture.md) にある。

ルールブックは `sources/rulebooks/text/` の文字起こしを、その場で読んだ。ページは PDF のページ順（文字起こしの改ページで数えた番号）で書く。ルールは私たちの言葉で書き、文面は写さない。

この文書が書くエンジンの振る舞いは、断りがない限り設計の意図であり、まだ動かしていない。中身は `todo!()` で、確かめたのは型が通ること（`cargo check`）、コンパイラが拒む書き間違い（`engine/check_mutations.sh` の 22 件）、3 つのテスト（大きさの表示、手順を積む順、`Choice` の番号の往復）だけである。動かした結果として書くものには、コマンドを添える。

## 問題

エンジンは決定点ごとに止まり、止まった位置をデータとして状態に持つ（ADR 0004）。探索のために状態を何百万回も複製し、プレイヤーごとに見えるものだけを返し、人間の対局ログを再生する。これから多くの作業者が、数百枚のカードを別々に書く。形を決めにくくしている制約は次のとおり。

- 試作の複製は 299.2 ns で、69.3% がアロケータだった（`docs/research/language-prototype-measurements.md`）。区画ごとにヒープを持っていた。
- 試作では、止まった位置が、その決定で出した手を全部処理するかをコンパイラが確かめなかった。漏れは実行時の panic で、乱数のエージェントは Possession まで届かなかった。
- 探索は、本物の対局の未来（山札の順番、乱数の状態）を読んではいけない。
- 人間のログは山札の順番ではなく、引いたカードの順番を記録する。しかも相手が普通に引いたカードは出ない（[docs/rules/open-questions.md](../rules/open-questions.md) の Q-0003）。
- 複数枚を選ぶ決定の粒度は、AI の行動空間を決める（`docs/brief.md`）。

## 使い方（呼び出し側から見た形）

型より先に書き、型をこれに合わせた。同じコードが `engine/examples/caller.rs` にあり、`cargo check --all-targets` で型を確かめている（G4）。動かしてはいない。

```rust
// 乱数の対局。同じ Rng が手と引くカードを決めるので、シードで再生できる。
let mut rng = Rng::new(seed);
let mut s = kingdom.start(Rules::default(), &mut rng)?;
while s.decision().is_some() {
    let legal = s.legal();
    let c = legal.as_slice()[rng.below(legal.len() as u32) as usize];
    s.step(c, &mut rng)?;
}

// 探索: 複製は1回のメモリコピー。
let mut next = *node;
next.step(c, rng)?;

// 隠れ情報のサンプリング: 観測から状態を1つ作る。状態は生成器も山札の順番も持たない。
let mut s = real.observe(viewer).determinize(rng);

// 記録と再生
let mut s = kingdom.start(rules, &mut Recorder { inner: &mut rng, events: &mut events })?;
let replayed = replay(&GameLog { kingdom, rules, unlogged_draws, fallback_seed, events })?;

// 学習: 1回の呼び出しで全部の対局を1手ずつ進め、呼び出し側の配列に書く。
env.step(&actions, &mut out)?;
```

カードを書く人から見た形。カードは `engine/src/cards/<拡張>/<名前>.rs` の1ファイルで、`data/cards` の同じ名前の項目に対応する。

```rust
// Throne Room: 手札の Action を1枚選んでよい。選んだら2回使う。
fn play(h: Hook<'_>, me: Me) {
    h.plan().ask(Choose { me });
}
impl Decide for Choose {
    type Answer = Option<Slot>;            // 「してよい」なので Stop がある
    fn resume(self, h: Hook<'_>, a: Option<Slot>) {
        let Some(card) = a else { return };
        let owner = self.me.owner();
        h.plan().play(owner, card, Loc::Hand(owner), Some(self.me), 2);
    }
    /* subject, among, allows */
}

// Vassal: 山札の一番上を表向きに捨て、その札を続きで受け取る（B10）。
fn play(h: Hook<'_>, me: Me) {
    let mut p = h.plan();
    p.add_coins(2);
    p.discard_from_deck(me.owner(), 0);
    p.after(Flipped { owner: me.owner() });
}
impl After for Flipped {
    fn resume(self, h: Hook<'_>, did: Outcome) { /* did.card が Action なら、使うかを尋ねる */ }
}
```

## 形

データの形が先にある（foundational-thinking に従う）。

**状態は1つの `Copy` の値である。** `State`（`engine/src/state.rs`）は、全部の区画を固定長の配列か固定容量の列で持つ。複製は `let b = a;` のメモリコピーで、`Vec` や `Box` の欄を足すと derive が通らない（E0204）。大きさは 5,848 バイト、最大のフレームは 14 バイト（下の「サイズの測り方」）。

**区画は種類ごとの枚数で持つ。** 手札、捨て札、Supply、廃棄置き場、脇の群は `Counts`（種類ごとの枚数、64 バイト）である。山札は、1枚ごとの位置の列（下が先頭、上が末尾）で、各位置は「分かった種類と、誰が見たか」か「不明」を持つ。不明の位置の札は、誰かが引くか見る時に、`pool`（不明な位置の種類ごとの数）から `Chance` が決める。分かった札は山札のどこにでも置ける。捨て札の一番上は公開なので（Dominion2nd の PDF 9 ページ目）、`Own::discard_top` に1枚分を持つ。場のカードは1枚ずつの記録で持つ。

**乱数は状態の外から渡す。** `State::step(choice, &mut dyn Chance)`。エンジンはシャッフルしない。山札の不明な位置から1枚取る時に、`Chance` がどれかを決める。順番を誰も見ていない間は、1枚ずつ残りから一様に選ぶのと、先にシャッフルするのとは同じ分布になる。

**止まった位置は、型で答えの決まった構造体である。** カードの止まった位置は `Decide`（決定を待つ）、`Selects`（集合を選ぶのを待つ）、`Then`（先の手順の後に続く）、`After`（直前の手順の結果を受け取る）、`Later`（後のタイミングで動く保留効果）のどれかを実装する。`Decide::Answer` が答えの型を決め、合法手の一覧と、呼び出し側の手の解読は、同じ `among`、`Answer::parse`、`allows` を通る。

**効果は手順の列を書き、エンジンが書いた順に実行する（G1）。** フックは `Hook`（フック開始時の状態を読むだけ）を受け取り、`Hook::plan` で `Plan` に変えて手順を足す。`plan` は `Hook` を消費するので、手順を書いた後に状態を読むコードはコンパイルが通らない（E0382）。設計の意図では、フックが返ると、エンジンは手順を逆順にスタックに積み、書いた順に1つずつ、開く窓も含めて最後まで実行する。確かめたのは積む順（テスト `plan_runs_in_written_order`）だけで、スタックから取り出すループは `todo!()` である。

1つの手順の流れは3ファイルで追える。`frame.rs`（実行のループ）から `cards/<カード>.rs`（フックと手順）、そして `turn.rs`（手順の実装）である。

型が守る不変条件。どれも `engine/check_mutations.sh` が、破った版がコンパイルできないことを確かめている。

- 状態にヒープがない: `#[derive(Copy)]`（E0204）。
- 止まった位置が、自分の出した手を全部処理する: 答えの型が止まった位置ごとに決まる。モードの列挙を増やすと `match` が網羅でなくなる（E0004）。
- 登録漏れがない: 登録表、カードの定数、種別から要るフックの確認は、`build.rs` が `data/cards` と `src/cards/` から作る。手で保つ一覧はない。
- カードのコードが区画を直接変えない: `State` の欄は `cards/` から見えない（E0616）。
- 選択の集合を2回使わず、偽造もしない: `Selection` は複製できず、作れるのは `card.rs` の `pick_answer` だけである（E0382、E0599、E0451）。
- カードのコードは `Me`、`Slot`、`PlayRef` を作れず、エンジンの決定を尋ねられない（E0599、E0423、E0277。下の「カードの API の封印」）。

公開する面は小さい。`Kingdom::start`、`State::{status, decision, legal, step, observe}`、`Observation::{determinize, encode, legal}`、`Chance`、`replay`、`VecEnv`。フレームのスタック、区画の配置、誰が何を見たか、ターンの構造、窓、乱数を使う時点は、どれも外から見えない（`pub(crate)` 以下）。

行動空間は `Choice::Card(CardId) | Mode(u8) | Stop` で、`Choice::index` は 0 から 791 である。モードが 0 から 7、Stop が 8、カード番号 `c` が `9 + c` になる（A1）。モードと Stop を先に置いたので、`ids.txt` にカードを足しても、どの番号も動かない。カードの数は 783 で、合計は 792 である。カード番号は `data/cards/ids.txt` の行で決まり、追記しかできない（F3）。決定の種類 `DecisionKind` は、尋ねたカードの番号と、そのカードの `frames!` の中の位置で、どちらも手で番号を振らない。

## 統合の決定

土台は案 B である。統括の読みと、案を伏せた審査役の点（B 24、A 21）が一致した。理由は次のとおり。

- 状態は `Copy` でヒープがなく、未来（生成器、山札の順番）を持たない。大きさは案 B の 2,860 バイトに対し、案 A は 6,352 バイトだった。どちらも審査役が各案の骨格で測った値である（`.orchestrate/dominion-engine/reports/m1-arch-judge.md`。案 B は `cargo test -- --nocapture sizes`、案 A は `cargo run --example sizes`、各 1 回）。
- 情報の型は、プレイヤーごとの種類の数と「見た」印で、サンプリングは見る側の知識を守る。
- 行動空間は全カード共通のカード番号で、番号の意味が王国によって変わらない。
- 止まった位置ごとに型があり、答えの型が止まった位置で決まる。フックは種別に照らして確かめる。

案 A から移したもの（G）と、土台の直し（F）。「実装した」は型と関数の形を置いたという意味で、振る舞いは動かしていない。

- G1 効果の順番: 実装した。フックは状態を読むだけで、`Plan` に手順を足す。引く、捨てる、公開する、見る、獲得する、廃棄する、使う、脇に置く、尋ねる、と +アクション などの数の増減も手順である。数も手順にしたのは、後の拡張で数の増減に割り込むもの（-1 コインのトークン、Possession で所有者に回る勝利点トークン）があるからと、全部を手順にすると「書いた順が実行の順」に例外がなくなるからである。引く手順は途中のシャッフルで止まれる（`When::Shuffle` の窓）。持続の効果の登録だけは手順にしない。誰も割り込めず、フックが返るまで誰にも見えないからである。`#![deny(unused_must_use)]` を付けた。
- G2 場に残る理由: 実装した。場の記録ごとの `keeps`（その札が残る限り残る札の集合）と、保留効果ごとの `hosts`。Throne Room、Royal Carriage、Band of Misfits は `Plan::play` などに自分を渡して、明示的に登録する。スタックからは導かない。Vassal は自分を渡さないので残らない。
- G3 複数枚の選択: 実装した。呼び出し側には、1種類か Stop を1つずつ、非減少の順で出す。ループはエンジンが持ち、カードは `Selects` で集合を頼み、`Selection` を1回だけ受け取る。
- G4 呼び出し側の例: 実装した。`engine/examples/caller.rs`。
- G5 引きの抜けたログの再生: 形だけ。`GameLog::unlogged_draws` と `fallback_seed`、`Script::with_fallback`。これだけではサイトのログを再生できない（後の作業の「再生」）。
- G6 場所による種別: 実装した。`State::types_of(slot, Whose)`。
- G7 1つしか手のない決定: 実装した。`Rules::auto_single`（既定で有効）。`Rules` は状態とログに入る。
- F1 Band of Misfits と Overlord: 実装した。`Me` に `host`（場に残る札）と `this`（「この札」が指すもの）を分けた。Band of Misfits は `Plan::play_supply`（Dominion-Rules-DarkAges の PDF 5 ページ目）。Overlord は手元の Empires のルールブックの文面で `Plan::become_card` と `acts_as`。どちらが現行かは Q-0007。
- F2 Reckless: 実装した。`EngineFrame::Playing { me, follow }` で、1回の使用の中で指示を2回たどる。値は Trait のカード `Reckless` の `TraitRule` が持つ。
- F3 カード番号の固定: 実装した。`data/cards/ids.txt`、`tools/cards/validate.py`。この直しの回で、`origin/main` の写しとの比較を CI に足した（下の「レビューへの対応」）。
- F4 容量: 実装した。下の容量の表に、到達できる状態で panic する行はない。前の回の4つの未解決は、表現を変えて消した（B4）。
- F5 観測の型: 実装した。`Observation` は `State` と別の型で、`step` に渡せない。
- F6 フレームに隠れたカードを持たない: 型では強制していない。Library の `Skip` のように、持ち主の決定の間だけ、相手の見ていない札をフレームが持つ。観測とサンプリングは見る側自身の決定点でだけ定義し、往復の確認（`observe(determinize(observe(s, p)), p) == observe(s, p)`）もそこで行う。
- F7 Possession の獲得: 形だけ。`Step::Gain` の中で、Possession された人の獲得を所有者の捨て札に行き先ごと変える（Dominion-Alchemy-Rules の PDF 5 ページ目）。

捨てたもの。案 A の `Hosting` フレームからホストを導く方法、王国の中の番号の行動空間、山札をシャッフルして順番を持つ方法、`Scripted` のための2本目のシャッフル。案 B の `Window::used` の3枠は集合にし、Throne Room の `Again` はエンジンの `Step::Play { times }` にまとめた。

## レビューへの対応

PR 13 の2つのレビュー（`.orchestrate/dominion-engine/reports/review-pr13-a.md` と `review-pr13-b.md`）への直しである。

- A1 行動空間の番号: モードと Stop を先に、カードを後にした。`from_index` を書き、全番号の往復をテストした（`choice_index_is_stable_and_round_trips`）。Python の型の写しは、このブランチにはない（`grep` で確かめた）。
- A2 `Selection` の偽造: 作る関数を `card.rs` の外から呼べなくし、偽造の書き間違いを `check_mutations.sh` に足した。
- A3 動かしていない振る舞いの書き方: この文書と ADR 0010 で、意図と結果を分けた。2,860 と 6,352 の出典を書いた。
- B1 移動の動詞: 下の「移動の動詞と見た印」。
- B2 トリガーの名前: 窓の答えと `Fired` は `Source`（区画の札、ランドスケープ、State、保留効果）で名前を持つ。酒場マットの札は、エンジンの `Step::Call` が場に出してから `fire` を呼び、呼んだ札自身の `Me` を `Fired::me` に入れる。獲得、廃棄、捨てる時の窓は、動いた札を `Fired::moved` に入れる。
- B3 Clean-up の後の捨て札の一番上: 手札を先に、場の札を後に捨てる取り決めにした。何かを使ったターンは、場の公開の札が一番上になり、手札に何が無かったかを相手に伝えない。Q-0004 に結びつけた仮定である。
- B4 容量の panic: 下の容量の表。
- B5 足りない手順と読み取り: 下の「M1 が動かす仕組みの通し」と、`Plan` と `State` の該当する関数。
- B6 カードの API の封印: 下の「カードの API の封印」。
- B7 `PLAYS_CARDS`: 手で書く定数をやめた。`build.rs` が、カードのファイルの `play`、`replay`、`play_supply`、`play_aside`、`become_card` の呼び出しから導く。
- B8 断る答え: Stop だけにした。「してよい」の選択は `Option<Slot>` か `Option<モード>` で答え、`build.rs` は断る意味の名前（Stop、No、Pass など）のモードを拒む。
- B9 付属の種類: `Behavior::COMPANIONS`（Heirloom と、獲得する非 Supply の山）を、準備が読む唯一の場所にした。
- B10 「そうしたら」と一括の手順: `Plan::after` の続きが直前の手順の `Outcome`（動いた枚数と最後の札）を受け取る。結果は手順からその続きへ直接渡り、間の窓で別の手順が走っても書き換わらない。枚数が状態で決まる移動は、一括の手順（`discard_selected`、`trash_selected`、`discard_aside`、`deck_to_discard`）か、自分を積み直す続き（Library）で書く。

受け入れた提案。`Plan` に `#[must_use]` を付けた。`Autoplay` を prelude に入れた。検査の限界を下に書いた。`ids.txt` を `origin/main` の写しと比べる確認を CI に足した（`ci/checks/30-engine.sh` と `validate.py --base`）。番号の誤りは最初の1件で報告を止め、大文字小文字の違いと `build.rs` の拒否は直し方を言う。容量の表に、抜けていた行を足した。日本語を直し、用語を `GLOSSARY.md` に足した。`militia.rs` の説明を書き直した。

## カードの API の封印

カードのファイルは crate の中にあるので、`pub(crate)` のものは全部カードから呼べる。そこでエンジンのモジュールを `engine/src/kernel.rs` の下にまとめ、カードに見せないものを `pub(in crate::kernel)` にした。`cards/` は `kernel` の外にある。

- `Me` の欄と作る関数: カードは自分の `Me` を受け取って渡すだけで、作れない（`Me::default()` は E0599）。
- `Slot` の中身: カードは決定、トリガー、`State::slot_of` から `Slot` を得る。番号から作れない（E0423）。
- `PlayRef` の欄と作る関数、`State` の欄: 区画と場の記録を直接読めない（E0616）。
- `Plan::engine`: ターンの構造の決定を積む関数で、カードからは見えない。`Plan::ask` は `frames!` に載せた構造体（`Into<CardFrame>`）しか受け取らないので、`Buys` を尋ねるとコンパイルが通らない（E0277）。
- `Selection`: 中身も作る関数も `card.rs` の中だけにある（E0451）。

カードが読むのは `State` の `pub(crate)` の関数である。`count`、`size`、`any`、`known_top`、`owned`、`empty_supply_piles`、`phase`、`turn_has`、`previous_turn_was_mine`、`played_this_turn`、`slot_of`、`types_of`、`cost_of` など。

## 検査の限界

型と `build.rs` が捕まえないものを書く。どれもカードのテストで捕まえる。

- crate は、カーネルの単位まで `dead_code` と `unused_variables` を許している（`engine/src/lib.rs`）。そのため `-D warnings` が通っても、`Hook` や `Me` を無視するフックや、誰も呼ばない関数は見つからない。中身を書く単位でこの許可を外す。
- Attack と Duration の種別は、フックを要求しない。`attack_others` を呼ばない Attack や、後の効果を登録しない Duration もコンパイルが通る。
- `plan` の前に読んだ値は、先の手順が走った後には古い。「引いた後の手札の枚数」を `plan` の前に読むと、引く前の枚数になる。コンパイラは止めない。後の値は続き（`then`、`after`）で読む。
- `h.plan();` だけの文はコンパイルが通らないが、`let _p = h.plan();` は通る。
- 1つのフックの手順は、ファイル全体の `Plan` の呼び出しを `build.rs` が数えて `PLAN_CAP`（16）以下に抑える。分岐の片方しか走らないカードでも全部を数えるので、上限は控えめに効く。
- 必須の `Slot` の決定に合法な手がない時、そのフレームは何もせずに終わる。その `resume` に書いた手順は走らない。決定の有無にかかわらず走らせる手順は、決定の後にフックの中で書く（Bandit の捨てる手順）。

## 移動の動詞と見た印

`Zones::mv` を書く前に、動詞の全部を `engine/src/zones.rs` の `Move` に決めた（B1）。見え方は動詞が決め、カードは選ばない。

| 動詞（`Plan` の関数） | 元から先 | 見え方 |
|---|---|---|
| `draw` | 山札の上から手札 | 持ち主 |
| `look_top` | 山札の上（動かさない） | 持ち主 |
| `reveal`、`reveal_hand` | 手札（動かさない） | 公開 |
| `reveal_top` | 山札の上から表向きの脇の群 | 公開 |
| `gain` | Supply から捨て札、手札、山札の上 | 公開 |
| `trash`、`trash_selected`、`trash_from_deck` | どこからでも廃棄置き場 | 公開 |
| `discard`、`discard_from_deck` | 1枚を捨て札へ | 公開 |
| `discard_selected` | 何枚かを一度に捨て札へ | 枚数と一番上だけ公開 |
| `discard_aside` | 表向きの脇の群を捨て札へ | 公開 |
| `deck_to_discard` | 山札全部を捨て札へ | 非公開 |
| `topdeck` | 手札から山札の上 | 持ち主（直前に `reveal` したら公開） |
| `discard_to_deck` | 捨て札から山札の上 | 持ち主 |
| `set_aside` | 手札から表向きの脇の群 | 公開 |
| `swap_top` | 山札の上の分かった2枚を入れ替える | 持ち主 |
| 使う、呼ぶ、酒場へ | 場への出入り | 公開 |
| シャッフル | 捨て札を山札の不明な位置へ | 非公開 |

見た印の決まり。

- 公開の移動では、両方が札を知る。見た印は札と一緒に動く（`hand_seen`、`discard_seen`、両方が見た山札の位置）。
- 持ち主の移動では、持ち主が札を知る。Possession のターンは、ターンを操る人も知る。相手には、元からは見えない札が出て行き、先には不明な札が入る。
- 何枚かを一度に捨てる時、枚数は公開で、最後の1枚が捨て札の一番上として公開になる。残りは持ち主の移動として扱う。Dominion2nd の PDF 12 ページ目（Cellar の説明）が、一番上以外は見せなくてよく、枚数は公開だとする。サイトのログがどうかは Q-0009 に聞いた。
- 見た印のある区画から、相手の見ていない札が出て行く時は、印のある全部の種類の数を1つずつ下げる（0 で止まる）。出て行った札が、どの種類でもありえたからである。本当の種類だけを下げると、相手は「どの札が出たか」で違う2つの状態を見分けられてしまう。
- シャッフルは捨て札を山札の不明な位置にし、捨て札の見た印と一番上を消す。
- 捨て札の一番上が出て行く時（Harbinger）、新しい一番上は残りから `Chance` で決めて公開する。Q-0004 に結びつけた仮定である。
- 札が元の場所を離れた後の移動は何もせず、`Outcome::moved` を 0 にする。`Counts` は引く前に確かめるので、下に溢れることはない。
- Library の引きは、引いた札を `after` の続きに渡す。山札を空にしてシャッフルしても、表向きの脇の群は混ぜない（Dominion2nd の PDF 13 ページ目）。
- 山札の分かった位置は、山札のどこにあってもよい。Bureaucrat の連続や、後の拡張の途中に置く札もこの列で表せる。

## 受け入れた交換条件

- 状態は 5,848 バイトで、案 B の 2,860 バイトの約 2 倍である。内訳は下の「サイズの測り方」の表にある。代わりに、山札の位置、場の記録、保留効果、追加ターンの容量で panic しなくなり、入れ子の使用とその残る理由を表せる。複製の時間は測っていない（中身が `todo!()` のため）。
- 同じ種類のカードを区別しない区画を受け入れる。代わりに状態が小さく、山札の順番が引くまで存在せず、ログの再生が1枚ずつの引きでできる。
- 複数枚の選択は決定の数が増える（Militia で2枚捨てるなら2回）。代わりに行動空間が 792 の固定長で、組み合わせごとに道が1本になる。
- 全部の効果が手順なので、フックの中で自分の手順の結果を読めない。読むには続きを登録する。代わりに、設計の意図では書いた順が実行の順になり、後の拡張で割り込みや置き換えの窓を足しても、カードの形が変わらない。
- `State` は生成器を持たないので、呼び出し側が `Chance` を隣に持つ。代わりに、探索が本物の未来を読めず、記録、再生、シードの対局が同じ `step` を通る。
- エンジンのモジュールを `kernel` の下に置いたので、パスが1段深い。`lib.rs` が各モジュールを crate の根に出し直すので、コードは `crate::turn::Step` のまま書ける。

## 比べた別の形

- カードをデータにして、効果を解釈器で動かす。採らなかった。カードの中身をコンパイラが確かめられず、Possession や Band of Misfits のたびに命令が増える。
- 答えのログから効果を毎回やり直す。カードは読みやすいが、止まるたびにスナップショットが要り、Library のような繰り返しで再実行が二乗になる。
- フックが状態を直接変え、`Flow` を返す形（案 B のまま）。採らなかった。即時の操作と積む操作が混ざり、2行を入れ替えても通って、実行の順が変わった（審査役の確認）。

## 未決の問いと危険

- 区画を種類の数で持つ前提は、全カードで成り立つか。手札や捨て札で同じ種類を1枚ずつ区別するカードが来たら、区画の形を変える（ADR 0010 の見直しの条件）。
- Clean-up の後の捨て札の一番上（Q-0004）、Reaction の再使用（Q-0005）、Overlord の文面（Q-0007）、コストの比べ方（Q-0008）、何枚かを一度に捨てた時のログ（Q-0009）、Possession の所有者に見えるもの（Q-0010）。
- `types_of` と `cost_of` に、Inheritance、Trait、コストの減少を全部入れないと、選択の絞り込みと購入がずれる。
- 準備の拒否（容量の表）は、式を決めただけで、`Kingdom::start` と各 `*_bound` は `todo!()` である。動かして確かめるのはカーネルの単位である。

## 次に作るもの

`zones.rs`（`Counts`、山札の位置、`Zones::apply` と見た印、`census`）と、手順の実行のループを、Village、Militia、Moat で動かし、乱数の対局で `census`、観測とサンプリングの往復、記録からの再生を毎手確かめる。その後、下の「書いたカード」の振る舞いのテストを、カードの単位ごとに書く。

## M1 が動かす仕組みの通し

grounding の表の行ごとに、どの型で表すかを書く。どれも設計の意図で、動かしていない。

- Throne Room と Caravan: `ActionPhase` が Throne Room を選ばせる。`Choose`（`Option<Slot>`）で Caravan を選ぶと `Step::Play { times: 2, by: Throne Room }`。Caravan が場に入り、Throne Room が Caravan の `keeps` に入る。1回目の使用で `at_next_turn` が保留効果を登録し、2回目は同じ値なので同じ項目の数が 2 になる。Clean-up で、保留効果のホストの Caravan と、その `keeps` の Throne Room が残る。
- Outpost: 使うと、`turn_has(Flag::OutpostPlayed)` と `previous_turn_was_mine` を読み、印を立てる。条件を満たせば `cleanup_draw(3)`、`extra_turn(Outpost)`、次のターンの始めまで場に残るための保留効果を書く（Seaside2nd の PDF 5 ページ目）。
- Possession: `extra_turn(Possessed)`。追加ターンはプレイヤーと種類ごとの数で、Outpost の追加ターンが先に来る。そのターン、`State::actor` が所有者を返し、獲得は手順の中で所有者の捨て札に行き、廃棄は `PossessedTrash` に置かれ、Clean-up の後に戻る。Potion は `Cost::potion` と `Turn::potions`。
- Ratcatcher と Royal Carriage: 使うと `to_tavern` で酒場マットへ。`TRIGGERS` が `Live::Tavern` で働く。窓で選ぶと、エンジンの `Step::Call` が場に出し、呼んだ札の `Me` を `Fired::me` に入れて `fire` を呼ぶ。Ratcatcher はターンの始めの窓で手札を1枚廃棄し、Royal Carriage は `When::ActionResolved` の窓（使ったカードが場に残っている時だけ）で `Plan::replay(target, me)` を書く。
- Inheritance: 購入の答え `BuyAnswer::Event`。`Behavior::ONCE_PER_GAME` なので、`Tokens::events_used` の印が立った後は購入の候補に出ない。Supply の勝利点でない Action（4 コイン以下）を選び、`Step::Inherit` が長く脇に置く記録にして `Tokens::inherited` に種類を入れる。`types_of(Estate, Whose::Player(p))` がその種別を返す（Dominion-Adventures-Rules の PDF 17 ページ目）。
- Druid: 準備で Boon の山から3つを `FateDecks::druid` に表向きに置く。答えの型は `Boon`（`BOONS` の番号）で、`Choice::Card` にその Boon のカード番号を出す。`receive_druid_boon` が受け取り、Boon は Druid の脇に残る。
- Werewolf: `phase()` が Night なら `hex_others(me)`。Hex を1枚だけめくり、この使用で守られていない各相手がそれに従う（Dominion-Nocturne-Rules の PDF 3 ページ目）。Night でなければ3枚引く。どちらでも Attack なので Moat の窓が開く。
- Hex から来る State と Turn の印: `take_state` が `Tokens::states` に印を立てる。Buy フェイズの始め（`When::BuyPhaseStart`）に Deluded と Envious が `Flag::NoActionBuys` と `Flag::EnviousTreasure` になり、購入の候補と、Silver と Gold が読む `turn_has` に効く（Dominion-Nocturne-Rules の PDF 10 ページ目）。
- Pooka と Cursed Gold: Pooka の `COMPANIONS` が Heirloom の Cursed Gold を名指しし、準備が初期の Copper を1枚置き換える。Cursed Gold は `Autoplay::Unsafe` で、まとめて出すモードでは出ない。
- Way of the Mouse: 準備で Mouse の札を長く脇に置く記録にする。`ChooseWay` で Mouse を選ぶと、Way の `WAY` フックが `play_aside` を書き、その札の `PLAY` を `This::Aside` でたどる（Dominion-Menagerie-Rules の PDF 14 ページ目）。
- Trait（Cheap、Reckless）: 各カードの `TraitRule`。Cheap は `cost_of` で 1 下げ、Reckless は `Playing { follow: 2 }` と、場から捨てる時の山への返却。
- Band of Misfits と Overlord: F1 のとおり。Overlord を Throne Room で2回使う時、2回目は1回目に選んだ札（`acts_as`）の指示をたどる（Dominion-Empires-Rules の PDF 10 ページ目）。Debt は `Cost::debt` と `Tokens::debt`、返済は購入の答え `BuyAnswer::PayDebt`。
- Tomb: ランドスケープの `TRIGGERS`（`When::Trash`、`Live::Table`）。`add_vp` は Possession のターンなら所有者に行く。
- Merchant: `this_turn(owner, When::Played, FirstSilver)`。`wants` が、使った札が持ち主の Silver で、このターン初めての Silver（`played_this_turn == 1`）の時だけ働く。2枚の Merchant は同じ値なので、数 2 の1項目になる。
- Moat、Militia、Bureaucrat、Bandit、Witch: Attack を使うと、効果の前に各相手の `Window(AttackPlayed)` を開く。Moat は `unaffected` で印を付け、`EachOther` が飛ばす。Militia は集合を選ばせ、Bureaucrat は公開してから山札の上へ（手札に勝利点が無ければ手札全部を公開）、Bandit は上の2枚を表向きの脇の群に出して選ばせ、残りを捨てる。Witch は Curse の獲得。
- Sentry、Library、Harbinger、Vassal、Artisan: Sentry は上の2枚を見て、位置ごとに廃棄、捨てる、戻すを選び、2枚とも戻して種類が違えば順を選ぶ（`swap_top`）。Library は `draw` と `after` で1枚ずつ引き、Action なら脇に置くかを尋ねる。Harbinger は捨て札から山札の上へ。Vassal は山札の上を表向きに捨て、`after` で受け取り、Action なら使うかを尋ねる。Artisan は手札への獲得と、手札から山札の上への移動。
- Cellar、Chapel、Poacher、Council Room、Gardens: Cellar は集合を捨ててその枚数を引く。Chapel は 4 枚までの集合を廃棄する。Poacher の集合の大きさは、選ぶ時点の空の Supply の山の数（`empty_supply_piles`）と手札の少ない方。Council Room は相手にも1枚引かせる。Gardens は `owned`（手札、山札、捨て札、場、マット、脇の札）を 10 で割る。

## 審査の9つの負荷ケース

どれも型の上で追ったもので、動かしていない。

1. Throne Room が Throne Room を使い、それが Caravan と Village を使う: TR2 は Caravan と Village の `keeps` に、TR1 は TR2 の `keeps` に入る。Caravan は保留効果のホストなので残り、TR2 と TR1 も残る。Village は残らない。保留効果は同じ値なので1項目で数が 2、ホストはどちらも Caravan。
2. Possession のターンに Militia、所有者の Moat、Band of Misfits、獲得: 決定は所有者が答える。Militia の窓は所有者のもので、所有者が自分の Moat を出す（Dominion-Alchemy-Rules の PDF 5 ページ目）。Band of Misfits は `Whose::Nobody` で Supply を見る。獲得は所有者の捨て札へ行き先ごと変わる（F7）。勝利点トークンも所有者に行く。
3. Sentry で1枚廃棄、1枚戻した後、5枚引く途中でシャッフル: 戻した札は本人だけが知る山札の位置。引く手順は1枚ずつ取り、山札が空になった所でシャッフルの窓を通る。捨て札の見た印は消える。相手は廃棄された札だけを知る。山札の札を捨て札へ送ってからシャッフルする操作は、1枚ずつにすると結果が変わるので、そうした動詞は一括の手順にする。
4. Library で Action を脇に置きながら山札が尽きる: 脇の札は表向きの群（数）にあり、シャッフルに入らない（Dominion2nd の PDF 13 ページ目）。引いた札は `after` の続きが受け取る。最後に `discard_aside` が群を捨てる。
5. ターンの始めに Caravan、酒場の Ratcatcher、Reckless か Cheap の山: 窓の候補は Caravan（保留効果）と Ratcatcher（酒場の札）の2つで、本人が順を選ぶ。必須の Caravan が残る間は Stop を出さない。Reckless と Cheap はターンの始めの効果ではない。後の拡張のランドスケープや State の始めの効果も `Source` で同じ窓に並ぶ。
6. Night の Werewolf と、山札を公開させる Hex、State を与える Hex: Hex は1枚だけめくり、各相手が従う（`hex_others`）。山札の公開は `reveal_top`、公開した群の扱いは `discard_aside` など、山札全部を捨て札へは `deck_to_discard`、手札から山札の上は `topdeck`、State は `take_state`。Deluded と Envious は Buy フェイズの始めの印になる。Hex の効果のカードは書いていない（後の単位）。
7. Inheritance の Estate を Throne Room で使う、Band of Misfits の対象に Estate: Throne Room の `allows` は `Whose::Player` で Estate を Action と見る。Band of Misfits は `Whose::Nobody` なので Estate の山を選べない（G6）。Inheritance 自体も書けるようになった。
8. 後のマイルストーン: 下の「後のマイルストーンの仕組み」。
9. AI の側: サンプリングは観測を1回コピーし、相手の見えない位置に `unknown` の数から配る。状態に未来がないので、ノードごとに新しい `Chance` で進められる。観測とサンプリングは見る側自身の決定点で定義する（F6）。費用は測っていない。

## 容量の表（F4、B4）

到達できる状態で panic する行はない。「準備で拒否」は、`Kingdom::start` か `from_names` が `SetupError` を返すという意味で、式は決めたが動かしていない。

| 容量 | 値 | 上限での扱い |
|---|---:|---|
| 区画に入る種類 `MAX_KINDS` | 64 | 準備で拒否。Boon、Hex、State、ランドスケープは数えない。山札の位置は種類を 6 ビットで持つので、64 を超えるには位置の形も変える。 |
| 1種類の枚数 | 255 | ルールから。2人戦で最も多い Copper でも 60 枚。 |
| 王国の山 `Kingdom::piles` | 11 | 準備で拒否。王国 10 と bane 1。 |
| ランドスケープ | 6 | 準備で拒否。 |
| Trait `Kingdom::traits`、`Landscapes::traits` | 2 | 準備で拒否。 |
| Supply の山 | 24 | 準備で拒否。 |
| 分割の山の種類 `PileOrder::Runs` | 4 | 準備で拒否。M1 にはない。Castles の 8 は後の作業。 |
| 1つの決定の手 `Legal::MAX` | 128 | ルールから。64 種類 + ランドスケープ 6 + モード 8 + Stop = 79。全カードから名前を選ぶ決定は M1 になく、後の作業。 |
| フレームの積み `STACK_CAP` | 96 | 準備で拒否。`stack_bound` は、別の札を使える札（`build.rs` が導く）の枚数に1段の費用を掛ける。1段の費用はカーネルのフレームから導き、selfcheck で最深を比べる（後の作業）。 |
| 窓の使用済み | 64 + 8 ビット | 溢れない。区画の札は `Slot` ごと、ランドスケープは番号ごと。保留効果は印を使わず、数で消える。 |
| 1つのフレーム | 16 バイト | コンパイル時の確認。実測 14 バイト。 |
| 1つのフックの手順と登録 `PLAN_CAP` | 16 | 状態によらない。`build.rs` がファイルごとに `Plan` の呼び出しを数え、ループを拒む。`Steps` は状態の外にあり、複製の費用にならない。A が挙げた登録の 2 はこれにまとめた。 |
| 保留効果 `PENDING_CAP` | 24 | 同じ値（プレイヤー、タイミング、寿命、フレーム）は1項目にまとめ、数を数える（`u16`）。`later` のフレームは持ち主の1バイト以下とコンパイル時に確かめるので、異なる値の数は「種類ごとの `later` の変種 × 2人」以下で、準備で拒否する。 |
| 予約された追加ターン | 種類とプレイヤーごとの数 | 列がないので溢れない。数は `u8` で `saturating_add`。 |
| 山札の位置 `DECK_CAP` | 320 | 準備で、対局の総枚数がこれを超えたら拒否。1人の山札は総枚数を超えない。M1 の2人戦は 300 枚未満（B の計算、山の大きさから）。 |
| 場の記録 `IN_PLAY_CAP` | 64 | 準備で拒否。`pinned_bound` は、持続、別の札を使う、使い直す種類の枚数に、使用中の数を足す。上限では、もう区別の要らない記録を数に落とす。 |
| 長く脇に置く記録 | 4 | ルールから。Mouse の札 1 と Inheritance（1人1回）2。 |
| 表向きの脇の群 | 数で持つ | 溢れない。1人に同時に開く群は1つという仮定（M1 の Library と Bandit）。 |
| このターンの使用の数 `Turn::played` | 255 で止まる | 読む側は「初めての使用か」だけを見るので、止まっても答えは変わらない。 |
| `PlayRef::gen`、`InPlay::next_seq` | `u8` で巡回 | panic しない。1つの記録が 256 回使い回されると、古い参照が一致しうる。後の作業。 |

B が上限に届かせた最小の状態が、今どうなるか。

- 保留効果 25 個（10 枚の Caravan を 10 枚の Throne Room で2回ずつ、5 枚の Band of Misfits が Supply の Caravan を使う）: 25 個は全部同じ値なので、数 25 の1項目になる。
- 追加ターン 5 個（Possession を Throne Room で重ねる）: Possession の数が 5 になる。
- 山札の上の既知の札 17 枚（Bureaucrat を 17 回、引かずに）: 山札の位置の列に 17 個の分かった位置が積まれる。列は総枚数まで持てる。
- 手放せない場の記録 49 個: 64 の中に収まり、準備の `pinned_bound` も M1 の最大を 49 と見積もる（B の計算）。

種類の上限を上げる費用。`Counts` は1種類につき1バイトで、状態には 23 個ある（プレイヤーごとに 9 個、Supply、廃棄置き場、場の数の部分 2 個、`Turn::played`）。上限を 64 から 128 にすると、`Counts` で約 1,470 バイト、`KindTable` で 192 バイト増え、山札の位置は 1 バイトに収まらなくなる（計算、測っていない）。

## ルールの仮定の表

核の型かターンの構造に効くものだけを並べる。確認はルールブックの文字起こしを読んだもの。

| # | 仮定 | 結果 | 出典 | 設計への影響 |
|---|---|---|---|---|
| 1 | 手札の枚数、捨て札の一番上、場、廃棄置き場は公開。脇は原則として公開。自分の山札は数えられる | 確認。案 B は捨て札の一番上を持たず、Clean-up の捨て札を全部隠すとしていた | Dominion2nd p.9 | `Own::discard_top` を足した。Clean-up 後の一番上は Q-0004 |
| 2 | 足りない時は捨て札をシャッフルして下に置いてから行う | 確認 | Dominion2nd p.8 | 1枚ずつ取り、空でシャッフルしても、残りの札は全部その操作で取られるので同じ結果。変えない |
| 3 | 「見る」は元の場所に戻す。脇は表向き | 確認。案 B は Sentry の2枚を脇に置いていた | Dominion2nd p.8 | Sentry は山札の上の既知の位置にした |
| 4 | 1人に同時に起きることは本人が順を選ぶ。別の人には手番の人から | 確認 | Dominion2nd p.9、Dominion-Adventures-Rules p.8 | `Window` のまま |
| 5 | Reaction は1枚ずつ使う。同じ Reaction を再び出せるか | 前半は確認、後半は見つからない | Dominion2nd p.6 | Q-0005。`Window::used` を集合にした |
| 6 | Moat は Attack が何かをする前に出す | 確認 | Dominion2nd p.13 | 窓は効果の前に開く |
| 7 | Throne Room は1回目を解決し切ってから2回目 | 確認 | Dominion2nd p.14 | `Step::Play { times }` |
| 8 | Duration は残る。Throne Room で Duration を複数回使うと Throne Room も残る | 確認 | Seaside2nd p.3 | G2 の `keeps` |
| 9 | Outpost は、そのターンに初めて使い、前のターンが他人のものの時だけ。次の手札は3枚 | 確認。案 B の「3連続でない」は違った | Seaside2nd p.5 | `Turn` に `outpost_played` と `previous_was_mine` |
| 10 | Possession: 所有者が決定、所有者は札を見る、獲得は所有者の捨て札（行き先にかかわらず）、廃棄は脇に置き Clean-up 後に戻す、Attack は所有者に当たる、追加ターンは今のターンの後、同じターンなら Outpost が先、重ねて使える、追加ターンは同点の判定に数えない | 確認。行き先の上書きは案 B になかった | Dominion-Alchemy-Rules p.5–6 | F7。`TurnKind::Possessed`、`Tokens::normal_turns` |
| 11 | 酒場マットの札は場にない。呼ぶと場に出る | 確認 | Dominion-Adventures-Rules p.5 | `Live::Tavern` |
| 12 | Royal Carriage は、場に残っている Action の解決の直後に呼ぶ。複数を同じ Action に使える。Duration を使い直すと残る | 確認 | Dominion-Adventures-Rules p.14–15 | `When::ActionResolved`、`Plan::replay` |
| 13 | Inheritance は勝利点でない Action（4 コイン以下）。自分の Estate だけが変わる | 確認。案 B は「Command でない」としていた | Dominion-Adventures-Rules p.17 | G6 の `Whose` |
| 14 | Event は Buy を使う。Event を買った後は財宝を出せない | 確認 | Dominion-Adventures-Rules p.5 | `Turn::bought` |
| 15 | Night フェイズは Buy の後 | 確認 | Dominion-Nocturne-Rules p.3 | `Phase::Night` |
| 16 | Heirloom は初期の Copper を置き換える | 確認 | Dominion-Nocturne-Rules p.2–3 | 準備 |
| 17 | 「他の各プレイヤーが次の Hex を受ける」は1枚の Hex に全員が従う | 確認。案 B は犠牲者ごとに Hex を引いていた | Dominion-Nocturne-Rules p.3 | `Step::HexEach` |
| 18 | Boon、Hex、State はカードではない | 確認 | Dominion-Nocturne-Rules p.3 | 区画の種類を使わない |
| 19 | Druid の3つの Boon は準備で表向きにし、山から外す | 確認 | Dominion-Nocturne-Rules p.6 | `FateDecks::druid` |
| 20 | Way で Duration を使うと、自分の能力で使った時だけ残る。Mouse は脇の札を脇に置いたまま使い、それは動けない | 確認 | Dominion-Menagerie-Rules p.3、p.14 | `This::Aside` |
| 21 | Trait は王国の Action か財宝の山に1つ。Cheap は 1 コイン下げ、0 未満にしない。Reckless は1回の使用で指示を2回たどり、場から捨てる時に山へ戻す | 確認。案 B は Reckless を「2回使う」としていた | DomPlunder p.3–4、p.7–8 | F2 |
| 22 | Band of Misfits は Supply の札を Supply に置いたまま使い、それは場にない。Band of Misfits はその札が残る間残る。Command は選べない | 確認。案 B は「その札になる」としていた | Dominion-Rules-DarkAges p.5 | F1 |
| 23 | Overlord は選んだ札に場を離れるまでなる。Command の制限 | 前半は確認（手元の版）、後半は見つからない | Dominion-Empires-Rules p.10 | Q-0007。`become_card` |
| 24 | Debt があると購入できない。Buy フェイズに返し、Buy を使わない | 確認 | Dominion-Empires-Rules p.4 | `BuyAnswer::PayDebt` |
| 25 | Potion を含むコストの比べ方 | 確認 | Dominion-Alchemy-Rules p.2 | `Cost::le` |
| 26 | 「より安い」と Debt の比べ方 | 見つからない | なし | Q-0008 |
| 27 | 同点ならターン数の少ない方が勝つ | 確認 | Dominion2nd p.6 | `Tokens::normal_turns` |
| 28 | 終了は3つの山か Province の山が空 | 確認 | Dominion2nd p.4 | `EndTurn` |
| 29 | Tomb は自分の手番でなくても働く | 確認 | Dominion-Empires-Rules p.14 | ランドスケープの `TRIGGERS` |
| 30 | 財宝は何枚でも好きな順に出せ、出さなくてもよい | 確認 | Dominion2nd p.5 | 1枚ずつの決定と「まとめて出す」モード |
| 31 | 何枚かを一度に捨てる時、一番上以外は見せなくてよく、枚数は公開 | 確認 | Dominion2nd p.12 | `Vis::TopOnly`。サイトのログは Q-0009 |

まとめると、31 項目のうち、ルールブックで確かめたものが 28 ある（31 はこの直しの回で足した）。そのうち 8 項目（1、3、9、10、13、17、21、22）は案の仮定と食い違い、設計を変えた。一部だけ確かめ、残りが見つからないものが 2（5、23）、見つからないものが 1（26）である。見つからない部分は [docs/rules/open-questions.md](../rules/open-questions.md) の Q-0005、Q-0007、Q-0008 にした。

カードの単位で決める細部（ここでは決めない）: Way of the Mouse が脇の Duration を使った時に、Way に使った札が残るか。Harbinger で山札の上に戻した札を相手が見るか（今は持ち主だけ）。Vassal で使う札がシャッフルで動いた場合。Outpost が次のターンの始めの窓に、何もしない保留効果として並ぶこと。Cursed Gold 以外の財宝の自動の可否。

## 書いたカード（37 枚、型の確認だけ）

`engine/src/cards/` の 37 枚は、カードを書く人が書く形で、実際の止まった位置と手順を使い、足りない操作の代わりの置き物はない（`grep -rn 'GAP\|todo!' engine/src/cards/` は何も出さない）。どれもコンパイルが通ることだけを確かめ、振る舞いは動かしていない。振る舞いのテストは、後のカードの単位に属する。効果は書く前にルールブックの文字起こしと照らし、説明は私たちの言葉で書いた。

- 前の回の 8 枚: Village、Militia、Moat、Throne Room、Caravan、Possession、Band of Misfits、Sentry。
- この回の 29 枚: Cellar、Chapel、Library、Bureaucrat、Bandit、Mine、Remodel、Artisan、Harbinger、Vassal、Witch、Moneylender、Poacher、Council Room、Merchant、Gardens、Outpost、Ratcatcher、Royal Carriage、Inheritance、Druid、Werewolf、Pooka、Cursed Gold、Way of the Mouse、Reckless、Cheap、Overlord、Tomb。

Boon、Hex、State のカード（Druid と Werewolf が使う 24 枚）は書いていない。受け取る手順と番号の表（`BOONS`、`HEXES`、`StateCard`）だけを置いた。

## 後の作業（記録だけ）

この回では直さず、後の単位で扱うもの。

- レビュー B の「待てるもの」: Castles のための `Runs` の 8（+96 バイト）。Ruins、Knights、Loot のような混ぜた非 Supply の山を引く `Chance` の形（公開の API に効く）。Divine Wind の途中で増える種類。`Autoplay` の「最後に出す」の順。サイトのログからの再生の埋め戻し。種類の順を `CardId` で決めること。全カードから名前を選ぶ決定と `Legal::MAX`。`PlayRef::gen` と `next_seq` の幅。タイミングごとのトリガーの印と、`selected` と `possessed_trash` を1つにして 128 バイト減らすこと。観測とサンプリングを見る側の決定点で定義すると、公開の文書に書くこと。
- Possession の所有者に見えるもの（B の指摘）: 「所有者は所有された人が見るものを見る」を字のとおりに取ると、所有者は相手の捨て札の中身と、相手だけが見た山札の上を知ってしまう。Dominion-Alchemy-Rules の PDF 5 ページ目はそのターンに見るカードとカードの効果で見るものを、Dominion2nd の PDF 9 ページ目は捨て札を調べないことを言う。所有者はそのターンの Clean-up で相手の次の手札を見るので、その後の `hand_seen` は手札全部になる。`Vis::Owner` は操る人にも数える。Q-0010 にした。
- 再生（B の指摘）: G5 の別の乱数だけではサイトのログを再生できない。相手がログに出ない札を後で使った時点で、`Script` は `Mismatch::Draw` を記録する。ログを読む道具が、後の公開の出来事から隠れた引きを埋め戻し、最後まで見えない札だけに別の乱数を使う必要がある。見る、公開する、山札から捨てる時の `Chance::card` の呼び出しも、ログの別の動詞と対応させる。
- 性能の見積もり（B の見積もり、測っていない）: 単純な使用1回は、試作の 1 手 38.8 ns の 1.2 から 3 倍。窓の確認をタイミングごとの印で行えば 1.2 から 1.5 倍、種類を走査すれば 2 から 3 倍。状態で最も大きいのはフレームのスタックである。最初に測るもの: Village、Smithy、財宝の王国で、決定1回あたりの ns と、決定ごとのフレームと窓の数。実際の対局途中の `State` の `let b = a;`。窓の走査と `legal()` に使う時間の割合。

## 財宝をまとめて出すモード

2026-12-16 のユーザーの決定である（Q-0006）。財宝の段の答え `TreasureAnswer` に `PlayAll` を足した。手札の財宝のうち `Autoplay::Safe` のものを `Slot` の順に出し、`Autoplay::Unsafe` のものは手札に残す。財宝のカードは `AUTOPLAY` を書かないとコンパイルが通らない（`build.rs` が種別から確認を作る）。dominion.games の自動の財宝出しが何を除くかは、ユーザーの記憶（Cursed Gold、Fool's Gold、Goat、持続の財宝など）で、確かめていない。エンジンの印は、カードの効果から各カードの作業で決める。

## 後のマイルストーンの仕組み

B の確認を受けて更新した。核の型を変えるものは最後にまとめる。

- 山とプレイヤーのトークン: `Pile::tokens` と `Tokens`。+1 カードなどの山のトークンは `When::Played` で働く。核の変更なし。
- 交換する Traveller: 場から捨てる時の窓と、交換の手順。核の変更なし。
- Project と Artifact: 買えるランドスケープ。窓では `Source::Landscape` で名前を持つ。Treasure Chest は `When::BuyPhaseStart`。核の変更なし。
- Villager と Coffers: `Tokens` の数。使うのはアクションと財宝の段のモード。核の変更なし。
- Exile: `Loc::Exile` と `Counts` をプレイヤーごとに。列挙の値を足す。
- Horse: 非 Supply の山と、山へ戻す手順。核の変更なし。
- 分割の山と回る山: `PileOrder::Runs`。Castles は大きさだけ変える。
- Shelter: 準備の初期の山札。Overgrown Estate は動く札の `Live` を足す。
- Ally と Favor: ランドスケープと `Tokens` の数。Cave Dwellers の始めの効果も `Source` で窓に並ぶ。
- Shadow: シャッフルの後に山札の下に置く。山札の位置の列で表せる。
- コストの減少: `cost_of` の1か所と `Turn` の数。核の変更なし。
- 獲得、購入、廃棄、捨て、公開の時の効果: `When` の値と、その手順の窓。動いた札は `Fired::moved`。Watchtower と Trader の置き換えも、獲得の手順の窓で書ける。
- 同時の効果の順をプレイヤーが選ぶ: `Window`。区画の札以外の源も `Source` で並ぶ。
- 動いた後の札を効果が探す: `PlayRef` の世代。数の区画で「今獲得した札」を探すには区画ごとの出口の数を足す。
- 何種類もの追加ターン: `TurnKind` の値と、種類ごとの数。

核の型を変えるもの: 手札や捨て札で同じ種類を区別するカード、64 を超える種類（ADR 0010 の見直しの条件）。混ぜた非 Supply の山（Loot、Ruins、Knights）を `Chance` で引く形は、プレイヤーに属する `DrawEvent` と `Event::Drew` を変える。Omen と Prophecy の Divine Wind は、準備で決めた種類と容量の確認を対局の途中で変える。

## サイズの測り方

`cd engine && cargo test --locked -- --nocapture sizes` を1回実行した出力。型が同じなら値は変わらない。

| 型 | 案 B（審査役の測定） | PR 13 の前の回 | 今 |
|---|---:|---:|---:|
| `State` | 2,860 | 4,672 | 5,848 |
| `Frame`（最大のフレーム） | 11 | 13 | 14 |
| `Zones` | 1,839 | 2,547 | 3,380 |
| `Own` | 474 | 620 | 900 |
| `InPlay` | 481 | 945 | 1,217 |
| `PendingEffect` | 16 | 24 | 32 |
| `Observation` | 2,926 | 4,744 | 5,920 |

案 B の値は審査役の報告（`.orchestrate/dominion-engine/reports/m1-arch-judge.md`）から、前の回の値は前の回の設計文書から取った。今の値の内訳は `Deck` 386、`Played` 17、`Pending` 776、`Stack` 1,345、`KindTable` 194、`Turn` 80、`ExtraTurns` 4。

2,860 バイトからの増分 2,988 バイトの内訳。測った型の大きさから計算した。

| 欄 | 案 B | 今 | 差 | 理由 |
|---|---:|---:|---:|---|
| フレームのスタック | 353（32 × 11 + 1） | 1,345（96 × 14 + 1） | +992 | 入れ子の使用のための深さ 96。窓が `Source` と `About` を持ち、フレームが 14 バイトになった |
| 場の記録 `InPlay` | 481 | 1,217 | +736 | 記録を 48 から 64 に（B4）。記録ごとの `keeps`（G2）。数に落とした札の `settled` |
| 2人の `Own` | 948 | 1,800 | +852 | 山札の位置の列（1人 386 バイト、B4）。`selected`、`possessed_trash` の数。捨て札の一番上 |
| 保留効果 | 385（24 × 16 + 1） | 776 | +391 | 数、寿命、`HostSet` の 8 バイトの揃え |
| `Turn` ほか | 693 | 710 | +17 | `Turn::played`（64 バイト）と印。長く脇に置く記録を 16 から 4 に |

最後の行の「ほか」は、`State` から上の4つと `Zones` の中の2人分と場の記録を引いた残りで、`KindTable`、`Landscapes`、`FateDecks`、`Tokens`、`Supply`、廃棄置き場などを含む。

複製の時間は測っていない。中身が `todo!()` で、動く `State` を作れないためである。
